//! jobsdemo's geodata, the same in the three SDKs: a layer `geo` with districts (boundaries, partitioned by their
//! administrative level) and points of interest, two models (the points of interest per district and category, a
//! spatial join; each district's area and simplified shape), two entities with a geometry (places and zones) and an
//! analytic view of the places per zone (a spatial join: it lives in the analytic copy only). `LoadDistricts` writes
//! districts with their boundaries as GeoJSON, `NearPharmacies` reads the ten pharmacies nearest a point within 5 km
//! (`sdk/conformance/query/geo_near.json`).

use celobus_sdk::geo::{Geometry, point};
use celobus_sdk::prelude::*;
use celobus_sdk::query::count;

use crate::MEMBER;

pub const GEO: Layer = Layer::new("geo").title("Geodata");

/// Administrative boundaries, by level.
#[derive(LakeTable, Clone, Debug)]
#[lake(layer = GEO, name = "district", partition(level), key(level, osm_id))]
pub struct District {
    pub osm_id: i64,
    pub name: String,
    pub level: i32,
    pub geom: Geometry,
}

/// Points of interest.
#[derive(LakeTable, Clone, Debug)]
#[lake(layer = GEO, name = "poi", key(osm_id))]
pub struct Poi {
    pub osm_id: i64,
    pub category: String,
    pub name: Option<String>,
    pub geom: Geometry,
}

/// The points of interest per district of level 6 and category: computed by a spatial join.
#[derive(LakeTable, Clone, Debug)]
#[lake(layer = GEO, name = "poi_per_district")]
pub struct PoiPerDistrict {
    pub district: i64,
    pub category: String,
    pub n: i64,
}

/// Each district's area and its shape simplified for a map.
#[derive(LakeTable, Clone, Debug)]
#[lake(layer = GEO, name = "district_shape", key(osm_id))]
pub struct DistrictShape {
    pub osm_id: i64,
    pub name: String,
    pub area: f64,
    pub shape: Geometry,
}

/// A place, where it is known.
#[derive(Entity, Clone, Debug, PartialEq)]
pub struct Place {
    pub id: Id<Place>,
    pub name: String,
    pub location: Option<Geometry>,
}

/// A zone of service.
#[derive(Entity, Clone, Debug, PartialEq)]
pub struct Zone {
    pub id: Id<Zone>,
    pub name: String,
    // its area indexed: which zones a point is in is answered from the index
    #[col(index)]
    pub area: Geometry,
}

/// The places in each zone.
#[derive(View, Clone, Debug)]
#[view(name = "place_zone")]
pub struct PlaceZone {
    pub zone: String,
    pub places: i64,
}

fn poi_per_district() -> Model<PoiPerDistrict> {
    Model::<PoiPerDistrict>::from::<Poi>()
        .join_on::<District>(Poi::geom.within(District::geom))
        .filter(District::level.eq(6))
        .group_by((District::osm_id, Poi::category))
        .col(PoiPerDistrict::district, District::osm_id)
        .col(PoiPerDistrict::category, Poi::category)
        .col(PoiPerDistrict::n, count())
}

fn district_shape() -> Model<DistrictShape> {
    Model::<DistrictShape>::from::<District>()
        .col(DistrictShape::osm_id, District::osm_id)
        .col(DistrictShape::name, District::name)
        .col(DistrictShape::area, District::geom.area())
        .col(DistrictShape::shape, District::geom.simplify(200.0))
}

fn place_zone() -> View<PlaceZone> {
    View::<PlaceZone>::from::<Place>()
        .join_on::<Zone>(Place::location.within(Zone::area))
        .group_by(Zone::name)
        .col(PlaceZone::zone, Zone::name)
        .col(PlaceZone::places, count())
}

/// The conformance geo query: the ten pharmacies nearest a point in downtown Los Angeles within 5 km, with their distance.
pub fn geo_near(ctx: &Ctx) -> celobus_sdk::query::Selected<(i64, Geometry, f64)> {
    let here = point(-118.2437, 34.0522);
    ctx.lake()
        .query::<Poi>()
        .filter(Poi::category.eq("pharmacy".to_string()) & Poi::geom.dwithin(&here, 5000.0))
        .select((Poi::osm_id, Poi::geom, Poi::geom.distance(&here)))
        .order_by(Poi::geom.distance(&here).asc())
        .limit(10)
}

/// `n` districts of level 6: `d<i>`, a square of 0.01° from -118.265° + 0.01°·i east, 34.045° north.
fn districts(n: i32) -> Vec<District> {
    (0..n)
        .map(|i| {
            let w = -118.265 + 0.01 * f64::from(i);
            let (e, s, n) = (w + 0.01, 34.045, 34.055);
            District {
                osm_id: 1000 + i64::from(i),
                name: format!("d{i}"),
                level: 6,
                geom: Geometry::polygon([vec![[w, s], [e, s], [e, n], [w, n], [w, s]]]),
            }
        })
        .collect()
}

#[derive(Message, Clone, Debug)]
pub struct LoadDistrictsRequest {
    pub rows: i32,
}

#[derive(Message, Clone, Debug)]
pub struct LoadDistrictsReply {
    pub rows: i64,
}

/// Merges `rows` districts with their boundaries.
pub async fn load_districts(ctx: Ctx, req: LoadDistrictsRequest) -> Result<LoadDistrictsReply> {
    let written = ctx
        .lake()
        .table::<District>()
        .merge(districts(req.rows))
        .await?;
    Ok(LoadDistrictsReply {
        rows: written.rows as i64,
    })
}

#[derive(Message, Clone, Debug)]
pub struct NearPharmaciesRequest {}

#[derive(Message, Clone, Debug)]
pub struct NearPharmaciesReply {
    pub rows: i32,
    // the nearest one's id, its distance in metres and its longitude (0: none)
    pub nearest: i64,
    pub metres: f64,
    pub lon: f64,
}

/// The ten pharmacies nearest the point, within 5 km.
pub async fn near_pharmacies(ctx: Ctx, _req: NearPharmaciesRequest) -> Result<NearPharmaciesReply> {
    let rows = geo_near(&ctx).all().await?;
    let (nearest, metres, lon) = match rows.first() {
        Some((id, Geometry::Point { coordinates }, m)) => (*id, *m, coordinates.lon),
        Some((id, _, m)) => (*id, *m, 0.0),
        None => (0, 0.0, 0.0),
    };
    Ok(NearPharmaciesReply {
        rows: rows.len() as i32,
        nearest,
        metres,
        lon,
    })
}

/// The layer, its tables, who reads them, the models, the entities and the view.
pub fn declare(p: Plugin) -> Plugin {
    p.layer(GEO)
        .lake_table::<District>()
        .lake_read::<District>([MEMBER])
        .lake_read_as_system::<District>()
        .lake_table::<Poi>()
        .lake_read::<Poi>([MEMBER])
        .lake_read_as_system::<Poi>()
        .lake_table::<PoiPerDistrict>()
        .model(poi_per_district())
        .lake_table::<DistrictShape>()
        .model(district_shape())
        .entity::<Place>()
        .entity::<Zone>()
        .view(place_zone())
        .endpoint(
            Endpoint::new(load_districts)
                .describe("Writes districts with their boundaries to the lake.")
                .roles([MEMBER]),
        )
        .endpoint(
            Endpoint::new(near_pharmacies)
                .describe("Reads the pharmacies nearest a point.")
                .roles([MEMBER]),
        )
}
