// Raw endpoints: a handler that takes the HTTP request as it came (method, URL, query, headers, body bytes, the client's
// address) and answers an HTTP response (status, headers in order, body). For webhooks, URL confirmations, a browser
// form that lands on a page; public or not.
using System.Text;
using System.Text.Json;

namespace Celobus.Sdk;

/// <summary>
/// A raw endpoint: it takes the HTTP request as it came and answers an HTTP response, with no request or response
/// message. Its URL has the shape of an endpoint's, <c>/&lt;id&gt;.v1.&lt;Service&gt;/&lt;Name&gt;</c>; its name is the
/// class's name. Declared with <c>.Raw&lt;PaymentHook&gt;()</c>.
/// <code>
/// public sealed class PaymentHook : RawEndpoint
/// {
///     public override void Configure(RawOptions o) =&gt; o.Auth(AuthKind.Public).Methods("POST", "GET");
///     public override async Task&lt;HttpResponse&gt; Handle(Ctx ctx, HttpRequest req)
///     {
///         if (req.Method == "GET") return HttpResponse.Ok().Text(req.Query);
///         var secret = ctx.Settings&lt;Config&gt;().PaymentSecret;
///         if (secret is null) return HttpResponse.Status(503);
///         if (!Webhook.VerifyHmac(HmacAlg.Sha256, secret.Expose(), req.Body.Span, req.Header("x-signature"), SigEncoding.Hex))
///             return HttpResponse.Status(400).Text("bad signature");
///         await ctx.AsSystem("payment webhook").Db&lt;Payment&gt;().Create(Payment.From(req.Json&lt;PaymentEvent&gt;()));
///         return HttpResponse.Ok();
///     }
/// }
/// </code>
/// The handler gets every method it declares (others are answered <c>405</c> before it). One instance serves every
/// request, concurrently: keep no per-request state in fields.
/// </summary>
public abstract class RawEndpoint
{
    /// <summary>The endpoint's options (who may call it, its methods, description, timeout).</summary>
    public virtual void Configure(RawOptions o) { }

    /// <summary>Serves one request; a <see cref="PluginError"/> it throws is answered as JSON, like an endpoint's.</summary>
    public abstract Task<HttpResponse> Handle(Ctx ctx, HttpRequest req);
}

/// <summary>The options of a raw endpoint, set in its <c>Configure</c>.</summary>
public sealed class RawOptions
{
    /// <summary>The methods a raw endpoint may take.</summary>
    internal static readonly string[] Known = ["GET", "HEAD", "POST", "PUT", "PATCH", "DELETE", "OPTIONS"];

    internal string Description { get; private set; } = "";
    internal AuthKind AuthKind { get; private set; } = AuthKind.User;
    /// <summary>The declared methods, upper-cased, each once; null: <c>POST</c>.</summary>
    internal List<string>? MethodList { get; private set; }
    internal TimeSpan TimeoutValue { get; private set; } = TimeSpan.FromSeconds(30);
    internal List<Role> RoleList { get; } = [];
    internal List<string>? ScopeList { get; private set; }

    /// <summary>The scopes it requires: none when public, else the declared ones, else <c>write</c>.</summary>
    internal IReadOnlyList<string> EffectiveScopes =>
        AuthKind == AuthKind.Public ? [] : ScopeList ?? [Scope.Write.Name];

    /// <summary>The methods it takes: the declared ones, else <c>POST</c>.</summary>
    internal IReadOnlyList<string> EffectiveMethods => MethodList ?? ["POST"];

    /// <summary>Display text.</summary>
    public RawOptions Describe(string text)
    {
        Description = text;
        return this;
    }

    /// <summary>
    /// Who may call it (default <see cref="AuthKind.User"/>). <see cref="AuthKind.Public"/>: anyone, with or without a
    /// token; a caller without one is <see cref="CallerKind.Anonymous"/>.
    /// </summary>
    public RawOptions Auth(AuthKind auth)
    {
        AuthKind = auth;
        return this;
    }

