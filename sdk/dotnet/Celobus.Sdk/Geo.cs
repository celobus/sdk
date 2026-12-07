// Geometry: a field type of entities, lake tables, OLAP entities and the rows of views and models (descriptor type
// `geometry`), a GeoJSON geometry in WGS84, longitude first. In a row's JSON it is the GeoJSON geometry object, both
// ways; as a value of a query it is sent as its GeoJSON text. The static Geo class names the spatial conditions and
// terms a query translates (Within, Contains, Intersects, DWithin, InBox; Distance, Area, Length, Centroid, Bbox,
// Simplify): the lake and the analytic copy run them.

using System.Buffers;
using System.Buffers.Binary;
using System.Globalization;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;

namespace Celobus.Sdk.Geo;

/// <summary>
/// A GeoJSON geometry (RFC 7946: <c>Point</c>, <c>MultiPoint</c>, <c>LineString</c>, <c>MultiLineString</c>,
/// <c>Polygon</c>, <c>MultiPolygon</c>, <c>GeometryCollection</c>) in WGS84, longitude first: the value of a
/// <c>geometry</c> field. Made with <see cref="Point"/>, <see cref="FromGeoJson"/> or <see cref="FromWkb(byte[])"/>; a row's
/// JSON carries it as the GeoJSON geometry object. The SDK checks its shape; the platform checks the rest when it is
/// written or sent (finite coordinates within ±180 and ±90, closed rings, no self-intersection; at most 64 MiB as
/// GeoJSON text): an invalid one fails the call with 400 <c>invalid</c>, naming its row and column.
/// </summary>
[JsonConverter(typeof(GeometryJsonConverter))]
public sealed class Geometry : IEquatable<Geometry>
{
    private static readonly HashSet<string> Types =
        ["Point", "MultiPoint", "LineString", "MultiLineString", "Polygon", "MultiPolygon", "GeometryCollection"];

    private readonly string _json;

    private Geometry(string type, string json)
    {
        Type = type;
        _json = json;
    }

    /// <summary>The GeoJSON type: <c>Point</c>, <c>LineString</c>, <c>Polygon</c>, <c>MultiPolygon</c>, ….</summary>
    public string Type { get; }

    /// <summary>A point at a longitude and a latitude (degrees, WGS84): <c>Geometry.Point(-118.2437, 34.0522)</c>.</summary>
    /// <exception cref="ArgumentOutOfRangeException">A coordinate that is not finite, or outside ±180 and ±90.</exception>
    public static Geometry Point(double longitude, double latitude)
    {
        if (!double.IsFinite(longitude) || longitude is < -180 or > 180)
            throw new ArgumentOutOfRangeException(nameof(longitude), longitude, "a longitude is within ±180");
        if (!double.IsFinite(latitude) || latitude is < -90 or > 90)
            throw new ArgumentOutOfRangeException(nameof(latitude), latitude, "a latitude is within ±90");
        return Write("Point", w =>
        {
            w.WriteStartArray();
            w.WriteNumberValue(longitude);
            w.WriteNumberValue(latitude);
            w.WriteEndArray();
        });
    }

    /// <summary>
    /// A geometry from its GeoJSON text: a geometry object (<c>{"type":"Polygon","coordinates":[..]}</c>), kept as its
    /// <c>type</c> and <c>coordinates</c> (or <c>geometries</c>), each position its longitude and latitude (an altitude
    /// is left out); other members are left aside. Its shape is checked here (the geometry types, coordinates within
    /// ±180 and ±90, a line of 2 points or more, rings closed with 4 or more).
    /// </summary>
    /// <exception cref="FormatException">The text is not a GeoJSON geometry.</exception>
    public static Geometry FromGeoJson(string geojson)
    {
        ArgumentNullException.ThrowIfNull(geojson);
        try
        {
            using var doc = JsonDocument.Parse(geojson);
            return FromElement(doc.RootElement);
        }
        catch (JsonException e)
        {
            throw new FormatException($"not a GeoJSON geometry: {e.Message}", e);
        }
    }

