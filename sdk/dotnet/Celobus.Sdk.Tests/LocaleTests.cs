// The translations of a plugin's texts (Locales.cs): locales/<tag>.yaml flattened into ui.texts[<tag>], from an
// embedded resource or a string, and the errors a plugin gets when it describes itself.
using System.Text.Json.Nodes;
using Celobus.Sdk.Ui;
using U = Celobus.Sdk.Ui.Ui;

namespace Celobus.Sdk.Tests;

public class LocaleTests
{
    private static PluginUi Screens() => new PluginUi()
        .Nav(Nav.Group(U.Text("nav.shop", "Shop")).Icon("shopping-bag"))
        .Nav(Nav.Group(U.Text("orders.title", "Orders")));

    private static Plugin Orders() => Plugin.Create("orders").Version("1.0.0").Ui(Screens());

    private static (JsonObject Json, IReadOnlyList<DescribeError> Errors) Describe(Plugin p) =>
        Descriptor.Build(p.Definition);

    private static List<(string Code, string Path)> Codes(IEnumerable<DescribeError> errors) =>
        [.. errors.Select(e => (e.Code, e.Path))];

    private static Dictionary<string, string> Flat(string yaml)
    {
        var (texts, errors) = Locales.Parse("pl", yaml);
        Assert.Empty(errors);
        return texts.ToDictionary(t => t.Key, t => t.Value.Text);
    }

    [Fact]
    public void NestedAndFlatKeysFlattenToDottedOnes()
    {
        var yaml = """
            # Polish
            entity:
              order:
                title: Zamówienie
                column:
                  status:
                    title: Stan
                    enum: { placed: Złożone, paid: Opłacone }
            "entity.order.column.status.enum.cancelled": Anulowane
            orders.shipped: "Zamówienie {number} wysłane"
            orders.count: "0"
            orders.empty:
            """;
        Assert.Equal(new Dictionary<string, string>
        {
            ["entity.order.title"] = "Zamówienie",
            ["entity.order.column.status.title"] = "Stan",
            ["entity.order.column.status.enum.placed"] = "Złożone",
            ["entity.order.column.status.enum.paid"] = "Opłacone",
            ["entity.order.column.status.enum.cancelled"] = "Anulowane",
            ["orders.shipped"] = "Zamówienie {number} wysłane",
            ["orders.count"] = "0",
        }, Flat(yaml));
        // an empty file, a file of comments, a file of keys not translated yet
        Assert.Empty(Flat(""));
        Assert.Empty(Flat("# later\n"));
        Assert.Empty(Flat("orders.title:\nnav.shop: ~\n"));
        // a block text keeps its lines; a plain text that looks like a word YAML 1.1 reads as a boolean is a text
        Assert.Equal(new Dictionary<string, string> { ["a"] = "one\ntwo\n", ["b"] = "yes", ["c"] = "1.2.3" },
            Flat("a: |\n  one\n  two\nb: yes\nc: 1.2.3\n"));
    }

    [Fact]
    public void AFileThatIsNotAMapOfStrings()
    {
        var (_, e) = Locales.Parse("es", "orders.title: Pedidos\norders.row_sub: {customer} · {items}\n");
        Assert.Equal("locales/es.yaml:2", Assert.Single(e).Path);
        Assert.StartsWith("not valid YAML: ", e[0].Message);
        Assert.DoesNotContain("(Line:", e[0].Message);

        (_, e) = Locales.Parse("es", "- a\n- b\n");
        Assert.Equal(("locales/es.yaml", "not a map of keys to texts: write `key: text` lines, e.g. `orders.title: Pedidos`"), Assert.Single(e));

        (_, e) = Locales.Parse("es", "orders:\n  title: Pedidos\n  count: 3\nnav.shop: true\norders.empty: [a]\nok: 1.5\nnull.tag: !!int \"7\"\n");
        Assert.Equal(["locales/es.yaml:3", "locales/es.yaml:4", "locales/es.yaml:5", "locales/es.yaml:6", "locales/es.yaml:7"],
            e.Select(x => x.Path));
        Assert.Equal("the text of orders.count is not a string: 3; quote it: `count.none: \"0\"`", e[0].Message);
        Assert.Equal("the text of orders.empty is not a string but a list; a text is one string", e[2].Message);

        // a key given twice in one map is not valid YAML
        (_, e) = Locales.Parse("es", "orders.title: Pedidos\norders.title: Otra\n");
        Assert.StartsWith("not valid YAML: ", Assert.Single(e).Message);
    }

