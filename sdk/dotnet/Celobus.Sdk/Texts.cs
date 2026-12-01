// Texts a plugin's code builds: card subtitles, captions, notices, notification titles, errors a person reads. Each is
// declared once with its key and its English text, as a static field of the plugin's assembly:
//
//   public static class Texts
//   {
//       public static readonly Text OrdersCount = new("orders.count", "{n, plural, one {# order} other {# orders}}");
//   }
//   ...
//   return new CaptionReply(ctx.Text(Texts.OrdersCount, ("n", count)));
//
// Every static field of type Text in the plugin's assembly goes into the descriptor's `ui.texts.en` when the plugin
// describes itself (no list to keep), so `celobus plugin i18n` counts it and its translation in `locales/<tag>.yaml` is
// checked like a screen's. At run time `ctx.Text` gives it in the workspace's language (`ctx.Locale`), with the
// client's rules: the catalog of the exact tag, then of its language, then English, then the key itself; plural forms
// by the rules of the language the template is written in; numbers in the workspace's format. A template outside the
// subset the screens draw (`celobus plugin check`: `E_UI_TEXT_TEMPLATE`) falls back to the English one, then to the
// template as it is: building a text never fails.
using System.Globalization;
using System.Numerics;
using System.Reflection;
using System.Text;
using System.Text.Json.Nodes;

namespace Celobus.Sdk;

/// <summary>
/// A text the plugin's code builds: its key and its English template (ICU subset: <c>{name}</c>, <c>{n, number}</c>,
/// <c>{n, plural, =0 {..} one {..} other {..}}</c> with <c>#</c>, <c>{v, select, a {..} other {..}}</c>). Declare it as a
/// static field of the plugin's assembly (<c>public static readonly Text OrdersCount = new("orders.count", "…");</c>):
/// the SDK finds it there, so its English goes into the descriptor. Use it with <see cref="Ctx.Text(Text, ValueTuple{string, object}[])"/>,
/// or on a screen where a catalog text goes. A key declared twice with another English text, or given another one by a
/// screen, is a definition error (<c>E_I18N_DUPLICATE</c>).
/// </summary>
public sealed record Text(string Key, string En)
{
    /// <summary>The text on a screen: its key, its English in the catalog.</summary>
    public static implicit operator Ui.Txt(Text text) => Ui.Txt.Catalog(text.Key, text.En);
}

/// <summary>The plugin's text catalogs as its descriptor carries them (<c>ui.texts</c>): locale → key → template.</summary>
internal sealed class TextCatalogs
{
    private readonly Dictionary<string, Dictionary<string, string>> _catalogs;

    public static readonly TextCatalogs Empty = new([]);

    internal TextCatalogs(Dictionary<string, Dictionary<string, string>> catalogs) { _catalogs = catalogs; }

    /// <summary>The catalogs of a descriptor's <c>ui</c> document (none: no texts).</summary>
    public static TextCatalogs FromUi(JsonNode? ui)
    {
        if (ui?["texts"] is not JsonObject texts) return Empty;
        var catalogs = new Dictionary<string, Dictionary<string, string>>(StringComparer.Ordinal);
        foreach (var (tag, catalog) in texts)
        {
            if (catalog is not JsonObject c) continue;
            var m = new Dictionary<string, string>(StringComparer.Ordinal);
            foreach (var (key, t) in c)
                if (t is JsonValue v && v.TryGetValue<string>(out var s)) m[key] = s;
            catalogs[tag] = m;
        }
        return new TextCatalogs(catalogs);
    }

    private string? Get(string tag, string key) =>
        _catalogs.TryGetValue(tag, out var c) && c.TryGetValue(key, out var t) ? t : null;

