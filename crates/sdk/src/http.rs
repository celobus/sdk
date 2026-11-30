//! The HTTP request a raw endpoint takes ([`HttpRequest`]) and the response it answers ([`HttpResponse`]), the
//! name → values multimap of a form ([`Form`]), and what a typed endpoint's caller sent ([`BodyFormat`]).

use bytes::Bytes;
use celobus_proto as pb;
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::endpoint::Method;
use crate::error::{Error, Result};

/// What the caller of a typed endpoint sent (`ctx.request().body_format()`): JSON, or a form the platform turned into
/// the request message's JSON before the handler got it. `Unspecified` for a raw endpoint (its body is as it came),
/// a call from inside the platform, and a unit test.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BodyFormat {
    #[default]
    Unspecified,
    Json,
    /// `application/x-www-form-urlencoded`.
    FormUrlencoded,
    /// `multipart/form-data`.
    FormMultipart,
}

impl BodyFormat {
    pub(crate) fn from_proto(value: i32) -> Self {
        match pb::request::BodyFormat::try_from(value) {
            Ok(pb::request::BodyFormat::Json) => BodyFormat::Json,
            Ok(pb::request::BodyFormat::FormUrlencoded) => BodyFormat::FormUrlencoded,
            Ok(pb::request::BodyFormat::FormMultipart) => BodyFormat::FormMultipart,
            _ => BodyFormat::Unspecified,
        }
    }

    /// The caller sent a form (urlencoded or multipart).
    pub fn is_form(self) -> bool {
        matches!(self, BodyFormat::FormUrlencoded | BodyFormat::FormMultipart)
    }
}

/// The HTTP request a raw endpoint takes, as it came: the method, the public URL, the query, the headers (names
/// lower-cased, in order, a name may repeat), the body bytes and the client's address.
#[derive(Debug, Clone)]
pub struct HttpRequest {
    method: Method,
    url: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Bytes,
    client_address: String,
}

impl HttpRequest {
    pub(crate) fn from_parts(
        method: Method,
        url: String,
        query: String,
        headers: Vec<(String, String)>,
        body: Bytes,
        client_address: String,
    ) -> Self {
        Self {
            method,
            url,
            query: query.strip_prefix('?').map(str::to_string).unwrap_or(query),
            headers: headers
                .into_iter()
                .map(|(n, v)| (n.to_ascii_lowercase(), v))
                .collect(),
            body,
            client_address,
        }
    }

    /// A request for unit tests of raw handlers: header names are lower-cased; the URL is empty and the query with
    /// it until [`HttpRequest::with_url`], the client's address unset until [`HttpRequest::with_client_address`].
    pub fn test<N, V>(
        method: Method,
        headers: impl IntoIterator<Item = (N, V)>,
        body: impl Into<Vec<u8>>,
    ) -> Self
    where
        N: Into<String>,
        V: Into<String>,
    {
        Self::from_parts(
            method,
            String::new(),
            String::new(),
            headers
                .into_iter()
                .map(|(n, v)| (n.into(), v.into()))
                .collect(),
            Bytes::from(body.into()),
            String::new(),
        )
    }