    [Fact]
    public void AKeyBothNestedAndFlat()
    {
        var (texts, e) = Locales.Parse("es", "orders:\n  title: Pedidos\norders.title: Pedidos\n");
        Assert.Empty(texts);
        Assert.Equal(("locales/es.yaml:2", "orders.title is given twice: nested and as a flat dotted key; keep one of them"),
            Assert.Single(e));
    }

    [Fact]
    public void RegisteredLocales()
    {
        Assert.Null(Locales.CheckLocale("es", false));
        Assert.Null(Locales.CheckLocale("es-MX", false));
        Assert.Null(Locales.CheckLocale("zh-Hant", false));
        Assert.Null(Locales.CheckLocale("es-419", false));
        Assert.StartsWith("\"es-mx\" is not the canonical form of the tag: write es-MX", Locales.CheckLocale("es-mx", false));
        Assert.StartsWith("\"es_MX\" is not the canonical form of the tag", Locales.CheckLocale("es_MX", false));
        Assert.StartsWith("\"spanish\" is not a locale tag", Locales.CheckLocale("spanish", false));
        Assert.StartsWith("en is the default locale", Locales.CheckLocale("en", false));
        Assert.Equal("locale es is registered twice", Locales.CheckLocale("es", true));
        // en-GB is a translation like any other
        Assert.Null(Locales.CheckLocale("en-GB", false));
    }

    [Fact]
    public void AStringLocaleGoesIntoUiTexts()
    {
        var (j, errors) = Describe(Orders().Locale("es", "nav:\n  shop: Tienda\norders.title: Pedidos\n"));
        Assert.Empty(errors);
        Assert.True(JsonNode.DeepEquals(
            JsonNode.Parse("""{"en":{"nav.shop":"Shop","orders.title":"Orders"},"es":{"nav.shop":"Tienda","orders.title":"Pedidos"}}"""),
            j["ui"]!["texts"]));
    }

    [Fact]
    public void ALocaleWithNothingTranslatedGetsAnEmptyCatalog()
    {
        var (j, errors) = Describe(Orders().Locale("fr", "nav.shop:\n").Locale("es", "# later\n"));
        Assert.Empty(errors);
        Assert.True(JsonNode.DeepEquals(
            JsonNode.Parse("""{"en":{"nav.shop":"Shop","orders.title":"Orders"},"es":{},"fr":{}}"""),
            j["ui"]!["texts"]));
        // a plugin with no English texts has nothing to translate: no catalogs
        var (plain, _) = Describe(Plugin.Create("plain").Version("1.0.0").Locale("fr", ""));
        Assert.Null(plain["ui"]);
    }

    [Fact]
    public void TheFileAndTheTextsInCodeMerge()
    {
        // locales and keys stay sorted whatever the order they come in
        var p = Plugin.Create("orders").Version("1.0.0")
            .Ui(Screens().Text("es", "nav.shop", "Tienda").Text("de", "nav.shop", "Laden"))
            .Locale("es", "orders.title: Pedidos\n")
            .Locale("da", "nav.shop: Butik\n");
        var (j, errors) = Describe(p);
        Assert.Empty(errors);
        Assert.Equal("""{"da":{"nav.shop":"Butik"},"de":{"nav.shop":"Laden"},"en":{"nav.shop":"Shop","orders.title":"Orders"},"es":{"nav.shop":"Tienda","orders.title":"Pedidos"}}""",
            j["ui"]!["texts"]!.ToJsonString());
        Assert.Equal("texts", j["ui"]!.AsObject().Last().Key);
    }