    /// <summary>
    /// The text of <paramref name="key"/> in <paramref name="locale"/> (canonical; empty is English): the template of
    /// the exact tag, of its language, of English (<paramref name="en"/> when the catalogs have none), else the key;
    /// drawn with <paramref name="args"/>, falling back to the English template and then to the template as it is.
    /// </summary>
    public string Render(string locale, string key, string? en, IReadOnlyList<(string Name, object? Value)> args)
    {
        if (locale.Length == 0) locale = "en";
        var dash = locale.IndexOf('-');
        var lang = dash < 0 ? locale : locale[..dash];
        var english = Get("en", key) ?? en;
        (string Template, string Tag)? found =
            Get(locale, key) is { } a ? (a, locale)
            : Get(lang, key) is { } b ? (b, lang)
            : english is { } c ? (c, "en")
            : null;
        if (found is not { } f) return key;
        var candidates = new List<(string Template, string Tag)> { f };
        if (f.Tag != "en" && english is not null) candidates.Add((english, "en"));
        var values = args.Select(x => (x.Name, TextValues.Of(x.Value))).ToList();
        foreach (var (template, tag) in candidates)
        {
            var parts = TextTemplate.Parse(template);
            if (parts is null) continue;
            var sb = new StringBuilder();
            TextTemplate.Draw(parts, values, tag, locale, null, sb);
            return sb.ToString();
        }
        return f.Template;
    }
}

/// <summary>The texts declared in a plugin's assembly, and their place in the descriptor.</summary>
internal static class DeclaredTexts
{
    /// <summary>
    /// Every static field of type <see cref="Text"/> in <paramref name="assembly"/> (any visibility, nested types too;
    /// a type that does not load, or whose fields cannot be read, is skipped), in the order of their keys.
    /// </summary>
    public static List<Text> Collect(Assembly? assembly)
    {
        var found = new List<Text>();
        if (assembly is null) return found;
        Type?[] types;
        try { types = assembly.GetTypes(); }
        catch (ReflectionTypeLoadException e) { types = e.Types; }
        foreach (var t in types)
        {
            if (t is null || t.ContainsGenericParameters) continue;
            FieldInfo[] fields;
            try { fields = t.GetFields(BindingFlags.Static | BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.DeclaredOnly); }
            catch (Exception) { continue; }
            foreach (var f in fields)
            {
                if (f.FieldType != typeof(Text)) continue;
                try
                {
                    if (f.GetValue(null) is Text text) found.Add(text);
                }
                catch (Exception) { /* a type that cannot initialize: none of its texts */ }
            }
        }
        return [.. found.OrderBy(x => x.Key, StringComparer.Ordinal).ThenBy(x => x.En, StringComparer.Ordinal)];
    }

    /// <summary>The texts the plugin's assembly declares (the assembly that called <c>Plugin.Create</c>).</summary>
    public static List<Text> Of(PluginDefinition p) => Collect(p.Assembly);

    /// <summary>
    /// The declared texts merged into <c>ui.texts.en</c> of <paramref name="json"/> (a document of the catalog revision
    /// and its texts only when the plugin declares no UI). A key given another English text by another declaration or by
    /// a screen is <c>E_I18N_DUPLICATE</c> at <c>texts[&lt;key&gt;]</c>.
    /// </summary>
    public static void Merge(JsonObject json, IReadOnlyList<Text> declared, Action<string, string, string> error)
    {
        if (declared.Count == 0) return;
        var mine = new SortedDictionary<string, string>(StringComparer.Ordinal);
        foreach (var t in declared)
        {
            if (mine.TryGetValue(t.Key, out var other))
            {
                if (other != t.En)
                    error("E_I18N_DUPLICATE", $"texts[{t.Key}]",
                        $"{t.Key} is declared twice with different English texts: {Quote(other)} and {Quote(t.En)} (keep one declaration)");
                continue;
            }
            mine[t.Key] = t.En;
        }
        if (json["ui"] is not JsonObject ui) json["ui"] = ui = new Ui.PluginUi().Build();
        if (ui["texts"] is not JsonObject texts) ui["texts"] = texts = new JsonObject();
        var en = new SortedDictionary<string, string>(StringComparer.Ordinal);
        if (texts["en"] is JsonObject existing)
            foreach (var (k, v) in existing)
                if (v is JsonValue jv && jv.TryGetValue<string>(out var s)) en[k] = s;
        foreach (var (key, text) in mine)
        {
            if (en.TryGetValue(key, out var screen))
            {
                if (screen != text)
                    error("E_I18N_DUPLICATE", $"texts[{key}]",
                        $"{key} is declared with the English text {Quote(text)}, and a screen gives it {Quote(screen)} (use one key per text, or the declared text on the screen)");
                continue;
            }
            en[key] = text;
        }
        var cat = new JsonObject();
        foreach (var (k, v) in en) cat[k] = v;
        // the locales in the order of their tags, `en` among them
        var all = new SortedDictionary<string, JsonNode?>(StringComparer.Ordinal);
        foreach (var (tag, c) in texts) if (tag != "en") all[tag] = c?.DeepClone();
        all["en"] = cat;
        var rebuilt = new JsonObject();
        foreach (var (tag, c) in all) rebuilt[tag] = c;
        ui["texts"] = rebuilt;
    }

