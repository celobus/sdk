using System.Collections.Immutable;
using System.Text.Json;
using System.Text.Json.Nodes;
using Celobus.Sdk.Analyzers;
using Celobus.Sdk.Geo;
using Celobus.V1;
using Google.Protobuf;
using Microsoft.CodeAnalysis;
using Microsoft.CodeAnalysis.CSharp;
using Microsoft.CodeAnalysis.Diagnostics;
using Microsoft.Extensions.Logging.Abstractions;
using G = Celobus.Sdk.Geo.Geo;

namespace Celobus.Sdk.Tests;

/// <summary>The lake tables, entities and views of the geometry tests (as jobsdemo declares them).</summary>
public static class Geodata
{
    [LakeTable(Layer = "geo", Name = "district", Partition = [nameof(Level)], Key = [nameof(Level), nameof(OsmId)])]
    public sealed record District(long OsmId, string Name, int Level, Geometry Geom);

    [LakeTable(Layer = "geo", Name = "poi", Key = [nameof(OsmId)])]
    public sealed record Poi(long OsmId, string Category, string? Name, Geometry Geom);

    [LakeTable(Layer = "geo", Name = "poi_per_district")]
    public sealed record PoiPerDistrict(long District, string Category, long N);

    [LakeTable(Layer = "geo", Name = "district_shape", Key = [nameof(OsmId)])]
    public sealed record DistrictShape(long OsmId, string Name, double Area, Geometry Shape);

    [Entity]
    public sealed record Place(Id<Place> Id, string Name, Geometry? Location);

    [Entity]
    public sealed record Zone(Id<Zone> Id, string Name, Geometry Area);

    [View(Name = "place_zone")]
    public sealed record PlaceZone(string Zone, long Places);

    public static readonly Geometry Here = Geometry.Point(-118.2437, 34.0522);

    /// <summary>The conformance query (sdk/conformance/query/geo_near.json): the ten nearest pharmacies within 5 km.</summary>
    public static IQueryable<Near> NearPharmacies(Ctx ctx) =>
        (from p in ctx.Lake().Query<Poi>()
         where p.Category == "pharmacy" && G.DWithin(p.Geom, Here, 5000)
         orderby G.Distance(p.Geom, Here)
         select new Near(p.OsmId, p.Geom, G.Distance(p.Geom, Here)))
        .Take(10);

    public sealed record Near(long OsmId, Geometry Geom, double Metres);

    public static readonly IQueryable<PoiPerDistrict> PerDistrict =
        from p in LakeModel.From<Poi>()
        from d in LakeModel.From<District>()
        where G.Within(p.Geom, d.Geom) && d.Level == 6
        group p by new { d.OsmId, p.Category } into g
        select new PoiPerDistrict(g.Key.OsmId, g.Key.Category, g.LongCount());

    public static readonly IQueryable<DistrictShape> Shapes =
        from d in LakeModel.From<District>()
        select new DistrictShape(d.OsmId, d.Name, G.Area(d.Geom), G.Simplify(d.Geom, 200));

    public static readonly IQueryable<PlaceZone> PlaceZones =
        from p in Views.From<Place>()
        from z in Views.From<Zone>()
        where G.Within(p.Location, z.Area)
        group p by z.Name into g
        select new PlaceZone(g.Key, g.LongCount());
}

/// <summary>
/// Geometry: the value (GeoJSON, WKB, a row's JSON), the field type, and the spatial conditions, terms and joins a LINQ
/// query translates.
/// </summary>
public class GeoTests
{
    private static Ctx Context(FakeSyscalls syscalls) => new(
        syscalls, new PluginInfo("geo", "1.0.0"),
        new RequestInfo(77, "Near", DateTimeOffset.UtcNow.AddSeconds(30), null),
        new Caller("geo", null), NullLogger.Instance, CancellationToken.None);

    private static readonly FakeSyscalls Nothing = new(_ => new SyscallResult { Ok = new Empty() });

    private const string HereJson = """{"type":"Point","coordinates":[-118.2437,34.0522]}""";

    [Fact]
    public void APointIsItsCompactGeoJson()
    {
        Assert.Equal(HereJson, Geodata.Here.ToGeoJson());
        Assert.Equal("Point", Geodata.Here.Type);
        Assert.Throws<ArgumentOutOfRangeException>(() => Geometry.Point(181, 0));
        Assert.Throws<ArgumentOutOfRangeException>(() => Geometry.Point(0, double.NaN));
    }