    /// <summary>
    /// The HTTP methods it takes (default <c>POST</c>): any of <c>GET</c>, <c>HEAD</c>, <c>POST</c>, <c>PUT</c>,
    /// <c>PATCH</c>, <c>DELETE</c>, <c>OPTIONS</c>. A raw endpoint that declares <c>OPTIONS</c> answers its own CORS
    /// preflight.
    /// </summary>
    public RawOptions Methods(params string[] methods)
    {
        MethodList ??= [];
        foreach (var m in methods)
        {
            var upper = m.Trim().ToUpperInvariant();
            if (!MethodList.Contains(upper)) MethodList.Add(upper);
        }
        return this;
    }

    /// <summary>
    /// Any of these roles admits the caller (a plugin role or <c>Role.WorkspaceAdmin</c>); none: any member. Never on
    /// a public endpoint.
    /// </summary>
    public RawOptions Roles(params Role[] roles)
    {
        RoleList.AddRange(roles);
        return this;
    }

    /// <summary>All of these scopes are required (default <c>write</c>). Never on a public endpoint.</summary>
    public RawOptions Scopes(params Scope[] scopes)
    {
        ScopeList = [.. ScopeList ?? [], .. scopes.Select(s => s.Name)];
        return this;
    }

    /// <summary>The handler's deadline (default 30 s, at most 600 s); <c>ctx.Cancelled</c> fires when it passes.</summary>
    public RawOptions Timeout(TimeSpan timeout)
    {
        TimeoutValue = timeout;
        return this;
    }
}

/// <summary>A registered raw endpoint: its instance, name and options.</summary>
internal sealed class RawRegistration(RawEndpoint endpoint, string name, RawOptions options)
{
    public RawEndpoint Endpoint { get; } = endpoint;
    public string Name { get; } = name;
    public RawOptions Options { get; } = options;
}

/// <summary>
/// The HTTP request a raw endpoint takes, as it came: header names lower-cased, without the caller's credentials,
/// cookies and forwarding headers. <c>HttpRequest.Test(..)</c> builds one for unit tests.
/// </summary>
public sealed class HttpRequest
{
    private HttpRequest(string method, string url, string query, IReadOnlyList<KeyValuePair<string, string>> headers,
        ReadOnlyMemory<byte> body, string clientAddress)
    {
        Method = method;
        Url = url;
        Query = query;
        Headers = headers;
        Body = body;
        ClientAddress = clientAddress;
    }

    /// <summary>The method, upper-case: <c>GET</c>, <c>POST</c>, ...</summary>
    public string Method { get; }

    /// <summary>
    /// The public URL the request was made to (scheme, host, path, query), for senders that sign the URL; empty for a
    /// call from another plugin.
    /// </summary>
    public string Url { get; }

    /// <summary>The query string, without the <c>?</c> (empty without one).</summary>
    public string Query { get; }

    /// <summary>Every header in order, names lower-cased; a name may repeat.</summary>
    public IReadOnlyList<KeyValuePair<string, string>> Headers { get; }

    /// <summary>The body's bytes, exactly as sent (verify a signature over them before parsing).</summary>
    public ReadOnlyMemory<byte> Body { get; }

    /// <summary>
    /// The client's address as the platform saw it (behind its own proxies); empty for a call from another plugin.
    /// The only client address to trust: forwarding headers never reach the handler.
    /// </summary>
    public string ClientAddress { get; }

    /// <summary>The first value of the header (any case), or null.</summary>
    public string? Header(string name)
    {
        foreach (var (n, v) in Headers)
            if (n.Equals(name, StringComparison.OrdinalIgnoreCase)) return v;
        return null;
    }

    /// <summary>
    /// The first value of the query parameter <paramref name="name"/>, decoded (<c>hub.challenge</c> of a URL check), or
    /// null when the query has none.
    /// </summary>
    public string? QueryValue(string name) => FormData.ParseUrlencoded(Query).Get(name);

    private static readonly UTF8Encoding StrictUtf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    /// <summary>The body as UTF-8 text; a body that is not UTF-8 is 400 <c>invalid</c>.</summary>
    public string Text()
    {
        try { return StrictUtf8.GetString(Body.Span); }
        catch (DecoderFallbackException) { throw PluginError.Invalid("the body is not UTF-8 text"); }
    }