    private static string Quote(string s) => "\"" + s.Replace("\\", "\\\\").Replace("\"", "\\\"") + "\"";
}

/// <summary>A value of a text's argument as the template draws it.</summary>
internal abstract record TextValue
{
    public sealed record Int(BigInteger Value) : TextValue;
    public sealed record Float(double Value) : TextValue;
    public sealed record Str(string Value) : TextValue;
    public sealed record Absent : TextValue
    {
        public static readonly Absent Instance = new();
    }
}

internal static class TextValues
{
    /// <summary>
    /// A .NET value as an argument: a number (drawn in the workspace's format, and what <c>plural</c> counts), a
    /// string (drawn as written), <c>true</c>/<c>false</c>, a decimal as written (as a screen gets it), null absent.
    /// </summary>
    public static TextValue Of(object? v) => v switch
    {
        null => TextValue.Absent.Instance,
        TextValue t => t,
        string s => new TextValue.Str(s),
        bool b => new TextValue.Str(b ? "true" : "false"),
        sbyte x => new TextValue.Int(x),
        byte x => new TextValue.Int(x),
        short x => new TextValue.Int(x),
        ushort x => new TextValue.Int(x),
        int x => new TextValue.Int(x),
        uint x => new TextValue.Int(x),
        long x => new TextValue.Int(x),
        ulong x => new TextValue.Int(x),
        nint x => new TextValue.Int(x),
        nuint x => new TextValue.Int(x),
        Int128 x => new TextValue.Int((BigInteger)x),
        UInt128 x => new TextValue.Int((BigInteger)x),
        BigInteger x => new TextValue.Int(x),
        // the float's shortest decimal, not its binary expansion (0.1f is 0.1)
        float x => new TextValue.Float(double.Parse(x.ToString("R", CultureInfo.InvariantCulture), CultureInfo.InvariantCulture)),
        double x => new TextValue.Float(x),
        decimal x => new TextValue.Str(x.ToString(CultureInfo.InvariantCulture)),
        char c => new TextValue.Str(c.ToString()),
        IFormattable f => new TextValue.Str(f.ToString(null, CultureInfo.InvariantCulture)),
        _ => new TextValue.Str(v.ToString() ?? ""),
    };
}

/// <summary>
/// The subset of ICU MessageFormat the screens draw (the descriptor's <c>E_UI_TEXT_TEMPLATE</c> reads the same grammar):
/// <c>{name}</c>, <c>{name, number}</c>, <c>{name, plural, =N|zero|one|two|few|many|other {..}}</c> with <c>#</c>,
/// <c>{name, select, word|other {..}}</c>; <c>other</c> required, each option once; apostrophes are plain text.
/// </summary>
internal static class TextTemplate
{
    internal abstract record Part;
    internal sealed record Lit(string Text) : Part;
    internal sealed record Hash : Part;
    internal sealed record ValuePart(string Name) : Part;
    internal sealed record NumberPart(string Name) : Part;
    internal sealed record PluralPart(string Name, List<(string Sel, List<Part> Body)> Options) : Part;
    internal sealed record SelectPart(string Name, List<(string Sel, List<Part> Body)> Options) : Part;

    private static readonly string[] PluralForms = ["zero", "one", "two", "few", "many", "other"];

    private static bool NameOk(string n) => n.Length > 0 && n.All(c => !char.IsWhiteSpace(c) && c is not ('{' or '}' or ',' or '#'));

    private static bool ExactOk(string sel)
    {
        if (!sel.StartsWith('=')) return false;
        var n = sel[1..];
        if (n.StartsWith('-')) n = n[1..];
        var dot = n.IndexOf('.');
        var (i, f) = dot < 0 ? (n, "0") : (n[..dot], n[(dot + 1)..]);
        return i.Length > 0 && f.Length > 0 && i.All(char.IsAsciiDigit) && f.All(char.IsAsciiDigit);
    }