    [Fact]
    public void GeoJsonIsReadAsItsTypeAndCoordinates()
    {
        var g = Geometry.FromGeoJson("""
            { "coordinates": [[[0, 0], [1, 0], [1, 1], [0, 0]]], "bbox": [0, 0, 1, 1], "type": "Polygon" }
            """);
        Assert.Equal("""{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}""", g.ToGeoJson());
        Assert.Equal(g, Geometry.FromGeoJson(g.ToGeoJson()));
        // an altitude is left out, a number is written shortest
        Assert.Equal("""{"type":"LineString","coordinates":[[1.5,2],[3,4]]}""",
            Geometry.FromGeoJson("""{"type":"LineString","coordinates":[[1.50,2,100],[3,4]]}""").ToGeoJson());
        var c = Geometry.FromGeoJson("""{"type":"GeometryCollection","geometries":[{"type":"Point","coordinates":[1,2]}]}""");
        Assert.Equal("GeometryCollection", c.Type);
        foreach (var bad in new[]
                 {
                     "[]", """{"type":"Feature","geometry":null}""", """{"type":"Point"}""", """{"type":"Point","coordinates":[1]}""",
                     """{"type":"Polygon","coordinates":[[1,2]]}""", "{", """{"type":"Point","coordinates":["1","2"]}""",
                     """{"type":"Point","coordinates":[181,0]}""", """{"type":"LineString","coordinates":[[0,0]]}""",
                     """{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,1]]]}""", """{"type":"Polygon","coordinates":[]}""",
                 })
            Assert.Throws<FormatException>(() => Geometry.FromGeoJson(bad));
    }

    private static byte[] Wkb(bool little, uint type, params double[] values)
    {
        var b = new List<byte> { (byte)(little ? 1 : 0) };
        void U(uint v)
        {
            var x = BitConverter.GetBytes(v);
            if (BitConverter.IsLittleEndian != little) Array.Reverse(x);
            b.AddRange(x);
        }
        U(type);
        foreach (var v in values)
        {
            var x = BitConverter.GetBytes(v);
            if (BitConverter.IsLittleEndian != little) Array.Reverse(x);
            b.AddRange(x);
        }
        return [.. b];
    }

    [Fact]
    public void WkbIsReadIntoGeoJson()
    {
        Assert.Equal(Geodata.Here, Geometry.FromWkb(Wkb(true, 1, -118.2437, 34.0522)));
        Assert.Equal(Geodata.Here, Geometry.FromWkb(Wkb(false, 1, -118.2437, 34.0522)));
        // ISO Z and M left out; extended WKB with an SRID; a coordinate out of range
        Assert.Equal("""{"type":"Point","coordinates":[1,2]}""", Geometry.FromWkb(Wkb(true, 1001, 1, 2, 3)).ToGeoJson());
        Assert.Throws<FormatException>(() => Geometry.FromWkb(Wkb(true, 1, 200, 2)));
        Assert.Equal("""{"type":"Point","coordinates":[1,2]}""", Geometry.FromWkb(Wkb(true, 2001, 1, 2, 9)).ToGeoJson());
        var srid = Wkb(true, 0x20000001, 0).Take(5).Concat(BitConverter.GetBytes(4326u)).Concat(Wkb(true, 1, 1, 2).Skip(5)).ToArray();
        Assert.Equal("""{"type":"Point","coordinates":[1,2]}""", Geometry.FromWkb(srid).ToGeoJson());
        // a polygon: one ring of four points
        var ring = new List<byte> { 1 };
        ring.AddRange(BitConverter.GetBytes(3u));
        ring.AddRange(BitConverter.GetBytes(1u));
        ring.AddRange(BitConverter.GetBytes(4u));
        foreach (var v in new double[] { 0, 0, 1, 0, 1, 1, 0, 0 }) ring.AddRange(BitConverter.GetBytes(v));
        Assert.Equal("""{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}""", Geometry.FromWkb(ring.ToArray()).ToGeoJson());
        // a multipoint of two
        var multi = new List<byte> { 1 };
        multi.AddRange(BitConverter.GetBytes(4u));
        multi.AddRange(BitConverter.GetBytes(2u));
        multi.AddRange(Wkb(true, 1, 1, 2));
        multi.AddRange(Wkb(true, 1, 3, 4));
        Assert.Equal("""{"type":"MultiPoint","coordinates":[[1,2],[3,4]]}""", Geometry.FromWkb(multi.ToArray()).ToGeoJson());
        Assert.Throws<FormatException>(() => Geometry.FromWkb(Wkb(true, 1, 1)));
        Assert.Throws<FormatException>(() => Geometry.FromWkb(Wkb(true, 9, 1, 2)));
        Assert.Throws<FormatException>(() => Geometry.FromWkb([.. Wkb(true, 1, 1, 2), 0]));
    }