    /// <summary>
    /// The body as JSON (by default the protobuf JSON mapping of <c>[Message]</c> types, camelCase names read in any
    /// case; pass <paramref name="options"/> for another shape). A body that is not such JSON is 400 <c>invalid</c>.
    /// </summary>
    public T Json<T>(JsonSerializerOptions? options = null)
    {
        try
        {
            return JsonSerializer.Deserialize<T>(Body.Span, options ?? CelobusJson.Options)
                   ?? throw new JsonException("the body is null");
        }
        catch (Exception e) when (e is JsonException or FormatException or OverflowException or ArgumentException
                                      or InvalidOperationException)
        {
            throw PluginError.Invalid($"the body is not {typeof(T).Name} JSON: {e.Message}");
        }
    }

    /// <summary>
    /// The body as a form: the names and values of an <c>application/x-www-form-urlencoded</c> body, or the plain parts
    /// of a <c>multipart/form-data</c> one (parts with a file name are left out). A body of another content type or of
    /// none is 415 <c>unsupported_media_type</c>; a multipart body without its boundary or that does not parse, or a
    /// form past the limits (1,000 fields, 64 KiB a value), is 400 <c>invalid</c>.
    /// </summary>
    public FormData Form()
    {
        var contentType = Header("content-type") ?? "";
        var media = contentType.Split(';', 2)[0].Trim();
        FormData form;
        if (media.Equals("multipart/form-data", StringComparison.OrdinalIgnoreCase))
        {
            var boundary = FormData.Parameter(contentType, "boundary");
            if (string.IsNullOrEmpty(boundary)) throw PluginError.Invalid("the multipart body names no boundary");
            form = FormData.ParseMultipart(Body.Span, boundary);
        }
        else if (media.Equals("application/x-www-form-urlencoded", StringComparison.OrdinalIgnoreCase))
            form = FormData.ParseUrlencoded(Encoding.UTF8.GetString(Body.Span));
        else
            throw new PluginError(415, "unsupported_media_type",
                $"{(media.Length > 0 ? media.ToLowerInvariant() : "a body without a content type")} is not a form: send application/x-www-form-urlencoded or multipart/form-data");
        if (form.Fields.Count > FormData.MaxFields) throw PluginError.Invalid($"the form has more than {FormData.MaxFields} fields");
        foreach (var (name, value) in form.Fields)
            if (Encoding.UTF8.GetByteCount(value) > FormData.MaxValue) throw PluginError.Invalid($"the form field {name} is longer than 64 KiB");
        return form;
    }

    /// <summary>
    /// A request for unit tests of a raw handler: <c>HttpRequest.Test("POST", new Dictionary&lt;string, string&gt;
    /// { ["content-type"] = "application/json" }, body)</c>. The query comes from <paramref name="url"/>.
    /// </summary>
    public static HttpRequest Test(string method, IEnumerable<KeyValuePair<string, string>>? headers,
        ReadOnlyMemory<byte> body, string url = "", string clientAddress = "")
    {
        var noFragment = url.Split('#', 2)[0];
        var q = noFragment.IndexOf('?');
        return new HttpRequest(method.ToUpperInvariant(), url, q >= 0 ? noFragment[(q + 1)..] : "",
            [.. (headers ?? []).Select(h => new KeyValuePair<string, string>(h.Key.ToLowerInvariant(), h.Value))],
            body, clientAddress);
    }

    /// <inheritdoc cref="Test(string, IEnumerable{KeyValuePair{string, string}}?, ReadOnlyMemory{byte}, string, string)"/>
    public static HttpRequest Test(string method, IEnumerable<KeyValuePair<string, string>>? headers = null,
        string body = "", string url = "", string clientAddress = "") =>
        Test(method, headers, Encoding.UTF8.GetBytes(body), url, clientAddress);

