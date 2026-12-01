// The translations of a plugin's texts: `locales/<tag>.yaml`, registered with `.Locale("es")` and read when the plugin
// describes itself into the UI document's `ui.texts[<tag>]`. English is the text next to each key in code
// (`Ui.Text(key, "English")`).
//
//   Plugin.Create("orders").Title("Orders").Ui(OrdersUi.Build()).Locale("es");   // the embedded locales/es.yaml
//
// A file is a YAML mapping of keys to texts. Nested mappings flatten to dotted keys and flat dotted keys are allowed
// too, mixed in one file: `orders: { title: Pedidos }` and `orders.title: Pedidos` are the same key. A key with no
// value (`orders.title:`) is not translated yet: the screens show its English. Errors (at describe):
// `E_I18N_LOCALE` at `locales[<tag>]` (a tag that is not canonical, `en`, a locale registered twice, a file not
// embedded); `E_I18N_YAML` (not YAML, not a map of strings, a key given both nested and flat) and `E_I18N_DUPLICATE`
// (a key also given with `PluginUi.Text(locale, ..)`) at `locales/<tag>.yaml:<line>` where the line is known.
using System.Reflection;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using YamlDotNet.Core;
using YamlDotNet.RepresentationModel;

namespace Celobus.Sdk;

/// <summary>
/// A registered locale: its tag, and its file's text (<c>.Locale(tag, yaml)</c>) or the assembly that embeds
/// <c>locales/&lt;tag&gt;.yaml</c> (<c>.Locale(tag)</c>).
/// </summary>
internal sealed record LocaleSource(string Tag, string? Yaml, Assembly? Assembly);

internal static partial class Locales
{
    /// <summary>The default locale: the texts in code.</summary>
    public const string DefaultLocale = "en";

    /// <summary>The project file's line that embeds the translations (the Celobus.Sdk package embeds them itself).</summary>
    public const string EmbedLine = "<EmbeddedResource Include=\"locales/*.yaml\" />";

    /// <summary>Where a locale's file is, by convention: <c>locales/es.yaml</c>.</summary>
    public static string FileOf(string tag) => $"locales/{tag}.yaml";

    /// <summary>
    /// Reads the registered locales into <c>ui.texts</c> of <paramref name="json"/> (a document of the catalog
    /// revision and the texts only when the plugin declares no UI). Keys and locales stay sorted.
    /// </summary>
    public static void Merge(PluginDefinition p, JsonObject json, Action<string, string, string> error)
    {
        if (p.Locales.Count == 0) return;
        var read = new List<(string Tag, string File, SortedDictionary<string, (string Text, int Line)> Texts)>();
        var seen = new HashSet<string>(StringComparer.Ordinal);
        foreach (var source in p.Locales)
        {
            var problem = CheckLocale(source.Tag, !seen.Add(source.Tag));
            if (problem is not null)
            {
                error("E_I18N_LOCALE", $"locales[{source.Tag}]", problem);
                continue;
            }
            var yaml = source.Yaml ?? Embedded(source.Tag, source.Assembly, error);
            if (yaml is null) continue;
            var (texts, errors) = Parse(source.Tag, yaml);
            foreach (var (path, message) in errors) error("E_I18N_YAML", path, message);
            if (errors.Count == 0) read.Add((source.Tag, FileOf(source.Tag), texts));
        }
        if (read.Count == 0) return;

        var ui = json["ui"] as JsonObject;
        var catalogs = new SortedDictionary<string, SortedDictionary<string, string>>(StringComparer.Ordinal);
        if (ui?["texts"] is JsonObject existing)
            foreach (var (tag, catalog) in existing)
                catalogs[tag] = new(catalog!.AsObject().ToDictionary(t => t.Key, t => t.Value!.GetValue<string>()), StringComparer.Ordinal);

        var added = false;
        foreach (var (tag, file, texts) in read)
        {
            if (texts.Count == 0)
            {
                // a registered locale gets its catalog even while nothing is translated ({}), so its coverage shows;
                // a plugin with no English texts has nothing to translate
                if (catalogs.ContainsKey(DefaultLocale) && catalogs.TryAdd(tag, new(StringComparer.Ordinal))) added = true;
                continue;
            }
            if (!catalogs.TryGetValue(tag, out var catalog)) catalogs[tag] = catalog = new(StringComparer.Ordinal);
            foreach (var (key, (text, line)) in texts)
            {
                if (!catalog.TryAdd(key, text))
                    error("E_I18N_DUPLICATE", At(file, line),
                        $"{key} of {tag} is given both in code (PluginUi.Text) and in the file; keep one: drop {key} "
                        + $"from the {tag} texts in code, or from the file");
                else added = true;
            }
        }
        if (!added) return;

        if (ui is null) json["ui"] = ui = new Ui.PluginUi().Build();
        var t = new JsonObject();
        foreach (var (tag, catalog) in catalogs)
        {
            var c = new JsonObject();
            foreach (var (key, text) in catalog) c[key] = text;
            t[tag] = c;
        }
        ui["texts"] = t;
    }

