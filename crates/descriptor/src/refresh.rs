//! When the platform refreshes a model of the Data Lakehouse or a load of an entity stored in OLAP (`refresh` of a
//! `lake_models` entry or of a `loads` entry): by itself, after the lake tables it reads changed (`auto`), or only when
//! the plugin asks (`manual`).
//!
//! ```json
//! "refresh": { "mode": "auto", "quiet_ms": 30000, "max_lag_ms": 600000 }
//! ```
//!
//!  * `auto`: once a write commits to a table the model or load reads (directly, or through other models), it is
//!    refreshed in the next refresh run: after the writes of that table have been quiet for `quiet_ms` (30 s when
//!    absent), or at once when the request that wrote it settled (`ctx.lake().settle()`), and at the latest
//!    `max_lag_ms` (10 minutes when absent) after the change was first seen, even while writes go on. Models run in
//!    the order of what they read; the loads of one run are in one update of the analytic copy.
//!  * `manual` (and a descriptor without `refresh`, or without `mode`: what SDKs before automatic refreshes write):
//!    only the plugin's own `refresh()` or `load().request()` runs it.
//!
//! A model over the plugin's entities or analytic views (it reads the analytic copy, which changes with every write of
//! the workspace's database) is refreshed automatically only every `max_lag_ms`, which it must give
//! (`E_REFRESH_MAX_LAG`); `quiet_ms` does not apply to it.
//!
//! [`validate`] runs in the descriptor's check (`E_REFRESH_*`). [`nodes`] is the graph the platform builds from the
//! installed descriptors: each model and load with what it reads.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{
    Descriptor, Error,
    lake_model::{Kind, kind, own},
};

/// The quiet period when the policy gives none: 30 s.
pub const QUIET_MS: u32 = 30_000;
/// The longest lag when the policy gives none: 10 minutes.
pub const MAX_LAG_MS: u32 = 600_000;
/// The bounds of `quiet_ms`: 1 s to 1 hour.
pub const QUIET_RANGE: (u32, u32) = (1_000, 3_600_000);
/// The bounds of `max_lag_ms`: 10 s to 1 day (1 minute for a model over entities or views).
pub const MAX_LAG_RANGE: (u32, u32) = (10_000, 86_400_000);
pub const MAX_LAG_OVER_COPY: u32 = 60_000;

/// How a model or a load is refreshed.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Not said (SDKs before automatic refreshes): manual.
    #[default]
    Unspecified,
    Manual,
    Auto,
}

impl Mode {
    pub fn is_unspecified(&self) -> bool {
        *self == Mode::Unspecified
    }
}

/// The `refresh` of a model or a load.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    #[serde(default, skip_serializing_if = "Mode::is_unspecified")]
    pub mode: Mode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quiet_ms: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_lag_ms: Option<u32>,
}

impl Policy {
    pub fn auto(&self) -> bool {
        self.mode == Mode::Auto
    }
    pub fn quiet_ms(&self) -> u32 {
        self.quiet_ms.unwrap_or(QUIET_MS)
    }
    pub fn max_lag_ms(&self) -> u32 {
        self.max_lag_ms.unwrap_or(MAX_LAG_MS)
    }
}

/// Whether an optional policy is automatic (absent: manual).
pub fn is_auto(p: &Option<Policy>) -> bool {
    p.as_ref().is_some_and(Policy::auto)
}

/// What a model or a load reads, as the refresh graph sees it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Source {
    /// a lake table: `plugin` is its owner (this plugin, or a dependency it declares)
    Table { plugin: String, table: String },
    /// the history of an entity of the plugin
    History { plugin: String, entity: String },
    /// the plugin's entities and views, read from the analytic copy: `olap` names the entities stored in OLAP among
    /// them (their loads come first)
    Copy { olap: Vec<String> },
}

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NodeKind {
    Model,
    Load,
}

impl NodeKind {
    pub fn word(&self) -> &'static str {
        match self {
            NodeKind::Model => "model",
            NodeKind::Load => "load",
        }
    }
}

