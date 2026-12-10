//! A reference into another plugin's entity read as text (`W_REF_AS_TEXT`, a warning of `celobus plugin check`).
//!
//! A field `ref:<plugin>.<entity>` of another plugin holds the target's key. The platform stores and compares it as
//! that key (a UUID, an integer, a string key), so a declared view or lake model that treats it as text stops working
//! once it does: a pattern match (`contains`, `search`), an ordering comparison with a value (`lt`, `le`, `gt`, `ge`),
//! a `parse` of it, or a join of it to a field that is not a key. [`uses`] finds them in the plugin's declared views
//! and lake models; the operators' look at a workspace lists the same for every installed plugin.

use std::collections::HashMap;

use serde_json::Value;

use crate::{Descriptor, Error, FieldType, lake_model};

/// The warning's code.
pub const CODE: &str = "W_REF_AS_TEXT";

/// One use of a reference column as text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    /// `views[<name>]` or `lake_models[<table>]`
    pub path: String,
    /// `view <name>` or `lake model <table>`
    pub place: String,
    /// `<plugin>.<entity>.<field>`
    pub reference: String,
    /// what it does with it: `compares it with contains`, `parses it`, `joins it to a field that is not a key`
    pub why: String,
}

/// The single reference fields of the plugin's entities into another plugin's entity: entity -> fields.
fn cross_refs(d: &Descriptor) -> HashMap<&str, Vec<&str>> {
    let mut refs: HashMap<&str, Vec<&str>> = HashMap::new();
    for e in &d.entities {
        for f in e.fields.iter().filter(|f| !f.repeated && f.name != "id") {
            if let Some(FieldType::Ref { plugin, .. }) = FieldType::parse(&f.ty)
                && plugin != d.id
                && plugin != "platform"
            {
                refs.entry(e.name.as_str())
                    .or_default()
                    .push(f.name.as_str());
            }
        }
    }
    refs
}

/// Every use of a reference into another plugin as text in the plugin's declared views and lake models, in their
/// order.
pub fn uses(d: &Descriptor) -> Vec<Use> {
    let refs = cross_refs(d);
    if refs.is_empty() {
        return vec![];
    }
    let trees = d
        .views
        .iter()
        .map(|v| {
            (
                format!("views[{}]", v.name),
                format!("view {}", v.name),
                serde_json::to_value(v).ok(),
            )
        })
        .chain(d.lake_models.iter().map(|m| {
            (
                format!("lake_models[{}]", m.table),
                format!("lake model {}", m.table),
                serde_json::to_value(m).ok(),
            )
        }));
    let mut out = vec![];
    for (path, place, tree) in trees {
        let Some(tree) = tree else { continue };
        // every alias of the tree (its sources, and those of `exists`) -> the entity it names
        let mut aliases: HashMap<String, String> = HashMap::new();
        collect_aliases(d, &tree, &mut aliases);
        let is_ref = |c: &Value| -> Option<String> {
            let entity = aliases.get(c["source"].as_str()?)?;
            let field = c["field"].as_str()?;
            refs.get(entity.as_str())?
                .contains(&field)
                .then(|| format!("{}.{entity}.{field}", d.id))
        };
        let mut found = vec![];
        walk(&tree, &is_ref, &mut found);
        found.dedup();
        for (reference, why) in found {
            out.push(Use {
                path: path.clone(),
                place: place.clone(),
                reference,
                why,
            });
        }
    }
    out
}

/// `W_REF_AS_TEXT` for each use [`uses`] finds.
pub fn warnings(d: &Descriptor) -> Vec<Error> {
    uses(d)
        .into_iter()
        .map(|u| {
            Error::new(
                CODE,
                u.path,
                format!(
                    "{} {} ({} names a row of another plugin by its key): a reference is compared as a key, not as \
                     text, and this stops working once the platform stores it as the key",
                    u.place, u.why, u.reference
                ),
            )
            .help(
                "compare it as a key: eq, ne, in, is_null or is_not_null with the target's ids, or join it to the \
                 target's id; filter or order by a field of the target (join it) instead of the reference's text",
            )
        })
        .collect()
}

fn collect_aliases(d: &Descriptor, v: &Value, out: &mut HashMap<String, String>) {
    match v {
        Value::Object(m) => {
            if let (Some(a), Some(e)) = (
                m.get("alias").and_then(Value::as_str),
                m.get("entity").and_then(Value::as_str),
            ) {
                out.insert(a.to_string(), lake_model::own(d, e).to_string());
            }
            m.values().for_each(|x| collect_aliases(d, x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| collect_aliases(d, x, out)),
        _ => {}
    }
}

/// The uses of a reference column as text in a declared tree: `(reference, why)`.
fn walk(v: &Value, is_ref: &dyn Fn(&Value) -> Option<String>, out: &mut Vec<(String, String)>) {
    match v {
        Value::Object(m) => {
            // a comparison that orders or pattern-matches the column
            if let (Some(op), Some(col)) = (
                m.get("op").and_then(Value::as_str),
                m.get("left").map(|l| &l["column"]),
            ) && matches!(op, "contains" | "search" | "lt" | "le" | "gt" | "ge")
                && let Some(r) = is_ref(col)
            {
                out.push((r, format!("compares it with {op}")));
            }
            // a column read as another type
            if m.get("parse")
                .and_then(Value::as_str)
                .is_some_and(|p| !p.is_empty())
                && let Some(r) = is_ref(v)
            {
                out.push((r, "parses it".into()));
            }
            // a join of it to a column that is not a key
            if let (Some(l), Some(r)) = (m.get("left"), m.get("right"))
                && m.contains_key("alias")
            {
                for (a, b) in [(l, r), (r, l)] {
                    if let Some(x) = is_ref(a)
                        && b["field"].as_str().is_some_and(|f| f != "id")
                        && is_ref(b).is_none()
                    {
                        out.push((x, "joins it to a field that is not a key".into()));
                    }
                }
            }
            for x in m.values() {
                walk(x, is_ref, out);
            }
        }
        Value::Array(a) => a.iter().for_each(|x| walk(x, is_ref, out)),
        _ => {}
    }
}