    /// The same request made to this URL; its query is the URL's (for tests).
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        let no_fragment = self.url.split('#').next().unwrap_or("");
        self.query = no_fragment
            .split_once('?')
            .map(|(_, q)| q.to_string())
            .unwrap_or_default();
        self
    }

    /// The same request from this client address (for tests).
    pub fn with_client_address(mut self, address: impl Into<String>) -> Self {
        self.client_address = address.into();
        self
    }

    /// The method: always one the endpoint declared.
    pub fn method(&self) -> Method {
        self.method
    }

    /// The public URL the request was made to (scheme, host, path and query), for senders that sign the URL.
    pub fn url(&self) -> &str {
        &self.url
    }

    /// The query string, without `?` and not decoded (empty when there is none).
    pub fn query(&self) -> &str {
        &self.query
    }

    /// The first value of the query parameter `name`, decoded (`hub.challenge` of a URL check).
    pub fn query_value(&self, name: &str) -> Option<String> {
        parse_urlencoded(self.query.as_bytes())
            .into_iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v)
    }

    /// The first value of the header `name` (any case).
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Every header in order, names lower-cased; a name may repeat.
    pub fn headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// The body as it came: what a signature is computed over.
    pub fn body(&self) -> &[u8] {
        &self.body
    }

    /// The body as text, or 400 `invalid` when it is not UTF-8.
    pub fn text(&self) -> Result<&str> {
        std::str::from_utf8(&self.body).map_err(|_| Error::invalid("the body is not UTF-8 text"))
    }

    /// The body read as JSON into `T` (any `serde` type, `serde_json::Value` too), or 400 `invalid`.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_slice(&self.body)
            .map_err(|e| Error::invalid(format!("the body is not the expected JSON: {e}")))
    }

    /// The fields of an `application/x-www-form-urlencoded` body, or the plain (non-file) parts of a
    /// `multipart/form-data` one, by name and in order; file parts are left out. 415 `unsupported_media_type` for
    /// another content type, 400 `invalid` for a multipart body that does not parse.
    pub fn form(&self) -> Result<Form> {
        let content_type = self.header("content-type").unwrap_or("");
        let (media, rest) = content_type.split_once(';').unwrap_or((content_type, ""));
        let media = media.trim().to_ascii_lowercase();
        match media.as_str() {
            "application/x-www-form-urlencoded" => Ok(Form {
                fields: parse_urlencoded(&self.body),
            }),
            "multipart/form-data" => {
                let boundary = params(rest)
                    .into_iter()
                    .find(|(n, _)| n == "boundary")
                    .map(|(_, v)| v)
                    .filter(|b| !b.is_empty())
                    .ok_or_else(|| Error::invalid("the multipart form names no boundary"))?;
                Ok(Form {
                    fields: parse_multipart(&self.body, &boundary)?,
                })
            }
            other => Err(Error::new(
                415,
                "unsupported_media_type",
                format!(
                    "{} is not a form: send application/x-www-form-urlencoded or multipart/form-data",
                    if other.is_empty() {
                        "a body without a content type"
                    } else {
                        other
                    }
                ),
            )),
        }
    }

    /// The client's address as the platform's edge saw it; forwarding headers never reach the handler, so this is
    /// the one to trust. `None` in a unit test without one.
    pub fn client_address(&self) -> Option<&str> {
        (!self.client_address.is_empty()).then_some(self.client_address.as_str())
    }
}

/// The fields of a form: name → values, in the order they came.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Form {
    fields: Vec<(String, String)>,
}

impl Form {
    /// The first value of `name`.
    pub fn get(&self, name: &str) -> Option<&str> {
        self.fields
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// Every value of `name`, in order (`tag=a&tag=b`).
    pub fn all(&self, name: &str) -> Vec<&str> {
        self.fields
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
            .collect()
    }

    /// Every field, in order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.fields.iter().map(|(n, v)| (n.as_str(), v.as_str()))
    }

    pub fn len(&self) -> usize {
        self.fields.len()
    }

    pub fn is_empty(&self) -> bool {
        self.fields.is_empty()
    }
}

/// The response a raw endpoint answers: a status, headers in order (a name may repeat), a body.
///
/// `HttpResponse::ok()`, `::status(404)` or `::redirect(url)`, then `.header(..)` and one of `.text(..)`, `.json(..)`,
/// `.html(..)`, `.body(..)`; each body setter replaces the content type set before.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: Bytes,
}

impl HttpResponse {
    /// `200` with no body.
    pub fn ok() -> Self {
        Self::status(200)
    }

    /// This status with no body: 200 to 599.
    pub fn status(status: u16) -> Self {
        Self {
            status,
            headers: Vec::new(),
            body: Bytes::new(),
        }
    }

    /// `303 See Other` to `url`: an absolute `https://` URL or a path on the same endpoint (a browser form that lands
    /// on a page).
    pub fn redirect(url: impl Into<String>) -> Self {
        Self::status(303).header("location", url)
    }