    private sealed class Fail : Exception;

    /// <summary>The parts of a template; null when it is outside the subset.</summary>
    public static List<Part>? Parse(string template)
    {
        var r = new Reader(template);
        try
        {
            var parts = r.Message(false);
            return r.I < r.S.Length ? null : parts;
        }
        catch (Fail) { return null; }
    }

    private sealed class Reader(string s)
    {
        public readonly string S = s;
        public int I;

        public List<Part> Message(bool nested)
        {
            var out_ = new List<Part>();
            var text = new StringBuilder();
            while (I < S.Length)
            {
                var ch = S[I];
                if (ch == '}')
                {
                    if (!nested) throw new Fail();
                    break;
                }
                if (ch == '{')
                {
                    if (text.Length > 0) { out_.Add(new Lit(text.ToString())); text.Clear(); }
                    out_.Add(Arg());
                }
                else if (ch == '#' && nested)
                {
                    if (text.Length > 0) { out_.Add(new Lit(text.ToString())); text.Clear(); }
                    out_.Add(new Hash());
                    I++;
                }
                else
                {
                    text.Append(ch);
                    I++;
                }
            }
            if (text.Length > 0) out_.Add(new Lit(text.ToString()));
            return out_;
        }

        private string Until(string stops)
        {
            var from = I;
            while (I < S.Length && !stops.Contains(S[I])) I++;
            if (I >= S.Length) throw new Fail();
            return S[from..I];
        }

        private Part Arg()
        {
            I++;
            var name = Until(",}").Trim();
            if (!NameOk(name)) throw new Fail();
            if (S[I] == '}')
            {
                I++;
                return new ValuePart(name);
            }
            I++;
            var kind = Until(",}").Trim();
            if (kind == "number")
            {
                if (S[I] != '}') throw new Fail();
                I++;
                return new NumberPart(name);
            }
            if ((kind != "plural" && kind != "select") || S[I] != ',') throw new Fail();
            I++;
            var options = new List<(string, List<Part>)>();
            for (; ; )
            {
                while (I < S.Length && char.IsWhiteSpace(S[I])) I++;
                if (I >= S.Length) throw new Fail();
                if (S[I] == '}') break;
                var sel = Until("{}").Trim();
                if (S[I] != '{') throw new Fail();
                var ok = kind == "plural" ? PluralForms.Contains(sel) || ExactOk(sel) : NameOk(sel);
                if (!ok || options.Any(o => o.Item1 == sel)) throw new Fail();
                I++;
                var body = Message(true);
                if (I >= S.Length || S[I] != '}') throw new Fail();
                I++;
                options.Add((sel, body));
            }
            if (!options.Any(o => o.Item1 == "other")) throw new Fail();
            I++;
            return kind == "plural" ? new PluralPart(name, options) : new SelectPart(name, options);
        }
    }

    // ------------------------------------------------------------------------------------------------- drawing

    private static TextValue ArgOf(IReadOnlyList<(string Name, TextValue Value)> args, string name)
    {
        for (var i = args.Count - 1; i >= 0; i--)
            if (args[i].Name == name) return args[i].Value;
        return TextValue.Absent.Instance;
    }

    /// <summary>The number a value stands for: a number, or a string that reads as a finite one.</summary>
    private static TextValue? AsNumber(TextValue v) => v switch
    {
        TextValue.Int i => i,
        TextValue.Float f when double.IsFinite(f.Value) => f,
        TextValue.Str s when s.Value.Trim().Length > 0
            && double.TryParse(s.Value.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out var d)
            && double.IsFinite(d) => new TextValue.Float(d),
        _ => null,
    };

    /// <summary>A value as written: a string as it is, a number as its digits, nothing empty.</summary>
    private static string AsWritten(TextValue v) => v switch
    {
        TextValue.Int i => i.Value.ToString(CultureInfo.InvariantCulture),
        TextValue.Float f => TextNumbers.Shortest(f.Value),
        TextValue.Str s => s.Value,
        _ => "",
    };

    private static double AsDouble(TextValue n) => n switch
    {
        TextValue.Int i => (double)i.Value,
        TextValue.Float f => f.Value,
        _ => 0,
    };