/// A model or a load of a plugin.
#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub plugin: String,
    pub kind: NodeKind,
    /// the table a model fills, the entity a load fills
    pub target: String,
    pub policy: Policy,
    pub sources: Vec<Source>,
}

impl Node {
    /// `<plugin>.<table>` or `<plugin>.<entity>`: the name people see.
    pub fn name(&self) -> String {
        format!("{}.{}", self.plugin, self.target)
    }

    /// `model:<plugin>.<table>` or `load:<plugin>.<entity>`: unique in a workspace.
    pub fn key(&self) -> String {
        format!("{}:{}.{}", self.kind.word(), self.plugin, self.target)
    }

    /// Whether it reads the analytic copy (a model over entities or views).
    pub fn over_copy(&self) -> bool {
        self.sources
            .iter()
            .any(|s| matches!(s, Source::Copy { .. }))
    }
}

/// The sources of a model's or load's names, deduplicated.
fn sources_of(d: &Descriptor, names: Vec<String>, entities: Vec<String>) -> Vec<Source> {
    let mut out = BTreeSet::new();
    let mut copy = false;
    for name in names {
        let n = own(d, &name);
        match kind(d, n) {
            Kind::Lake => {
                if let Some((entity, _)) = crate::history::parse_source(n) {
                    out.insert(Source::History {
                        plugin: d.id.clone(),
                        entity: entity.to_string(),
                    });
                } else if let Some((p, t)) = n.split_once('.') {
                    out.insert(Source::Table {
                        plugin: p.into(),
                        table: t.into(),
                    });
                } else {
                    out.insert(Source::Table {
                        plugin: d.id.clone(),
                        table: n.into(),
                    });
                }
            }
            Kind::Entity | Kind::View => copy = true,
            Kind::Unknown => {}
        }
    }
    let mut out: Vec<Source> = out.into_iter().collect();
    if copy {
        let olap = entities
            .into_iter()
            .filter(|e| d.entities.iter().any(|x| x.name == *e && x.olap()))
            .collect();
        out.push(Source::Copy { olap });
    }
    out
}

/// The plugin's models and loads with what each reads.
pub fn nodes(d: &Descriptor) -> Vec<Node> {
    let mut out = vec![];
    for m in &d.lake_models {
        out.push(Node {
            plugin: d.id.clone(),
            kind: NodeKind::Model,
            target: m.table.clone(),
            policy: m.refresh.unwrap_or_default(),
            sources: sources_of(d, m.source_names(), crate::lake_model::entities(d, m)),
        });
    }
    for l in &d.loads {
        out.push(Node {
            plugin: d.id.clone(),
            kind: NodeKind::Load,
            target: l.entity.clone(),
            policy: l.refresh.unwrap_or_default(),
            sources: sources_of(d, l.source_names(), vec![]),
        });
    }
    out
}