    /// <summary>
    /// A geometry from its WKB (OGC well-known binary, either byte order; ISO and extended WKB with Z, M or an SRID):
    /// each position is its longitude and latitude (Z and M are left out, the SRID is not read: coordinates are WGS84).
    /// </summary>
    /// <exception cref="FormatException">The bytes are not WKB of a geometry.</exception>
    public static Geometry FromWkb(ReadOnlySpan<byte> wkb)
    {
        var reader = new WkbReader(wkb);
        var buffer = new ArrayBufferWriter<byte>();
        string type;
        using (var w = new Utf8JsonWriter(buffer))
        {
            type = reader.Geometry(w, 0);
            w.Flush();
        }
        if (!reader.AtEnd) throw new FormatException("not WKB of a geometry: bytes after its end");
        using var doc = JsonDocument.Parse(buffer.WrittenMemory);
        Check(doc.RootElement, 0);
        return new Geometry(type, Encoding.UTF8.GetString(buffer.WrittenSpan));
    }

    /// <summary>A geometry from its WKB (see the other overload).</summary>
    public static Geometry FromWkb(byte[] wkb) => FromWkb(wkb.AsSpan());

    /// <summary>The geometry's GeoJSON text, compact: <c>{"type":"Point","coordinates":[-118.2437,34.0522]}</c>.</summary>
    public string ToGeoJson() => _json;

    public override string ToString() => _json;

    public bool Equals(Geometry? other) => other is not null && string.Equals(_json, other._json, StringComparison.Ordinal);

    public override bool Equals(object? obj) => obj is Geometry g && Equals(g);

    public override int GetHashCode() => StringComparer.Ordinal.GetHashCode(_json);

    public static bool operator ==(Geometry? a, Geometry? b) => a is null ? b is null : a.Equals(b);

    public static bool operator !=(Geometry? a, Geometry? b) => !(a == b);

    internal static Geometry FromElement(JsonElement e)
    {
        var type = Check(e, 0);
        var buffer = new ArrayBufferWriter<byte>();
        using (var w = new Utf8JsonWriter(buffer)) Canonical(e, w);
        return new Geometry(type, Encoding.UTF8.GetString(buffer.WrittenSpan));
    }

    private static Geometry Write(string type, Action<Utf8JsonWriter> coordinates)
    {
        var buffer = new ArrayBufferWriter<byte>();
        using (var w = new Utf8JsonWriter(buffer))
        {
            w.WriteStartObject();
            w.WriteString("type", type);
            w.WritePropertyName("coordinates");
            coordinates(w);
            w.WriteEndObject();
        }
        return new Geometry(type, Encoding.UTF8.GetString(buffer.WrittenSpan));
    }

    /// <summary>The geometry's type, once its shape is checked: positions of two or three numbers, nested as its type says.</summary>
    private static string Check(JsonElement e, int depth)
    {
        if (e.ValueKind != JsonValueKind.Object) throw new FormatException("a GeoJSON geometry is an object");
        if (!e.TryGetProperty("type", out var t) || t.ValueKind != JsonValueKind.String || !Types.Contains(t.GetString()!))
            throw new FormatException("a GeoJSON geometry's type is Point, MultiPoint, LineString, MultiLineString, Polygon, MultiPolygon or GeometryCollection");
        var type = t.GetString()!;
        if (type == "GeometryCollection")
        {
            if (depth > 8) throw new FormatException("a GeometryCollection nested more than 8 deep");
            if (!e.TryGetProperty("geometries", out var g) || g.ValueKind != JsonValueKind.Array)
                throw new FormatException("a GeometryCollection has an array `geometries`");
            foreach (var x in g.EnumerateArray()) Check(x, depth + 1);
            return type;
        }
        if (!e.TryGetProperty("coordinates", out var c)) throw new FormatException($"a {type} has `coordinates`");
        var nesting = type switch
        {
            "Point" => 0,
            "MultiPoint" or "LineString" => 1,
            "MultiLineString" or "Polygon" => 2,
            _ => 3,
        };
        Positions(c, nesting, type);
        return type;
    }

