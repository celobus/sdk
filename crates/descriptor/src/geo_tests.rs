use serde_json::{Value, json};

use super::*;

fn field(name: &str, n: u32, ty: &str) -> Value {
    json!({ "name": name, "number": n, "type": ty, "repeated": false, "optional": false, "description": "" })
}

fn col(source: &str, field: &str) -> Value {
    json!({ "column": { "source": source, "field": field } })
}

fn term(source: &str, field: &str) -> Value {
    json!({ "term": col(source, field) })
}

fn point() -> Value {
    json!({ "literal": { "geojson": { "type": "Point", "coordinates": [-118.24, 34.05] } } })
}

/// `atlas`: customers with a location, regions (stored in OLAP, loaded from the lake's districts, simplified),
/// districts and points of interest in the lake, a model counting the points per district (a spatial join), and
/// views: customers in their region (a spatial join), customers near a point, and a plain list of customers.
fn atlas() -> Value {
    json!({
      "schema": 1, "id": "atlas", "version": "1.0.0",
      "roles": [{ "name": "viewer", "title": "Viewer" }],
      "messages": [
        { "name": "DistrictRow", "kind": "message", "description": "",
          "fields": [field("osm_id", 1, "int64"), field("name", 2, "string"), field("level", 3, "int32"),
                     field("geom", 4, "geometry")] },
        { "name": "PoiRow", "kind": "message", "description": "",
          "fields": [field("osm_id", 1, "int64"), field("category", 2, "string"), field("geom", 3, "geometry")] },
        { "name": "PoiPerDistrict", "kind": "message", "description": "",
          "fields": [field("district", 1, "int64"), field("category", 2, "string"), field("n", 3, "int64")] },
        { "name": "CustomerRegion", "kind": "message", "description": "",
          "fields": [field("customer", 1, "ref:atlas.customer"), field("region", 2, "string"),
                     field("area", 3, "double"), field("shape", 4, "geometry")] },
        { "name": "Near", "kind": "message", "description": "",
          "fields": [field("customer", 1, "ref:atlas.customer"), field("metres", 2, "double")] },
        { "name": "Names", "kind": "message", "description": "",
          "fields": [field("customer", 1, "ref:atlas.customer"), field("name", 2, "string")] }
      ],
      "entities": [
        { "name": "customer", "message": "Customer", "key": "uuid", "label": "name",
          "fields": [field("id", 1, "ref:atlas.customer"), field("name", 2, "string"),
                     field("location", 3, "geometry")],
          "access": { "read": "authenticated" } },
        { "name": "region", "message": "Region", "key": "uuid", "storage": "olap", "olap_key": ["code"],
          "fields": [field("id", 1, "ref:atlas.region"), field("code", 2, "string"), field("geom", 3, "geometry")],
          "access": { "read": "authenticated" } }
      ],
      "layers": [{ "name": "geo", "title": "Geodata" }],
      "lake_tables": [
        { "name": "district", "layer": "geo", "message": "DistrictRow", "partition": ["level"], "key": ["level", "osm_id"],
          "read": ["viewer"], "system_read": true },
        { "name": "poi", "layer": "geo", "message": "PoiRow", "key": ["osm_id"], "read": ["viewer"],
          "system_read": true },
        { "name": "poi_per_district", "layer": "geo", "message": "PoiPerDistrict", "read": ["viewer"] }
      ],
      "lake_models": [
        { "table": "poi_per_district",
          "sources": [{ "entity": "poi", "alias": "p" },
                      { "entity": "district", "alias": "d", "join": "inner",
                        "spatial_on": { "subject": col("p", "geom"), "within": term("d", "geom") } }],
          "filter": { "compare": { "left": col("d", "level"), "op": "eq", "values": [6] } },
          "group_by": [{ "source": "d", "field": "osm_id" }, { "source": "p", "field": "category" }],
          "columns": [
            { "name": "district", "value": col("d", "osm_id") },
            { "name": "category", "value": col("p", "category") },
            { "name": "n", "value": { "aggregate": { "fn": "count" } } }
          ] }
      ],
      "loads": [
        { "entity": "region",
          "sources": [{ "entity": "district", "alias": "d" }],
          "filter": { "compare": { "left": col("d", "level"), "op": "eq", "values": [4] } },
          "columns": [
            { "name": "code", "value": col("d", "name") },
            { "name": "geom", "value": { "geo": { "subject": col("d", "geom"), "simplify": 100.0 } } }
          ] }
      ],
      "views": [
        { "name": "customer_region", "message": "CustomerRegion", "description": "",
          "sources": [{ "entity": "customer", "alias": "c" },
                      { "entity": "region", "alias": "r", "join": "left",
                        "spatial_on": { "subject": col("c", "location"), "within": term("r", "geom") } }],
          "columns": [
            { "name": "customer", "value": col("c", "id") },
            { "name": "region", "value": col("r", "code") },
            { "name": "area", "value": { "geo": { "subject": col("r", "geom"), "area": {} } } },
            { "name": "shape", "value": { "geo": { "subject": col("r", "geom"), "simplify": 200.0 } } }
          ] },
        { "name": "near", "message": "Near", "description": "",
          "sources": [{ "entity": "customer", "alias": "c" }],
          "filter": { "and": [
            { "spatial": { "subject": col("c", "location"), "dwithin": { "other": point(), "metres": 5000.0 } } },
            { "spatial": { "subject": col("c", "location"), "in_box": { "west": 40.0, "south": 40.0, "east": 46.0, "north": 43.0 } } }
          ] },
          "columns": [
            { "name": "customer", "value": col("c", "id") },
            { "name": "metres", "value": { "geo": { "subject": col("c", "location"), "distance": point() } } }
          ] },
        { "name": "names", "message": "Names", "description": "",
          "sources": [{ "entity": "customer", "alias": "c" }],
          "columns": [
            { "name": "customer", "value": col("c", "id") },
            { "name": "name", "value": col("c", "name") }
          ] }
      ]
    })
}