    /// <summary>The problem of a registered tag: one that is not canonical, <c>en</c>, or one registered twice.</summary>
    public static string? CheckLocale(string tag, bool registeredBefore)
    {
        if (registeredBefore) return $"locale {tag} is registered twice";
        var canonical = CanonicalTag(tag);
        if (canonical is null)
            return $"\"{tag}\" is not a locale tag: name a locale by its language (es) or language and region (es-MX)";
        if (canonical != tag)
            return $"\"{tag}\" is not the canonical form of the tag: write {canonical} (and name the file {FileOf(canonical)})";
        if (canonical == DefaultLocale)
            return "en is the default locale: its texts are the ones in code; remove the en registration and "
                + "locales/en.yaml, and change an English text where it is declared";
        return null;
    }

    /// <summary>
    /// A language tag in its canonical form (<c>es-mx</c> → <c>es-MX</c>, <c>zh_hant</c> → <c>zh-Hant</c>): a
    /// language of 2–3 letters, then an optional script of 4 letters and an optional region of 2 letters or 3 digits;
    /// <c>null</c> when it is not one.
    /// </summary>
    public static string? CanonicalTag(string tag)
    {
        var parts = tag.Split('-', '_');
        var lang = parts[0];
        if (lang.Length is < 2 or > 3 || !lang.All(char.IsAsciiLetter)) return null;
        var out_ = lang.ToLowerInvariant();
        bool script = false, region = false;
        foreach (var p in parts.Skip(1))
        {
            if (!script && !region && p.Length == 4 && p.All(char.IsAsciiLetter))
            {
                script = true;
                out_ += "-" + char.ToUpperInvariant(p[0]) + p[1..].ToLowerInvariant();
            }
            else if (!region && ((p.Length == 2 && p.All(char.IsAsciiLetter)) || (p.Length == 3 && p.All(char.IsAsciiDigit))))
            {
                region = true;
                out_ += "-" + p.ToUpperInvariant();
            }
            else return null;
        }
        return out_;
    }

    /// <summary>
    /// The text of <c>locales/&lt;tag&gt;.yaml</c> embedded in <paramref name="assembly"/>: the resource named
    /// <c>locales/&lt;tag&gt;.yaml</c> (as the Celobus.Sdk package names it), else the one whose name ends with
    /// <c>.locales.&lt;tag&gt;.yaml</c> (<see cref="EmbedLine"/> in the project file names it
    /// <c>&lt;RootNamespace&gt;.locales.&lt;tag&gt;.yaml</c>). <c>null</c>, with an error, when there is none.
    /// </summary>
    private static string? Embedded(string tag, Assembly? assembly, Action<string, string, string> error)
    {
        var file = FileOf(tag);
        var name = assembly is null ? null : ResourceName(tag, assembly.GetManifestResourceNames());
        if (name is null)
        {
            error("E_I18N_LOCALE", $"locales[{tag}]",
                $"{file} is not embedded in the assembly {assembly?.GetName().Name ?? "of the plugin"}: put the file "
                + $"next to the project file and embed it with {EmbedLine} in the project");
            return null;
        }
        using var stream = assembly!.GetManifestResourceStream(name)!;
        using var reader = new StreamReader(stream);
        return reader.ReadToEnd();
    }

    /// <summary>The resource of a locale among an assembly's: see <see cref="Embedded"/>.</summary>
    internal static string? ResourceName(string tag, IEnumerable<string> names)
    {
        var all = names.ToList();
        var exact = FileOf(tag);
        if (all.Contains(exact, StringComparer.Ordinal)) return exact;
        var suffix = $".locales.{tag}.yaml";
        return all.Where(n => n.EndsWith(suffix, StringComparison.Ordinal)).OrderBy(n => n.Length).FirstOrDefault();
    }

