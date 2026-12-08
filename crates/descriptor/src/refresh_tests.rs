use serde_json::{Value, json};

use super::*;
use crate::refresh::{self, Mode, Node, NodeKind, Policy, Source};

fn field(name: &str, n: u32, ty: &str) -> Value {
    json!({ "name": name, "number": n, "type": ty, "repeated": false, "optional": false, "description": "" })
}

fn col(source: &str, field: &str) -> Value {
    json!({ "column": { "source": source, "field": field } })
}

/// `retail`: the raw lake table `sales`, the model `daily` over it, the entity `store_metric` stored in OLAP loaded from
/// `daily`, and the model `store_copy` over the entity `store`.
fn retail() -> Value {
    json!({
      "schema": 1, "id": "retail", "version": "1.0.0",
      "messages": [
        { "name": "Sale", "kind": "message", "description": "",
          "fields": [field("day", 1, "date"), field("metric", 2, "string"), field("value", 3, "string")] },
        { "name": "Daily", "kind": "message", "description": "",
          "fields": [field("day", 1, "date"), field("metric", 2, "string"), field("value", 3, "string")] },
        { "name": "StoreCopy", "kind": "message", "description": "",
          "fields": [field("name", 1, "string")] }
      ],
      "capabilities": [{ "name": "authz:bypass", "reason": "the copy of stores",
                         "on": [{ "entity": "store", "ops": ["read"] }] }],
      "entities": [
        { "name": "store", "message": "Store", "key": "uuid", "label": "name",
          "fields": [field("id", 1, "ref:retail.store"), field("name", 2, "string")],
          "access": { "read": "authenticated" } },
        { "name": "store_metric", "message": "StoreMetric", "key": "uuid", "storage": "olap",
          "olap_key": ["day", "metric"],
          "fields": [field("id", 1, "ref:retail.store_metric"), field("day", 2, "date"),
                     field("metric", 3, "string"), field("value", 4, "string")],
          "access": { "read": "authenticated" } }
      ],
      "layers": [{ "name": "raw", "title": "" }, { "name": "mart", "title": "" }],
      "lake_tables": [
        { "name": "sales", "layer": "raw", "message": "Sale", "partition": ["day"], "system_read": true },
        { "name": "daily", "layer": "mart", "message": "Daily", "partition": ["day"], "system_read": true },
        { "name": "store_copy", "layer": "mart", "message": "StoreCopy" }
      ],
      "lake_models": [
        { "table": "daily", "sources": [{ "entity": "sales", "alias": "s" }],
          "columns": [{ "name": "day", "value": col("s", "day") }, { "name": "metric", "value": col("s", "metric") },
                      { "name": "value", "value": col("s", "value") }],
          "refresh": { "mode": "auto", "quiet_ms": 10000 } },
        { "table": "store_copy", "sources": [{ "entity": "store", "alias": "s" }],
          "columns": [{ "name": "name", "value": col("s", "name") }] }
      ],
      "loads": [
        { "entity": "store_metric", "sources": [{ "entity": "daily", "alias": "d" }],
          "columns": [{ "name": "day", "value": col("d", "day") }, { "name": "metric", "value": col("d", "metric") },
                      { "name": "value", "value": col("d", "value") }],
          "refresh": { "mode": "auto" } }
      ]
    })
}

fn errors(v: &Value) -> Vec<(&'static str, String)> {
    let d = parse(v.to_string().as_bytes()).unwrap();
    refresh::validate(&d)
        .into_iter()
        .map(|e| (e.code, e.path))
        .collect()
}

#[test]
fn a_policy_reads_and_defaults_to_manual() {
    let d = parse(retail().to_string().as_bytes()).unwrap();
    let daily = d.lake_models[0].refresh.unwrap();
    assert_eq!(daily.mode, Mode::Auto);
    assert_eq!(daily.quiet_ms(), 10_000);
    assert_eq!(daily.max_lag_ms(), refresh::MAX_LAG_MS);
    assert!(d.lake_models[1].refresh.is_none());
    assert!(!refresh::is_auto(&d.lake_models[1].refresh));
    // an empty policy is manual, and writes nothing back
    assert!(!Policy::default().auto());
    assert_eq!(serde_json::to_value(Policy::default()).unwrap(), json!({}));
    assert_eq!(errors(&retail()), vec![]);
    let mut v = retail();
    v["lake_models"][0]["refresh"]["mode"] = json!("sometimes");
    assert!(parse(v.to_string().as_bytes()).is_err());
}

#[test]
fn a_policy_is_not_part_of_what_a_model_or_a_load_computes() {
    let d = parse(retail().to_string().as_bytes()).unwrap();
    let mut v = retail();
    v["lake_models"][0]["refresh"] = json!({ "mode": "manual" });
    v["loads"][0].as_object_mut().unwrap().remove("refresh");
    let e = parse(v.to_string().as_bytes()).unwrap();
    assert_eq!(d.lake_models[0].hash(&d), e.lake_models[0].hash(&e));
    assert_eq!(d.loads[0].hash(&d), e.loads[0].hash(&e));
    // what it computes still counts
    v["lake_models"][0]["columns"][2]["name"] = json!("other");
    let f = parse(v.to_string().as_bytes()).unwrap();
    assert_ne!(d.lake_models[0].hash(&d), f.lake_models[0].hash(&f));
}