fn codes(v: &Value) -> Vec<(&'static str, String)> {
    let d = parse(v.to_string().as_bytes()).unwrap();
    validate(&d).into_iter().map(|e| (e.code, e.path)).collect()
}

fn after(f: impl FnOnce(&mut Value)) -> Vec<&'static str> {
    let mut v = atlas();
    f(&mut v);
    let mut c: Vec<&'static str> = codes(&v).into_iter().map(|(c, _)| c).collect();
    c.dedup();
    c
}

fn view<'a>(v: &'a mut Value, name: &str) -> &'a mut Value {
    v["views"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|x| x["name"] == name)
        .unwrap()
}

#[test]
fn geometry_columns_spatial_joins_and_terms_check() {
    assert_eq!(codes(&atlas()), vec![]);
    assert!(check(atlas().to_string().as_bytes()).is_ok());
    assert_eq!(
        FieldType::parse("geometry"),
        Some(FieldType::Scalar("geometry"))
    );
    let d = parse(atlas().to_string().as_bytes()).unwrap();
    let t = d.lake_tables.iter().find(|t| t.name == "district").unwrap();
    let geom = lake::columns(&d, t).unwrap().pop().unwrap();
    assert_eq!(geom.ty, lake::ColumnType::Geometry);
}

#[test]
fn a_view_with_a_spatial_node_is_analytic_only() {
    let d = parse(atlas().to_string().as_bytes()).unwrap();
    let only: Vec<(&str, bool)> = d
        .views
        .iter()
        .map(|v| (v.name.as_str(), v.analytic_only))
        .collect();
    assert_eq!(
        only,
        [("customer_region", true), ("near", true), ("names", false)]
    );
    // written when set, left out otherwise, and read back the same
    let out = serde_json::to_value(&d).unwrap();
    assert_eq!(out["views"][0]["analytic_only"], json!(true));
    assert!(out["views"][2].get("analytic_only").is_none());
    let again: Descriptor = serde_json::from_value(out).unwrap();
    assert_eq!(again.views, d.views);
    // derived, never declared: a value in the JSON is replaced
    let mut v = atlas();
    view(&mut v, "names")["analytic_only"] = json!(true);
    view(&mut v, "near")["analytic_only"] = json!(false);
    let d = parse(v.to_string().as_bytes()).unwrap();
    assert!(!d.views[2].analytic_only && d.views[1].analytic_only);
    // a geometry column alone is no spatial node
    let mut v = atlas();
    view(&mut v, "names")["columns"][1]["value"] = col("c", "location");
    let mut m = v["messages"][5].clone();
    m["fields"][1]["type"] = json!("geometry");
    v["messages"][5] = m;
    let d = parse(v.to_string().as_bytes()).unwrap();
    assert!(!d.views[2].analytic_only);
    assert_eq!(validate(&d), vec![]);
}

