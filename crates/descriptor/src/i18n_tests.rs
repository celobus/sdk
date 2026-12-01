use std::collections::BTreeMap;

use serde_json::json;

use super::*;

fn map(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn codes(errors: &[Error]) -> Vec<(&str, &str)> {
    errors.iter().map(|e| (e.code, e.path.as_str())).collect()
}

#[test]
fn nested_and_flat_keys_flatten_to_dotted_ones() {
    let yaml = "# Polish\nentity:\n  order:\n    title: Zamówienie\n    column:\n      status:\n        title: Stan\n        \
                enum: { placed: Złożone, paid: Opłacone }\n\"entity.order.column.status.enum.cancelled\": Anulowane\n\
                orders.shipped: \"Zamówienie {number} wysłane\"\norders.empty:\n";
    assert_eq!(
        parse("pl", yaml).unwrap(),
        map(&[
            ("entity.order.title", "Zamówienie"),
            ("entity.order.column.status.title", "Stan"),
            ("entity.order.column.status.enum.placed", "Złożone"),
            ("entity.order.column.status.enum.paid", "Opłacone"),
            ("entity.order.column.status.enum.cancelled", "Anulowane"),
            ("orders.shipped", "Zamówienie {number} wysłane"),
        ])
    );
    // an empty file, a file of comments
    assert!(parse("pl", "").unwrap().is_empty());
    assert!(parse("pl", "# later\n").unwrap().is_empty());
}

#[test]
fn a_file_that_is_not_a_map_of_strings() {
    let e = parse(
        "es",
        "orders.title: Pedidos\norders.row_sub: {customer} · {items}\n",
    )
    .unwrap_err();
    assert_eq!(codes(&e), [("E_I18N_YAML", "locales/es.yaml:2")]);
    assert!(
        e[0].message.starts_with("not valid YAML"),
        "{}",
        e[0].message
    );

    let e = parse("es", "- a\n- b\n").unwrap_err();
    assert_eq!(codes(&e), [("E_I18N_YAML", "locales/es.yaml")]);

    let e = parse(
        "es",
        "orders:\n  title: Pedidos\n  count: 3\nnav.shop: true\norders.empty: [a]\n",
    )
    .unwrap_err();
    assert_eq!(
        codes(&e),
        [
            ("E_I18N_YAML", "locales/es.yaml:3"),
            ("E_I18N_YAML", "locales/es.yaml:4"),
            ("E_I18N_YAML", "locales/es.yaml:5"),
        ]
    );
    assert_eq!(e[0].message, "the text of orders.count is not a string: 3");
}

#[test]
fn a_key_both_nested_and_flat() {
    let e = parse("es", "orders:\n  title: Pedidos\norders.title: Pedidos\n").unwrap_err();
    assert_eq!(codes(&e), [("E_I18N_YAML", "locales/es.yaml:3")]);
    assert_eq!(
        e[0].message,
        "orders.title is given twice: nested and as a flat dotted key"
    );
}

#[test]
fn registered_locales() {
    assert!(check_locale("es", false).is_none());
    assert!(check_locale("es-MX", false).is_none());
    assert!(check_locale("zh-Hant", false).is_none());
    for (tag, twice, message) in [
        (
            "es-mx",
            false,
            "\"es-mx\" is not the canonical form of the tag",
        ),
        (
            "es_MX",
            false,
            "\"es_MX\" is not the canonical form of the tag",
        ),
        ("spanish", false, "\"spanish\" is not a locale tag"),
        (
            "en",
            false,
            "en is the default locale: its texts are the ones in code",
        ),
        ("es", true, "locale es is registered twice"),
    ] {
        let e = check_locale(tag, twice).unwrap();
        assert_eq!((e.code, e.message.as_str()), ("E_I18N_LOCALE", message));
    }
    assert_eq!(
        check_locale("es-mx", false).unwrap().help.as_deref(),
        Some("write es-MX (and name the file locales/es-MX.yaml)")
    );
}

#[test]
fn arguments_of_templates() {
    let set = |s: &[&str]| Some(s.iter().map(|x| x.to_string()).collect());
    assert_eq!(args("No orders"), set(&[]));
    assert_eq!(args("Order {number} shipped"), set(&["number"]));
    assert_eq!(
        args("{customer} · {items, plural, one {# item} other {# items of {shop}}}"),
        set(&["customer", "items", "shop"])
    );
    // a branch's text is not an argument
    assert_eq!(args("{g, select, male {he} other {they}}"), set(&["g"]));
    assert_eq!(args("{n, number, ::percent}"), set(&["n"]));
    assert_eq!(args("It''s '{literal}' {x}"), set(&["x"]));
    assert_eq!(
        args("{n, plural, one {# plik} few {# pliki} many {# plików} other {# pliku}}"),
        set(&["n"])
    );
    assert_eq!(args("{unclosed"), None);
}

fn descriptor(texts: serde_json::Value) -> Descriptor {
    crate::from_value(&json!({
        "schema": 1, "id": "orders", "version": "1.0.0",
        "ui": { "catalog": 1, "texts": texts }
    }))
    .unwrap()
}

#[test]
fn a_translation_with_an_argument_english_lacks() {
    let d = descriptor(json!({
        "en": { "orders.shipped": "Order {number} shipped", "orders.title": "Orders", "orders.sub": "{n, plural, one {# item} other {# items}}" },
        "es": { "orders.shipped": "Pedido {numero} enviado", "orders.title": "Pedidos {x}", "orders.sub": "{n, plural, one {# artículo} other {# artículos}}" },
        "pl": { "orders.shipped": "Zamówienie wysłane" }
    }));
    let e = validate(&d);
    assert_eq!(
        codes(&e),
        [
            ("E_I18N_ARG", "ui.texts[es][orders.shipped]"),
            ("E_I18N_ARG", "ui.texts[es][orders.title]"),
        ]
    );
    assert_eq!(
        e[0].message,
        "the es text names {numero}, which the English text doesn't have"
    );
    assert_eq!(
        e[0].help.as_deref(),
        Some("the English text's arguments: {number}")
    );
    // the whole check reports it
    let all = crate::validate(&d);
    assert!(all.iter().any(|x| x.code == "E_I18N_ARG"), "{all:?}");
}

#[test]
fn coverage_per_locale() {
    let d = descriptor(json!({
        "en": { "a": "A", "b": "B", "c": "C" },
        "es": { "a": "A", "b": "B", "c": "C" },
        "pl": { "b": "B" }
    }));
    assert_eq!(
        coverage(&d),
        [
            Coverage {
                locale: "es".into(),
                translated: 3,
                total: 3,
                missing: vec![]
            },
            Coverage {
                locale: "pl".into(),
                translated: 1,
                total: 3,
                missing: vec!["a".into(), "c".into()]
            },
        ]
    );
}

#[test]
fn the_skeleton_reads_back_as_nothing_translated() {
    let en = map(&[
        ("orders.title", "Orders"),
        ("orders.sub", "{n, plural, one {# item} other {# items}}"),
        ("yes", "Yes"),
        ("two\nlines", "a\nb"),
    ]);
    let s = skeleton("es", "orders", &en);
    assert!(s.contains("\n# Orders\norders.title:\n"), "{s}");
    assert!(s.contains("\n\"yes\":\n"), "{s}");
    assert!(s.contains("\n# a\n# b\n\"two\\nlines\":\n"), "{s}");
    assert!(parse("es", &s).unwrap().is_empty());
    // filled in, it reads back
    let filled = s.replace("orders.title:\n", "orders.title: Pedidos\n");
    assert_eq!(
        parse("es", &filled).unwrap(),
        map(&[("orders.title", "Pedidos")])
    );
}

#[test]
fn keys_checked_against_english_and_code() {
    let yaml = "orders:\n  titel: Pedidos\n  shipped: Enviado\nnav.shop: Tienda\n";
    let texts = parse("es", yaml).unwrap();
    let en = map(&[
        ("orders.title", "Orders"),
        ("orders.shipped", "Shipped"),
        ("nav.shop", "Shop"),
    ]);
    let code = map(&[("nav.shop", "Tienda")]);
    let e = check_keys("es", yaml, &texts, &en, Some(&code));
    assert_eq!(
        codes(&e),
        [
            ("E_I18N_KEY_UNKNOWN", "locales/es.yaml:2"),
            ("E_I18N_DUPLICATE", "locales/es.yaml:4"),
        ]
    );
    assert_eq!(e[0].help.as_deref(), Some("did you mean orders.title?"));
    assert!(check_keys("es", yaml, &map(&[("orders.shipped", "x")]), &en, None).is_empty());
}

#[test]
fn lines_of_flat_keys() {
    let yaml = "# c\norders:\n  title: A\n\"nav.shop\": B\n";
    assert_eq!(line_of_key(yaml, "orders.title"), Some(3));
    assert_eq!(line_of_key(yaml, "nav.shop"), Some(4));
    assert_eq!(line_of_key(yaml, "orders"), Some(2));
    assert_eq!(line_of_key(yaml, "orders.number"), None);
}