    [Fact]
    public void ARowCarriesTheGeoJsonObject()
    {
        var row = new Geodata.Poi(7, "pharmacy", null, Geodata.Here);
        var json = CelobusJson.Serialize(row);
        Assert.Equal($$"""{"osmId":"7","category":"pharmacy","geom":{{HereJson}}}""", json);
        Assert.Equal(row, CelobusJson.Deserialize<Geodata.Poi>(json));
        // its text is read too; a geometry that is not one fails the row, naming the field
        Assert.Equal(row, CelobusJson.Deserialize<Geodata.Poi>(
            $$"""{"osmId":"7","category":"pharmacy","geom":{{JsonSerializer.Serialize(HereJson)}}}"""));
        var e = Assert.ThrowsAny<JsonException>(() => CelobusJson.Deserialize<Geodata.Poi>("""{"osmId":"7","category":"x","geom":{"type":"Circle"}}"""));
        Assert.StartsWith("geom:", e.Message);
        Assert.Equal(new DbValue { GeometryGeojson = HereJson }, DbValues.Of(Geodata.Here));
    }

    private static Plugin GeoPlugin() => Plugin.Create("geo").Version("1.0.0")
        .Role(new Role("member") { Title = "Member" })
        .Layer(new Layer("geo") { Title = "Geodata" })
        .LakeTable<Geodata.District>().LakeReadAsSystem<Geodata.District>()
        .LakeTable<Geodata.Poi>().LakeReadAsSystem<Geodata.Poi>()
        .LakeTable<Geodata.PoiPerDistrict>().Model(Geodata.PerDistrict)
        .LakeTable<Geodata.DistrictShape>().Model(Geodata.Shapes)
        .Entity<Geodata.Place>().Entity<Geodata.Zone>()
        .View(Geodata.PlaceZones);

    private static JsonNode Column(string source, string field) =>
        new JsonObject { ["column"] = new JsonObject { ["source"] = source, ["field"] = field } };