#[test]
fn an_analytic_only_view_is_read_by_analytic_only_views() {
    let mut v = atlas();
    view(&mut v, "names")["sources"] = json!([{ "entity": "customer_region", "alias": "x" }]);
    view(&mut v, "names")["columns"] = json!([
        { "name": "customer", "value": col("x", "customer") },
        { "name": "name", "value": col("x", "region") }
    ]);
    let errors = codes(&v);
    assert_eq!(
        errors,
        [("E_VIEW_ANALYTIC_ONLY", "views[names]".to_string())]
    );
    // in an exists too
    let mut v = atlas();
    view(&mut v, "names")["filter"] = json!({ "exists": { "entity": "customer_region", "alias": "x",
        "filter": { "compare": { "left": col("x", "customer"), "op": "eq", "right": col("c", "id") } } } });
    assert_eq!(
        codes(&v).into_iter().map(|(c, _)| c).collect::<Vec<_>>(),
        ["E_VIEW_ANALYTIC_ONLY"]
    );
    // a view with a spatial node of its own reads it
    let mut v = atlas();
    let names = view(&mut v, "names");
    names["sources"] = json!([{ "entity": "customer_region", "alias": "x" }]);
    names["filter"] = json!({ "spatial": { "subject": col("x", "shape"), "intersects": point() } });
    names["columns"] = json!([
        { "name": "customer", "value": col("x", "customer") },
        { "name": "name", "value": col("x", "region") }
    ]);
    assert_eq!(codes(&v), vec![]);
    // a model over entities and views reads it (in the analytic engine)
    let mut v = atlas();
    v["capabilities"] = json!([{ "name": "authz:bypass", "reason": "models",
        "on": [{ "entity": "customer", "ops": ["read"] }, { "entity": "region", "ops": ["read"] }] }]);
    v["messages"].as_array_mut().unwrap().push(
        json!({ "name": "Copy", "kind": "message", "description": "",
            "fields": [field("customer", 1, "ref:atlas.customer"), field("region", 2, "string")] }),
    );
    v["lake_tables"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "copy", "layer": "geo", "message": "Copy" }));
    v["lake_models"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "table": "copy",
        "sources": [{ "entity": "customer_region", "alias": "x" }],
        "columns": [{ "name": "customer", "value": col("x", "customer") },
                    { "name": "region", "value": col("x", "region") }] }));
    assert_eq!(codes(&v), vec![]);
}

#[test]
fn a_geometry_is_no_partition_key_or_olap_key() {
    assert_eq!(
        after(|v| v["lake_tables"][0]["partition"] = json!(["geom"])),
        ["E_LAKE_PARTITION"]
    );
    assert_eq!(
        after(|v| v["lake_tables"][0]["key"] = json!(["geom"])),
        ["E_LAKE_KEY"]
    );
    assert_eq!(
        after(|v| v["entities"][1]["olap_key"] = json!(["geom"])),
        ["E_OLAP_KEY"]
    );
    let mut v = atlas();
    v["lake_tables"][0]["partition"] = json!(["geom"]);
    let d = parse(v.to_string().as_bytes()).unwrap();
    let e = validate(&d);
    assert!(
        e[0].message
            .contains("a geometry cannot be a partition column")
    );
}

