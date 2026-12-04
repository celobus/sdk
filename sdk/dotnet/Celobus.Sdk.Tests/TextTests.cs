// Texts a plugin's code builds (Texts.cs): ctx.Text in the call's language from the plugin's catalogs, the shared
// vectors every SDK and the web client draw alike, the declared texts in the descriptor, the call's language from a
// request and a job's run.
// No static Text field is declared in this assembly: its test plugins would all describe it.
using System.Collections.Concurrent;
using System.Text.Json.Nodes;
using System.Threading.Channels;
using Celobus.Sdk.Ui;
using Celobus.V1;
using U = Celobus.Sdk.Ui.Ui;

namespace Celobus.Sdk.Tests;

[Message] public sealed partial record SayCount(long N);

public sealed class SayCountJob : Job<SayCount>
{
    public static readonly ConcurrentQueue<(string Locale, string Text)> Seen = new();

    public override Task Run(Ctx ctx, SayCount p)
    {
        Seen.Enqueue((ctx.Locale, ctx.Text(new Text("orders.count", "{n, plural, one {# order} other {# orders}}"), ("n", p.N))));
        return Task.CompletedTask;
    }
}

public class TextTests
{
    private static TextValue Arg(JsonNode? v) => v switch
    {
        null => TextValue.Absent.Instance,
        JsonValue x when x.TryGetValue<bool>(out var b) => TextValues.Of(b),
        JsonValue x when x.TryGetValue<string>(out var s) => TextValues.Of(s),
        // an integer as JSON writes it (`1`), a fraction as a double (`1.5`)
        JsonValue x when !x.ToJsonString().Contains('.') && !x.ToJsonString().Contains('e') && x.TryGetValue<long>(out var l) => TextValues.Of(l),
        JsonValue x => TextValues.Of(x.GetValue<double>()),
        _ => throw new InvalidOperationException($"an argument of the vectors is not a value: {v}"),
    };

