//! Texts a plugin's code builds: card subtitles, captions, notices, notification titles, errors a person reads. Each
//! is declared once with its key and its English text, next to the code that uses it:
//!
//! ```ignore
//! celobus_sdk::text!(pub ORDERS_COUNT = "orders.count", "{n, plural, one {# order} other {# orders}}");
//!
//! async fn caption(ctx: Ctx, req: CaptionRequest) -> Result<CaptionReply> {
//!     Ok(CaptionReply { text: ctx.text(ORDERS_COUNT, &[("n", req.count.into())]) })
//! }
//! ```
//!
//! Every text declared in the program goes into the descriptor's `ui.texts.en` when the plugin describes itself (no
//! list to keep), so `celobus plugin i18n` counts it and its translation in `locales/<tag>.yaml` is checked like a
//! screen's. At run time `ctx.text` gives it in the workspace's language (`ctx.locale()`), with the client's rules:
//! the catalog of the exact tag, then of its language, then English, then the key itself; plural forms by the rules
//! of the language the template is written in; numbers in the workspace's format. A template outside the subset the
//! screens draw (`celobus plugin check`: `E_UI_TEXT_TEMPLATE`) falls back to the English one, then to the template as
//! it is: building a text never fails.

use std::collections::BTreeMap;

use crate::descriptor::{DescribeError, DescribeErrors};

/// A text the plugin's code builds: its key and its English template (ICU subset: `{name}`, `{n, number}`,
/// `{n, plural, =0 {..} one {..} other {..}}` with `#`, `{v, select, a {..} other {..}}`). Declare it with
/// [`text!`](crate::text!); use it with [`Ctx::text`](crate::Ctx::text), or on a screen in place of `t(key, en)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Text {
    key: &'static str,
    en: &'static str,
}

impl Text {
    #[doc(hidden)]
    pub const fn new(key: &'static str, en: &'static str) -> Self {
        Self { key, en }
    }

    /// The text's key in the catalogs (`orders.count`).
    pub const fn key(&self) -> &'static str {
        self.key
    }

    /// Its English template.
    pub const fn en(&self) -> &'static str {
        self.en
    }
}

impl From<Text> for crate::ui::Txt {
    fn from(t: Text) -> Self {
        crate::ui::Txt(crate::ui::doc::Text::Key {
            key: t.key.into(),
            args: BTreeMap::new(),
        })
    }
}

impl From<&Text> for crate::ui::Txt {
    fn from(t: &Text) -> Self {
        (*t).into()
    }
}

#[doc(hidden)]
pub mod __private {
    pub use linkme;

    /// Every text declared in the program.
    #[linkme::distributed_slice]
    pub static TEXTS: [super::Text];
}