#[test]
fn a_geometry_is_indexed_on_its_own_and_never_unique() {
    // an index of the geometry itself, on an ordinary entity and on one stored in OLAP
    assert_eq!(
        after(|v| {
            v["entities"][0]["fields"][2]["index"] = json!(true);
            v["entities"][1]["fields"][2]["index"] = json!(true);
        }),
        Vec::<&str>::new()
    );
    assert_eq!(
        after(|v| v["entities"][0]["fields"][2]["unique"] = json!(true)),
        ["E_UNIQUE_TYPE"]
    );
    assert_eq!(
        after(|v| v["entities"][0]["indexes"] =
            json!([{ "columns": [{ "name": "name" }, { "name": "location" }] }])),
        ["E_IDX_COLUMN"]
    );
    let mut v = atlas();
    v["entities"][0]["indexes"] = json!([{ "columns": [{ "name": "location" }] }]);
    let d = parse(v.to_string().as_bytes()).unwrap();
    assert!(
        validate(&d)[0]
            .message
            .contains("a geometry is indexed on its own")
    );
    // a lake table's column takes no index (its message's field takes no modifier)
    assert_eq!(
        after(|v| v["messages"][0]["fields"][3]["index"] = json!(true)),
        ["E_COL_MODIFIER"]
    );
}

#[test]
fn spatial_nodes_take_geometries() {
    // a condition on a text
    assert_eq!(
        after(|v| view(v, "near")["filter"]["and"][0]["spatial"]["subject"] = col("c", "name")),
        ["E_VIEW_SPATIAL_TYPE"]
    );
    // an operand that is no geometry
    assert_eq!(
        after(|v| view(v, "near")["columns"][1]["value"]["geo"]["distance"] = term("c", "name")),
        ["E_VIEW_SPATIAL_TYPE"]
    );
    // a term over a number
    assert_eq!(
        after(
            |v| view(v, "customer_region")["columns"][2]["value"]["geo"]["subject"] =
                json!({ "geo": { "subject": col("r", "geom"), "area": {} } })
        ),
        ["E_VIEW_SPATIAL_TYPE"]
    );
    // a geometry-valued term composes
    assert_eq!(
        after(
            |v| view(v, "customer_region")["columns"][2]["value"]["geo"]["subject"] =
                json!({ "geo": { "subject": col("r", "geom"), "centroid": {} } })
        ),
        Vec::<&str>::new()
    );
    // a model's and a load's
    assert_eq!(
        after(
            |v| v["lake_models"][0]["sources"][1]["spatial_on"]["subject"] = col("p", "category")
        ),
        ["E_LAKE_MODEL_SPATIAL_TYPE"]
    );
    assert_eq!(
        after(|v| v["loads"][0]["columns"][1]["value"]["geo"]["subject"] = col("d", "name")),
        ["E_LOAD_SPATIAL_TYPE"]
    );
    // a geometry is not compared as a value, but is_null holds
    assert_eq!(
        after(|v| view(v, "names")["filter"] =
            json!({ "compare": { "left": col("c", "location"), "op": "eq", "values": ["x"] } })),
        ["E_VIEW_TYPE"]
    );
    assert_eq!(
        after(|v| view(v, "names")["filter"] =
            json!({ "compare": { "left": col("c", "location"), "op": "is_null" } })),
        Vec::<&str>::new()
    );
    // exactly one test, exactly one function
    assert_eq!(
        after(|v| view(v, "near")["filter"]["and"][0]["spatial"]["within"] = point()),
        ["E_VIEW_FILTER"]
    );
    assert_eq!(
        after(|v| view(v, "near")["columns"][1]["value"]["geo"]["area"] = json!({})),
        ["E_VIEW_TERM"]
    );
}