    [Fact]
    public void AKeyBothInCodeAndInTheFile()
    {
        var p = Plugin.Create("orders").Version("1.0.0")
            .Ui(Screens().Text("es", "nav.shop", "Tienda"))
            .Locale("es", "orders.title: Pedidos\nnav.shop: Tienda\n");
        var e = Assert.Single(Describe(p).Errors);
        Assert.Equal(("E_I18N_DUPLICATE", "locales/es.yaml:2"), (e.Code, e.Path));
        Assert.Equal("nav.shop of es is given both in code (PluginUi.Text) and in the file; keep one: drop nav.shop from "
            + "the es texts in code, or from the file", e.Message);
    }

    [Fact]
    public void ErrorsAtDescribe()
    {
        var p = Orders()
            .Locale("en", "nav.shop: Shop\n")
            .Locale("es-mx", "nav.shop: Tienda\n")
            .Locale("es", "nav.shop: Tienda\n")
            .Locale("es", "nav.shop: Tienda\n")
            .Locale("fr", "nav: { shop: 3 }\n")
            .Locale("it");
        var errors = Describe(p).Errors;
        Assert.Equal([
            ("E_I18N_LOCALE", "locales[en]"),
            ("E_I18N_LOCALE", "locales[es-mx]"),
            ("E_I18N_LOCALE", "locales[es]"),
            ("E_I18N_YAML", "locales/fr.yaml:1"),
            ("E_I18N_LOCALE", "locales[it]"),
        ], Codes(errors));
        // a file that is not embedded names the file and the line that embeds it
        Assert.Equal("locales/it.yaml is not embedded in the assembly Celobus.Sdk.Tests: put the file next to the project "
            + "file and embed it with <EmbeddedResource Include=\"locales/*.yaml\" /> in the project", errors[^1].Message);
    }

    [Fact]
    public void AnEmbeddedFile()
    {
        // locales/de.yaml of this project, embedded by the line in its project file
        var (j, errors) = Describe(Orders().Locale("de"));
        Assert.Empty(errors);
        Assert.Equal("""{"nav.shop":"Laden","orders.title":"Bestellungen"}""", j["ui"]!["texts"]!["de"]!.ToJsonString());
    }

    [Fact]
    public void TheResourceOfALocale()
    {
        // the package's name first, then the one a project's own line gives
        Assert.Equal("locales/es.yaml", Locales.ResourceName("es", ["Orders.locales.es.yaml", "locales/es.yaml"]));
        Assert.Equal("Orders.locales.es.yaml", Locales.ResourceName("es", ["Orders.locales.es.yaml", "Orders.locales.es-MX.yaml"]));
        Assert.Equal("Orders.locales.es-MX.yaml", Locales.ResourceName("es-MX", ["Orders.locales.es.yaml", "Orders.locales.es-MX.yaml"]));
        Assert.Null(Locales.ResourceName("es", ["Orders.locales.des.yaml", "Orders.Resources.resources"]));
    }

    [Fact]
    public void LocalesWithoutScreens()
    {
        // a plugin with no UI gets a document of the catalog revision and the texts (the check tells keys with no English)
        var (j, errors) = Describe(Plugin.Create("orders").Version("1.0.0").Locale("es", "orders.title: Pedidos\n"));
        Assert.Empty(errors);
        Assert.Equal("""{"catalog":5,"texts":{"es":{"orders.title":"Pedidos"}}}""", j["ui"]!.ToJsonString());
        // an empty file adds nothing
        Assert.False(Describe(Plugin.Create("orders").Version("1.0.0").Locale("es", "# later\n")).Json.ContainsKey("ui"));
    }
}