    private static void Positions(JsonElement c, int nesting, string type)
    {
        if (c.ValueKind != JsonValueKind.Array) throw new FormatException($"the coordinates of a {type} are arrays");
        switch (nesting)
        {
            case 0:
            {
                var n = c.GetArrayLength();
                if (n is < 2 or > 4 || c.EnumerateArray().Any(x => x.ValueKind != JsonValueKind.Number))
                    throw new FormatException($"a position of a {type} is an array [longitude, latitude]");
                var (x, y) = (c[0].GetDouble(), c[1].GetDouble());
                if (!double.IsFinite(x) || !double.IsFinite(y) || x is < -180 or > 180 || y is < -90 or > 90)
                    throw new FormatException($"[{x.ToString(CultureInfo.InvariantCulture)}, {y.ToString(CultureInfo.InvariantCulture)}] is out of range: the longitude within ±180, then the latitude within ±90");
                return;
            }
            // a line (of a LineString, a MultiLineString) has 2 points or more; a polygon's ring is closed, of 4 or more
            case 1 when type is "LineString" or "MultiLineString":
                if (c.GetArrayLength() < 2) throw new FormatException("a line has at least 2 points");
                break;
            case 1 when type is "Polygon" or "MultiPolygon":
                if (c.GetArrayLength() < 4) throw new FormatException("a ring has at least 4 points");
                if (!c[0].EnumerateArray().Take(2).Select(v => v.GetDouble())
                        .SequenceEqual(c[c.GetArrayLength() - 1].EnumerateArray().Take(2).Select(v => v.GetDouble())))
                    throw new FormatException("a ring is closed: its last point is its first");
                break;
            case 2 when type is "Polygon" or "MultiPolygon":
                if (c.GetArrayLength() == 0) throw new FormatException("a polygon has a ring");
                break;
        }
        foreach (var x in c.EnumerateArray()) Positions(x, nesting - 1, type);
    }

    /// <summary>Coordinates, each position its longitude and latitude as numbers (an altitude or a measure left out).</summary>
    private static void Coordinates(JsonElement c, Utf8JsonWriter w)
    {
        w.WriteStartArray();
        if (c[0].ValueKind == JsonValueKind.Number)
        {
            w.WriteNumberValue(c[0].GetDouble());
            w.WriteNumberValue(c[1].GetDouble());
        }
        else
        {
            foreach (var x in c.EnumerateArray()) Coordinates(x, w);
        }
        w.WriteEndArray();
    }

    private static void Canonical(JsonElement e, Utf8JsonWriter w)
    {
        var type = e.GetProperty("type").GetString()!;
        w.WriteStartObject();
        w.WriteString("type", type);
        if (type == "GeometryCollection")
        {
            w.WritePropertyName("geometries");
            w.WriteStartArray();
            foreach (var g in e.GetProperty("geometries").EnumerateArray()) Canonical(g, w);
            w.WriteEndArray();
        }
        else
        {
            w.WritePropertyName("coordinates");
            var c = e.GetProperty("coordinates");
            if (c.GetArrayLength() == 0) { w.WriteStartArray(); w.WriteEndArray(); }
            else Coordinates(c, w);
        }
        w.WriteEndObject();
    }