/// The edges of a set of nodes (by index): `from` is read by `to`. A model's table is read by the nodes that read it;
/// a load's entity by the models over the copy that read it.
pub fn edges(nodes: &[Node]) -> Vec<(usize, usize)> {
    let mut models: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    let mut loads: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for (i, n) in nodes.iter().enumerate() {
        match n.kind {
            NodeKind::Model => models.insert((&n.plugin, &n.target), i),
            NodeKind::Load => loads.insert((&n.plugin, &n.target), i),
        };
    }
    let mut out = vec![];
    for (to, n) in nodes.iter().enumerate() {
        for s in &n.sources {
            match s {
                Source::Table { plugin, table } => {
                    if let Some(&from) = models.get(&(plugin.as_str(), table.as_str())) {
                        out.push((from, to));
                    }
                }
                Source::Copy { olap } => {
                    for e in olap {
                        if let Some(&from) = loads.get(&(n.plugin.as_str(), e.as_str())) {
                            out.push((from, to));
                        }
                    }
                }
                Source::History { .. } => {}
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The nodes in an order where every node comes after what it reads, and the nodes on a cycle (left out of the
/// order). Ties keep the input's order.
pub fn order(nodes: &[Node]) -> (Vec<usize>, Vec<usize>) {
    let edges = edges(nodes);
    let mut indegree = vec![0usize; nodes.len()];
    let mut next: Vec<Vec<usize>> = vec![vec![]; nodes.len()];
    for &(a, b) in &edges {
        // a node that reads itself never gets ready: it is on a cycle
        indegree[b] += 1;
        if a != b {
            next[a].push(b);
        }
    }
    let mut ready: BTreeSet<usize> = (0..nodes.len()).filter(|&i| indegree[i] == 0).collect();
    let mut out = vec![];
    while let Some(i) = ready.pop_first() {
        out.push(i);
        for &j in &next[i] {
            indegree[j] -= 1;
            if indegree[j] == 0 {
                ready.insert(j);
            }
        }
    }
    let cycle = (0..nodes.len()).filter(|i| !out.contains(i)).collect();
    (out, cycle)
}

/// Every problem of the descriptor's refresh policies (`E_REFRESH_*`).
pub fn validate(d: &Descriptor) -> Vec<Error> {
    let mut errors = vec![];
    let nodes = nodes(d);
    for n in &nodes {
        let path = match n.kind {
            NodeKind::Model => format!("lake_models[{}].refresh", n.target),
            NodeKind::Load => format!("loads[{}].refresh", n.target),
        };
        let p = n.policy;
        if let Some(q) = p.quiet_ms
            && !(QUIET_RANGE.0..=QUIET_RANGE.1).contains(&q)
        {
            errors.push(
                Error::new(
                    "E_REFRESH_RANGE",
                    format!("{path}.quiet_ms"),
                    format!("a quiet period of {q} ms: it is 1 s to 1 hour"),
                )
                .help("RefreshPolicy auto with a quiet period takes 1 s to 1 hour (30 s when not given)"),
            );
        }
        if let Some(l) = p.max_lag_ms {
            let least = if n.over_copy() {
                MAX_LAG_OVER_COPY
            } else {
                MAX_LAG_RANGE.0
            };
            if !(least..=MAX_LAG_RANGE.1).contains(&l) {
                errors.push(
                    Error::new(
                        "E_REFRESH_RANGE",
                        format!("{path}.max_lag_ms"),
                        format!(
                            "a longest lag of {l} ms: it is {} s to 1 day",
                            least / 1000
                        ),
                    )
                    .help("RefreshPolicy auto with a longest lag takes 10 s to 1 day (1 minute for a model over entities or views)"),
                );
            } else if p.quiet_ms() > l && !n.over_copy() {
                errors.push(Error::new(
                    "E_REFRESH_RANGE",
                    format!("{path}.max_lag_ms"),
                    format!(
                        "a longest lag of {l} ms is shorter than the quiet period of {} ms",
                        p.quiet_ms()
                    ),
                ));
            }
        }
        if p.auto() && n.over_copy() && p.max_lag_ms.is_none() {
            errors.push(
                Error::new(
                    "E_REFRESH_MAX_LAG",
                    path.clone(),
                    format!(
                        "{} reads the plugin's entities or views: it refreshes automatically only with a longest lag \
                         (`max_lag_ms`), how often it is computed again",
                        n.target
                    ),
                )
                .help("give RefreshPolicy auto a longest lag of 1 minute or more, or refresh it by hand (RefreshPolicy manual)"),
            );
        }
    }
    let (_, cycle) = order(&nodes);
    if !cycle.is_empty() {
        let names: Vec<String> = cycle.iter().map(|&i| nodes[i].name()).collect();
        let first = &nodes[cycle[0]];
        errors.push(
            Error::new(
                "E_REFRESH_CYCLE",
                match first.kind {
                    NodeKind::Model => format!("lake_models[{}]", first.target),
                    NodeKind::Load => format!("loads[{}]", first.target),
                },
                format!(
                    "the models and loads {} read each other in a circle: each is refreshed after what it reads, so \
                     none could be",
                    names.join(", ")
                ),
            )
            .help("a model over entities or views never reads an entity stored in OLAP whose load reads its table"),
        );
    }
    errors
}