    /// Adds a header (its name lower-cased); a name may repeat.
    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers
            .push((name.into().to_ascii_lowercase(), value.into()));
        self
    }

    /// A `text/plain; charset=utf-8` body.
    pub fn text(self, text: impl Into<String>) -> Self {
        self.body("text/plain; charset=utf-8", text.into().into_bytes())
    }

    /// A JSON body of `value`; a value that does not serialize answers 500 with no body.
    pub fn json<T: Serialize + ?Sized>(self, value: &T) -> Self {
        match serde_json::to_vec(value) {
            Ok(bytes) => self.body("application/json", bytes),
            Err(_) => {
                let mut resp = self.body("application/json", Vec::new());
                resp.status = 500;
                resp
            }
        }
    }

    /// A `text/html; charset=utf-8` body. It renders sandboxed: no script runs.
    pub fn html(self, html: impl Into<String>) -> Self {
        self.body("text/html; charset=utf-8", html.into().into_bytes())
    }

    /// A body of this content type.
    pub fn body(mut self, content_type: impl Into<String>, body: impl Into<Bytes>) -> Self {
        self.headers.retain(|(n, _)| n != "content-type");
        self.headers
            .push(("content-type".into(), content_type.into()));
        self.body = body.into();
        self
    }

    /// The status (for tests).
    pub fn get_status(&self) -> u16 {
        self.status
    }

    /// The first value of the header `name`, any case (for tests).
    pub fn get_header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Every header in order (for tests).
    pub fn get_headers(&self) -> &[(String, String)] {
        &self.headers
    }

    /// The body (for tests).
    pub fn get_body(&self) -> &[u8] {
        &self.body
    }

    pub(crate) fn into_proto(self) -> pb::Response {
        pb::Response {
            id: 0,
            status: self.status as u32,
            headers: self
                .headers
                .into_iter()
                .map(|(name, value)| pb::Header { name, value })
                .collect(),
            body: self.body,
        }
    }
}

/// `a=1&b=x+y`: `+` is a space, `%XX` a byte, anything else as it is; text that is not UTF-8 is read lossily.
fn parse_urlencoded(body: &[u8]) -> Vec<(String, String)> {
    body.split(|b| *b == b'&')
        .filter(|pair| !pair.is_empty())
        .map(|pair| {
            let (name, value) = match pair.iter().position(|b| *b == b'=') {
                Some(i) => (&pair[..i], &pair[i + 1..]),
                None => (pair, &[][..]),
            };
            (percent_decode(name), percent_decode(value))
        })
        .collect()
}

