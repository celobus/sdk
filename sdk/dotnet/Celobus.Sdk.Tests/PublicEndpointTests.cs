// Public endpoints, raw endpoints and the webhook helper: the descriptor, the declaration checks, raw dispatch, forms,
// the anonymous caller and the request facts, HMAC vectors.
using System.Text;
using System.Text.Json.Nodes;
using Celobus.V1;
using Google.Protobuf;

namespace Celobus.Sdk.Tests;

[Message] public sealed record SubscribeRequest(string Email, bool Consent, string? Source);
[Message] public sealed record Subscribed(bool Ok, string Caller, string Facts);
[Message] public sealed record UploadRequest(string Title, Celobus.Sdk.File Attachment);
[Message] public sealed record Uploaded(bool Ok);
[Message] public sealed record Attachment(string Name, Celobus.Sdk.File Bytes);
[Message] public sealed record NestedUploadRequest(string Title, IReadOnlyList<Attachment> Attachments);

/// <summary>A public typed endpoint: it answers who called and the request's facts.</summary>
public sealed class Subscribe : Endpoint<SubscribeRequest, Subscribed>
{
    public override void Configure(EndpointOptions e) => e.Auth(AuthKind.Public).Describe("Signs up for the newsletter.");

    public override Task<Subscribed> Handle(Ctx ctx, SubscribeRequest req) => Task.FromResult(new Subscribed(true,
        $"{ctx.Caller.Kind} {ctx.Caller.IsAnonymous} {ctx.Caller}",
        $"{ctx.Request.ClientAddress} {ctx.Request.Url} {ctx.Request.BodyFormat}"));
}

/// <summary>A public raw endpoint taking POST and GET.</summary>
public sealed class PaymentHook : RawEndpoint
{
    public const string Secret = "whsec";

    public override void Configure(RawOptions o) => o.Auth(AuthKind.Public).Methods("POST", "GET").Timeout(TimeSpan.FromSeconds(5));

    public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req)
    {
        if (req.Method == "GET")
            return Task.FromResult(HttpResponse.Ok().Text(req.Query));
        if (!Webhook.VerifyHmac(HmacAlg.Sha256, Secret, req.Body.Span, req.Header("x-signature"), SigEncoding.Hex, "sha256="))
            return Task.FromResult(HttpResponse.Status(400).Text("bad signature"));
        if (req.Header("content-type") is { } ct && ct.StartsWith("application/x-www-form-urlencoded"))
            return Task.FromResult(HttpResponse.Redirect("https://example.com/thanks?email=" + req.Form().Get("email")));
        var anonymous = ctx.Caller.IsAnonymous;
        return Task.FromResult(HttpResponse.Status(202)
            .Header("vary", "accept").Header("vary", "origin")
            .Json(new JsonObject
            {
                ["anonymous"] = anonymous,
                ["address"] = req.ClientAddress,
                ["url"] = req.Url,
                ["event"] = req.Json<JsonObject>()["event"]!.GetValue<string>(),
            }));
    }
}

/// <summary>A raw endpoint with the defaults: signed-in callers, POST.</summary>
public sealed class Echo : RawEndpoint
{
    public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req) =>
        Task.FromResult(HttpResponse.Ok().Body("application/octet-stream", req.Body));
}

public sealed class BadMethods : RawEndpoint
{
    public override void Configure(RawOptions o) => o.Methods("POST", "TRACE");
    public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req) => Task.FromResult(HttpResponse.Ok());
}

public sealed class NoMethods : RawEndpoint
{
    public override void Configure(RawOptions o) => o.Methods();
    public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req) => Task.FromResult(HttpResponse.Ok());
}

public sealed class RawWithRoles : RawEndpoint
{
    public override void Configure(RawOptions o) => o.Roles(Roles.Clerk, Role.WorkspaceAdmin).Scopes(Scope.Read);
    public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req) => Task.FromResult(HttpResponse.Ok());
}

public sealed class PublicRawWithRoles : RawEndpoint
{
    public override void Configure(RawOptions o) => o.Auth(AuthKind.Public).Roles(Roles.Clerk);
    public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req) => Task.FromResult(HttpResponse.Ok());
}

