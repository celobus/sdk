//! Spatial queries in the SDK: the conditions, terms and joins the builders send, their types, the declarations of
//! models, views and loads with spatial nodes, and geometry rows read back.

use celobus_proto as pb;
use pb::{syscall, syscall_result};
use serde_json::{Value, json};

use super::tests::tree_json;
use crate::db_tests::ctx_with;
use crate::geo::{Geometry, point};
use crate::prelude::*;
use crate::query::count;

const MEMBER: Role = Role::new("member").title("Member");
const GEO: Layer = Layer::new("geo").title("Geodata");

#[derive(LakeTable, Clone, Debug, PartialEq)]
#[lake(layer = GEO, name = "district", partition(level), key(level, osm_id))]
pub struct District {
    pub osm_id: i64,
    pub name: String,
    pub level: i32,
    pub geom: Geometry,
}

#[derive(LakeTable, Clone, Debug, PartialEq)]
#[lake(layer = GEO, name = "poi", key(osm_id))]
pub struct Poi {
    pub osm_id: i64,
    pub category: String,
    pub geom: Geometry,
}

#[derive(LakeTable, Clone, Debug, PartialEq)]
#[lake(layer = GEO, name = "poi_per_district")]
pub struct PoiPerDistrict {
    pub district: i64,
    pub category: String,
    pub n: i64,
}

#[derive(LakeTable, Clone, Debug, PartialEq)]
#[lake(layer = GEO, name = "district_shape", key(osm_id))]
pub struct DistrictShape {
    pub osm_id: i64,
    pub area: f64,
    pub shape: Geometry,
}

#[derive(Entity, Clone, Debug, PartialEq)]
pub struct Customer {
    pub id: Id<Customer>,
    pub name: String,
    pub location: Option<Geometry>,
}

#[derive(Entity, Clone, Debug, PartialEq)]
pub struct Region {
    pub id: Id<Region>,
    pub name: String,
    pub area: Geometry,
}

#[derive(View, Clone, Debug)]
#[view(name = "customer_region")]
pub struct CustomerRegion {
    pub region: Option<String>,
    pub customers: i64,
}

/// The boundaries of the regions, kept in the analytic copy, loaded from the lake.
#[derive(Entity, Clone, Debug, PartialEq)]
#[entity(storage = olap, key(osm_id))]
pub struct Boundary {
    pub id: Id<Boundary>,
    pub osm_id: i64,
    pub shape: Geometry,
}

fn col(s: &str, f: &str) -> Value {
    json!({ "column": { "source": s, "field": f } })
}

fn here() -> Geometry {
    point(-118.2437, 34.0522)
}

