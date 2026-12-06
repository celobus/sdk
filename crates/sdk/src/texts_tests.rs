use std::collections::BTreeMap;

use serde_json::{Value, json};

use super::*;

fn arg_of(v: &Value) -> TextArg {
    match v {
        Value::Null => TextArg::Absent,
        Value::Bool(b) => (*b).into(),
        Value::Number(n) => match n.as_i64() {
            Some(i) => i.into(),
            None => n.as_f64().unwrap().into(),
        },
        Value::String(s) => s.as_str().into(),
        other => panic!("an argument of the vectors is not a value: {other}"),
    }
}

/// The shared vectors (`sdk/conformance/texts/vectors.json`, drawn by the web client): every SDK and the client give
/// the same text.
#[test]
fn ctx_text_matches_the_shared_vectors() {
    let vectors: Value =
        serde_json::from_str(include_str!("../../../sdk/conformance/texts/vectors.json")).unwrap();
    let catalogs: BTreeMap<String, BTreeMap<String, String>> =
        serde_json::from_value(vectors["catalogs"].clone()).unwrap();
    let catalogs = Catalogs::from_map(catalogs);
    let mut failed = vec![];
    for c in vectors["cases"].as_array().unwrap() {
        let args: Vec<(String, TextArg)> = c["args"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| (k.clone(), arg_of(v)))
            .collect();
        let args: Vec<(&str, TextArg)> =
            args.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        let got = catalogs.render(
            c["locale"].as_str().unwrap(),
            c["key"].as_str().unwrap(),
            None,
            &args,
        );
        if got != c["text"].as_str().unwrap() {
            failed.push(format!("{c}\n  got {got:?}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}

#[test]
fn a_declared_text_falls_back_to_its_own_english() {
    let none = Catalogs::default();
    let t = Text::new(
        "orders.count",
        "{n, plural, one {# order} other {# orders}}",
    );
    assert_eq!(
        none.render("ru", t.key(), Some(t.en()), &[("n", 21.into())]),
        "21 orders"
    );
    assert_eq!(
        none.render("", t.key(), Some(t.en()), &[("n", 1.into())]),
        "1 order"
    );
    assert_eq!(none.render("en", "nope", None, &[]), "nope");
}

#[test]
fn arguments_convert_from_rust_values() {
    let c = Catalogs::default();
    let draw = |en: &str, args: &[(&str, TextArg)]| c.render("en", "k", Some(en), args);
    assert_eq!(draw("{n}", &[("n", 1234567u64.into())]), "1,234,567");
    assert_eq!(draw("{n}", &[("n", (-5i8).into())]), "-5");
    assert_eq!(draw("{n}", &[("n", 0.1f32.into())]), "0.1");
    assert_eq!(draw("{n}", &[("n", Option::<i32>::None.into())]), "");
    assert_eq!(draw("{n}", &[("n", Some("x").into())]), "x");
    assert_eq!(
        draw(
            "{n, number}",
            &[("n", "2.5".parse::<crate::types::Decimal>().unwrap().into())]
        ),
        "2.5"
    );
    // an integer past 2^53 keeps its digits
    assert_eq!(
        draw("{n}", &[("n", i64::MAX.into())]),
        "9,223,372,036,854,775,807"
    );
}

#[test]
fn rounding_carries_into_the_integer() {
    let c = Catalogs::default();
    assert_eq!(
        c.render("de", "k", Some("{n}"), &[("n", 9.9995.into())]),
        "10"
    );
    assert_eq!(
        c.render("en", "k", Some("{n}"), &[("n", 999.9996.into())]),
        "1,000"
    );
    assert_eq!(
        c.render("en", "k", Some("{n}"), &[("n", (-0.0001).into())]),
        "-0"
    );
    assert_eq!(
        c.render("pt-PT", "k", Some("{n}"), &[("n", 1234.into())]),
        "1234"
    );
    assert_eq!(
        c.render("pt-PT", "k", Some("{n}"), &[("n", 12345.into())]),
        "12\u{a0}345"
    );
}

#[test]
fn declared_texts_go_into_the_english_catalog() {
    // a plugin without a UI gets a document of its texts only
    let mut ui = None;
    merge(&mut ui, &[("a.b", "A {n}"), ("a.c", "C")]).unwrap();
    let ui = ui.unwrap();
    assert_eq!(ui["texts"], json!({ "en": { "a.b": "A {n}", "a.c": "C" } }));
    assert_eq!(ui["catalog"], json!(crate::ui::WRITES_CATALOG));

    // next to a screen's texts; the same English twice is one text
    let mut ui = Some(json!({ "catalog": 6, "texts": { "en": { "nav.all": "All" } } }));
    merge(&mut ui, &[("a.b", "B"), ("a.b", "B"), ("nav.all", "All")]).unwrap();
    assert_eq!(
        ui.unwrap()["texts"]["en"],
        json!({ "a.b": "B", "nav.all": "All" })
    );
}

#[test]
fn a_key_with_two_english_texts_is_an_error() {
    let mut ui = None;
    let e = merge(&mut ui, &[("a.b", "B"), ("a.b", "Bee")]).unwrap_err();
    assert_eq!(e.0[0].code, "E_I18N_DUPLICATE");
    assert_eq!(e.0[0].path, "texts[a.b]");

    let mut ui = Some(json!({ "catalog": 6, "texts": { "en": { "nav.all": "All" } } }));
    let e = merge(&mut ui, &[("nav.all", "Everything")]).unwrap_err();
    assert_eq!(e.0[0].code, "E_I18N_DUPLICATE");
    assert!(
        e.0[0].message.contains("a screen gives it"),
        "{}",
        e.0[0].message
    );
}