public sealed class PublicRawWithScopes : RawEndpoint
{
    public override void Configure(RawOptions o) => o.Auth(AuthKind.Public).Scopes(Scope.Read);
    public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req) => Task.FromResult(HttpResponse.Ok());
}

public sealed class RawUnknownAccess : RawEndpoint
{
    public override void Configure(RawOptions o) => o.Roles(new Role("nobody")).Scopes(new Scope("nothing"));
    public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req) => Task.FromResult(HttpResponse.Ok());
}

public sealed class lowerHook : RawEndpoint
{
    public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req) => Task.FromResult(HttpResponse.Ok());
}

public static class Dup
{
    /// <summary>A raw endpoint named like the typed endpoint <c>Subscribe</c>.</summary>
    public sealed class Subscribe : RawEndpoint
    {
        public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req) => Task.FromResult(HttpResponse.Ok());
    }
}

public sealed class PublicWithRoles : Endpoint<SubscribeRequest, Subscribed>
{
    public override void Configure(EndpointOptions e) => e.Auth(AuthKind.Public).Roles(Roles.Clerk);
    public override Task<Subscribed> Handle(Ctx ctx, SubscribeRequest req) => throw new NotImplementedException();
}

public sealed class PublicWithScopes : Endpoint<SubscribeRequest, Subscribed>
{
    public override void Configure(EndpointOptions e) => e.Auth(AuthKind.Public).Scopes(Scope.Read);
    public override Task<Subscribed> Handle(Ctx ctx, SubscribeRequest req) => throw new NotImplementedException();
}

public sealed class PublicUpload : Endpoint<UploadRequest, Uploaded>
{
    public override void Configure(EndpointOptions e) => e.Auth(AuthKind.Public);
    public override Task<Uploaded> Handle(Ctx ctx, UploadRequest req) => throw new NotImplementedException();
}

public sealed class NestedUpload : Endpoint<NestedUploadRequest, Uploaded>
{
    public override void Configure(EndpointOptions e) => e.Auth(AuthKind.Public);
    public override Task<Uploaded> Handle(Ctx ctx, NestedUploadRequest req) => throw new NotImplementedException();
}

public class PublicEndpointTests
{
    private static Plugin Hooks() => Plugin.Create("hooks").Version("1.0.0").Role(Roles.Clerk)
        .Endpoint<Subscribe>().Raw<PaymentHook>().Raw<Echo>();

    private static readonly Runtime Runtime = new(Hooks().Definition);

    private static readonly Principal Anonymous = new() { Kind = Principal.Types.Kind.Anonymous };

    private static Request Call(string method, string endpoint, string body, Principal? principal, params (string, string)[] headers)
    {
        var r = new Request
        {
            Id = 3,
            Method = method,
            Path = $"/hooks.v1.Hooks/{endpoint}",
            Body = ByteString.CopyFromUtf8(body),
            Principal = principal,
            ClientAddress = "203.0.113.7",
            Url = $"https://api.example.com/w/acme/p/hooks/hooks.v1.Hooks/{endpoint}",
        };
        foreach (var (n, v) in headers) r.Headers.Add(new Header { Name = n, Value = v });
        return r;
    }

    private static Task<Response> Send(Request req) =>
        Runtime.Dispatch(req, new FakeSyscalls(_ => new SyscallResult { Error = "no platform" }), CancellationToken.None);

    private static string Sign(string body) =>
        "sha256=" + Convert.ToHexStringLower(System.Security.Cryptography.HMACSHA256.HashData(
            Encoding.UTF8.GetBytes(PaymentHook.Secret), Encoding.UTF8.GetBytes(body)));

    // --- the descriptor