fn here_literal() -> Value {
    json!({ "literal": { "geometryGeojson": r#"{"type":"Point","coordinates":[-118.2437,34.0522]}"# } })
}

#[test]
fn a_nearest_query_sends_its_spatial_nodes_typed() {
    let ctx = Ctx::test("geo", "1.0.0");
    let q: crate::query::Selected<(i64, Geometry, f64)> = ctx
        .lake()
        .query::<Poi>()
        .filter(Poi::category.eq("pharmacy".to_string()) & Poi::geom.dwithin(here(), 5000))
        .select((Poi::osm_id, Poi::geom, Poi::geom.distance(here())))
        .order_by(Poi::geom.distance(here()).asc())
        .limit(10);
    let t = tree_json(q.tree());
    assert_eq!(
        t["filter"]["and"]["items"][1],
        json!({ "spatial": { "subject": col("poi", "geom"),
                             "dwithin": { "other": here_literal(), "metres": 5000 } } })
    );
    let distance = json!({ "geo": { "subject": col("poi", "geom"), "distance": here_literal() } });
    assert_eq!(t["select"][2], json!({ "term": distance }));
    assert_eq!(t["order"][0], json!({ "term": distance }));
}

#[test]
fn every_condition_and_term_has_its_node() {
    let ctx = Ctx::test("geo", "1.0.0");
    let box_ = District::geom.in_box(170.5, -10.0, -170.25, 10.0);
    let q = ctx
        .lake()
        .query::<District>()
        .filter(
            box_ | District::geom.contains(here())
                | District::geom.intersects(here())
                | !District::geom.within(here())
                | District::geom.area().gt(1_000_000),
        )
        .select((
            District::geom.centroid().distance(here()),
            District::geom.length(),
            District::geom.bbox(),
            District::geom.simplify(200),
        ));
    let t = tree_json(q.tree());
    let items = &t["filter"]["or"]["items"][0]["or"]["items"][0]["or"]["items"][0]["or"]["items"];
    assert_eq!(
        items[0],
        json!({ "spatial": { "subject": col("district", "geom"),
                             "inBox": { "west": 170.5, "south": -10, "east": -170.25, "north": 10 } } })
    );
    assert_eq!(
        items[1]["spatial"]["contains"],
        here_literal(),
        "the text search `contains` is a text's only"
    );
    let area = json!({ "geo": { "subject": col("district", "geom"), "area": {} } });
    assert_eq!(
        t["filter"]["or"]["items"][1],
        json!({ "compare": { "left": area, "op": "GT", "values": [{ "doubleValue": 1000000.0 }] } })
    );
    // a term of a term: the distance from the centroid
    assert_eq!(
        t["select"][0]["term"],
        json!({ "geo": { "subject": { "geo": { "subject": col("district", "geom"), "centroid": {} } },
                         "distance": here_literal() } })
    );
    assert_eq!(t["select"][1]["term"]["geo"]["length"], json!({}));
    assert_eq!(t["select"][2]["term"]["geo"]["bbox"], json!({}));
    assert_eq!(t["select"][3]["term"]["geo"]["simplify"], json!(200));
    // a text column keeps its text search
    let _ = District::name.contains("Tbil");
}

#[test]
fn a_spatial_join_has_its_condition_and_a_left_one_reads_optional() {
    let ctx = Ctx::test("geo", "1.0.0");
    let q: crate::query::Selected<(Option<String>, Option<f64>, i64)> = ctx
        .analytics()
        .query::<Customer>()
        .left_join_on::<Region>(Customer::location.within(Region::area))
        .group_by(Region::name)
        .select((
            Region::name,
            Region::area.centroid().distance(here()),
            count(),
        ));
    let t = tree_json(q.tree());
    assert_eq!(
        t["sources"][1],
        json!({ "entity": "region", "alias": "region", "join": "LEFT",
                "spatialOn": { "subject": col("customer", "location"), "within": { "term": col("region", "area") } } })
    );
    // an alias: a second region joined on a spatial condition, its measures optional as the alias is left
    let near = crate::query::alias::<Region>("near").left();
    let q: crate::query::Selected<(String, Option<f64>)> = ctx
        .analytics()
        .query::<Customer>()
        .join_on_as(
            &near,
            Customer::location.dwithin(near.col(Region::area), 1000),
        )
        .select((Customer::name, near.col(Region::area).area()));
    let t = tree_json(q.tree());
    assert_eq!(
        t["sources"][1]["spatialOn"]["dwithin"],
        json!({ "other": { "term": col("near", "area") }, "metres": 1000 })
    );
    assert_eq!(t["sources"][1]["join"], "LEFT");
    // an optional geometry measures to an optional number
    let _: crate::query::Selected<Option<f64>> = ctx
        .analytics()
        .query::<Customer>()
        .select(Customer::location.distance(here()));
}

#[test]
fn models_views_and_loads_declare_spatial_nodes() {
    let model = Model::<PoiPerDistrict>::from::<Poi>()
        .join_on::<District>(Poi::geom.within(District::geom))
        .filter(District::level.eq(6))
        .group_by((District::osm_id, Poi::category))
        .col(PoiPerDistrict::district, District::osm_id)
        .col(PoiPerDistrict::category, Poi::category)
        .col(PoiPerDistrict::n, count());
    let shape = Model::<DistrictShape>::from::<District>()
        .col(DistrictShape::osm_id, District::osm_id)
        .col(DistrictShape::area, District::geom.area())
        .col(DistrictShape::shape, District::geom.simplify(200.0));
    let view = View::<CustomerRegion>::from::<Customer>()
        .left_join_on::<Region>(Customer::location.within(Region::area))
        .filter(Customer::location.dwithin(here(), 50_000.5))
        .group_by(Region::name)
        .col(CustomerRegion::region, Region::name)
        .col(CustomerRegion::customers, count());
    let load = Load::<Boundary>::from::<DistrictShape>()
        .col(Boundary::osm_id, DistrictShape::osm_id)
        .col(Boundary::shape, DistrictShape::shape.simplify(50));
    let plugin = Plugin::new("geo", "1.0.0")
        .role(MEMBER)
        .layer(GEO)
        .lake_table::<District>()
        .lake_read_as_system::<District>()
        .lake_table::<Poi>()
        .lake_read_as_system::<Poi>()
        .lake_table::<PoiPerDistrict>()
        .model(model)
        .lake_table::<DistrictShape>()
        .lake_read_as_system::<DistrictShape>()
        .model(shape)
        .entity::<Customer>()
        .access::<Customer>(Access::build(|a| {
            a.read(MEMBER);
        }))
        .entity::<Region>()
        .access::<Region>(Access::build(|a| {
            a.read(MEMBER);
        }))
        .view(view)
        .entity::<Boundary>()
        .access::<Boundary>(Access::build(|a| {
            a.read(MEMBER);
        }))
        .load(load);
    let json: Value = serde_json::from_str(&plugin.describe_json().unwrap()).unwrap();
    let models = json["lake_models"].as_array().unwrap();
    assert_eq!(
        models[0]["sources"][1],
        json!({ "entity": "district", "alias": "district", "join": "inner",
                "spatial_on": { "subject": col("poi", "geom"), "within": { "term": col("district", "geom") } } })
    );
    assert_eq!(
        models[1]["columns"][1],
        json!({ "name": "area", "value": { "geo": { "subject": col("district", "geom"), "area": {} } } })
    );
    // a whole double prints as an integer, as the other SDKs print it
    assert_eq!(
        models[1]["columns"][2]["value"]["geo"]["simplify"],
        json!(200)
    );
    let v = &json["views"][0];
    assert_eq!(v["analytic_only"], true, "{v}");
    assert_eq!(
        v["filter"],
        json!({ "spatial": { "subject": col("customer", "location"), "dwithin": {
            "other": { "literal": { "geojson": { "type": "Point", "coordinates": [-118.2437, 34.0522] } } },
            "metres": 50000.5 } } })
    );
    assert_eq!(
        json["loads"][0]["columns"][1]["value"]["geo"]["simplify"],
        json!(50)
    );
    let fields = |name: &str| {
        json["lake_tables"]
            .as_array()
            .unwrap()
            .iter()
            .chain(json["entities"].as_array().unwrap())
            .find(|t| t["name"] == name)
            .cloned()
            .unwrap()
    };
    assert!(fields("district").is_object());
    let customer = fields("customer");
    assert_eq!(customer["fields"][2]["type"], "geometry");
    assert_eq!(customer["fields"][2]["optional"], true);
    // the platform's check reads the same
    let checked = celobus_descriptor::check(json.to_string().as_bytes());
    assert!(checked.is_ok(), "{:?}", checked.err());
}

#[tokio::test]
async fn geometries_come_back_as_values_and_go_as_geojson() {
    let (ctx, seen) = ctx_with(|call| match call {
        syscall::Call::Query(_) => Ok(crate::db_tests::rows(&[json!([
            "1001",
            { "type": "Point", "coordinates": [-118.2442, 34.0524] },
            48.25
        ])])),
        syscall::Call::LakeWrite(w) => Ok(syscall_result::Result::LakeWritten(pb::LakeWritten {
            write: 1,
            rows: w.rows.len() as u64,
            committed: w.last,
            skipped: false,
            ..Default::default()
        })),
        _ => Err(("invalid: no".into(), None)),
    });
    let rows = ctx
        .lake()
        .query::<Poi>()
        .select((Poi::osm_id, Poi::geom, Poi::geom.distance(here())))
        .all()
        .await
        .unwrap();
    assert_eq!(rows, vec![(1001, point(-118.2442, 34.0524), 48.25)]);
    let square = Geometry::polygon([vec![[0.5, 0.5], [1.5, 0.5], [1.5, 1.5], [0.5, 0.5]]]);
    ctx.lake()
        .table::<District>()
        .merge([District {
            osm_id: 7,
            name: "d".into(),
            level: 6,
            geom: square.clone(),
        }])
        .await
        .unwrap();
    let calls = seen.lock().unwrap().clone();
    let syscall::Call::LakeWrite(w) = &calls[1] else {
        panic!("{calls:?}")
    };
    let row: Value = serde_json::from_slice(&w.rows[0]).unwrap();
    assert_eq!(row["geom"], serde_json::to_value(&square).unwrap());
    assert_eq!(row["geom"]["type"], "Polygon");
}