    public static void Draw(List<Part> parts, IReadOnlyList<(string Name, TextValue Value)> args, string pluralTag,
        string locale, TextValue? count, StringBuilder out_)
    {
        foreach (var p in parts)
        {
            switch (p)
            {
                case Lit l:
                    out_.Append(l.Text);
                    break;
                case Hash:
                    out_.Append(count is null ? "#" : TextNumbers.Format(count, locale));
                    break;
                case ValuePart v:
                {
                    var a = ArgOf(args, v.Name);
                    out_.Append(a is TextValue.Int or TextValue.Float ? TextNumbers.Format(a, locale) : AsWritten(a));
                    break;
                }
                case NumberPart n:
                {
                    var a = ArgOf(args, n.Name);
                    out_.Append(AsNumber(a) is { } num ? TextNumbers.Format(num, locale) : AsWritten(a));
                    break;
                }
                case PluralPart pl:
                {
                    var n = AsNumber(ArgOf(args, pl.Name)) ?? new TextValue.Int(0);
                    var d = AsDouble(n);
                    var exact = pl.Options.FirstOrDefault(o => o.Sel.StartsWith('=')
                        && double.TryParse(o.Sel[1..], NumberStyles.Float, CultureInfo.InvariantCulture, out var x) && x == d);
                    var category = TextNumbers.PluralCategory(n, pluralTag);
                    var pick = exact.Body ?? pl.Options.FirstOrDefault(o => o.Sel == category).Body
                        ?? pl.Options.FirstOrDefault(o => o.Sel == "other").Body;
                    if (pick is not null) Draw(pick, args, pluralTag, locale, n, out_);
                    break;
                }
                case SelectPart sel:
                {
                    var v = AsWritten(ArgOf(args, sel.Name));
                    var pick = sel.Options.FirstOrDefault(o => o.Sel == v).Body
                        ?? sel.Options.FirstOrDefault(o => o.Sel == "other").Body;
                    if (pick is not null) Draw(pick, args, pluralTag, locale, count, out_);
                    break;
                }
            }
        }
    }
}

/// <summary>Numbers as the screens draw them, and the plural categories of the languages the workspace offers.</summary>
internal static class TextNumbers
{
    /// <summary>
    /// The shortest decimal that reads back as the same double, written out in full (no exponent): <c>1E+21</c> is
    /// <c>1000000000000000000000</c>, <c>1E-07</c> is <c>0.0000001</c>.
    /// </summary>
    public static string Shortest(double f)
    {
        if (double.IsNaN(f)) return "NaN";
        if (double.IsInfinity(f)) return f < 0 ? "-inf" : "inf";
        var s = Math.Abs(f).ToString("R", CultureInfo.InvariantCulture);
        var neg = double.IsNegative(f) && f != 0 ? "-" : "";
        var e = s.IndexOfAny(['E', 'e']);
        if (e < 0) return neg + s;
        var exp = int.Parse(s[(e + 1)..], NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture);
        var mant = s[..e];
        var dot = mant.IndexOf('.');
        var digits = dot < 0 ? mant : mant[..dot] + mant[(dot + 1)..];
        var point = (dot < 0 ? mant.Length : dot) + exp;
        string plain;
        if (point <= 0) plain = "0." + new string('0', -point) + digits;
        else if (point >= digits.Length) plain = digits + new string('0', point - digits.Length);
        else plain = digits[..point] + "." + digits[point..];
        return neg + plain;
    }

    /// <summary>
    /// A number's digits as the screens show it (at most 3 decimals, rounded half away from zero), without its sign.
    /// </summary>
    private static (bool Negative, string Int, string Frac) Digits(TextValue n)
    {
        if (n is TextValue.Int i) return (i.Value < 0, BigInteger.Abs(i.Value).ToString(CultureInfo.InvariantCulture), "");
        var f = ((TextValue.Float)n).Value;
        var negative = double.IsNegative(f);
        var s = Shortest(Math.Abs(f));
        var dot = s.IndexOf('.');
        var ip = (dot < 0 ? s : s[..dot]).Select(c => c - '0').ToList();
        var fp = (dot < 0 ? "" : s[(dot + 1)..]).Select(c => c - '0').ToList();
        if (fp.Count > 3)
        {
            var up = fp[3] >= 5;
            fp.RemoveRange(3, fp.Count - 3);
            if (up)
            {
                var carry = true;
                for (var k = fp.Count - 1; k >= 0 && carry; k--)
                {
                    if (fp[k] == 9) fp[k] = 0;
                    else { fp[k]++; carry = false; }
                }
                for (var k = ip.Count - 1; k >= 0 && carry; k--)
                {
                    if (ip[k] == 9) ip[k] = 0;
                    else { ip[k]++; carry = false; }
                }
                if (carry) ip.Insert(0, 1);
            }
        }
        while (fp.Count > 0 && fp[^1] == 0) fp.RemoveAt(fp.Count - 1);
        return (negative, string.Concat(ip.Select(d => (char)('0' + d))), string.Concat(fp.Select(d => (char)('0' + d))));
    }