    [Fact]
    public void DescribesPublicAndRawEndpoints()
    {
        var plugin = Hooks();
        Assert.Empty(plugin.Check());
        var d = JsonNode.Parse(plugin.DescriptorJson())!;
        Assert.Equal(2, d["contract"]!.GetValue<int>());
        var endpoints = d["endpoints"]!.AsArray();
        Assert.Equal(["Subscribe", "PaymentHook", "Echo"], endpoints.Select(e => e!["name"]!.GetValue<string>()));
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""
            {"name":"Subscribe","input":"SubscribeRequest","output":"Subscribed","description":"Signs up for the newsletter.",
             "auth":"public","roles":[],"scopes":[],"idempotency":"off","timeout_ms":30000}
            """), endpoints[0]), endpoints[0]!.ToJsonString());
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""
            {"name":"PaymentHook","input":"","output":"","description":"","auth":"public","roles":[],"scopes":[],
             "idempotency":"off","timeout_ms":5000,"raw":true,"methods":["POST","GET"]}
            """), endpoints[1]), endpoints[1]!.ToJsonString());
        // the default: signed-in callers with the default scope, POST written as no list
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""
            {"name":"Echo","input":"","output":"","description":"","auth":"user","roles":[],"scopes":["write"],
             "idempotency":"off","timeout_ms":30000,"raw":true}
            """), endpoints[2]), endpoints[2]!.ToJsonString());
        // a raw endpoint uses no message
        Assert.DoesNotContain(d["messages"]!.AsArray(), m => m!["name"]!.GetValue<string>() is "" or "HttpRequest");
    }

    [Fact]
    public void ChecksTheDeclarations()
    {
        Assert.Contains(Plugin.Create("hooks").Version("1.0.0").Role(Roles.Clerk).Endpoint<PublicWithRoles>().Check(),
            e => e is { Code: "E_ENDPOINT_PUBLIC_ACCESS", Path: "endpoints[0].roles" });
        Assert.Contains(Plugin.Create("hooks").Version("1.0.0").Endpoint<PublicWithScopes>().Check(),
            e => e is { Code: "E_ENDPOINT_PUBLIC_ACCESS", Path: "endpoints[0].scopes" });
        var files = Plugin.Create("hooks").Version("1.0.0").Endpoint<PublicUpload>().Check();
        Assert.Contains(files, e => e is { Code: "E_ENDPOINT_PUBLIC_FILES", Path: "endpoints[0].input" } && e.Message.Contains("attachment"));
        var nested = Plugin.Create("hooks").Version("1.0.0").Endpoint<NestedUpload>().Check();
        Assert.Contains(nested, e => e.Code == "E_ENDPOINT_PUBLIC_FILES" && e.Message.Contains("attachments.bytes"));
        var methods = Plugin.Create("hooks").Version("1.0.0").Raw<BadMethods>().Check();
        Assert.Contains(methods, e => e is { Code: "E_ENDPOINT_RAW_SHAPE", Path: "raw[0].methods[1]" } && e.Message.Contains("TRACE"));
        Assert.Contains(Plugin.Create("hooks").Version("1.0.0").Raw<NoMethods>().Check(),
            e => e is { Code: "E_ENDPOINT_RAW_SHAPE", Path: "raw[0].methods" });
        Assert.Contains(Plugin.Create("hooks").Version("1.0.0").Endpoint<Subscribe>().Raw<Dup.Subscribe>().Check(),
            e => e is { Code: "E_ENDPOINT_DUP", Path: "raw[0]" });
        Assert.Contains(Plugin.Create("hooks").Version("1.0.0").Raw<lowerHook>().Check(),
            e => e is { Code: "E_ENDPOINT_NAME", Path: "raw[0]" });
        // a public raw endpoint names no roles and no scopes
        Assert.Contains(Plugin.Create("hooks").Version("1.0.0").Role(Roles.Clerk).Raw<PublicRawWithRoles>().Check(),
            e => e is { Code: "E_ENDPOINT_PUBLIC_ACCESS", Path: "raw[0].roles" });
        Assert.Contains(Plugin.Create("hooks").Version("1.0.0").Raw<PublicRawWithScopes>().Check(),
            e => e is { Code: "E_ENDPOINT_PUBLIC_ACCESS", Path: "raw[0].scopes" });
        var unknown = Plugin.Create("hooks").Version("1.0.0").Raw<RawUnknownAccess>().Check();
        Assert.Contains(unknown, e => e is { Code: "E_ENDPOINT_ROLE_UNKNOWN", Path: "raw[0].roles" });
        Assert.Contains(unknown, e => e is { Code: "E_ENDPOINT_SCOPE_UNKNOWN", Path: "raw[0].scopes" });
    }

    [Fact]
    public void ARawEndpointThatIsNotPublicCarriesItsRolesAndScopes()
    {
        var plugin = Plugin.Create("hooks").Version("1.0.0").Role(Roles.Clerk).Raw<RawWithRoles>();
        Assert.Empty(plugin.Check());
        var e = JsonNode.Parse(plugin.DescriptorJson())!["endpoints"]![0]!;
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""
            {"name":"RawWithRoles","input":"","output":"","description":"","auth":"user","roles":["clerk","workspace.admin"],
             "scopes":["read"],"idempotency":"off","timeout_ms":30000,"raw":true}
            """), e), e.ToJsonString());
    }

    [Fact]
    public void MethodsAreUpperCasedOnce()
    {
        var o = new RawOptions().Methods("get", "GET", "post");
        Assert.Equal(["GET", "POST"], o.EffectiveMethods);
        Assert.Equal(["POST"], new RawOptions().EffectiveMethods);
    }

    // --- raw dispatch

    [Fact]
    public async Task RawPostGetsTheRequestAsItCame()
    {
        const string body = """{"event":"paid"}""";
        var r = await Send(Call("POST", "PaymentHook", body, Anonymous, ("content-type", "application/json"), ("X-Signature", Sign(body))));
        Assert.Equal(202u, r.Status);
        Assert.Equal(["vary: accept", "vary: origin", "content-type: application/json"], r.Headers.Select(h => $"{h.Name}: {h.Value}"));
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""
            {"anonymous":true,"address":"203.0.113.7","url":"https://api.example.com/w/acme/p/hooks/hooks.v1.Hooks/PaymentHook","event":"paid"}
            """), JsonNode.Parse(r.Body.ToStringUtf8())), r.Body.ToStringUtf8());

        var bad = await Send(Call("POST", "PaymentHook", body, Anonymous, ("x-signature", Sign("other"))));
        Assert.Equal(400u, bad.Status);
        Assert.Equal("bad signature", bad.Body.ToStringUtf8());
        Assert.Equal("text/plain; charset=utf-8", bad.Headers.Single(h => h.Name == "content-type").Value);
    }

    [Fact]
    public async Task RawGetEchoesTheQuery()
    {
        var req = Call("GET", "PaymentHook", "", Anonymous);
        req.Query = "challenge=abc123";
        var r = await Send(req);
        Assert.Equal(200u, r.Status);
        Assert.Equal("challenge=abc123", r.Body.ToStringUtf8());
    }

    [Fact]
    public async Task RawFormAnswersARedirect()
    {
        const string body = "email=sarah%40example.com&consent=on";
        var r = await Send(Call("POST", "PaymentHook", body, Anonymous,
            ("content-type", "application/x-www-form-urlencoded"), ("x-signature", Sign(body))));
        Assert.Equal(303u, r.Status);
        Assert.Equal("https://example.com/thanks?email=sarah@example.com", r.Headers.Single(h => h.Name == "location").Value);
    }

    [Fact]
    public async Task RawRefusesAnUndeclaredMethod()
    {
        var r = await Send(Call("DELETE", "PaymentHook", "", Anonymous));
        Assert.Equal(405u, r.Status);
        Assert.Equal("POST, GET", r.Headers.Single(h => h.Name == "allow").Value);
        Assert.Equal("method_not_allowed", JsonNode.Parse(r.Body.ToStringUtf8())!["code"]!.GetValue<string>());
        // a raw endpoint with the defaults takes POST, any content type
        var echo = await Send(Call("POST", "Echo", "\u0001bytes", null, ("content-type", "application/octet-stream")));
        Assert.Equal(200u, echo.Status);
        Assert.Equal("\u0001bytes", echo.Body.ToStringUtf8());
        Assert.Equal(405u, (await Send(Call("GET", "Echo", "", null))).Status);
    }

    [Fact]
    public async Task RawHandlerErrorsAreJson()
    {
        // a body that does not verify answers 400 itself; a Json<T>() of a body that is not JSON is 400 invalid
        var r = await Send(Call("POST", "PaymentHook", "not json", Anonymous, ("x-signature", Sign("not json"))));
        Assert.Equal(400u, r.Status);
        Assert.Equal("invalid", JsonNode.Parse(r.Body.ToStringUtf8())!["code"]!.GetValue<string>());
    }

    // --- the anonymous caller and the request facts

    [Fact]
    public async Task AnonymousPrincipalIsTheAnonymousCaller()
    {
        var r = await Send(Call("POST", "Subscribe", """{"email":"a@example.com","consent":true}""", Anonymous,
            ("content-type", "application/json")));
        Assert.Equal(200u, r.Status);
        var body = JsonNode.Parse(r.Body.ToStringUtf8())!;
        Assert.Equal("Anonymous True (anonymous)", body["caller"]!.GetValue<string>());
        Assert.Equal("203.0.113.7 https://api.example.com/w/acme/p/hooks/hooks.v1.Hooks/Subscribe Unspecified", body["facts"]!.GetValue<string>());
    }

    [Fact]
    public async Task NoPrincipalIsTheSystemNotAnonymous()
    {
        var r = await Send(Call("POST", "Subscribe", """{"email":"a@example.com","consent":true}""", null));
        var body = JsonNode.Parse(r.Body.ToStringUtf8())!;
        Assert.Equal("None False (nobody)", body["caller"]!.GetValue<string>());
    }

    [Fact]
    public async Task TypedEndpointKnowsAFormBody()
    {
        var req = Call("POST", "Subscribe", """{"email":"a@example.com","consent":false}""", Anonymous, ("content-type", "application/json"));
        req.BodyFormat = Request.Types.BodyFormat.FormUrlencoded;
        var body = JsonNode.Parse((await Send(req)).Body.ToStringUtf8())!;
        Assert.EndsWith("FormUrlencoded", body["facts"]!.GetValue<string>());
        // typed endpoints still take POST only
        Assert.Equal(405u, (await Send(Call("GET", "Subscribe", "", Anonymous))).Status);
    }

    [Fact]
    public void TestAnonymousCaller()
    {
        var ctx = Ctx.Test("hooks", "1.0.0").WithCaller(Caller.TestAnonymous());
        Assert.True(ctx.Caller.IsAnonymous);
        Assert.Equal(CallerKind.Anonymous, ctx.Caller.Kind);
        Assert.Null(ctx.Caller.UserId);
        Assert.False(Ctx.Test("hooks", "1.0.0").Caller.IsAnonymous);
        Assert.Throws<PluginError>(() => ctx.Caller.User());
    }

    // --- HttpRequest

    [Fact]
    public void FormOfAnUrlencodedBody()
    {
        var req = HttpRequest.Test("post", new Dictionary<string, string> { ["Content-Type"] = "application/x-www-form-urlencoded; charset=utf-8" },
            "tag=a&tag=b&name=Sarah+Bennett&city=K%C3%B6ln&empty=&flag&tag%5B%5D=c");
        Assert.Equal("POST", req.Method);
        Assert.Equal("application/x-www-form-urlencoded; charset=utf-8", req.Header("content-type"));
        Assert.Equal("content-type", req.Headers[0].Key);
        var form = req.Form();
        Assert.Equal(["a", "b"], form.GetAll("tag"));
        Assert.Equal("a", form.Get("tag"));
        Assert.Equal("Sarah Bennett", form.Get("name"));
        Assert.Equal("Köln", form.Get("city"));
        Assert.Equal("", form.Get("empty"));
        Assert.Equal("", form.Get("flag"));
        Assert.Equal(["c"], form.GetAll("tag[]"));
        Assert.Null(form.Get("missing"));
        Assert.Empty(form.GetAll("missing"));
    }

    [Fact]
    public void FormOfAMultipartBodyKeepsThePlainParts()
    {
        var body = string.Join("\r\n",
            "preamble",
            "--XyZ",
            "Content-Disposition: form-data; name=\"email\"",
            "",
            "sarah@example.com",
            "--XyZ",
            "Content-Disposition: form-data; name=\"note\"",
            "Content-Type: text/plain; charset=utf-8",
            "",
            "line one\r\nline two",
            "--XyZ",
            "Content-Disposition: form-data; name=\"file\"; filename=\"a.txt\"",
            "Content-Type: text/plain",
            "",
            "file bytes",
            "--XyZ",
            "content-disposition: form-data; name=\"tag\"",
            "",
            "x",
            "--XyZ",
            "Content-Disposition: form-data; name=\"tag\"",
            "",
            "y",
            "--XyZ--",
            "");
        var req = HttpRequest.Test("POST", new Dictionary<string, string> { ["content-type"] = "multipart/form-data; boundary=\"XyZ\"" }, body);
        var form = req.Form();
        Assert.Equal("sarah@example.com", form.Get("email"));
        Assert.Equal("line one\r\nline two", form.Get("note"));
        Assert.Null(form.Get("file"));
        Assert.Equal(["x", "y"], form.GetAll("tag"));
        Assert.Equal(["email", "note", "tag", "tag"], form.Fields.Select(f => f.Key));
    }

    [Fact]
    public void FormOfAnotherContentTypeIsUnsupported()
    {
        var json = HttpRequest.Test("POST", new Dictionary<string, string> { ["content-type"] = "application/json" }, "{}");
        var e = Assert.Throws<PluginError>(() => json.Form());
        Assert.Equal((415, "unsupported_media_type"), (e.Status, e.Code));
        e = Assert.Throws<PluginError>(() => HttpRequest.Test("POST", null, "a=1").Form());
        Assert.Equal((415, "unsupported_media_type"), (e.Status, e.Code));
        // a broken form is invalid
        var noBoundary = HttpRequest.Test("POST", new Dictionary<string, string> { ["content-type"] = "multipart/form-data" }, "");
        e = Assert.Throws<PluginError>(() => noBoundary.Form());
        Assert.Equal((400, "invalid"), (e.Status, e.Code));
        var unclosed = HttpRequest.Test("POST", new Dictionary<string, string> { ["content-type"] = "multipart/form-data; boundary=b1" },
            "--b1\r\nContent-Disposition: form-data; name=x\r\n\r\n1");
        e = Assert.Throws<PluginError>(() => unclosed.Form());
        Assert.Equal((400, "invalid"), (e.Status, e.Code));
        var many = HttpRequest.Test("POST", new Dictionary<string, string> { ["content-type"] = "application/x-www-form-urlencoded" },
            string.Join("&", Enumerable.Range(0, 1001).Select(i => $"f{i}=1")));
        Assert.Equal(400, Assert.Throws<PluginError>(() => many.Form()).Status);
        var long_ = HttpRequest.Test("POST", new Dictionary<string, string> { ["content-type"] = "application/x-www-form-urlencoded" },
            "a=" + new string('x', 65 * 1024));
        Assert.Equal(400, Assert.Throws<PluginError>(() => long_.Form()).Status);
    }

    [Fact]
    public void TestRequestTakesItsQueryFromTheUrl()
    {
        var req = HttpRequest.Test("GET", url: "https://api.example.com/w/acme/p/hooks/hooks.v1.Hooks/PaymentHook?challenge=x", clientAddress: "198.51.100.2");
        Assert.Equal("challenge=x", req.Query);
        Assert.Equal("198.51.100.2", req.ClientAddress);
        Assert.Empty(req.Text());
        var json = HttpRequest.Test("POST", null, """{"event":"paid"}"""u8.ToArray());
        Assert.Equal("paid", json.Json<JsonObject>()["event"]!.GetValue<string>());
        var check = HttpRequest.Test("GET", url: "https://example.com/hook?hub.challenge=a%20b+c&x=1#top");
        Assert.Equal("hub.challenge=a%20b+c&x=1", check.Query);
        Assert.Equal("a b c", check.QueryValue("hub.challenge"));
        Assert.Null(check.QueryValue("nope"));
        // a body that is not UTF-8 is not text
        var bytes = HttpRequest.Test("POST", null, new byte[] { 0xff, 0xfe });
        var e = Assert.Throws<PluginError>(() => bytes.Text());
        Assert.Equal((400, "invalid"), (e.Status, e.Code));
    }

    // --- HttpResponse

    [Fact]
    public void ResponseBuilders()
    {
        var redirect = HttpResponse.Redirect("https://example.com/thanks");
        Assert.Equal(303, redirect.StatusCode);
        Assert.Equal(["location: https://example.com/thanks"], redirect.Headers.Select(h => $"{h.Key}: {h.Value}"));
        var html = HttpResponse.Ok().Header("Cache-Control", "no-store").Text("first").Html("<p>Thanks</p>");
        Assert.Equal(["cache-control: no-store", "content-type: text/html; charset=utf-8"], html.Headers.Select(h => $"{h.Key}: {h.Value}"));
        Assert.Equal("<p>Thanks</p>", Encoding.UTF8.GetString(html.Content.Span));
        var json = HttpResponse.Status(201).Json(new Uploaded(true));
        Assert.Equal(201, json.StatusCode);
        Assert.Equal("""{"ok":true}""", Encoding.UTF8.GetString(json.Content.Span));
        Assert.True(HttpResponse.Ok().Content.IsEmpty);
    }

    // --- Webhook.VerifyHmac: RFC 4231 (SHA-256, SHA-512), RFC 2202 (SHA-1)

    public static TheoryData<HmacAlg, string, string, string> Vectors => new()
    {
        // RFC 4231 test case 1
        { HmacAlg.Sha256, "0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b", "4869205468657265",
          "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7" },
        { HmacAlg.Sha512, "0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b0b", "4869205468657265",
          "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cdedaa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854" },
        // RFC 4231 test case 2: key "Jefe", "what do ya want for nothing?"
        { HmacAlg.Sha256, "4a656665", "7768617420646f2079612077616e7420666f72206e6f7468696e673f",
          "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843" },
        { HmacAlg.Sha512, "4a656665", "7768617420646f2079612077616e7420666f72206e6f7468696e673f",
          "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737" },
        // RFC 4231 test case 6: a key longer than the block
        { HmacAlg.Sha256, string.Concat(Enumerable.Repeat("aa", 131)),
          "54657374205573696e67204c6172676572205468616e20426c6f636b2d53697a65204b6579202d2048617368204b6579204669727374",
          "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54" },
        // RFC 2202 test case 2
        { HmacAlg.Sha1, "4a656665", "7768617420646f2079612077616e7420666f72206e6f7468696e673f",
          "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79" },
    };

    [Theory]
    [MemberData(nameof(Vectors))]
    public void VerifyHmacMatchesTheVectors(HmacAlg alg, string key, string data, string mac)
    {
        var k = Convert.FromHexString(key);
        var d = Convert.FromHexString(data);
        Assert.True(Webhook.VerifyHmac(alg, k, d, mac, SigEncoding.Hex));
        Assert.True(Webhook.VerifyHmac(alg, k, d, mac.ToUpperInvariant(), SigEncoding.Hex));
        Assert.True(Webhook.VerifyHmac(alg, k, d, Convert.ToBase64String(Convert.FromHexString(mac)), SigEncoding.Base64));
        Assert.True(Webhook.VerifyHmac(alg, k, d, "sha=" + mac, SigEncoding.Hex, "sha="));
        Assert.False(Webhook.VerifyHmac(alg, k, d, "SHA=" + mac, SigEncoding.Hex, "sha="));
        // one bit off, cut short, the prefix missing, not hex
        var flipped = (mac[0] == '0' ? '1' : '0') + mac[1..];
        Assert.False(Webhook.VerifyHmac(alg, k, d, flipped, SigEncoding.Hex));
        Assert.False(Webhook.VerifyHmac(alg, k, d, mac[..^2], SigEncoding.Hex));
        Assert.False(Webhook.VerifyHmac(alg, k, d, mac, SigEncoding.Hex, "sha="));
        Assert.False(Webhook.VerifyHmac(alg, k, d, "zz" + mac[2..], SigEncoding.Hex));
        Assert.False(Webhook.VerifyHmac(alg, k, [.. d, 0], mac, SigEncoding.Hex));
    }

    private const string S256 = "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM=";
    private const string S512 = "Fkt6e/z4GeLjlfvnO1bgo4e9ZCIugx/WECcM1+olBVSXWL91wFqZSm0DT2X48Ob9yuqxo01Ka0tjbgcKOLznNw==";
    private const string H256 = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";

    /// <summary>The edge cases every SDK's helper answers the same (key "Jefe", the RFC 4231 data); the Rust and
    /// TypeScript tests hold the same list.</summary>
    public static TheoryData<int, HmacAlg, string, SigEncoding, string?, bool> EdgeCases => new()
    {
        { 0, HmacAlg.Sha256, S256, SigEncoding.Base64, null, true },
        { 1, HmacAlg.Sha256, "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM", SigEncoding.Base64, null, true },
        { 2, HmacAlg.Sha256, "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM==", SigEncoding.Base64, null, false },
        { 3, HmacAlg.Sha512, S512, SigEncoding.Base64, null, true },
        { 4, HmacAlg.Sha512, S512[..^1], SigEncoding.Base64, null, true },
        { 5, HmacAlg.Sha512, S512[..^2], SigEncoding.Base64, null, true },
        { 6, HmacAlg.Sha512, S512 + "=", SigEncoding.Base64, null, false },
        { 7, HmacAlg.Sha256, "W9zBRr9gdU5qBCQm CJV1x1oAPwidJzmDnexYuWTsOEM=", SigEncoding.Base64, null, false },
        { 8, HmacAlg.Sha512, S512.Replace('/', '_').Replace('+', '-'), SigEncoding.Base64, null, false },
        { 9, HmacAlg.Sha256, " \t" + S256 + "\r\n", SigEncoding.Base64, null, true },
        { 10, HmacAlg.Sha256, "v1=" + S256, SigEncoding.Base64, "v1=", true },
        { 11, HmacAlg.Sha256, H256, SigEncoding.Hex, null, true },
        { 12, HmacAlg.Sha256, H256.ToUpperInvariant(), SigEncoding.Hex, null, true },
        { 13, HmacAlg.Sha256, "  " + H256 + "  ", SigEncoding.Hex, null, true },
        { 14, HmacAlg.Sha256, H256[..32] + " " + H256[32..], SigEncoding.Hex, null, false },
        { 15, HmacAlg.Sha256, H256[1..], SigEncoding.Hex, null, false },
        { 16, HmacAlg.Sha256, H256, SigEncoding.Hex, "", true },
        { 17, HmacAlg.Sha256, "sha256=" + H256, SigEncoding.Hex, "sha256=", true },
        { 18, HmacAlg.Sha256, " sha256=" + H256 + " ", SigEncoding.Hex, "sha256=", true },
        { 19, HmacAlg.Sha256, "sha256= " + H256, SigEncoding.Hex, "sha256=", false },
        { 20, HmacAlg.Sha256, "SHA256=" + H256, SigEncoding.Hex, "sha256=", false },
        { 21, HmacAlg.Sha256, H256, SigEncoding.Hex, "sha256=", false },
        { 22, HmacAlg.Sha256, "sha256=", SigEncoding.Hex, "sha256=", false },
        { 23, HmacAlg.Sha256, "", SigEncoding.Base64, null, false },
        { 24, HmacAlg.Sha256, "=", SigEncoding.Base64, null, false },
        // the last symbol's unused bits set: not the canonical encoding
        { 25, HmacAlg.Sha256, "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEN=", SigEncoding.Base64, null, false },
    };

    [Theory]
    [MemberData(nameof(EdgeCases))]
    public void VerifyHmacAnswersTheSharedEdgeCases(int n, HmacAlg alg, string signature, SigEncoding encoding, string? prefix, bool want)
    {
        _ = n;
        Assert.Equal(want, Webhook.VerifyHmac(alg, "Jefe", "what do ya want for nothing?"u8, signature, encoding, prefix));
    }

    [Fact]
    public void VerifyHmacRefusesMissingAndMalformedSignatures()
    {
        var body = "{}"u8.ToArray();
        Assert.False(Webhook.VerifyHmac(HmacAlg.Sha256, "secret", body, null, SigEncoding.Hex));
        Assert.False(Webhook.VerifyHmac(HmacAlg.Sha256, "secret", body, "", SigEncoding.Hex));
        Assert.False(Webhook.VerifyHmac(HmacAlg.Sha256, "secret", body, "abc", SigEncoding.Hex));
        Assert.False(Webhook.VerifyHmac(HmacAlg.Sha256, "secret", body, "!!not base64!!", SigEncoding.Base64));
        Assert.False(Webhook.VerifyHmac(HmacAlg.Sha256, "secret", body, "sha256=", SigEncoding.Hex, "sha256="));
    }
}