    /// <summary>
    /// A locale's file read into a flat map of keys to texts, each with its line (keys without a value left out), and
    /// its problems as (path, message), each at <c>locales/&lt;tag&gt;.yaml:&lt;line&gt;</c> where the line is known.
    /// </summary>
    public static (SortedDictionary<string, (string Text, int Line)> Texts, List<(string Path, string Message)> Errors) Parse(string tag, string yaml)
    {
        var file = FileOf(tag);
        var texts = new SortedDictionary<string, (string Text, int Line)>(StringComparer.Ordinal);
        var errors = new List<(int Line, string Path, string Message)>();
        var stream = new YamlStream();
        try
        {
            stream.Load(new StringReader(yaml));
        }
        catch (YamlException e)
        {
            var reason = MarkPrefix().Replace(e.Message, "");
            return (texts, [(At(file, (int)e.Start.Line), $"not valid YAML: {reason}; quote a text that starts with `{{` or holds `: ` or ` #`")]);
        }
        catch (ArgumentException e)
        {
            return (texts, [(file, $"not valid YAML: {e.Message}")]);
        }
        if (stream.Documents.Count == 0) return (texts, []); // an empty file, a file of comments
        if (stream.Documents.Count > 1) return (texts, [(file, "not one YAML document but several")]);
        var root = stream.Documents[0].RootNode;
        if (root is YamlScalarNode s0 && IsNull(s0)) return (texts, []);
        if (root is not YamlMappingNode map)
            return (texts, [(file, "not a map of keys to texts: write `key: text` lines, e.g. `orders.title: Pedidos`")]);

        // a key as the file spelt it (nested or flat) and its line, to tell one given both ways
        var spelt = new Dictionary<string, int>(StringComparer.Ordinal);
        void Walk(string prefix, YamlMappingNode node)
        {
            foreach (var (k, v) in node.Children)
            {
                if (k is not YamlScalarNode ks || IsNull(ks))
                {
                    var line = (int)k.Start.Line;
                    errors.Add((line, At(file, line), $"a key under \"{prefix}\" is not a string"));
                    continue;
                }
                var key = prefix.Length == 0 ? ks.Value! : $"{prefix}.{ks.Value}";
                var at = (int)k.Start.Line;
                switch (v)
                {
                    case YamlMappingNode m:
                        Walk(key, m);
                        break;
                    case YamlScalarNode sv when IsNull(sv):
                        break; // not translated yet
                    case YamlScalarNode sv when IsString(sv):
                        if (spelt.TryGetValue(key, out var first))
                        {
                            var line = Math.Min(first, at);
                            errors.Add((line, At(file, line), $"{key} is given twice: nested and as a flat dotted key; keep one of them"));
                            continue;
                        }
                        spelt[key] = at;
                        texts[key] = (sv.Value!, at);
                        break;
                    case YamlScalarNode sv:
                        errors.Add((at, At(file, at), $"the text of {key} is not a string: {sv.Value}; quote it: `count.none: \"0\"`"));
                        break;
                    default:
                        errors.Add((at, At(file, at), $"the text of {key} is not a string but a list; a text is one string"));
                        break;
                }
            }
        }
        Walk("", map);
        if (errors.Count > 0) texts.Clear();
        return (texts, [.. errors.OrderBy(e => e.Line).Select(e => (e.Path, e.Message))]);
    }

    private static string At(string file, int line) => line > 0 ? $"{file}:{line}" : file;

    private const string StrTag = "tag:yaml.org,2002:str";
    private const string NullTag = "tag:yaml.org,2002:null";

    /// <summary>A scalar YAML reads as null: <c>key:</c>, <c>~</c>, <c>null</c> unquoted.</summary>
    private static bool IsNull(YamlScalarNode s) =>
        (!s.Tag.IsEmpty && s.Tag.Value == NullTag)
        || (s.Tag.IsEmpty && s.Style == ScalarStyle.Plain && s.Value is "" or "~" or "null" or "Null" or "NULL");

    /// <summary>
    /// A scalar YAML reads as a string: quoted, a block, tagged <c>!!str</c>, or plain and none of null, a boolean or
    /// a number (YAML 1.2's core schema), so <c>count: 0</c> and <c>ok: true</c> are not texts.
    /// </summary>
    private static bool IsString(YamlScalarNode s) =>
        (!s.Tag.IsEmpty && s.Tag.Value == StrTag)
        || (s.Tag.IsEmpty && (s.Style != ScalarStyle.Plain || !(IsNull(s) || NotText().IsMatch(s.Value ?? ""))));

    [GeneratedRegex(@"^(true|True|TRUE|false|False|FALSE|[-+]?[0-9]+|0o[0-7]+|0x[0-9a-fA-F]+|[-+]?(\.[0-9]+|[0-9]+(\.[0-9]*)?)([eE][-+]?[0-9]+)?|[-+]?\.(inf|Inf|INF)|\.(nan|NaN|NAN))$")]
    private static partial Regex NotText();

    /// <summary>Where a YAML error is, in front of its message: <c>(Line: 2, Col: 17, Idx: 38) - (Line: …): </c>.</summary>
    [GeneratedRegex(@"^\(Line: [^)]*\) - \(Line: [^)]*\): ")]
    private static partial Regex MarkPrefix();
}