    /// <summary>OGC WKB, read into GeoJSON.</summary>
    private ref struct WkbReader(ReadOnlySpan<byte> bytes)
    {
        private readonly ReadOnlySpan<byte> _bytes = bytes;
        private int _at;

        public readonly bool AtEnd => _at == _bytes.Length;

        private static FormatException Bad(string why) => new($"not WKB of a geometry: {why}");

        private ReadOnlySpan<byte> Take(int n)
        {
            if (_at + n > _bytes.Length) throw Bad("it ends early");
            var s = _bytes.Slice(_at, n);
            _at += n;
            return s;
        }

        private uint UInt(bool little)
        {
            var s = Take(4);
            return little ? BinaryPrimitives.ReadUInt32LittleEndian(s) : BinaryPrimitives.ReadUInt32BigEndian(s);
        }

        private double Double(bool little)
        {
            var s = Take(8);
            return little ? BinaryPrimitives.ReadDoubleLittleEndian(s) : BinaryPrimitives.ReadDoubleBigEndian(s);
        }

        /// <summary>One geometry (its byte order, type, dimensions), written as a GeoJSON object; its GeoJSON type.</summary>
        public string Geometry(Utf8JsonWriter w, int depth)
        {
            if (depth > 8) throw Bad("collections nested more than 8 deep");
            var order = Take(1)[0];
            if (order > 1) throw Bad("its byte order is neither 0 nor 1");
            var little = order == 1;
            var code = UInt(little);
            // extended WKB: flags in the high bits, an SRID after the type
            var z = (code & 0x80000000) != 0;
            var m = (code & 0x40000000) != 0;
            if ((code & 0x20000000) != 0) UInt(little);
            code &= 0x0FFFFFFF;
            // ISO WKB: 1000 Z, 2000 M, 3000 ZM
            switch (code / 1000)
            {
                case 1: z = true; break;
                case 2: m = true; break;
                case 3: z = m = true; break;
                case 0: break;
                default: throw Bad($"type {code}");
            }
            code %= 1000;
            var type = code switch
            {
                1 => "Point",
                2 => "LineString",
                3 => "Polygon",
                4 => "MultiPoint",
                5 => "MultiLineString",
                6 => "MultiPolygon",
                7 => "GeometryCollection",
                _ => throw Bad($"type {code}"),
            };
            w.WriteStartObject();
            w.WriteString("type", type);
            if (code == 7)
            {
                w.WritePropertyName("geometries");
                w.WriteStartArray();
                var n = UInt(little);
                for (var i = 0; i < n; i++) Geometry(w, depth + 1);
                w.WriteEndArray();
                w.WriteEndObject();
                return type;
            }
            w.WritePropertyName("coordinates");
            switch (code)
            {
                case 1:
                    Position(w, little, z, m);
                    break;
                case 2:
                    Positions(w, little, z, m);
                    break;
                case 3:
                    Rings(w, little, z, m);
                    break;
                default:
                {
                    // a multi geometry: each part is a geometry of its own, with its own header
                    var expected = code - 3;
                    w.WriteStartArray();
                    var n = UInt(little);
                    for (var i = 0; i < n; i++)
                    {
                        var partOrder = Take(1)[0];
                        if (partOrder > 1) throw Bad("its byte order is neither 0 nor 1");
                        var partLittle = partOrder == 1;
                        var part = UInt(partLittle);
                        if ((part & 0x20000000) != 0) UInt(partLittle);
                        if ((part & 0x0FFFFFFF) % 1000 != expected) throw Bad($"a part of type {part} in a {type}");
                        switch (expected)
                        {
                            case 1: Position(w, partLittle, z, m); break;
                            case 2: Positions(w, partLittle, z, m); break;
                            default: Rings(w, partLittle, z, m); break;
                        }
                    }
                    w.WriteEndArray();
                    break;
                }
            }
            w.WriteEndObject();
            return type;
        }

        private void Position(Utf8JsonWriter w, bool little, bool z, bool m)
        {
            var x = Double(little);
            var y = Double(little);
            var zv = z ? Double(little) : 0;
            if (m) Double(little);
            if (!double.IsFinite(x) || !double.IsFinite(y) || (z && !double.IsFinite(zv)))
                throw Bad("a coordinate is not finite (an empty point has no GeoJSON)");
            w.WriteStartArray();
            w.WriteNumberValue(x);
            w.WriteNumberValue(y);
            w.WriteEndArray();
        }

        private void Positions(Utf8JsonWriter w, bool little, bool z, bool m)
        {
            var n = UInt(little);
            if (n > (_bytes.Length - _at) / 16) throw Bad("it ends early");
            w.WriteStartArray();
            for (var i = 0; i < n; i++) Position(w, little, z, m);
            w.WriteEndArray();
        }

        private void Rings(Utf8JsonWriter w, bool little, bool z, bool m)
        {
            var n = UInt(little);
            if (n > (_bytes.Length - _at) / 4) throw Bad("it ends early");
            w.WriteStartArray();
            for (var i = 0; i < n; i++) Positions(w, little, z, m);
            w.WriteEndArray();
        }
    }
}

/// <summary>A geometry in JSON: the GeoJSON geometry object (reading also takes its text as a string).</summary>
internal sealed class GeometryJsonConverter : JsonConverter<Geometry>
{
    public override Geometry Read(ref Utf8JsonReader reader, Type typeToConvert, JsonSerializerOptions options)
    {
        try
        {
            if (reader.TokenType == JsonTokenType.String) return Geometry.FromGeoJson(reader.GetString()!);
            using var doc = JsonDocument.ParseValue(ref reader);
            return Geometry.FromElement(doc.RootElement);
        }
        catch (FormatException e)
        {
            throw new JsonException(e.Message, e);
        }
    }

    public override void Write(Utf8JsonWriter writer, Geometry value, JsonSerializerOptions options) =>
        writer.WriteRawValue(value.ToGeoJson(), skipInputValidation: true);
}