    /// <summary>The request of a plugin call, as the handler sees it.</summary>
    internal static HttpRequest From(V1.Request req)
    {
        var query = req.Query.StartsWith('?') ? req.Query[1..] : req.Query;
        return new HttpRequest(req.Method.ToUpperInvariant(), req.Url, query,
            [.. req.Headers.Select(h => new KeyValuePair<string, string>(h.Name.ToLowerInvariant(), h.Value))],
            req.Body.Memory, req.ClientAddress);
    }
}

/// <summary>The names and values of a form (<see cref="HttpRequest.Form"/>), in order; a name may repeat.</summary>
public sealed class FormData
{
    internal const int MaxFields = 1000;
    internal const int MaxValue = 64 << 10;

    private readonly List<KeyValuePair<string, string>> _fields;

    private FormData(List<KeyValuePair<string, string>> fields) => _fields = fields;

    /// <summary>Every field in order.</summary>
    public IReadOnlyList<KeyValuePair<string, string>> Fields => _fields;

    /// <summary>The first value of the field, or null when the form has none.</summary>
    public string? Get(string name)
    {
        foreach (var (n, v) in _fields)
            if (n == name) return v;
        return null;
    }

    /// <summary>Every value of the field, in order (<c>tag=a&amp;tag=b</c>); empty when the form has none.</summary>
    public IReadOnlyList<string> GetAll(string name) => [.. _fields.Where(f => f.Key == name).Select(f => f.Value)];

    internal static FormData ParseUrlencoded(string text)
    {
        var fields = new List<KeyValuePair<string, string>>();
        foreach (var pair in text.Split('&'))
        {
            if (pair.Length == 0) continue;
            var eq = pair.IndexOf('=');
            var name = eq >= 0 ? pair[..eq] : pair;
            var value = eq >= 0 ? pair[(eq + 1)..] : "";
            fields.Add(new(Unescape(name), Unescape(value)));
        }
        return new FormData(fields);
    }

    private static string Unescape(string s) => Uri.UnescapeDataString(s.Replace('+', ' '));

    internal static FormData ParseMultipart(ReadOnlySpan<byte> body, string boundary)
    {
        var fields = new List<KeyValuePair<string, string>>();
        var delimiter = Encoding.ASCII.GetBytes("--" + boundary);
        var start = body.IndexOf(delimiter);
        if (start < 0) throw PluginError.Invalid("the multipart body has no part");
        var rest = body[(start + delimiter.Length)..];
        var next = Encoding.ASCII.GetBytes("\r\n--" + boundary);
        while (true)
        {
            // after a delimiter: "--" ends the body, else the line ends and a part begins
            if (rest.StartsWith("--"u8)) break;
            var eol = rest.IndexOf("\r\n"u8);
            if (eol < 0) throw PluginError.Invalid("the multipart body ends inside a part");
            rest = rest[(eol + 2)..];
            var end = rest.IndexOf(next);
            if (end < 0) throw PluginError.Invalid("the multipart body ends inside a part");
            var part = rest[..end];
            rest = rest[(end + next.Length)..];

            var split = part.IndexOf("\r\n\r\n"u8);
            var head = split >= 0 ? Encoding.UTF8.GetString(part[..split]) : Encoding.UTF8.GetString(part);
            var content = split >= 0 ? part[(split + 4)..] : [];
            string? disposition = null;
            foreach (var line in head.Split("\r\n"))
            {
                var colon = line.IndexOf(':');
                if (colon > 0 && line[..colon].Trim().Equals("content-disposition", StringComparison.OrdinalIgnoreCase))
                    disposition = line[(colon + 1)..];
            }
            if (disposition is null) continue;
            var name = Parameter(disposition, "name");
            // a file part is not a plain field
            if (name is null || Parameter(disposition, "filename") is not null || Parameter(disposition, "filename*") is not null)
                continue;
            fields.Add(new(name, Encoding.UTF8.GetString(content)));
        }
        return new FormData(fields);
    }