#[test]
fn a_spatial_join_joins_one_geometry_of_each_side() {
    let on =
        |v: &mut Value| -> Value { view(v, "customer_region")["sources"][1]["spatial_on"].clone() };
    let set = |v: &mut Value, x: Value| view(v, "customer_region")["sources"][1]["spatial_on"] = x;
    // both sides of one source
    assert_eq!(
        after(|v| {
            let mut x = on(v);
            x["within"] = term("c", "location");
            set(v, x)
        }),
        ["E_VIEW_SPATIAL_JOIN"]
    );
    // a literal, a box
    assert_eq!(
        after(|v| {
            let mut x = on(v);
            x["within"] = point();
            set(v, x)
        }),
        ["E_VIEW_SPATIAL_JOIN"]
    );
    assert_eq!(
        after(|v| set(
            v,
            json!({ "subject": col("r", "geom"),
            "in_box": { "west": 0.0, "south": 0.0, "east": 1.0, "north": 1.0 } })
        )),
        ["E_VIEW_SPATIAL_JOIN"]
    );
    // either direction, and dwithin, join
    assert_eq!(
        after(|v| set(
            v,
            json!({ "subject": col("r", "geom"), "contains": term("c", "location") })
        )),
        Vec::<&str>::new()
    );
    assert_eq!(
        after(|v| set(
            v,
            json!({ "subject": col("c", "location"),
            "dwithin": { "other": term("r", "geom"), "metres": 1000.0 } })
        )),
        Vec::<&str>::new()
    );
    // left and right too
    assert_eq!(
        after(|v| {
            let s = &mut view(v, "customer_region")["sources"][1];
            s["left"] = json!({ "source": "c", "field": "id" });
            s["right"] = json!({ "source": "r", "field": "id" });
        }),
        ["E_VIEW_SPATIAL_JOIN"]
    );
    // a model's and a load's
    assert_eq!(
        after(|v| v["lake_models"][0]["sources"][1]["spatial_on"]["within"] = term("p", "geom")),
        ["E_LAKE_MODEL_SPATIAL_JOIN"]
    );
    assert_eq!(
        after(
            |v| v["loads"][0]["sources"] = json!([{ "entity": "district", "alias": "d" },
            { "entity": "poi", "alias": "p", "join": "inner",
              "spatial_on": { "subject": col("p", "geom"), "within": point() } }])
        ),
        ["E_LOAD_SPATIAL_JOIN"]
    );
    // a geometry is no equality join
    assert_eq!(
        after(
            |v| v["lake_models"][0]["sources"][1] = json!({ "entity": "district", "alias": "d", "join": "inner",
            "left": { "source": "p", "field": "geom" }, "right": { "source": "d", "field": "geom" } })
        ),
        ["E_LAKE_MODEL_JOIN"]
    );
}