fn percent_decode(s: &[u8]) -> String {
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(s.len());
    let mut i = 0;
    while i < s.len() {
        match s[i] {
            b'+' => out.push(b' '),
            b'%' => match (
                s.get(i + 1).copied().and_then(hex),
                s.get(i + 2).copied().and_then(hex),
            ) {
                (Some(h), Some(l)) => {
                    out.push(h << 4 | l);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The `; name=value` parameters after a header's first value (`multipart/form-data; boundary=x`,
/// `form-data; name="a"`): names lower-cased, quoted values unquoted.
fn params(s: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut chars = s.chars().peekable();
    loop {
        while matches!(chars.peek(), Some(c) if *c == ';' || c.is_whitespace()) {
            chars.next();
        }
        if chars.peek().is_none() {
            break;
        }
        let mut name = String::new();
        while let Some(&c) = chars.peek() {
            if c == '=' || c == ';' {
                break;
            }
            name.push(c);
            chars.next();
        }
        let mut value = String::new();
        if chars.peek() == Some(&'=') {
            chars.next();
            while matches!(chars.peek(), Some(c) if c.is_whitespace()) {
                chars.next();
            }
            if chars.peek() == Some(&'"') {
                chars.next();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => value.extend(chars.next()),
                        '"' => break,
                        c => value.push(c),
                    }
                }
                // anything up to the next `;` is not part of a quoted value
                while matches!(chars.peek(), Some(c) if *c != ';') {
                    chars.next();
                }
            } else {
                while let Some(&c) = chars.peek() {
                    if c == ';' {
                        break;
                    }
                    value.push(c);
                    chars.next();
                }
                value = value.trim_end().to_string();
            }
        }
        out.push((name.trim().to_ascii_lowercase(), value));
    }
    out
}

fn find(haystack: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if needle.is_empty() || from > haystack.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|i| i + from)
}

/// The plain parts of a `multipart/form-data` body (RFC 7578): parts with a `filename` are files and left out.
fn parse_multipart(body: &[u8], boundary: &str) -> Result<Vec<(String, String)>> {
    let bad = |why: &str| Error::invalid(format!("the multipart form does not parse: {why}"));
    let delimiter = format!("--{boundary}").into_bytes();
    let mut next_delimiter = b"\r\n".to_vec();
    next_delimiter.extend_from_slice(&delimiter);

    let mut pos = if body.starts_with(&delimiter) {
        0
    } else {
        find(body, &next_delimiter, 0).ok_or_else(|| bad("no boundary in the body"))? + 2
    };
    let mut fields = Vec::new();
    loop {
        pos += delimiter.len();
        if body[pos..].starts_with(b"--") {
            return Ok(fields);
        }
        while matches!(body.get(pos), Some(b' ' | b'\t')) {
            pos += 1;
        }
        if !body[pos..].starts_with(b"\r\n") {
            return Err(bad("a boundary is not followed by a line break"));
        }
        pos += 2;
        let (head, start) = if body[pos..].starts_with(b"\r\n") {
            (&body[pos..pos], pos + 2)
        } else {
            let end =
                find(body, b"\r\n\r\n", pos).ok_or_else(|| bad("a part's headers do not end"))?;
            (&body[pos..end], end + 4)
        };
        let end =
            find(body, &next_delimiter, start).ok_or_else(|| bad("the form is not closed"))?;
        let head = String::from_utf8_lossy(head);
        let disposition = head.split("\r\n").find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.trim()
                .eq_ignore_ascii_case("content-disposition")
                .then(|| value.trim().to_string())
        });
        if let Some(disposition) = disposition {
            let rest = disposition.split_once(';').map(|(_, r)| r).unwrap_or("");
            let ps = params(rest);
            let file = ps.iter().any(|(n, _)| n == "filename" || n == "filename*");
            if let Some((_, name)) = ps.iter().find(|(n, _)| n == "name")
                && !file
            {
                fields.push((
                    name.clone(),
                    String::from_utf8_lossy(&body[start..end]).into_owned(),
                ));
            }
        }
        pos = end + 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn post(content_type: &str, body: &str) -> HttpRequest {
        HttpRequest::test(Method::Post, [("Content-Type", content_type)], body)
    }

    #[test]
    fn urlencoded_form() {
        let req = post(
            "application/x-www-form-urlencoded",
            "email=sarah%40example.com&tag=a&tag=b&note=hello+world&empty=&flag&bad=%zz%4",
        );
        let form = req.form().unwrap();
        assert_eq!(form.get("email"), Some("sarah@example.com"));
        assert_eq!(form.all("tag"), vec!["a", "b"]);
        assert_eq!(form.get("note"), Some("hello world"));
        assert_eq!(form.get("empty"), Some(""));
        assert_eq!(form.get("flag"), Some(""));
        assert_eq!(form.get("bad"), Some("%zz%4"));
        assert_eq!(form.get("missing"), None);
        assert_eq!(form.len(), 7);
        let names: Vec<&str> = form.iter().map(|(n, _)| n).collect();
        assert_eq!(
            names,
            ["email", "tag", "tag", "note", "empty", "flag", "bad"]
        );
    }

    #[test]
    fn multipart_form_keeps_plain_parts() {
        let body = "preamble\r\n--XyZ\r\n\
            Content-Disposition: form-data; name=\"email\"\r\n\r\n\
            sarah@example.com\r\n--XyZ\r\n\
            Content-Disposition: form-data; name=\"tag\"\r\nContent-Type: text/plain\r\n\r\n\
            a\r\n--XyZ\r\n\
            content-disposition: form-data; name=\"file\"; filename=\"a.txt\"\r\nContent-Type: text/plain\r\n\r\n\
            file body\r\n--XyZ\r\n\
            Content-Disposition: form-data; name=\"tag\"\r\n\r\n\
            line one\r\nline two\r\n--XyZ\r\n\
            Content-Disposition: form-data; name=\"quoted \\\"name\\\"\"\r\n\r\n\
            \r\n--XyZ--\r\nepilogue";
        let req = post("multipart/form-data; boundary=\"XyZ\"", body);
        let form = req.form().unwrap();
        assert_eq!(form.get("email"), Some("sarah@example.com"));
        assert_eq!(form.all("tag"), vec!["a", "line one\r\nline two"]);
        assert_eq!(form.get("file"), None);
        assert_eq!(form.get("quoted \"name\""), Some(""));
        assert_eq!(form.len(), 4);

        // the boundary as the first bytes, unquoted
        let req = post(
            "multipart/form-data; boundary=b1",
            "--b1\r\nContent-Disposition: form-data; name=x\r\n\r\n1\r\n--b1--",
        );
        assert_eq!(req.form().unwrap().get("x"), Some("1"));
    }

    #[test]
    fn form_refusals() {
        let e = post("application/json", "{}").form().unwrap_err();
        assert_eq!((e.status(), e.code()), (415, "unsupported_media_type"));
        let e = post("multipart/form-data", "").form().unwrap_err();
        assert_eq!((e.status(), e.code()), (400, "invalid"));
        let e = post(
            "multipart/form-data; boundary=b1",
            "--b1\r\nContent-Disposition: form-data; name=x\r\n\r\n1",
        )
        .form()
        .unwrap_err();
        assert_eq!(e.code(), "invalid");
        let e = post("multipart/form-data; boundary=b1", "nothing here")
            .form()
            .unwrap_err();
        assert_eq!(e.code(), "invalid");
    }

    #[test]
    fn request_reads() {
        let req = HttpRequest::test(
            Method::Get,
            [("X-Signature", "abc"), ("Vary", "a"), ("vary", "b")],
            r#"{"id": 7}"#,
        )
        .with_url("https://example.com/w/acme/p/shop/shop.v1.Shop/PaymentHook?hub.challenge=a%20b&x=1#top")
        .with_client_address("203.0.113.9");
        assert_eq!(req.method(), Method::Get);
        assert_eq!(req.header("x-signature"), Some("abc"));
        assert_eq!(req.header("VARY"), Some("a"));
        assert_eq!(req.headers()[0].0, "x-signature");
        assert_eq!(req.query(), "hub.challenge=a%20b&x=1");
        assert_eq!(req.query_value("hub.challenge").as_deref(), Some("a b"));
        assert_eq!(req.query_value("nope"), None);
        assert_eq!(req.client_address(), Some("203.0.113.9"));
        assert_eq!(req.text().unwrap(), r#"{"id": 7}"#);
        let v: serde_json::Value = req.json().unwrap();
        assert_eq!(v["id"], 7);
        assert_eq!(req.json::<Vec<u8>>().unwrap_err().code(), "invalid");
        let bad = HttpRequest::test(Method::Post, [("a", "b")], vec![0xff, 0xfe]);
        assert_eq!(bad.text().unwrap_err().code(), "invalid");
        assert_eq!(bad.client_address(), None);
        let raw = HttpRequest::from_parts(
            Method::Get,
            String::new(),
            "?a=1".into(),
            vec![],
            Bytes::new(),
            String::new(),
        );
        assert_eq!(
            (raw.query(), raw.query_value("a").as_deref()),
            ("a=1", Some("1"))
        );
    }

    #[test]
    fn response_builders() {
        let r = HttpResponse::ok();
        assert_eq!((r.get_status(), r.get_body()), (200, &b""[..]));
        let r = HttpResponse::status(400)
            .header("X-Reason", "sig")
            .text("bad signature");
        assert_eq!(r.get_status(), 400);
        assert_eq!(r.get_header("x-reason"), Some("sig"));
        assert_eq!(
            r.get_header("content-type"),
            Some("text/plain; charset=utf-8")
        );
        assert_eq!(r.get_body(), b"bad signature");
        let r = HttpResponse::ok()
            .text("x")
            .json(&serde_json::json!({"ok": true}));
        assert_eq!(r.get_header("content-type"), Some("application/json"));
        assert_eq!(
            r.get_headers()
                .iter()
                .filter(|(n, _)| n == "content-type")
                .count(),
            1
        );
        assert_eq!(r.get_body(), br#"{"ok":true}"#);
        let r = HttpResponse::redirect("https://example.com/thanks");
        assert_eq!(r.get_status(), 303);
        assert_eq!(r.get_header("location"), Some("https://example.com/thanks"));
        let r = HttpResponse::ok().html("<p>Thanks</p>");
        assert_eq!(
            r.get_header("content-type"),
            Some("text/html; charset=utf-8")
        );
        let r = HttpResponse::ok()
            .header("vary", "a")
            .header("vary", "b")
            .body("application/octet-stream", vec![1u8, 2]);
        let p = r.into_proto();
        assert_eq!(p.status, 200);
        let names: Vec<&str> = p.headers.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["vary", "vary", "content-type"]);
        assert_eq!(&p.body[..], &[1, 2]);
    }

    #[test]
    fn body_formats() {
        assert_eq!(BodyFormat::from_proto(0), BodyFormat::Unspecified);
        assert_eq!(BodyFormat::from_proto(1), BodyFormat::Json);
        assert_eq!(BodyFormat::from_proto(2), BodyFormat::FormUrlencoded);
        assert_eq!(BodyFormat::from_proto(3), BodyFormat::FormMultipart);
        assert_eq!(BodyFormat::from_proto(99), BodyFormat::Unspecified);
        assert!(BodyFormat::FormMultipart.is_form() && !BodyFormat::Json.is_form());
    }
}