    [Fact]
    public void GeometryIsAFieldTypeAndAModelsSpatialJoinIsDeclared()
    {
        var d = JsonNode.Parse(GeoPlugin().DescriptorJson())!;
        var district = d["messages"]!.AsArray().First(m => (string)m!["name"]! == "District")!;
        Assert.Equal("geometry", (string)district["fields"]!.AsArray().First(f => (string)f!["name"]! == "geom")!["type"]!);
        var models = d["lake_models"]!.AsArray();
        var expected = JsonNode.Parse("""
            { "table": "poi_per_district",
              "sources": [
                { "entity": "poi", "alias": "poi" },
                { "entity": "district", "alias": "district", "join": "inner",
                  "spatial_on": { "subject": { "column": { "source": "poi", "field": "geom" } },
                                  "within": { "term": { "column": { "source": "district", "field": "geom" } } } } }
              ],
              "filter": { "compare": { "left": { "column": { "source": "district", "field": "level" } }, "op": "eq", "values": [6] } },
              "group_by": [{ "source": "district", "field": "osm_id" }, { "source": "poi", "field": "category" }],
              "columns": [
                { "name": "district", "value": { "column": { "source": "district", "field": "osm_id" } } },
                { "name": "category", "value": { "column": { "source": "poi", "field": "category" } } },
                { "name": "n", "value": { "aggregate": { "fn": "count" } } }
              ],
              "refresh": { "mode": "auto" } }
            """);
        Assert.True(JsonNode.DeepEquals(expected, models[0]), models[0]!.ToJsonString());
        var shapes = JsonNode.Parse("""
            { "table": "district_shape",
              "sources": [{ "entity": "district", "alias": "district" }],
              "columns": [
                { "name": "osm_id", "value": { "column": { "source": "district", "field": "osm_id" } } },
                { "name": "name", "value": { "column": { "source": "district", "field": "name" } } },
                { "name": "area", "value": { "geo": { "subject": { "column": { "source": "district", "field": "geom" } }, "area": {} } } },
                { "name": "shape", "value": { "geo": { "subject": { "column": { "source": "district", "field": "geom" } }, "simplify": 200 } } }
              ],
              "refresh": { "mode": "auto" } }
            """);
        Assert.True(JsonNode.DeepEquals(shapes, models[1]), models[1]!.ToJsonString());
        var view = d["views"]!.AsArray().Single()!;
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""
            [ { "entity": "place", "alias": "place" },
              { "entity": "zone", "alias": "zone", "join": "inner",
                "spatial_on": { "subject": { "column": { "source": "place", "field": "location" } },
                                "within": { "term": { "column": { "source": "zone", "field": "area" } } } } } ]
            """), view["sources"]), view["sources"]!.ToJsonString());
        Assert.False(view.AsObject().ContainsKey("filter"));
        Assert.True((bool)view["analytic_only"]!);
    }

    private static readonly JsonNode HereLiteral = new JsonObject { ["literal"] = new JsonObject { ["geometryGeojson"] = HereJson } };

    [Fact]
    public async Task TheNearestPharmaciesAreTheSharedTree()
    {
        var expected = JsonNode.Parse($$"""
            {
              "sources": [{ "entity": "poi", "alias": "poi" }],
              "filter": { "and": { "items": [
                { "compare": { "left": { "column": { "source": "poi", "field": "category" } }, "op": "EQ", "values": [{ "stringValue": "pharmacy" }] } },
                { "spatial": { "subject": { "column": { "source": "poi", "field": "geom" } },
                               "dwithin": { "other": {{HereLiteral.ToJsonString()}}, "metres": 5000 } } }
              ] } },
              "select": [
                { "column": { "source": "poi", "field": "osm_id" } },
                { "column": { "source": "poi", "field": "geom" } },
                { "term": { "geo": { "subject": { "column": { "source": "poi", "field": "geom" } }, "distance": {{HereLiteral.ToJsonString()}} } } }
              ],
              "order": [{ "term": { "geo": { "subject": { "column": { "source": "poi", "field": "geom" } }, "distance": {{HereLiteral.ToJsonString()}} } } }],
              "limit": 10
            }
            """);
        var tree = JsonNode.Parse(Geodata.NearPharmacies(Context(Nothing)).TreeJson());
        Assert.True(JsonNode.DeepEquals(expected, tree), tree!.ToJsonString());
        var file = JsonNode.Parse(System.IO.File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "conformance/geo_near.json")));
        Assert.True(JsonNode.DeepEquals(file, tree), tree!.ToJsonString());
        // the rows: a geometry and a distance
        var platform = new FakeSyscalls(_ => new SyscallResult
        {
            DbRows = new DbRows { Rows = { ByteString.CopyFromUtf8($$"""["7",{{HereJson}},12.5]""") } },
        });
        var rows = await Geodata.NearPharmacies(Context(platform)).ToListAsync();
        Assert.Equal([new Geodata.Near(7, Geodata.Here, 12.5)], rows);
        Assert.Equal(Engine.Lake, platform.Calls.Single().Query.Engine);
    }

    [Fact]
    public void GeoTermsComposeAndAValueFirstIsTurnedAround()
    {
        var ctx = Context(Nothing);
        var area = Geometry.FromGeoJson("""{"type":"Polygon","coordinates":[[[44,41],[45,41],[45,42],[44,41]]]}""");
        var q = from d in ctx.Lake().Query<Geodata.District>()
                where G.Contains(area, d.Geom) && G.InBox(d.Geom, 44, 41, 45, 42) && G.Area(d.Geom) > 1000
                orderby G.Distance(G.Centroid(d.Geom), Geodata.Here) descending
                select new { d.OsmId, Box = G.Bbox(d.Geom), Long = G.Length(G.Simplify(d.Geom, 50)) };
        var tree = JsonNode.Parse(q.TreeJson())!;
        var geom = Column("district", "geom");
        var items = tree["filter"]!["and"]!["items"]!.AsArray();
        // ((contains && in_box) && area > 1000)
        var inner = items[0]!["and"]!["items"]!.AsArray();
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse($$"""
            { "spatial": { "subject": {{geom.ToJsonString()}}, "within": { "literal": { "geometryGeojson": {{JsonSerializer.Serialize(area.ToGeoJson())}} } } } }
            """), inner[0]), inner[0]!.ToJsonString());
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse($$"""
            { "spatial": { "subject": {{geom.ToJsonString()}}, "inBox": { "west": 44, "south": 41, "east": 45, "north": 42 } } }
            """), inner[1]), inner[1]!.ToJsonString());
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse($$"""
            { "compare": { "left": { "geo": { "subject": {{geom.ToJsonString()}}, "area": {} } }, "op": "GT", "values": [{ "intValue": "1000" }] } }
            """), items[1]), items[1]!.ToJsonString());
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse($$"""
            [{ "term": { "geo": { "subject": { "geo": { "subject": {{geom.ToJsonString()}}, "centroid": {} } }, "distance": {{HereLiteral.ToJsonString()}} } }, "desc": true }]
            """), tree["order"]), tree["order"]!.ToJsonString());
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse($$"""
            [ { "column": { "source": "district", "field": "osm_id" } },
              { "term": { "geo": { "subject": {{geom.ToJsonString()}}, "bbox": {} } } },
              { "term": { "geo": { "subject": { "geo": { "subject": {{geom.ToJsonString()}}, "simplify": 50 } }, "length": {} } } } ]
            """), tree["select"]), tree["select"]!.ToJsonString());
    }

    [Fact]
    public void ASpatialJoinOfTheAnalyticCopyAndALeftOne()
    {
        var ctx = Context(Nothing);
        var a = ctx.Analytics();
        var inner = from p in a.Query<Geodata.Place>()
                    from z in a.Query<Geodata.Zone>()
                    where p.Name != "" && G.Intersects(z.Area, p.Location) && z.Name != ""
                    select new { Place = p.Name, Zone = z.Name };
        var tree = JsonNode.Parse(inner.TreeJson())!;
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""
            { "alias": "zone", "entity": "zone", "join": "INNER",
              "spatialOn": { "subject": { "column": { "source": "zone", "field": "area" } },
                             "intersects": { "term": { "column": { "source": "place", "field": "location" } } } } }
            """), tree["sources"]![1]), tree["sources"]!.ToJsonString());
        // the two other conditions stay, in their order
        Assert.Equal(["name", "name"], tree["filter"]!["and"]!["items"]!.AsArray().Select(x => (string)x!["compare"]!["left"]!["column"]!["field"]!));
        Assert.Equal(["place", "zone"], tree["filter"]!["and"]!["items"]!.AsArray().Select(x => (string)x!["compare"]!["left"]!["column"]!["source"]!));

        var left = from p in a.Query<Geodata.Place>()
                   from z in a.Query<Geodata.Zone>().Where(z => G.DWithin(p.Location, z.Area, 250)).DefaultIfEmpty()
                   where p.Name != ""
                   select new { Place = p.Name, Zone = z!.Name };
        tree = JsonNode.Parse(left.TreeJson())!;
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""
            { "alias": "zone", "entity": "zone", "join": "LEFT",
              "spatialOn": { "subject": { "column": { "source": "place", "field": "location" } },
                             "dwithin": { "other": { "term": { "column": { "source": "zone", "field": "area" } } }, "metres": 250 } } }
            """), tree["sources"]![1]), tree["sources"]!.ToJsonString());
        Assert.Equal("place", (string)tree["filter"]!["compare"]!["left"]!["column"]!["source"]!);
    }

    [Fact]
    public void AnInvalidGeometryNamesItsRowAndColumnAndTheStoreRefusesSpatialNodes()
    {
        var e = Ctx.SyscallFailed("invalid: the ring is not closed", new DbErrorDetails { Column = "geom", Row = 3 });
        Assert.Equal((400, "invalid", "geom", 3u), (e.Status, e.Code, (string)e.Details!["column"]!, (uint)e.Details!["row"]!));
        Assert.Equal((400, "spatial_engine"), (Ctx.SyscallFailed("spatial_engine: a spatial condition runs on the analytic copy or the lake").Status,
            Ctx.SyscallFailed("spatial_engine: x").Code));
        Assert.Null(Ctx.SyscallFailed("invalid: no", new DbErrorDetails()).Details);
    }

    [Entity(Storage = EntityStorage.Olap, OlapKey = [nameof(OsmId)])]
    public sealed record DistrictCopy(Id<DistrictCopy> Id, long OsmId, string Name, double Area, Geometry Shape, long? Pois);

    [Fact]
    public void EveryRootTranslatesTheSameNodes()
    {
        // ctx.Query<T>() translates them too: the store refuses them when the query is read
        var store = JsonNode.Parse(Context(Nothing).Query<Geodata.Place>().Where(p => G.InBox(p.Location, 0, 0, 1, 1)).TreeJson())!;
        Assert.NotNull(store["filter"]!["spatial"]);
        // a left spatial join of a model and of a view's sources
        var model = from d in LakeModel.From<Geodata.District>()
                    from p in LakeModel.From<Geodata.Poi>().Where(p => G.Within(p.Geom, d.Geom)).DefaultIfEmpty()
                    group p by new { d.OsmId, d.Name } into g
                    select new Geodata.PoiPerDistrict(g.Key.OsmId, g.Key.Name, g.LongCount());
        var (tree, _) = Translator.TranslateView(model.Expression, typeof(Geodata.PoiPerDistrict));
        Assert.Equal((QuerySource.Types.Join.Left, "poi", "district"),
            (tree.Sources[1].Join, tree.Sources[1].SpatialOn.Subject.Column.Source, tree.Sources[1].SpatialOn.Within.Term.Column.Source));
        var view = from z in Views.From<Geodata.Zone>()
                   from p in Views.From<Geodata.Place>().Where(p => G.Within(p.Location, z.Area)).DefaultIfEmpty()
                   group p by z.Name into g
                   select new Geodata.PlaceZone(g.Key, g.LongCount());
        (tree, _) = Translator.TranslateView(view.Expression, typeof(Geodata.PlaceZone));
        Assert.Equal(QuerySource.Types.Join.Left, tree.Sources[1].Join);
        // a load: Geo terms as columns, from a spatial join
        var load = from d in LakeModel.From<Geodata.District>()
                   from p in LakeModel.From<Geodata.Poi>()
                   where G.Intersects(d.Geom, p.Geom)
                   group d by new { d.OsmId, d.Name, d.Geom } into g
                   select new { g.Key.OsmId, g.Key.Name, Pois = g.LongCount() };
        var (loadTree, columns) = Translator.TranslateLoad(load.Expression);
        Assert.NotNull(loadTree.Sources[1].SpatialOn.Intersects);
        Assert.Equal(["osm_id", "name", "pois"], columns.Select(c => c.Name));
        var shapes = from d in LakeModel.From<Geodata.District>()
                     select new { d.OsmId, d.Name, Area = G.Area(d.Geom), Shape = G.Simplify(d.Geom, 100) };
        (_, columns) = Translator.TranslateLoad(shapes.Expression);
        Assert.Equal(QueryGeo.FnOneofCase.Simplify, columns.Single(c => c.Name == "shape").Term.Geo.FnCase);
    }

    [Fact]
    public void WhatASpatialQueryRefuses()
    {
        var ctx = Context(Nothing);
        var lake = ctx.Lake();
        void Refused(IQueryable q, string part)
        {
            var e = Assert.Throws<NotSupportedException>(() => Translator.Translate(q.Expression));
            Assert.Contains(part, e.Message);
        }
        // a Geo call on a member that is not a geometry
        Refused(lake.Query<Geodata.Poi>().Where(p => G.Within((Geometry)(object)p.Category, Geodata.Here)), "a geometry column");
        Refused(lake.Query<Geodata.Poi>().Select(p => new { A = G.Area((Geometry)(object)p.Name!) }), "a geometry column");
        // Area is not a geometry: no Geo term of it
        Refused(lake.Query<Geodata.Poi>().Select(p => new { A = G.Area(G.Simplify(p.Geom, 1)), B = G.Area((Geometry)(object)G.Area(p.Geom)) }), "a geometry column");
        // a second from with no spatial tie, or a tie to a value only
        Refused(from p in lake.Query<Geodata.Poi>() from d in lake.Query<Geodata.District>() select new { p.Name, d.Level }, "not tied");
        Refused(from p in lake.Query<Geodata.Poi>() from d in lake.Query<Geodata.District>() where G.Within(d.Geom, Geodata.Here) select new { p.Name },
            "no Geo condition between it and an earlier source");
        // a left spatial join with more than its tie
        Refused(from p in lake.Query<Geodata.Poi>()
                from d in lake.Query<Geodata.District>().Where(d => G.Within(p.Geom, d.Geom) && d.Level == 6).DefaultIfEmpty()
                select new { p.Name }, "one Geo condition");
        // a group by a Geo term, an order by a geometry, a Geo condition after group by
        Refused(from p in lake.Query<Geodata.Poi>() group p by G.Centroid(p.Geom) into g select new { N = g.Count() }, "a group by a Geo term");
        Refused(lake.Query<Geodata.Poi>().OrderBy(p => p.Geom).Select(p => new { p.OsmId }), "a geometry is not ordered");
        Refused(from p in lake.Query<Geodata.Poi>() group p by p.Category into g where G.InBox(g.First().Geom, 0, 0, 1, 1) select new { g.Key }, "after group by");
        // a Geo call outside a query
        Assert.Throws<NotSupportedException>(() => G.Area(Geodata.Here));
    }

    [Fact]
    public async Task GeoCallsAreWhatTheAnalyzerLetsThrough()
    {
        const string source = """
            using System.Linq;
            using Celobus.Sdk;
            using Celobus.Sdk.Geo;

            [LakeTable(Layer = "geo", Name = "poi")] public sealed record Poi(long OsmId, string Category, Geometry Geom);

            public static class Q
            {
                public static object M(Ctx ctx, double lon, double lat) =>
                    from p in ctx.Lake().Query<Poi>()
                    where Geo.DWithin(p.Geom, Geometry.Point(lon, lat), 5000)
                    orderby Geo.Distance(Geo.Centroid(p.Geom), Geometry.Point(lon, lat))
                    select new { p.OsmId, M = Geo.Distance(p.Geom, Geometry.Point(lon, lat)), S = Geo.Simplify(p.Geom, 10) };
                public static object N(Ctx ctx) => ctx.Lake().Query<Poi>().Where(p => p.Geom.ToGeoJson() == "");
                public static object J(Ctx ctx) =>
                    from p in ctx.Lake().Query<Poi>()
                    from d in ctx.Lake().Query<Poi>()
                    where Geo.Within(p.Geom, d.Geom) && p.Category != ""
                    select new { p.OsmId, D = d.OsmId };
                public static object L(Ctx ctx) =>
                    from p in ctx.Lake().Query<Poi>()
                    from d in ctx.Lake().Query<Poi>().Where(d => Geo.DWithin(p.Geom, d.Geom, 10)).DefaultIfEmpty()
                    select new { p.OsmId, D = Geo.Distance(p.Geom, d!.Geom) };
                public static object V() =>
                    from p in Views.From<Poi>()
                    from d in LakeModel.From<Poi>().Where(d => Geo.Intersects(p.Geom, Geo.Bbox(d.Geom))).DefaultIfEmpty()
                    select new { p.OsmId };
            }
            """;
        var tpa = ((string)AppContext.GetData("TRUSTED_PLATFORM_ASSEMBLIES")!).Split(Path.PathSeparator);
        var refs = tpa.Select(p => MetadataReference.CreateFromFile(p)).ToList();
        refs.Add(MetadataReference.CreateFromFile(typeof(Ctx).Assembly.Location));
        var compilation = CSharpCompilation.Create("snippet", [CSharpSyntaxTree.ParseText(source)], refs,
            new CSharpCompilationOptions(OutputKind.DynamicallyLinkedLibrary, nullableContextOptions: NullableContextOptions.Enable));
        Assert.Empty(compilation.GetDiagnostics().Where(d => d.Severity == DiagnosticSeverity.Error));
        ImmutableArray<Diagnostic> d = await compilation.WithAnalyzers([new QueryAnalyzer()]).GetAnalyzerDiagnosticsAsync();
        Assert.Equal(["Geometry.ToGeoJson"], d.Select(x => x.GetMessage().Split(' ')[0]));
    }
}