    /// <summary>A parameter of a header value (<c>boundary</c> of a content type, <c>name</c> of a disposition), unquoted.</summary>
    internal static string? Parameter(string header, string name)
    {
        var i = header.IndexOf(';');
        while (i >= 0 && i < header.Length)
        {
            i++;
            while (i < header.Length && header[i] is ' ' or '\t') i++;
            var eq = header.IndexOf('=', i);
            if (eq < 0) return null;
            var key = header[i..eq].Trim();
            i = eq + 1;
            string value;
            if (i < header.Length && header[i] == '"')
            {
                var sb = new StringBuilder();
                i++;
                while (i < header.Length && header[i] != '"')
                {
                    if (header[i] == '\\' && i + 1 < header.Length) i++;
                    sb.Append(header[i]);
                    i++;
                }
                value = sb.ToString();
                i = header.IndexOf(';', Math.Min(i, header.Length));
            }
            else
            {
                var semi = header.IndexOf(';', i);
                value = (semi < 0 ? header[i..] : header[i..semi]).Trim();
                i = semi;
            }
            if (key.Equals(name, StringComparison.OrdinalIgnoreCase)) return value;
        }
        return null;
    }
}

/// <summary>
/// The HTTP response of a raw endpoint: <c>HttpResponse.Ok()</c>, <c>HttpResponse.Status(400).Text("bad signature")</c>,
/// <c>HttpResponse.Redirect("https://example.com/thanks")</c>. Headers go out in order (a name may repeat).
/// <para>
/// What a browser may act on is limited: <c>set-cookie</c> and other headers that would change the browser's state
/// for the shared origin are dropped; <c>content-type</c>, <c>cache-control</c>, <c>etag</c>, <c>location</c>,
/// <c>access-control-*</c>, <c>x-*</c> and the like pass. A body that is not JSON is served sandboxed (an HTML page
/// renders, its scripts do not run). A redirect goes to an <c>https://</c> URL or a path of the same endpoint.
/// </para>
/// </summary>
public sealed class HttpResponse
{
    private readonly List<KeyValuePair<string, string>> _headers = [];

    private HttpResponse(int status) => StatusCode = status;

    /// <summary>The status code.</summary>
    public int StatusCode { get; }

    /// <summary>The headers, in order.</summary>
    public IReadOnlyList<KeyValuePair<string, string>> Headers => _headers;

    /// <summary>The body's bytes.</summary>
    public ReadOnlyMemory<byte> Content { get; private set; }

    /// <summary>A <c>200</c> with no body.</summary>
    public static HttpResponse Ok() => new(200);

    /// <summary>A response with this status (200 to 599) and no body.</summary>
    public static HttpResponse Status(int status) => new(status);

    /// <summary>A <c>303 See Other</c> to <paramref name="url"/> (an <c>https://</c> URL): where a browser form lands.</summary>
    public static HttpResponse Redirect(string url) => new HttpResponse(303).Header("location", url);

    /// <summary>Adds a header, its name lower-cased (a name may repeat).</summary>
    public HttpResponse Header(string name, string value)
    {
        _headers.Add(new(name.ToLowerInvariant(), value));
        return this;
    }

    /// <summary>A <c>text/plain; charset=utf-8</c> body.</summary>
    public HttpResponse Text(string text) => Body("text/plain; charset=utf-8", Encoding.UTF8.GetBytes(text));

    /// <summary>An <c>application/json</c> body (by default the protobuf JSON mapping, as an endpoint's reply).</summary>
    public HttpResponse Json<T>(T value, JsonSerializerOptions? options = null) =>
        Body("application/json", JsonSerializer.SerializeToUtf8Bytes(value, options ?? CelobusJson.Options));

    /// <summary>A <c>text/html; charset=utf-8</c> body (served sandboxed: its scripts do not run).</summary>
    public HttpResponse Html(string html) => Body("text/html; charset=utf-8", Encoding.UTF8.GetBytes(html));

    /// <summary>A body of this content type; it replaces an earlier body and content type.</summary>
    public HttpResponse Body(string contentType, ReadOnlyMemory<byte> bytes)
    {
        _headers.RemoveAll(h => h.Key.Equals("content-type", StringComparison.OrdinalIgnoreCase));
        _headers.Add(new("content-type", contentType));
        Content = bytes;
        return this;
    }
}