#[test]
fn spatial_values_are_in_range_and_literals_parse() {
    let dwithin = |m: f64| {
        after(move |v| {
            view(v, "near")["filter"]["and"][0]["spatial"]["dwithin"]["metres"] = json!(m)
        })
    };
    assert_eq!(dwithin(0.0), ["E_VIEW_SPATIAL_VALUE"]);
    assert_eq!(dwithin(-5.0), ["E_VIEW_SPATIAL_VALUE"]);
    assert_eq!(dwithin(20_037_510.0), ["E_VIEW_SPATIAL_VALUE"]);
    assert_eq!(dwithin(20_037_509.0), Vec::<&str>::new());
    let bx =
        |b: Value| after(move |v| view(v, "near")["filter"]["and"][1]["spatial"]["in_box"] = b);
    assert_eq!(
        bx(json!({ "west": 0.0, "south": 10.0, "east": 1.0, "north": 5.0 })),
        ["E_VIEW_SPATIAL_VALUE"]
    );
    assert_eq!(
        bx(json!({ "west": -200.0, "south": 0.0, "east": 1.0, "north": 5.0 })),
        ["E_VIEW_SPATIAL_VALUE"]
    );
    assert_eq!(
        bx(json!({ "west": 0.0, "south": 0.0, "east": 1.0, "north": 95.0 })),
        ["E_VIEW_SPATIAL_VALUE"]
    );
    // across ±180
    assert_eq!(
        bx(json!({ "west": 170.0, "south": 60.0, "east": -170.0, "north": 70.0 })),
        Vec::<&str>::new()
    );
    let lit = |l: Value| {
        after(move |v| {
            view(v, "near")["filter"]["and"][0]["spatial"]["dwithin"]["other"] =
                json!({ "literal": l })
        })
    };
    assert_eq!(
        lit(
            json!({ "geojson": { "type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1], [0, 1]]] } })
        ),
        ["E_VIEW_SPATIAL_VALUE"]
    );
    assert_eq!(
        lit(json!({ "geojson": "not json" })),
        ["E_VIEW_SPATIAL_VALUE"]
    );
    assert_eq!(
        lit(json!({ "geojson": "{\"type\":\"Point\",\"coordinates\":[1,2]}" })),
        Vec::<&str>::new()
    );
    assert_eq!(
        lit(json!({ "wkb": "AQEAAAAAAAAAAADwPwAAAAAAAABA" })),
        Vec::<&str>::new()
    );
    assert_eq!(
        lit(json!({ "wkb": "AQEAAAAAAAAAAADwPw" })),
        ["E_VIEW_SPATIAL_VALUE"]
    );
    // simplify above 0
    assert_eq!(
        after(
            |v| view(v, "customer_region")["columns"][3]["value"]["geo"]["simplify"] = json!(0.0)
        ),
        ["E_VIEW_SPATIAL_VALUE"]
    );
    // a model's and a load's
    assert_eq!(
        after(
            |v| v["lake_models"][0]["sources"][1]["spatial_on"] = json!({ "subject": col("p", "geom"),
            "dwithin": { "other": term("d", "geom"), "metres": 0.0 } })
        ),
        ["E_LAKE_MODEL_SPATIAL_VALUE"]
    );
    assert_eq!(
        after(|v| v["loads"][0]["columns"][1]["value"]["geo"]["simplify"] = json!(-1.0)),
        ["E_LOAD_SPATIAL_VALUE"]
    );
}

#[test]
fn a_geometry_is_never_a_group_key() {
    assert_eq!(
        after(|v| v["lake_models"][0]["group_by"][0] = json!({ "source": "d", "field": "geom" })),
        ["E_LAKE_MODEL_GEOMETRY_GROUP", "E_LAKE_MODEL_GROUP"]
    );
    // a grouped view with a geometry column or a spatial term
    let grouped = |v: &mut Value, value: Value, ty: &str| {
        let names = view(v, "names");
        names["group_by"] = json!([{ "source": "c", "field": "id" }]);
        names["columns"][1]["value"] = value;
        v["messages"][5]["fields"][1]["type"] = json!(ty);
    };
    assert_eq!(
        after(|v| grouped(v, col("c", "location"), "geometry")),
        ["E_VIEW_GEOMETRY_GROUP"]
    );
    assert_eq!(
        after(|v| grouped(
            v,
            json!({ "geo": { "subject": col("c", "location"), "area": {} } }),
            "double"
        )),
        ["E_VIEW_GEOMETRY_GROUP"]
    );
    assert_eq!(
        after(|v| {
            view(v, "names")["group_by"] = json!([{ "source": "c", "field": "location" }]);
        }),
        ["E_VIEW_GEOMETRY_GROUP", "E_VIEW_GROUP"]
    );
    assert_eq!(
        after(|v| {
            v["loads"][0]["group_by"] = json!([{ "source": "d", "field": "name" }]);
        }),
        ["E_LOAD_GEOMETRY_GROUP"]
    );
    // nor aggregated
    assert_eq!(
        after(
            |v| v["lake_models"][0]["columns"][2]["value"] = json!({ "aggregate": { "fn": "count_distinct", "column": { "source": "p", "field": "geom" } } })
        ),
        ["E_LAKE_MODEL_TERM"]
    );
}

#[test]
fn a_masked_geometry_under_a_spatial_node_is_named() {
    let mut v = atlas();
    v["capabilities"] = json!([{ "name": "authz:bypass", "reason": "models",
        "on": [{ "entity": "customer", "ops": ["read"] }] }]);
    v["entities"][0]["access"]["masks"] = json!([{ "field": "location", "roles": ["viewer"] }]);
    v["entities"][0]["fields"][2]["optional"] = json!(true);
    v["messages"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "Ids", "kind": "message", "description": "",
            "fields": [field("customer", 1, "ref:atlas.customer")] }));
    v["lake_tables"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "ids", "layer": "geo", "message": "Ids" }));
    v["lake_models"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "table": "ids",
        "sources": [{ "entity": "customer", "alias": "c" }],
        "filter": { "spatial": { "subject": col("c", "location"), "intersects": point() } },
        "columns": [{ "name": "customer", "value": col("c", "id") }] }));
    let errors: Vec<&str> = codes(&v).into_iter().map(|(c, _)| c).collect();
    assert_eq!(errors, ["E_LAKE_MODEL_MASKED"]);
}

#[test]
fn the_contract_writes_a_geometry_as_geojson() {
    let d = parse(atlas().to_string().as_bytes()).unwrap();
    let p = proto::to_proto(&d, None);
    assert!(p.contains("google.protobuf.Value"), "{p}");
    assert!(p.contains("geometry: a GeoJSON geometry"), "{p}");
}