    /// <summary>
    /// How a locale writes numbers: the grouping separator, the decimal one, and the fewest digits in front of the
    /// first separator (2: <c>1234</c> stays whole, <c>12.345</c> is grouped).
    /// </summary>
    private static (string Group, string Decimal, int Min) Style(string locale)
    {
        if (locale == "pt-PT") return (" ", ",", 2);
        var dash = locale.IndexOf('-');
        return (dash < 0 ? locale : locale[..dash]) switch
        {
            "de" or "nl" or "pt" => (".", ",", 1),
            "es" or "it" => (".", ",", 2),
            "fr" => (" ", ",", 1),
            "ru" or "uk" => (" ", ",", 1),
            "pl" => (" ", ",", 2),
            _ => (",", ".", 1),
        };
    }

    /// <summary>A number as the screens of <paramref name="locale"/> draw it.</summary>
    public static string Format(TextValue n, string locale)
    {
        if (n is TextValue.Float f)
        {
            if (double.IsNaN(f.Value)) return "NaN";
            if (double.IsInfinity(f.Value)) return f.Value < 0 ? "-∞" : "∞";
        }
        var (negative, ip, fp) = Digits(n);
        var (group, dec, min) = Style(locale);
        var sb = new StringBuilder();
        if (negative) sb.Append('-');
        if (ip.Length >= 3 + min)
        {
            var lead = ip.Length % 3;
            for (var i = 0; i < ip.Length; i++)
            {
                if (i > 0 && (i + 3 - lead) % 3 == 0) sb.Append(group);
                sb.Append(ip[i]);
            }
        }
        else sb.Append(ip);
        if (fp.Length > 0) sb.Append(dec).Append(fp);
        return sb.ToString();
    }

    /// <summary>
    /// The CLDR cardinal plural category of <paramref name="n"/> in the language of <paramref name="tag"/>: the rules of
    /// the languages the workspace's Language menu offers (en, de, fr, es, it, nl, pt, pl, ru, uk, ja, zh), and
    /// English's for any other.
    /// </summary>
    public static string PluralCategory(TextValue n, string tag)
    {
        var (_, ip, fp) = Digits(n);
        var v = fp.Length;
        var low = ulong.Parse(ip.Length > 6 ? ip[^6..] : ip, CultureInfo.InvariantCulture);
        var iZero = ip.All(c => c == '0');
        var iOne = ip == "1";
        var (i10, i100) = (low % 10, low % 100);
        var million = v == 0 && !iZero && low % 1_000_000 == 0;
        var dash = tag.IndexOf('-');
        var lang = dash < 0 ? tag : tag[..dash];
        switch (lang)
        {
            case "ja" or "zh" or "ko" or "th" or "vi" or "id" or "ms":
                return "other";
            case "fr":
            case "pt" when tag != "pt-PT":
                return iZero || iOne ? "one" : million ? "many" : "other";
            case "es" or "it" or "pt":
                return iOne && v == 0 ? "one" : million ? "many" : "other";
            case "ru" or "uk":
                if (v != 0) return "other";
                if (i10 == 1 && i100 != 11) return "one";
                if (i10 is >= 2 and <= 4 && i100 is not (>= 12 and <= 14)) return "few";
                return "many";
            case "pl":
                if (v != 0) return "other";
                if (iOne) return "one";
                if (i10 is >= 2 and <= 4 && i100 is not (>= 12 and <= 14)) return "few";
                return "many";
            default:
                return iOne && v == 0 ? "one" : "other";
        }
    }
}