#[test]
fn an_automatic_model_over_entities_needs_a_longest_lag() {
    let mut v = retail();
    v["lake_models"][1]["refresh"] = json!({ "mode": "auto" });
    assert_eq!(
        errors(&v),
        vec![(
            "E_REFRESH_MAX_LAG",
            "lake_models[store_copy].refresh".into()
        )]
    );
    v["lake_models"][1]["refresh"]["max_lag_ms"] = json!(30_000);
    assert_eq!(
        errors(&v),
        vec![(
            "E_REFRESH_RANGE",
            "lake_models[store_copy].refresh.max_lag_ms".into()
        )]
    );
    v["lake_models"][1]["refresh"]["max_lag_ms"] = json!(3_600_000);
    assert_eq!(errors(&v), vec![]);
    // by hand it needs none
    v["lake_models"][1]["refresh"] = json!({ "mode": "manual" });
    assert_eq!(errors(&v), vec![]);
}

#[test]
fn a_policy_is_held_to_its_bounds() {
    let mut v = retail();
    v["lake_models"][0]["refresh"]["quiet_ms"] = json!(10);
    v["loads"][0]["refresh"]["max_lag_ms"] = json!(100_000_000);
    assert_eq!(
        errors(&v),
        vec![
            (
                "E_REFRESH_RANGE",
                "lake_models[daily].refresh.quiet_ms".into()
            ),
            (
                "E_REFRESH_RANGE",
                "loads[store_metric].refresh.max_lag_ms".into()
            )
        ]
    );
    // a lag shorter than the quiet period
    let mut v = retail();
    v["lake_models"][0]["refresh"]["max_lag_ms"] = json!(5_000);
    assert_eq!(
        errors(&v),
        vec![(
            "E_REFRESH_RANGE",
            "lake_models[daily].refresh.max_lag_ms".into()
        )]
    );
}

#[test]
fn the_graph_names_what_each_node_reads() {
    let d = parse(retail().to_string().as_bytes()).unwrap();
    let nodes = refresh::nodes(&d);
    assert_eq!(
        nodes.iter().map(Node::key).collect::<Vec<_>>(),
        vec![
            "model:retail.daily",
            "model:retail.store_copy",
            "load:retail.store_metric"
        ]
    );
    assert_eq!(
        nodes[0].sources,
        vec![Source::Table {
            plugin: "retail".into(),
            table: "sales".into()
        }]
    );
    assert_eq!(nodes[1].sources, vec![Source::Copy { olap: vec![] }]);
    assert!(nodes[1].over_copy());
    assert_eq!(refresh::edges(&nodes), vec![(0, 2)]);
    let (order, cycle) = refresh::order(&nodes);
    assert_eq!(order, vec![0, 1, 2]);
    assert!(cycle.is_empty());
}

fn node(plugin: &str, kind: NodeKind, target: &str, sources: Vec<Source>) -> Node {
    Node {
        plugin: plugin.into(),
        kind,
        target: target.into(),
        policy: Policy {
            mode: Mode::Auto,
            ..Default::default()
        },
        sources,
    }
}

fn table(plugin: &str, table: &str) -> Source {
    Source::Table {
        plugin: plugin.into(),
        table: table.into(),
    }
}

#[test]
fn the_order_puts_each_node_after_what_it_reads_and_sets_cycles_apart() {
    // c reads b reads a (listed backwards), across plugins; d reads nothing of them
    let nodes = vec![
        node("p", NodeKind::Load, "c", vec![table("q", "b")]),
        node("q", NodeKind::Model, "b", vec![table("p", "a")]),
        node("p", NodeKind::Model, "a", vec![table("p", "raw")]),
        node("p", NodeKind::Model, "d", vec![table("p", "raw")]),
    ];
    let (order, cycle) = refresh::order(&nodes);
    assert_eq!(order, vec![2, 1, 0, 3]);
    assert!(cycle.is_empty());
    // a model over the copy reading the entity a load fills, whose load reads the model's table: a cycle; what reads
    // the cycle is held with it
    let nodes = vec![
        node(
            "p",
            NodeKind::Model,
            "copy",
            vec![Source::Copy {
                olap: vec!["metric".into()],
            }],
        ),
        node("p", NodeKind::Load, "metric", vec![table("p", "copy")]),
        node("p", NodeKind::Model, "after", vec![table("p", "copy")]),
        node("p", NodeKind::Model, "free", vec![table("p", "raw")]),
    ];
    let (order, cycle) = refresh::order(&nodes);
    assert_eq!(order, vec![3]);
    assert_eq!(cycle, vec![0, 1, 2]);
}
