// jobsdemo's geodata, the same in the three SDKs: a layer `geo` with districts (boundaries, partitioned by their
// administrative level) and points of interest, two models (the points of interest per district and category, a
// spatial join; each district's area and simplified shape), two entities with a geometry (places and zones) and an
// analytic view of the places per zone (a spatial join: it lives in the analytic copy only). `LoadDistricts` writes
// districts with their boundaries as GeoJSON, `NearPharmacies` reads the ten pharmacies nearest a point within 5 km
// (../../query/geo_near.json).
using System.Text.Json;
using Celobus.Sdk;
using Celobus.Sdk.Geo;

namespace Jobsdemo;

[LakeTable(Layer = "geo", Name = "district", Partition = [nameof(Level)], Key = [nameof(Level), nameof(OsmId)]), Describe("Administrative boundaries, by level.")]
public sealed partial record District(long OsmId, string Name, int Level, Geometry Geom);

[LakeTable(Layer = "geo", Name = "poi", Key = [nameof(OsmId)]), Describe("Points of interest.")]
public sealed partial record Poi(long OsmId, string Category, string? Name, Geometry Geom);

[LakeTable(Layer = "geo", Name = "poi_per_district"), Describe("The points of interest per district of level 6 and category: computed by a spatial join.")]
public sealed partial record PoiPerDistrict(long District, string Category, long N);

[LakeTable(Layer = "geo", Name = "district_shape", Key = [nameof(OsmId)]), Describe("Each district's area and its shape simplified for a map.")]
public sealed partial record DistrictShape(long OsmId, string Name, double Area, Geometry Shape);

[Entity, Describe("A place, where it is known.")]
public sealed partial record Place(Id<Place> Id, string Name, Geometry? Location);

// its area indexed: which zones a point is in is answered from the index
[Entity, Describe("A zone of service.")]
public sealed partial record Zone(Id<Zone> Id, string Name, [Index] Geometry Area);

[View(Name = "place_zone"), Describe("The places in each zone.")]
public sealed partial record PlaceZone(string Zone, long Places);

[Message] public sealed partial record LoadDistrictsRequest(int Rows);
[Message] public sealed partial record LoadDistrictsReply(long Rows);

[Message] public sealed partial record NearPharmaciesRequest;
// the nearest one's id, its distance in metres and its longitude (0: none)
[Message] public sealed partial record NearPharmaciesReply(int Rows, long Nearest, double Metres, double Lon);

public static class Geodata
{
    public static readonly Layer Layer = new("geo") { Title = "Geodata" };

    /// <summary>The points of interest per district of level 6 and category.</summary>
    public static readonly IQueryable<PoiPerDistrict> PoiPerDistrictModel =
        from p in LakeModel.From<Poi>()
        from d in LakeModel.From<District>()
        where Geo.Within(p.Geom, d.Geom) && d.Level == 6
        group p by new { d.OsmId, p.Category } into g
        select new PoiPerDistrict(g.Key.OsmId, g.Key.Category, g.LongCount());

    /// <summary>Each district's area (m²) and its shape simplified to 200 m.</summary>
    public static readonly IQueryable<DistrictShape> DistrictShapeModel =
        from d in LakeModel.From<District>()
        select new DistrictShape(d.OsmId, d.Name, Geo.Area(d.Geom), Geo.Simplify(d.Geom, 200));

    /// <summary>The places counted by the zone they lie in.</summary>
    public static readonly IQueryable<PlaceZone> PlaceZones =
        from p in Views.From<Place>()
        from z in Views.From<Zone>()
        where Geo.Within(p.Location, z.Area)
        group p by z.Name into g
        select new PlaceZone(g.Key, g.LongCount());

    /// <summary>The conformance geo query: the ten pharmacies nearest a point in downtown Los Angeles within 5 km, with their distance.</summary>
    public static IQueryable<Near> GeoNear(Ctx ctx)
    {
        var here = Geometry.Point(-118.2437, 34.0522);
        return (from p in ctx.Lake().Query<Poi>()
                where p.Category == "pharmacy" && Geo.DWithin(p.Geom, here, 5000)
                orderby Geo.Distance(p.Geom, here)
                select new Near(p.OsmId, p.Geom, Geo.Distance(p.Geom, here)))
            .Take(10);
    }

    /// <summary>A row of the conformance geo query.</summary>
    public sealed record Near(long OsmId, Geometry Geom, double Metres);

    /// <summary><paramref name="n"/> districts of level 6: <c>d&lt;i&gt;</c>, a square of 0.01° from -118.265° + 0.01°·i east, 34.045° north.</summary>
    public static IEnumerable<District> Districts(int n)
    {
        for (var i = 0; i < n; i++)
        {
            var w = -118.265 + 0.01 * i;
            var (e, s, north) = (w + 0.01, 34.045, 34.055);
            double[][][] ring = [[[w, s], [e, s], [e, north], [w, north], [w, s]]];
            var geom = Geometry.FromGeoJson(JsonSerializer.Serialize(new { type = "Polygon", coordinates = ring }));
            yield return new District(1000 + i, $"d{i}", 6, geom);
        }
    }

    /// <summary>The layer, its tables, who reads them, the models, the entities and the view.</summary>
    public static Plugin Declare(Plugin p) => p
        .Layer(Layer)
        .LakeTable<District>()
        .LakeRead<District>(JobsdemoPlugin.Member)
        .LakeReadAsSystem<District>()
        .LakeTable<Poi>()
        .LakeRead<Poi>(JobsdemoPlugin.Member)
        .LakeReadAsSystem<Poi>()
        .LakeTable<PoiPerDistrict>()
        .Model(PoiPerDistrictModel)
        .LakeTable<DistrictShape>()
        .Model(DistrictShapeModel)
        .Entity<Place>()
        .Entity<Zone>()
        .View(PlaceZones)
        .Endpoint<LoadDistricts>()
        .Endpoint<NearPharmacies>();
}

/// <summary>Merges <c>Rows</c> districts with their boundaries.</summary>
public sealed class LoadDistricts : Endpoint<LoadDistrictsRequest, LoadDistrictsReply>
{
    public override void Configure(EndpointOptions e) =>
        e.Describe("Writes districts with their boundaries to the lake.").Roles(JobsdemoPlugin.Member);

    public override async Task<LoadDistrictsReply> Handle(Ctx ctx, LoadDistrictsRequest req) =>
        new((await ctx.Lake().Table<District>().MergeAsync(Geodata.Districts(req.Rows))).Rows);
}

/// <summary>The ten pharmacies nearest the point, within 5 km.</summary>
public sealed class NearPharmacies : Endpoint<NearPharmaciesRequest, NearPharmaciesReply>
{
    public override void Configure(EndpointOptions e) =>
        e.Describe("Reads the pharmacies nearest a point.").Roles(JobsdemoPlugin.Member);

    public override async Task<NearPharmaciesReply> Handle(Ctx ctx, NearPharmaciesRequest req)
    {
        var rows = await Geodata.GeoNear(ctx).ToListAsync();
        if (rows.Count == 0) return new NearPharmaciesReply(0, 0, 0, 0);
        var first = rows[0];
        using var geojson = JsonDocument.Parse(first.Geom.ToGeoJson());
        var lon = first.Geom.Type == "Point" ? geojson.RootElement.GetProperty("coordinates")[0].GetDouble() : 0;
        return new NearPharmaciesReply(rows.Count, first.OsmId, first.Metres, lon);
    }
}