    /// <summary>The shared vectors (sdk/conformance/texts/vectors.json, drawn by the web client).</summary>
    [Fact]
    public void CtxTextMatchesTheSharedVectors()
    {
        var vectors = JsonNode.Parse(System.IO.File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "conformance", "texts-vectors.json")))!;
        var catalogs = TextCatalogs.FromUi(new JsonObject { ["texts"] = vectors["catalogs"]!.DeepClone() });
        var failed = new List<string>();
        foreach (var c in vectors["cases"]!.AsArray())
        {
            var args = c!["args"]!.AsObject().Select(a => (a.Key, (object?)Arg(a.Value))).ToList();
            var got = catalogs.Render(c["locale"]!.GetValue<string>(), c["key"]!.GetValue<string>(), null, Values(args));
            if (got != c["text"]!.GetValue<string>()) failed.Add($"{c.ToJsonString()}\n  got {got}");
        }
        Assert.True(failed.Count == 0, string.Join("\n", failed));
    }

    // the vectors' values already converted: passed through as they are
    private static List<(string, object?)> Values(List<(string Key, object? Value)> args) => args;

    [Fact]
    public void ADeclaredTextFallsBackToItsOwnEnglish()
    {
        var ctx = Ctx.Test("orders", "1.0.0");
        var t = new Text("orders.count", "{n, plural, one {# order} other {# orders}}");
        Assert.Equal("en", ctx.Locale);
        Assert.Equal("1 order", ctx.Text(t, ("n", 1)));
        Assert.Equal("21 orders", ctx.WithLocale("ru").Text(t, ("n", 21)));
        Assert.Equal("nope", ctx.Text("nope"));
    }

    [Fact]
    public void ArgumentsConvertFromDotnetValues()
    {
        var ctx = Ctx.Test("orders", "1.0.0");
        string Draw(string en, object? v) => ctx.Text(new Text("k", en), ("n", v));
        Assert.Equal("1,234,567", Draw("{n}", 1234567UL));
        Assert.Equal("-5", Draw("{n}", (sbyte)-5));
        Assert.Equal("0.1", Draw("{n}", 0.1f));
        Assert.Equal("", Draw("{n}", null));
        Assert.Equal("2.50", Draw("{n}", 2.50m));
        Assert.Equal("2.5", Draw("{n, number}", 2.50m));
        Assert.Equal("true", Draw("{n}", true));
        Assert.Equal("9,223,372,036,854,775,807", Draw("{n}", long.MaxValue));
        Assert.Equal("1,000,000,000,000,000,000,000", Draw("{n}", 1e21));
        Assert.Equal("0", Draw("{n}", 1e-7));
    }

    [Fact]
    public void RoundingCarriesIntoTheInteger()
    {
        var ctx = Ctx.Test("orders", "1.0.0");
        string Draw(string locale, object v) => ctx.WithLocale(locale).Text(new Text("k", "{n}"), ("n", v));
        Assert.Equal("10", Draw("de", 9.9995));
        Assert.Equal("1,000", Draw("en", 999.9996));
        Assert.Equal("-0", Draw("en", -0.0001));
        Assert.Equal("1234", Draw("pt-PT", 1234));
        Assert.Equal("12 345", Draw("pt-PT", 12345));
    }

    [Fact]
    public void WithLocaleCanonicalizesTheTag()
    {
        var ctx = Ctx.Test("orders", "1.0.0");
        Assert.Equal("pt-BR", ctx.WithLocale("pt_br").Locale);
        Assert.Equal("en", ctx.WithLocale("spanish").Locale);
        // the other copies keep it
        var ru = ctx.WithLocale("ru");
        Assert.Equal("ru", ru.WithCaller(Caller.TestUser("u-1")).Locale);
        Assert.Equal("ru", ru.WithRun("run-1", 1, 3).Locale);
        Assert.Equal("ru", ru.AsSystem("test").Locale);
    }

    private static Plugin Orders() => Plugin.Create("orders").Version("1.0.0")
        .Ui(new PluginUi().Nav(Nav.Group(U.Text("orders.count", "{n, plural, one {# order} other {# orders}}"))))
        .Locale("ru", "orders.count: \"{n, plural, one {# zakaz} few {# zakaza} many {# zakazov} other {# zakaza}}\"\n")
        .Job<SayCountJob>();

    [Fact]
    public void WithTextsReadsThePluginsTranslations()
    {
        var ctx = Ctx.Test("orders", "1.0.0").WithTexts(Orders());
        var ru = ctx.WithLocale("ru");
        Assert.Equal(["1 zakaz", "2 zakaza", "5 zakazov", "21 zakaz"], new[] { 1, 2, 5, 21 }.Select(n => ru.Text("orders.count", ("n", n))));
        Assert.Equal(["1 order", "2 orders"], new[] { 1, 2 }.Select(n => ctx.Text("orders.count", ("n", n))));
        // the texts stay with the copies
        Assert.Equal("21 zakaz", ru.WithSettings(new object()).Text("orders.count", ("n", 21)));
    }

    [Fact]
    public void DeclaredTextsAreCollectedFromThePluginsAssembly()
    {
        var texts = DeclaredTexts.Collect(typeof(Hello.CountText).Assembly);
        Assert.Contains(new Text("notes.count", "{count, plural, one {# note} other {# notes}}"), texts);
        // and described with the locale's translation
        var d = JsonNode.Parse(Hello.HelloPlugin.Define().DescriptorJson())!;
        Assert.Equal("{count, plural, one {# note} other {# notes}}", d["ui"]!["texts"]!["en"]!["notes.count"]!.GetValue<string>());
        Assert.Equal("{count, plural, one {# nota} other {# notas}}", d["ui"]!["texts"]!["es"]!["notes.count"]!.GetValue<string>());
        // this assembly declares none
        Assert.Empty(DeclaredTexts.Collect(typeof(TextTests).Assembly));
    }

    private static List<(string Code, string Path, string Message)> Merge(JsonObject json, params Text[] declared)
    {
        var errors = new List<(string, string, string)>();
        DeclaredTexts.Merge(json, declared, (c, p, m) => errors.Add((c, p, m)));
        return errors;
    }

    [Fact]
    public void DeclaredTextsGoIntoTheEnglishCatalog()
    {
        // a plugin without a UI gets a document of its texts only
        var json = new JsonObject();
        Assert.Empty(Merge(json, new Text("a.c", "C"), new Text("a.b", "A {n}")));
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""{"en":{"a.b":"A {n}","a.c":"C"}}"""), json["ui"]!["texts"]), json.ToJsonString());
        Assert.NotNull(json["ui"]!["catalog"]);

        // next to a screen's texts; the same English twice is one text
        json = JsonNode.Parse("""{"ui":{"catalog":5,"texts":{"en":{"nav.all":"All"},"de":{"nav.all":"Alle"}}}}""")!.AsObject();
        Assert.Empty(Merge(json, new Text("a.b", "B"), new Text("a.b", "B"), new Text("nav.all", "All")));
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""{"de":{"nav.all":"Alle"},"en":{"a.b":"B","nav.all":"All"}}"""), json["ui"]!["texts"]), json.ToJsonString());
    }

    [Fact]
    public void AKeyWithTwoEnglishTextsIsAnError()
    {
        var e = Assert.Single(Merge(new JsonObject(), new Text("a.b", "B"), new Text("a.b", "Bee")));
        Assert.Equal(("E_I18N_DUPLICATE", "texts[a.b]"), (e.Code, e.Path));

        var json = JsonNode.Parse("""{"ui":{"catalog":5,"texts":{"en":{"nav.all":"All"}}}}""")!.AsObject();
        e = Assert.Single(Merge(json, new Text("nav.all", "Everything")));
        Assert.Equal("E_I18N_DUPLICATE", e.Code);
        Assert.Contains("a screen gives it", e.Message);
    }

    [Fact]
    public async Task ARequestCarriesTheWorkspacesLanguage()
    {
        var runtime = new Runtime(Hello.HelloPlugin.Define().Definition);
        async Task<string> Say(string locale, long count)
        {
            var r = new Request
            {
                Id = 7, Method = "POST", Path = "/hello.v1.Hello/CountText", Locale = locale,
                Body = Google.Protobuf.ByteString.CopyFromUtf8($$"""{"count":"{{count}}"}"""),
                Principal = new Principal { UserId = "u-1", Kind = Principal.Types.Kind.Person, Roles = { "workspace.member" } },
            };
            r.Headers.Add(new Header { Name = "content-type", Value = "application/json" });
            var resp = await runtime.Dispatch(r, new FakeSyscalls(_ => new SyscallResult { Error = "no platform" }), CancellationToken.None);
            Assert.Equal(200u, resp.Status);
            return JsonNode.Parse(resp.Body.ToStringUtf8())!["text"]!.GetValue<string>();
        }
        Assert.Equal("1 nota", await Say("es", 1));
        Assert.Equal("12.345 notas", await Say("es", 12345));
        Assert.Equal("2 notas", await Say("es-mx", 2));
        Assert.Equal("1 note", await Say("", 1));
        Assert.Equal("21 notes", await Say("ru", 21));
    }

    [Fact]
    public async Task AJobsRunCarriesTheWorkspacesLanguage()
    {
        var sent = Channel.CreateUnbounded<PluginMessage>();
        var pool = new Runtime(Orders().Definition).Pool(new FakeSyscalls(_ => new SyscallResult { Ok = new Empty() }), sent.Writer.TryWrite);
        pool.Start(new JobRun
        {
            RunId = "run-ru", Job = "say_count", Attempt = 1, MaxAttempts = 1, Payload = """{"n":"21"}""",
            ScheduledAtUnixMs = 1_800_000_000_000, TimeoutMs = 60_000, RequestId = 901, Locale = "ru",
        }, false);
        using var timeout = new CancellationTokenSource(TimeSpan.FromSeconds(10));
        while ((await sent.Reader.ReadAsync(timeout.Token)).JobDone is null) { }
        Assert.Contains(("ru", "21 zakaz"), SayCountJob.Seen);
    }
}