/// Declares a text the plugin's code builds: a `static` of type [`Text`] with its key and English template. The text
/// goes into the descriptor's `ui.texts.en` by itself, wherever in the program it is declared.
///
/// ```ignore
/// celobus_sdk::text!(pub LEADS_CAPTION = "leads.caption", "{n, plural, one {# lead} other {# leads}} · oldest first");
/// celobus_sdk::text!(STALE = "leads.stale", "No reply for {days, plural, one {# day} other {# days}}");
/// ```
///
/// A key declared twice with another English text, or with another one on a screen (`t(key, en)`), is a definition
/// error (`E_I18N_DUPLICATE`).
#[macro_export]
macro_rules! text {
    ($(#[$meta:meta])* $vis:vis $name:ident = $key:literal, $en:literal $(;)?) => {
        $(#[$meta])*
        #[$crate::texts::__private::linkme::distributed_slice($crate::texts::__private::TEXTS)]
        #[linkme(crate = $crate::texts::__private::linkme)]
        $vis static $name: $crate::Text = $crate::Text::new($key, $en);
    };
}

/// What `ctx.text` is asked for: a declared [`Text`] (its English is the last resort), or a key of the plugin's
/// catalogs (a screen's text, `t(key, en)`).
pub trait TextRef {
    fn key(&self) -> &str;
    fn en(&self) -> Option<&str>;
}

impl TextRef for Text {
    fn key(&self) -> &str {
        self.key
    }
    fn en(&self) -> Option<&str> {
        Some(self.en)
    }
}

impl TextRef for &Text {
    fn key(&self) -> &str {
        self.key
    }
    fn en(&self) -> Option<&str> {
        Some(self.en)
    }
}

impl TextRef for &str {
    fn key(&self) -> &str {
        self
    }
    fn en(&self) -> Option<&str> {
        None
    }
}

impl TextRef for &String {
    fn key(&self) -> &str {
        self
    }
    fn en(&self) -> Option<&str> {
        None
    }
}

/// A value of a text's argument: a number (drawn in the workspace's format, and what `plural` counts), a string
/// (drawn as written; `{x, number}` and `plural` read a numeric one as its number), or nothing (drawn empty; a
/// `select` takes `other`, a `plural` counts 0). `5.into()`, `name.as_str().into()`, `Some(3).into()`.
#[derive(Debug, Clone, PartialEq)]
pub enum TextArg {
    Int(i128),
    Float(f64),
    Str(String),
    Absent,
}

macro_rules! text_arg_int {
    ($($t:ty),*) => {$(
        impl From<$t> for TextArg {
            fn from(v: $t) -> Self {
                TextArg::Int(v as i128)
            }
        }
    )*};
}
text_arg_int!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

impl From<f64> for TextArg {
    fn from(v: f64) -> Self {
        TextArg::Float(v)
    }
}

impl From<f32> for TextArg {
    fn from(v: f32) -> Self {
        // the f32's shortest decimal, not its binary expansion (0.1f32 is 0.1)
        TextArg::Float(v.to_string().parse().unwrap_or(v as f64))
    }
}

impl From<&str> for TextArg {
    fn from(v: &str) -> Self {
        TextArg::Str(v.into())
    }
}

impl From<String> for TextArg {
    fn from(v: String) -> Self {
        TextArg::Str(v)
    }
}

impl From<&String> for TextArg {
    fn from(v: &String) -> Self {
        TextArg::Str(v.clone())
    }
}

impl From<bool> for TextArg {
    fn from(v: bool) -> Self {
        TextArg::Str(v.to_string())
    }
}

impl From<crate::types::Decimal> for TextArg {
    /// As written, as a decimal arrives on a screen; `{x, number}` and `plural` read its number.
    fn from(v: crate::types::Decimal) -> Self {
        TextArg::Str(v.to_string())
    }
}

impl<T: Into<TextArg>> From<Option<T>> for TextArg {
    fn from(v: Option<T>) -> Self {
        v.map_or(TextArg::Absent, Into::into)
    }
}

// ---------------------------------------------------------------------------------------------- the catalogs

/// The plugin's text catalogs as its descriptor carries them (`ui.texts`): locale → key → template.
#[derive(Debug, Clone, Default)]
pub(crate) struct Catalogs(BTreeMap<String, BTreeMap<String, String>>);

impl Catalogs {
    /// The catalogs of a descriptor's `ui` document (none: no texts).
    pub(crate) fn of_ui(ui: Option<&serde_json::Value>) -> Self {
        Catalogs(
            ui.and_then(|u| u.get("texts"))
                .and_then(|t| serde_json::from_value(t.clone()).ok())
                .unwrap_or_default(),
        )
    }

    #[cfg(test)]
    pub(crate) fn from_map(m: BTreeMap<String, BTreeMap<String, String>>) -> Self {
        Catalogs(m)
    }

    fn get(&self, tag: &str, key: &str) -> Option<&str> {
        self.0.get(tag)?.get(key).map(String::as_str)
    }

    /// The text of `key` in `locale` (canonical; empty is English): the template of the exact tag, of its language,
    /// of English (`en` when the catalogs have none), else the key; drawn with `args`, falling back to the English
    /// template and then to the template as it is.
    pub(crate) fn render(
        &self,
        locale: &str,
        key: &str,
        en: Option<&str>,
        args: &[(&str, TextArg)],
    ) -> String {
        let locale = if locale.is_empty() { "en" } else { locale };
        let lang = locale.split('-').next().unwrap_or(locale);
        let english = self.get("en", key).or(en);
        let found = self
            .get(locale, key)
            .map(|t| (t, locale))
            .or_else(|| self.get(lang, key).map(|t| (t, lang)))
            .or_else(|| english.map(|t| (t, "en")));
        let Some((template, tag)) = found else {
            return key.to_string();
        };
        let mut candidates = vec![(template, tag)];
        if tag != "en"
            && let Some(e) = english
        {
            candidates.push((e, "en"));
        }
        for (t, plural_tag) in candidates {
            if let Ok(parts) = parse(t) {
                let mut out = String::new();
                draw(&parts, args, plural_tag, locale, None, &mut out);
                return out;
            }
        }
        template.to_string()
    }
}

/// The texts declared in the program ([`text!`]), merged into `ui.texts.en` (a document of the catalog revision and
/// its texts only when the plugin declares no UI). A key given another English text by another declaration or by the
/// UI is `E_I18N_DUPLICATE`.
pub(crate) fn merge_declared(ui: &mut Option<serde_json::Value>) -> Result<(), DescribeErrors> {
    let declared: Vec<(&str, &str)> = __private::TEXTS.iter().map(|t| (t.key, t.en)).collect();
    merge(ui, &declared)
}

pub(crate) fn merge(
    ui: &mut Option<serde_json::Value>,
    declared: &[(&str, &str)],
) -> Result<(), DescribeErrors> {
    if declared.is_empty() {
        return Ok(());
    }
    let mut errors = vec![];
    let mut mine: BTreeMap<&str, &str> = BTreeMap::new();
    for (key, en) in declared {
        match mine.get(key) {
            Some(other) if other != en => errors.push(DescribeError::new(
                "E_I18N_DUPLICATE",
                format!("texts[{key}]"),
                format!(
                    "{key} is declared twice with different English texts: {other:?} and {en:?} (keep one declaration)"
                ),
            )),
            _ => {
                mine.insert(key, en);
            }
        }
    }
    let ui = ui.get_or_insert_with(|| {
        serde_json::to_value(crate::ui::doc::Ui {
            catalog: crate::ui::WRITES_CATALOG,
            ..Default::default()
        })
        .expect("the UI serializes")
    });
    let Some(doc) = ui.as_object_mut() else {
        return Ok(());
    };
    let texts = doc
        .entry("texts")
        .or_insert_with(|| serde_json::Value::Object(Default::default()));
    let Some(cat) = texts
        .as_object_mut()
        .map(|t| {
            t.entry("en")
                .or_insert_with(|| serde_json::Value::Object(Default::default()))
        })
        .and_then(|c| c.as_object_mut())
    else {
        return Ok(());
    };
    for (key, en) in mine {
        match cat.get(key).and_then(|v| v.as_str()) {
            Some(screen) if screen != en => errors.push(DescribeError::new(
                "E_I18N_DUPLICATE",
                format!("texts[{key}]"),
                format!(
                    "{key} is declared with the English text {en:?}, and a screen gives it {screen:?} (use one key per \
                     text, or the declared text on the screen)"
                ),
            )),
            Some(_) => {}
            None => {
                cat.insert(key.into(), serde_json::Value::String(en.into()));
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(DescribeErrors(errors))
    }
}

// ---------------------------------------------------------------------------------------------- the template grammar

// The subset of ICU MessageFormat the screens draw (the descriptor's `E_UI_TEXT_TEMPLATE` reads the same grammar):
//
//   message  := (text | "#" | "{" arg "}")*        `#` is the number inside a plural's (or nested) option
//   arg      := name | name "," "number" | name "," ("plural" | "select") "," options
//   options  := (selector "{" message "}")+        `other` required, each once; plural: =N | zero..other
//
// Apostrophes are plain text.

enum Part {
    Text(String),
    Hash,
    Value(String),
    Number(String),
    Plural(String, Vec<(String, Vec<Part>)>),
    Select(String, Vec<(String, Vec<Part>)>),
}

const PLURAL_FORMS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

fn name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.chars()
            .all(|c| !c.is_whitespace() && !matches!(c, '{' | '}' | ',' | '#'))
}

fn exact_ok(sel: &str) -> bool {
    let Some(n) = sel.strip_prefix('=') else {
        return false;
    };
    let n = n.strip_prefix('-').unwrap_or(n);
    let (int, frac) = n.split_once('.').unwrap_or((n, "0"));
    !int.is_empty()
        && !frac.is_empty()
        && int.chars().all(|c| c.is_ascii_digit())
        && frac.chars().all(|c| c.is_ascii_digit())
}

fn parse(template: &str) -> Result<Vec<Part>, ()> {
    let mut r = Reader {
        s: template.chars().collect(),
        i: 0,
    };
    let parts = r.message(false)?;
    if r.i < r.s.len() {
        return Err(());
    }
    Ok(parts)
}

struct Reader {
    s: Vec<char>,
    i: usize,
}

impl Reader {
    fn message(&mut self, nested: bool) -> Result<Vec<Part>, ()> {
        let mut out = vec![];
        let mut text = String::new();
        while self.i < self.s.len() {
            let ch = self.s[self.i];
            match ch {
                '}' if !nested => return Err(()),
                '}' => break,
                '{' => {
                    if !text.is_empty() {
                        out.push(Part::Text(std::mem::take(&mut text)));
                    }
                    out.push(self.arg()?);
                }
                '#' if nested => {
                    if !text.is_empty() {
                        out.push(Part::Text(std::mem::take(&mut text)));
                    }
                    out.push(Part::Hash);
                    self.i += 1;
                }
                _ => {
                    text.push(ch);
                    self.i += 1;
                }
            }
        }
        if !text.is_empty() {
            out.push(Part::Text(text));
        }
        Ok(out)
    }

    fn until(&mut self, stops: &[char]) -> Result<String, ()> {
        let from = self.i;
        while self.i < self.s.len() && !stops.contains(&self.s[self.i]) {
            self.i += 1;
        }
        if self.i >= self.s.len() {
            return Err(());
        }
        Ok(self.s[from..self.i].iter().collect())
    }

    fn arg(&mut self) -> Result<Part, ()> {
        self.i += 1;
        let name = self.until(&[',', '}'])?.trim().to_string();
        if !name_ok(&name) {
            return Err(());
        }
        if self.s[self.i] == '}' {
            self.i += 1;
            return Ok(Part::Value(name));
        }
        self.i += 1;
        let kind = self.until(&[',', '}'])?.trim().to_string();
        if kind == "number" {
            if self.s[self.i] != '}' {
                return Err(());
            }
            self.i += 1;
            return Ok(Part::Number(name));
        }
        if (kind != "plural" && kind != "select") || self.s[self.i] != ',' {
            return Err(());
        }
        self.i += 1;
        let mut options: Vec<(String, Vec<Part>)> = vec![];
        loop {
            while self.i < self.s.len() && self.s[self.i].is_whitespace() {
                self.i += 1;
            }
            if self.i >= self.s.len() {
                return Err(());
            }
            if self.s[self.i] == '}' {
                break;
            }
            let sel = self.until(&['{', '}'])?.trim().to_string();
            if self.s[self.i] != '{' {
                return Err(());
            }
            let ok = if kind == "plural" {
                PLURAL_FORMS.contains(&sel.as_str()) || exact_ok(&sel)
            } else {
                name_ok(&sel)
            };
            if !ok || options.iter().any(|(s, _)| *s == sel) {
                return Err(());
            }
            self.i += 1;
            let body = self.message(true)?;
            if self.i >= self.s.len() || self.s[self.i] != '}' {
                return Err(());
            }
            self.i += 1;
            options.push((sel, body));
        }
        if !options.iter().any(|(s, _)| s == "other") {
            return Err(());
        }
        self.i += 1;
        Ok(if kind == "plural" {
            Part::Plural(name, options)
        } else {
            Part::Select(name, options)
        })
    }
}

// ---------------------------------------------------------------------------------------------- drawing

#[derive(Clone, Copy)]
enum Num {
    Int(i128),
    Float(f64),
}

impl Num {
    fn as_f64(self) -> f64 {
        match self {
            Num::Int(i) => i as f64,
            Num::Float(f) => f,
        }
    }
}

fn arg<'a>(args: &'a [(&str, TextArg)], name: &str) -> &'a TextArg {
    args.iter()
        .rev()
        .find(|(n, _)| *n == name)
        .map_or(&TextArg::Absent, |(_, v)| v)
}

/// The number a value stands for: a number, or a string that reads as a finite one.
fn as_number(v: &TextArg) -> Option<Num> {
    match v {
        TextArg::Int(i) => Some(Num::Int(*i)),
        TextArg::Float(f) if f.is_finite() => Some(Num::Float(*f)),
        TextArg::Str(s) if !s.trim().is_empty() => s
            .trim()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .map(Num::Float),
        _ => None,
    }
}

/// A value as written: a string as it is, a number as its digits, nothing empty.
fn as_written(v: &TextArg) -> String {
    match v {
        TextArg::Int(i) => i.to_string(),
        TextArg::Float(f) => f.to_string(),
        TextArg::Str(s) => s.clone(),
        TextArg::Absent => String::new(),
    }
}

fn draw(
    parts: &[Part],
    args: &[(&str, TextArg)],
    plural_tag: &str,
    locale: &str,
    count: Option<Num>,
    out: &mut String,
) {
    for p in parts {
        match p {
            Part::Text(t) => out.push_str(t),
            Part::Hash => match count {
                Some(n) => out.push_str(&format_number(n, locale)),
                None => out.push('#'),
            },
            Part::Value(name) => match arg(args, name) {
                TextArg::Int(i) => out.push_str(&format_number(Num::Int(*i), locale)),
                TextArg::Float(f) => out.push_str(&format_number(Num::Float(*f), locale)),
                v => out.push_str(&as_written(v)),
            },
            Part::Number(name) => {
                let v = arg(args, name);
                match as_number(v) {
                    Some(n) => out.push_str(&format_number(n, locale)),
                    None => out.push_str(&as_written(v)),
                }
            }
            Part::Plural(name, options) => {
                let n = as_number(arg(args, name)).unwrap_or(Num::Int(0));
                let exact = options.iter().find(|(k, _)| {
                    k.strip_prefix('=')
                        .and_then(|x| x.parse::<f64>().ok())
                        .is_some_and(|x| x == n.as_f64())
                });
                let category = plural_category(n, plural_tag);
                let pick = exact
                    .or_else(|| options.iter().find(|(k, _)| k == category))
                    .or_else(|| options.iter().find(|(k, _)| k == "other"))
                    .map(|(_, b)| b);
                if let Some(body) = pick {
                    draw(body, args, plural_tag, locale, Some(n), out);
                }
            }
            Part::Select(name, options) => {
                let v = as_written(arg(args, name));
                let pick = options
                    .iter()
                    .find(|(k, _)| *k == v)
                    .or_else(|| options.iter().find(|(k, _)| k == "other"))
                    .map(|(_, b)| b);
                if let Some(body) = pick {
                    draw(body, args, plural_tag, locale, count, out);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------- numbers

/// A number's digits as the screens show it (at most 3 decimals, rounded half away from zero), without its sign:
/// (integer digits, fraction digits).
fn digits(n: Num) -> (bool, String, String) {
    match n {
        Num::Int(i) => (i < 0, i.unsigned_abs().to_string(), String::new()),
        Num::Float(f) => {
            let negative = f.is_sign_negative();
            // the shortest decimal that reads back as the same double, as the screens start from
            let s = f.abs().to_string();
            let (int, frac) = s.split_once('.').unwrap_or((&s, ""));
            let mut int: Vec<u8> = int.bytes().map(|b| b - b'0').collect();
            let mut frac: Vec<u8> = frac.bytes().map(|b| b - b'0').collect();
            if frac.len() > 3 {
                let up = frac[3] >= 5;
                frac.truncate(3);
                if up {
                    // carry through the fraction, then the integer digits
                    let mut carry = true;
                    for d in frac.iter_mut().rev().chain(int.iter_mut().rev()) {
                        if !carry {
                            break;
                        }
                        if *d == 9 {
                            *d = 0;
                        } else {
                            *d += 1;
                            carry = false;
                        }
                    }
                    if carry {
                        int.insert(0, 1);
                    }
                }
            }
            while frac.last() == Some(&0) {
                frac.pop();
            }
            let text = |d: &[u8]| d.iter().map(|x| (x + b'0') as char).collect::<String>();
            (negative, text(&int), text(&frac))
        }
    }
}

/// How a locale writes numbers: the grouping separator, the decimal one, and the fewest digits in front of the first
/// separator (2: `1234` stays whole, `12.345` is grouped).
fn number_style(locale: &str) -> (&'static str, &'static str, usize) {
    if locale == "pt-PT" {
        return ("\u{a0}", ",", 2);
    }
    match locale.split('-').next().unwrap_or(locale) {
        "de" | "nl" | "pt" => (".", ",", 1),
        "es" | "it" => (".", ",", 2),
        "fr" => ("\u{202f}", ",", 1),
        "ru" | "uk" => ("\u{a0}", ",", 1),
        "pl" => ("\u{a0}", ",", 2),
        _ => (",", ".", 1),
    }
}

/// A number as the screens of `locale` draw it.
fn format_number(n: Num, locale: &str) -> String {
    if let Num::Float(f) = n {
        if f.is_nan() {
            return "NaN".into();
        }
        if f.is_infinite() {
            return if f < 0.0 { "-∞".into() } else { "∞".into() };
        }
    }
    let (negative, int, frac) = digits(n);
    let (group, decimal, min) = number_style(locale);
    let mut out = String::new();
    if negative {
        out.push('-');
    }
    if int.len() >= 3 + min {
        let lead = int.len() % 3;
        for (i, ch) in int.chars().enumerate() {
            if i > 0 && (i + 3 - lead) % 3 == 0 {
                out.push_str(group);
            }
            out.push(ch);
        }
    } else {
        out.push_str(&int);
    }
    if !frac.is_empty() {
        out.push_str(decimal);
        out.push_str(&frac);
    }
    out
}

/// The CLDR cardinal plural category of `n` in the language of `tag`: the rules of the languages the workspace's
/// Language menu offers (en, de, fr, es, it, nl, pt, pl, ru, uk, ja, zh), and English's for any other.
fn plural_category(n: Num, tag: &str) -> &'static str {
    let (_, int, frac) = digits(n);
    let v = frac.len();
    // the integer's last six digits are all the rules look at, besides whether it is 0 or 1
    let low: u64 = int[int.len().saturating_sub(6)..].parse().unwrap_or(0);
    let i_zero = int.bytes().all(|b| b == b'0');
    let i_one = int == "1";
    let (i10, i100) = (low % 10, low % 100);
    let million = v == 0 && !i_zero && low == 0;
    let lang = tag.split('-').next().unwrap_or(tag);
    match lang {
        "ja" | "zh" | "ko" | "th" | "vi" | "id" | "ms" => "other",
        "fr" => {
            if i_zero || i_one {
                "one"
            } else if million {
                "many"
            } else {
                "other"
            }
        }
        "pt" if tag != "pt-PT" => {
            if i_zero || i_one {
                "one"
            } else if million {
                "many"
            } else {
                "other"
            }
        }
        "es" | "it" | "pt" => {
            if i_one && v == 0 {
                "one"
            } else if million {
                "many"
            } else {
                "other"
            }
        }
        "ru" | "uk" => {
            if v != 0 {
                "other"
            } else if i10 == 1 && i100 != 11 {
                "one"
            } else if (2..=4).contains(&i10) && !(12..=14).contains(&i100) {
                "few"
            } else {
                "many"
            }
        }
        "pl" => {
            if v != 0 {
                "other"
            } else if i_one {
                "one"
            } else if (2..=4).contains(&i10) && !(12..=14).contains(&i100) {
                "few"
            } else {
                "many"
            }
        }
        _ => {
            if i_one && v == 0 {
                "one"
            } else {
                "other"
            }
        }
    }
}

#[cfg(test)]
#[path = "texts_tests.rs"]
mod tests;