/// <summary>
/// The spatial conditions and terms of a query (<c>using Celobus.Sdk.Geo;</c>): parts of a query of the lake
/// (<c>ctx.Lake().Query&lt;T&gt;()</c>, a model's), of the analytic copy (<c>ctx.Analytics().Query&lt;T&gt;()</c>,
/// an analytic view's, a load's), never methods to call. Each takes a geometry column, or a term that is a geometry
/// (<see cref="Centroid"/>, <see cref="Bbox"/>, <see cref="Simplify"/>), and composes:
/// <c>Geo.Distance(Geo.Centroid(d.Geom), here)</c>. The other geometry may be a value
/// (<c>Geometry.Point(lon, lat)</c>), sent as its GeoJSON text. Distances are in metres and areas in square metres,
/// measured on the ellipsoid. A geometry is never a group key nor compared: group by an id, order by a distance, an
/// area or a length. A query of the workspace's data (<c>ctx.Query&lt;T&gt;()</c>) refuses them (400
/// <c>spatial_engine</c>).
/// <para>
/// A second <c>from</c> tied to an earlier source by a spatial condition in the next <c>where</c> is a spatial join
/// (its rows with the earlier rows the condition holds for): <c>from p in LakeModel.From&lt;Poi&gt;() from d in
/// LakeModel.From&lt;District&gt;() where Geo.Within(p.Geom, d.Geom) &amp;&amp; d.Level == 6</c>. A left spatial join
/// (every earlier row, with none when no row matches) puts its one condition on the source:
/// <c>from z in Views.From&lt;Zone&gt;().Where(z =&gt; Geo.Within(p.Location, z.Area)).DefaultIfEmpty()</c>.
/// </para>
/// </summary>
public static class Geo
{
    /// <summary>Whether <paramref name="geometry"/> lies whole inside <paramref name="other"/>.</summary>
    public static bool Within(Geometry? geometry, Geometry? other) => throw OutsideQuery();

    /// <summary>Whether <paramref name="geometry"/> holds <paramref name="other"/> whole.</summary>
    public static bool Contains(Geometry? geometry, Geometry? other) => throw OutsideQuery();

    /// <summary>Whether the two share any point.</summary>
    public static bool Intersects(Geometry? geometry, Geometry? other) => throw OutsideQuery();

    /// <summary>Whether <paramref name="geometry"/> is within <paramref name="metres"/> (&gt; 0, at most 20,037,509) of <paramref name="other"/>.</summary>
    public static bool DWithin(Geometry? geometry, Geometry? other, double metres) => throw OutsideQuery();

    /// <summary>
    /// Whether <paramref name="geometry"/> meets a box of longitudes and latitudes (within ±180 and ±90,
    /// <paramref name="south"/> ≤ <paramref name="north"/>; <paramref name="west"/> &gt; <paramref name="east"/> is a
    /// box across ±180): what a map's visible area shows.
    /// </summary>
    public static bool InBox(Geometry? geometry, double west, double south, double east, double north) => throw OutsideQuery();

    /// <summary>The shortest distance between the two, in metres.</summary>
    public static double Distance(Geometry? geometry, Geometry? other) => throw OutsideQuery();

    /// <summary>The area, in square metres (0 for a point or a line).</summary>
    public static double Area(Geometry? geometry) => throw OutsideQuery();

    /// <summary>The length of its lines, in metres (0 for a point or a polygon).</summary>
    public static double Length(Geometry? geometry) => throw OutsideQuery();

    /// <summary>Its centre of mass, a point.</summary>
    public static Geometry Centroid(Geometry? geometry) => throw OutsideQuery();

    /// <summary>Its bounding box, a polygon.</summary>
    public static Geometry Bbox(Geometry? geometry) => throw OutsideQuery();

    /// <summary>Simplified to a tolerance of <paramref name="metres"/> (&gt; 0), for drawing on a map.</summary>
    public static Geometry Simplify(Geometry? geometry, double metres) => throw OutsideQuery();

    internal static NotSupportedException OutsideQuery() =>
        new("Geo's conditions and terms are parts of a query (ctx.Lake().Query<T>(), ctx.Analytics().Query<T>(), a view's, a model's or a load's), not methods to call");
}
