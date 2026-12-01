//! Texts a plugin's code builds (`text!`, `ctx.text`): declared anywhere in the program, they reach the descriptor's
//! English catalog by themselves; a handler gets them in the workspace's language from the plugin's catalogs.

use celobus_sdk::prelude::*;

mod handlers {
    // a text only a handler uses, declared next to it
    celobus_sdk::text!(
        /// "4 orders"
        pub ORDERS_COUNT = "orders.count",
        "{n, plural, one {# order} other {# orders}}"
    );
}

celobus_sdk::text!(GREETING = "greeting", "Hello, {name}!");

// Russian in Latin letters: what is tested is its plural rules
const RU: &str = r#"
orders:
  count: "{n, plural, one {# zakaz} few {# zakaza} many {# zakazov} other {# zakaza}}"
"#;

fn plugin() -> Plugin {
    Plugin::new("orders", "1.0.0").locale("ru", RU)
}

#[test]
fn declared_texts_reach_the_descriptor_and_are_translated() {
    let d = plugin().descriptor().unwrap();
    let texts = &d.ui.as_ref().unwrap()["texts"];
    assert_eq!(
        texts["en"],
        serde_json::json!({
            "greeting": "Hello, {name}!",
            "orders.count": "{n, plural, one {# order} other {# orders}}",
        })
    );
    assert_eq!(
        texts["ru"]["orders.count"],
        "{n, plural, one {# zakaz} few {# zakaza} many {# zakazov} other {# zakaza}}"
    );
}

#[test]
fn a_handler_builds_texts_in_the_workspace_language() {
    let ctx = Ctx::test("orders", "1.0.0").with_texts(&plugin());
    assert_eq!(ctx.locale(), "en");
    let ru = ctx.with_locale("ru");
    assert_eq!(ru.locale(), "ru");
    let n = |c: &Ctx, n: i64| c.text(handlers::ORDERS_COUNT, &[("n", n.into())]);
    assert_eq!(
        [1, 2, 5, 21].map(|x| n(&ru, x)),
        ["1 zakaz", "2 zakaza", "5 zakazov", "21 zakaz"]
    );
    assert_eq!([1, 2].map(|x| n(&ctx, x)), ["1 order", "2 orders"]);
    // by key, as a screen's text is
    assert_eq!(
        ru.text("orders.count", &[("n", 1234.into())]),
        "1\u{a0}234 zakaza"
    );
    // no Russian: the English, with English plurals
    assert_eq!(
        ru.text(GREETING, &[("name", "Sarah".into())]),
        "Hello, Sarah!"
    );
    // a tag is canonical; what is no tag is English
    assert_eq!(ctx.with_locale("pt_br").locale(), "pt-BR");
    assert_eq!(ctx.with_locale("russian").locale(), "en");
}

#[test]
fn without_the_plugin_texts_a_declared_text_is_its_english() {
    let ctx = Ctx::test("orders", "1.0.0").with_locale("ru");
    assert_eq!(
        ctx.text(handlers::ORDERS_COUNT, &[("n", 21.into())]),
        "21 orders"
    );
    assert_eq!(ctx.text("nope", &[]), "nope");
}
