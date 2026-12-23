//! The definition-time rules of the UI document (`E_UI_*`), its warnings (`W_UI_*`), the catalog revision each
//! screen needs (for the client's `compat` verdict) and the change classes of a new version's UI.
//!
//! Every reference is checked: endpoints (declared, marked `ui`), topics, queries in scope, actions, screens,
//! overlays, params and state; request fields of arguments and forms; response fields of `rows`, `data`, row
//! fields of tables, lists, charts, the binds of a `viz` and timelines; text keys; value contexts (`row` inside a
//! row, `result` after a call, `error` inside `on_error`); limits. Types are checked where both sides are known.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ui::*;
use crate::{Change, Descriptor, Endpoint, Error, Field, FieldType};

/// Limits per document (`E_UI_LIMIT`).
pub const MAX_SCREENS: usize = 200;
pub const MAX_QUERIES: usize = 50;
pub const MAX_FOLLOWED: usize = 8;
pub const MAX_NODES: usize = 2_000;
/// The document as JSON, every locale's texts included: what a browser loads (once per version: it is immutable and
/// gzipped on the way). A localized plugin's catalogs hold its screens' texts and those its code builds (`ctx.text`),
/// so a large plugin in several languages reaches a few MiB; 16 MiB leaves it room.
pub const MAX_DOCUMENT: usize = 16 << 20;
/// The largest sidebar priority, either way (`ui.priority` is -`MAX_PRIORITY` to `MAX_PRIORITY`).
pub const MAX_PRIORITY: i64 = 1_000_000;
/// One locale's catalog, keys and templates: as large as the document, so the document's limit is the one that binds;
/// it names the locale when one catalog alone is too large.
pub const MAX_TEXTS: usize = 16 << 20;

/// A size as a person reads it and to the byte: `16.2 MiB (16987654 bytes)`, `16 MiB (16777216 bytes)`.
fn bytes(n: usize) -> String {
    let (unit, of) = if n >= 1 << 20 {
        ("MiB", (1 << 20) as f64)
    } else {
        ("KiB", 1024.0)
    };
    let v = n as f64 / of;
    let v = if v.fract() == 0.0 {
        format!("{v}")
    } else {
        format!("{v:.1}")
    };
    format!("{v} {unit} ({n} bytes)")
}

/// The shortest poll.
pub const MIN_POLL: u32 = 15;

/// What a screen, overlay or contribution needs of a client: the highest catalog revision of its interactive parts
/// (forms, inputs, buttons, menus, steps) and of its display parts. An interactive part inside a newer layout (a
/// button in a `board`) needs the layout's revision: a client that cannot draw the layout cannot show the button.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize)]
pub struct Requires {
    pub interactive: u32,
    pub display: u32,
}

impl Requires {
    /// `full`, `degraded` (a display part is newer: its fallback or a placeholder is drawn) or `unsupported`.
    pub fn compat(&self, client: u32) -> &'static str {
        if self.interactive > client {
            "unsupported"
        } else if self.display > client {
            "degraded"
        } else {
            "full"
        }
    }
}

/// Per screen id, document-level overlay id (`overlay:<id>`) and `nav`/`home`/`commands`, what it requires.
pub fn requirements(ui: &Ui) -> BTreeMap<String, Requires> {
    /// `within`: the highest revision of the layouts the node is in.
    fn walk(n: &Node, r: &mut Requires, within: u32) {
        let rev = n.kind.revision().max(within);
        if n.kind.interactive() {
            r.interactive = r.interactive.max(rev);
        } else {
            r.display = r.display.max(rev);
        }
        for c in children(&n.kind) {
            walk(c, r, rev);
        }
        if let Kind::Form(f) = &n.kind {
            for s in &f.sections {
                for i in &s.inputs {
                    r.interactive = r.interactive.max(1);
                    let _ = i;
                }
            }
        }
    }
    fn node(n: &Node, r: &mut Requires) {
        walk(n, r, 0);
    }
    fn actions(a: &[Action], r: &mut Requires) {
        for s in a.iter().flat_map(|a| a.steps.iter().chain(&a.on_error)) {
            r.interactive = r.interactive.max(s.revision());
        }
    }
    let mut out = BTreeMap::new();
    for s in &ui.screens {
        let mut r = Requires::default();
        node(&s.layout, &mut r);
        s.header.iter().for_each(|n| node(n, &mut r));
        actions(&s.actions, &mut r);
        for o in &s.overlays {
            node(&o.layout, &mut r);
            o.buttons.iter().for_each(|n| node(n, &mut r));
            actions(&o.actions, &mut r);
        }
        out.insert(s.id.clone(), r);
    }
    for o in &ui.overlays {
        let mut r = Requires::default();
        node(&o.layout, &mut r);
        o.buttons.iter().for_each(|n| node(n, &mut r));
        actions(&o.actions, &mut r);
        out.insert(format!("overlay:{}", o.id), r);
    }
    let mut home = Requires::default();
    for w in &ui.home {
        node(&w.node, &mut home);
    }
    if !ui.home.is_empty() {
        out.insert("home".into(), home);
    }
    out
}

/// The children of a primitive (layout containers, row actions, toolbars, actions of notices and empties).
pub fn children(k: &Kind) -> Vec<&Node> {
    match k {
        Kind::Stack(s) => s.children.iter().collect(),
        Kind::Columns(c) => c.children.iter().collect(),
        Kind::Section(s) => s
            .actions
            .iter()
            .chain(&s.children)
            .chain(&s.footer)
            .collect(),
        Kind::Card(c) => c.children.iter().collect(),
        Kind::Tabs(t) => t.tabs.iter().flat_map(|t| t.children.iter()).collect(),
        Kind::Split(s) => vec![s.list.as_ref(), s.detail.as_ref()],
        Kind::Board(b) => b.children.iter().map(|c| &c.node).collect(),
        Kind::Table(t) => t.row_actions.iter().chain(&t.toolbar).collect(),
        Kind::List(l) => l.row_actions.iter().collect(),
        Kind::Empty(e) => e.action.iter().map(|b| b.as_ref()).collect(),
        Kind::Notice(n) => n.action.iter().map(|b| b.as_ref()).collect(),
        Kind::RecordHeader(h) => h.tags.iter().chain(&h.actions).collect(),
        Kind::Header(h) => h.icons.iter().collect(),
        _ => vec![],
    }
}

/// A record: a `stack` whose first child, past leading `breadcrumbs` and `notice`s, is its `record_header`.
pub fn is_record(n: &Node) -> bool {
    let Kind::Stack(s) = &n.kind else {
        return false;
    };
    s.children
        .iter()
        .find(|c| !matches!(c.kind, Kind::Breadcrumbs(_) | Kind::Notice(_)))
        .is_some_and(|c| matches!(c.kind, Kind::RecordHeader(_)))
}

/// Every problem of the descriptor's `topics` and `ui` (empty when valid or absent).
pub fn validate_ui(d: &Descriptor) -> Vec<Error> {
    checked(Check::new(d))
}

/// [`validate_ui`] of a document that is already published. One that breaks a rule of the buttons in a table's rows
/// alone is valid: it was accepted before the buttons ran anything, and the rest of its screens work.
pub fn validate_published_ui(d: &Descriptor) -> Vec<Error> {
    let errors = validate_ui(d);
    if errors.is_empty() {
        return errors;
    }
    let before = checked(Check {
        buttons: false,
        ..Check::new(d)
    });
    if before.is_empty() { before } else { errors }
}

fn checked(mut c: Check<'_>) -> Vec<Error> {
    let d = c.d;
    c.topics();
    if let Some(ui) = &d.ui {
        c.document(ui);
    }
    c.errors
}

/// A button in the rows of a `viz` table: a column with `"f": "button"` and an `action`.
pub struct VizButton<'a> {
    /// Where the column is in the options: `cols[3]`, `narrow.cols[1]`.
    pub path: String,
    pub action: &'a str,
    /// The button's words, when the column gives them (else each row does).
    pub text: Option<&'a str>,
}

/// The buttons in the rows of a `table.grid` or a `table.list` that run an action of the frame, of the card's columns
/// and of those it has on a phone (`narrow`). `open` is the card's own link, not an action.
pub fn viz_buttons(v: &Viz) -> Vec<VizButton<'_>> {
    if v.family != "table" || !matches!(v.kind.as_str(), "grid" | "list") {
        return vec![];
    }
    let narrow = v.options.get("narrow").and_then(|n| n.get("cols"));
    [("cols", v.options.get("cols")), ("narrow.cols", narrow)]
        .into_iter()
        .flat_map(|(at, cols)| {
            let cols = cols.and_then(|c| c.as_array()).into_iter().flatten();
            cols.enumerate().filter_map(move |(i, c)| {
                let get = |k: &str| c.get(k).and_then(|x| x.as_str());
                let action = get("action").filter(|a| *a != "open")?;
                (get("f") == Some("button")).then(|| VizButton {
                    path: format!("{at}[{i}]"),
                    action,
                    text: get("text"),
                })
            })
        })
        .collect()
}

/// The query whose rows a `viz` table draws: its last `rows` bind to `rows`.
pub fn viz_rows_query(v: &Viz) -> Option<&str> {
    match &v.bind.iter().rev().find(|b| b.to == "rows")?.from {
        VizSource::Rows { query, .. } => Some(query),
        _ => None,
    }
}

/// Every node of the document: screens (header, layout, overlays), document overlays, home widgets.
pub fn all_nodes(ui: &Ui) -> Vec<(String, &Node)> {
    fn walk<'n>(n: &'n Node, p: String, out: &mut Vec<(String, &'n Node)>) {
        for (i, c) in children(&n.kind).into_iter().enumerate() {
            walk(c, format!("{p}.{}[{i}]", n.kind.name()), out);
        }
        if let Some(f) = &n.fallback {
            walk(f, format!("{p}.fallback"), out);
        }
        out.push((p, n));
    }
    fn overlay<'n>(o: &'n Overlay, p: String, out: &mut Vec<(String, &'n Node)>) {
        walk(&o.layout, format!("{p}.layout"), out);
        for (i, b) in o.buttons.iter().enumerate() {
            walk(b, format!("{p}.buttons[{i}]"), out);
        }
    }
    let mut out = vec![];
    for s in &ui.screens {
        let p = format!("ui.screens[{}]", s.id);
        walk(&s.layout, format!("{p}.layout"), &mut out);
        for (i, h) in s.header.iter().enumerate() {
            walk(h, format!("{p}.header[{i}]"), &mut out);
        }
        for o in &s.overlays {
            overlay(o, format!("{p}.overlays[{}]", o.id), &mut out);
        }
    }
    for o in &ui.overlays {
        overlay(o, format!("ui.overlays[{}]", o.id), &mut out);
    }
    for w in &ui.home {
        walk(&w.node, format!("ui.home[{}].node", w.id), &mut out);
    }
    out
}

/// Where the document uses the deprecated `chat` node.
fn chat_nodes(ui: &Ui) -> Vec<String> {
    all_nodes(ui)
        .into_iter()
        .filter(|(_, n)| matches!(n.kind, Kind::Chat(_)))
        .map(|(p, _)| p)
        .collect()
}

/// Warnings: a mutating `ui` endpoint called by an action without idempotency; a followed topic no endpoint
/// and no agent's runs invalidate; the deprecated `chat` node.
pub fn ui_warnings(d: &Descriptor) -> Vec<Error> {
    let mut out = vec![];
    let Some(ui) = &d.ui else { return out };
    for p in chat_nodes(ui) {
        out.push(
            Error::new(
                "W_UI_DEPRECATED",
                format!("{p}.chat"),
                "the chat node is deprecated: stream, post, composer, header and strip replace it in catalog 3",
            )
            .help("build the screen from a fill split with a header, a stream of posts and a composer"),
        );
    }
    let mut called = HashSet::new();
    let all_actions = ui
        .screens
        .iter()
        .flat_map(|s| {
            s.actions
                .iter()
                .chain(s.overlays.iter().flat_map(|o| o.actions.iter()))
        })
        .chain(ui.overlays.iter().flat_map(|o| o.actions.iter()))
        .chain(ui.menus.iter().flat_map(|m| m.actions.iter()));
    for a in all_actions {
        for s in a.steps.iter().chain(&a.on_error) {
            if let Step::Call(c) = s {
                called.insert(c.endpoint.as_str());
            }
        }
    }
    for e in &d.endpoints {
        if called.contains(e.name.as_str())
            && !read_only(e)
            && e.idempotency == crate::Idempotency::Off
        {
            out.push(
                Error::new(
                    "W_UI_CALL_NOT_IDEMPOTENT",
                    format!("endpoints[{}]", e.name),
                    format!("{} changes data, is called from the UI and has no idempotency", e.name),
                )
                .help("an unknown outcome (a lost answer) can then not be retried safely; set idempotency optional"),
            );
        }
    }
    let invalidated: HashSet<&str> = d
        .endpoints
        .iter()
        .flat_map(|e| e.invalidates.iter().map(|i| i.topic.as_str()))
        // the runs of an agent invalidate the topic it names
        .chain(d.agents.iter().map(|a| a.topic.as_str()))
        .collect();
    let mut followed = BTreeMap::new();
    let queries = ui.queries.iter().chain(ui.screens.iter().flat_map(|s| {
        s.queries
            .iter()
            .chain(s.overlays.iter().flat_map(|o| o.queries.iter()))
    }));
    for q in queries {
        for f in &q.follow {
            followed.entry(f.topic.as_str()).or_insert(q.name.as_str());
        }
    }
    for (topic, q) in followed {
        if !invalidated.contains(topic) && !d.topics.iter().any(|t| t.name == topic && t.manual) {
            out.push(
                Error::new(
                    "W_UI_TOPIC_NEVER_INVALIDATED",
                    format!("topics[{topic}]"),
                    format!("query {q} follows {topic}, but no endpoint declares that it invalidates it"),
                )
                .help("declare .invalidates(TOPIC) on the endpoints that change it, or mark the topic manual if code calls ctx.invalidate"),
            );
        }
    }
    out
}

fn read_only(e: &Endpoint) -> bool {
    e.read_only
}

/// The UI change classes of a new version: removed screens, document overlays, commands and record menus, and new
/// required params, are breaking; new screens and contributions are additions (the rest is a patch).
pub fn ui_changes(old: &Descriptor, new: &Descriptor) -> Vec<Change> {
    let empty = Ui::default();
    let (o, n) = (
        old.ui.as_ref().unwrap_or(&empty),
        new.ui.as_ref().unwrap_or(&empty),
    );
    let mut out = vec![];
    for s in &o.screens {
        match n.screens.iter().find(|x| x.id == s.id) {
            None => out.push(Change::new(
                "E_UI_SCREEN_REMOVED",
                format!("ui.screens[{}]", s.id),
                format!(
                    "screen {} was removed: links and bookmarks to it break",
                    s.id
                ),
                true,
            )),
            Some(x) => {
                // a param with a default is never missing: a link without it gets the default
                for p in x
                    .params
                    .iter()
                    .filter(|p| p.required && p.default.is_none())
                {
                    if !s
                        .params
                        .iter()
                        .any(|q| q.name == p.name && q.required && q.default.is_none())
                    {
                        out.push(Change::new(
                            "E_UI_PARAM_REQUIRED",
                            format!("ui.screens[{}].params[{}]", s.id, p.name),
                            format!(
                                "screen {} now requires param {}: older links lack it",
                                s.id, p.name
                            ),
                            true,
                        ));
                    }
                }
            }
        }
    }
    for x in &o.overlays {
        if !n.overlays.iter().any(|y| y.id == x.id) {
            out.push(Change::new(
                "E_UI_OVERLAY_REMOVED",
                format!("ui.overlays[{}]", x.id),
                format!("overlay {} was removed", x.id),
                true,
            ));
        }
    }
    for c in &o.commands {
        if !n.commands.iter().any(|y| y.id == c.id) {
            out.push(Change::new(
                "E_UI_COMMAND_REMOVED",
                format!("ui.commands[{}]", c.id),
                format!("command {} was removed", c.id),
                true,
            ));
        }
    }
    for m in &o.menus {
        if !n.menus.iter().any(|y| y.message == m.message) {
            out.push(Change::new(
                "E_UI_MENU_REMOVED",
                format!("ui.menus[{}]", m.message),
                format!("the record menu of {} was removed", m.message),
                true,
            ));
        }
    }
    // the deprecated chat node stays valid where it was, but no version may start using it
    if chat_nodes(o).is_empty() {
        for p in chat_nodes(n) {
            out.push(Change::new(
                "E_UI_DEPRECATED_ADDED",
                format!("{p}.chat"),
                "the chat node is deprecated: a new version may keep it, not add it (use stream, post, composer)",
                true,
            ));
        }
    }
    for s in &n.screens {
        if !o.screens.iter().any(|x| x.id == s.id) {
            out.push(Change::new(
                "UI_SCREEN_ADDED",
                format!("ui.screens[{}]", s.id),
                format!("screen {} was added", s.id),
                false,
            ));
        }
    }
    out
}

// ---------------------------------------------------------------------------------------------- the checker

/// What names a scope (a screen, an overlay, the document level) offers.
#[derive(Default, Clone)]
struct Scope<'a> {
    params: HashMap<&'a str, &'a str>,
    /// The defaults of the params that have one.
    defaults: HashMap<&'a str, &'a serde_json::Value>,
    state: HashMap<&'a str, &'a str>,
    /// The defaults of the state values.
    state_defaults: HashMap<&'a str, &'a serde_json::Value>,
    queries: HashMap<&'a str, &'a Query>,
    actions: HashMap<&'a str, &'a Action>,
    overlays: HashSet<&'a str>,
}

/// Where a value is read: inside a row of a message, a form of a request, after a call, inside `on_error`.
#[derive(Default, Clone)]
struct Ctx {
    row: Option<String>,
    /// The lookups of the row's query (`row.<as>.<field>`): name, message.
    joins: Vec<(String, String)>,
    form: Option<String>,
    /// The form's `pick` inputs (`form.<name>.count`, `.agents`, `.first`, `.query`).
    picks: Vec<String>,
    result: Option<String>,
    error: bool,
    /// The drop values available here (catalog 5), each with its type when known.
    moves: Vec<(MoveField, Option<String>)>,
    /// The target column's row message, in a board's rules of columns from a query (catalog 5).
    column: Option<String>,
}

/// The form context of an agent run's message box (its only value is `{form: text}`).
const MESSAGE_BOX: &str = "$message";
/// The form context of a `composer` (catalog 3): `$composer:<option>,<option>`; `{form: text, audio, duration,
/// language, words, reply}` and each option (a bool).
const COMPOSER: &str = "$composer";
/// The composer's options list carries this entry when it has `to`: its send action reads `form.to`.
const COMPOSER_TO: &str = "=to";
/// The form context of a post's edit, reactions, card and proposals (catalog 3): `{form: text, emoji, to, proposal}`.
const POST_FORM: &str = "$post";
/// The form context of a toggle `icon_button` (catalog 3): `{form: pressed}`.
const TOGGLE: &str = "$toggle";
/// The form context of a conversation's message box: `{form: text}` and `{form: to}`.
const THREAD_COMPOSER: &str = "$thread_composer";
/// The form context of a chat screen's composers: `{form: text}`, `to`, `also` and `emoji`; the thread's bell:
/// `{form: follow}`.
const CHAT_FORM: &str = "$chat";

struct Check<'a> {
    d: &'a Descriptor,
    /// whether the buttons in a table's rows are checked (see [`validate_published_ui`])
    buttons: bool,
    errors: Vec<Error>,
    nodes: usize,
    en: HashSet<&'a str>,
    /// actions referenced, with the contexts they are referenced from (for `row` and `form` values)
    used: HashMap<(String, &'a str), Vec<Ctx>>,
    /// the request of the form in the frame whose queries are checked (a quote query reads the form's values)
    frame_form: Option<String>,
    /// the node being checked is inside a board (a board is not nested in another)
    in_board: bool,
    /// the frame being checked (catalog 3): its streams' ids, the composers' `for`, its primary composers, the
    /// bottom-anchored streams of each column (a split's side starts a column)
    frame: Frame,
}

#[derive(Default)]
struct Frame {
    /// a screen's frame (an overlay's and a home widget's are not): a stream may be carried only here
    screen: bool,
    /// the carried streams so far (one per screen)
    carried: usize,
    streams: HashSet<String>,
    fors: Vec<(String, String)>,
    primaries: usize,
    columns: Vec<usize>,
}

impl<'a> Check<'a> {
    fn new(d: &'a Descriptor) -> Self {
        let en =
            d.ui.as_ref()
                .and_then(|u| u.texts.get("en"))
                .map(|m| m.keys().map(String::as_str).collect())
                .unwrap_or_default();
        Self {
            d,
            buttons: true,
            errors: vec![],
            nodes: 0,
            en,
            used: HashMap::new(),
            frame_form: None,
            in_board: false,
            frame: Frame::default(),
        }
    }

    fn err(&mut self, code: &'static str, path: impl Into<String>, msg: impl Into<String>) {
        self.errors.push(Error::new(code, path, msg));
    }

    fn topics(&mut self) {
        let mut seen = HashSet::new();
        for (i, t) in self.d.topics.iter().enumerate() {
            let p = format!(
                "topics[{}]",
                if t.name.is_empty() {
                    i.to_string()
                } else {
                    t.name.clone()
                }
            );
            if !snake(&t.name) {
                self.err(
                    "E_TOPIC_NAME",
                    format!("{p}.name"),
                    format!("{:?} is not a topic name (snake_case)", t.name),
                );
            }
            if !seen.insert(t.name.as_str()) {
                self.err(
                    "E_TOPIC_DUP",
                    &p,
                    format!("topic {} is declared twice", t.name),
                );
            }
            if !self.d.messages.iter().any(|m| m.name == t.key) {
                self.err(
                    "E_TOPIC_KEY",
                    format!("{p}.key"),
                    format!("the key message {} is not declared", t.key),
                );
            }
            for r in &t.roles {
                if !self.d.roles.iter().any(|x| &x.name == r) && !r.starts_with("workspace.") {
                    self.err(
                        "E_TOPIC_ROLE",
                        format!("{p}.roles"),
                        format!("role {r} is not declared"),
                    );
                }
            }
        }
        for t in &self.d.topics {
            // a keyed topic (its key message has fields) needs a read endpoint that admits keys
            let keyed = self
                .d
                .messages
                .iter()
                .find(|m| m.name == t.key)
                .is_some_and(|m| !m.fields.is_empty());
            if keyed && t.authorize.is_none() {
                self.err(
                    "E_TOPIC_AUTHORIZE",
                    format!("topics[{}].authorize", t.name),
                    format!(
                        "topic {} is keyed by {}: name the read endpoint that admits a key (.authorize(..))",
                        t.name, t.key
                    ),
                );
            }
            if let Some(a) = &t.authorize {
                match self.d.endpoints.iter().find(|e| &e.name == a) {
                    None => self.err("E_UI_ENDPOINT_UNKNOWN", format!("topics[{}].authorize", t.name), format!("endpoint {a} is not declared")),
                    Some(e) if !self.covers(&e.input, &t.key) => self.err(
                        "E_TOPIC_AUTHORIZE",
                        format!("topics[{}].authorize", t.name),
                        format!("{a} takes {}, which lacks a field of the topic's key {} (same name and type)", e.input, t.key),
                    ),
                    Some(e) if !read_only(e) => self.err("E_UI_QUERY_MUTATES", format!("topics[{}].authorize", t.name), format!("{a} must be read-only")),
                    _ => {}
                }
            }
        }
        for e in &self.d.endpoints {
            for (i, inv) in e.invalidates.iter().enumerate() {
                let p = format!("endpoints[{}].invalidates[{i}]", e.name);
                match self.d.topics.iter().find(|x| x.name == inv.topic) {
                    None => self.err(
                        "E_UI_TOPIC_UNKNOWN",
                        &p,
                        format!("topic {} is not declared", inv.topic),
                    ),
                    Some(t) => {
                        for k in &inv.key {
                            if self.path(&t.key, &k.field).is_none() {
                                self.err(
                                    "E_UI_FIELD_UNKNOWN",
                                    format!("{p}.key"),
                                    format!("{} has no field {}", t.key, k.field),
                                );
                            }
                            if self.path(&e.output, &k.from).is_none() {
                                self.err(
                                    "E_UI_FIELD_UNKNOWN",
                                    format!("{p}.key"),
                                    format!("{} has no field {}", e.output, k.from),
                                );
                            }
                        }
                    }
                }
            }
        }
    }

    /// The landing names a screen of the plugin that opens without arguments (`E_UI_LANDING`).
    fn landing(&mut self, ui: &Ui, screens: &HashMap<&str, &Screen>) {
        let Some(id) = &ui.landing else { return };
        match screens.get(id.as_str()) {
            None => self.err(
                "E_UI_LANDING",
                "ui.landing",
                format!("the landing {id:?} is not a screen of this plugin"),
            ),
            Some(s) => {
                let required: Vec<&str> = s
                    .params
                    .iter()
                    .filter(|p| p.required && p.default.is_none())
                    .map(|p| p.name.as_str())
                    .collect();
                if !required.is_empty() {
                    self.err(
                        "E_UI_LANDING",
                        "ui.landing",
                        format!(
                            "the landing screen {id} requires param {}: a plugin opens on it without arguments \
                             (give the param a default or make it optional)",
                            required.join(", ")
                        ),
                    );
                }
            }
        }
    }

    /// `visible` of a screen, a navigation entry or a command asks for the viewer's roles only: the platform answers
    /// it before anything of the plugin is drawn, so there is no param, state or data to read (`E_UI_VISIBLE`).
    fn visible(&mut self, c: Option<&Cond>, at: &str) {
        let Some(c) = c else { return };
        let p = format!("{at}.visible");
        if c.by_roles(&|_| true).is_none() {
            self.errors.push(
                Error::new(
                    "E_UI_VISIBLE",
                    p,
                    "visible reads something else than the viewer's roles",
                )
                .help(
                    "compare whether the viewer has a role with true or false, and combine such conditions with and, \
                     or, not; a condition on data belongs to a node inside the screen",
                ),
            );
            return;
        }
        self.cond(c, &p, &Scope::default(), &Ctx::default());
    }

    /// The sidebar priority is within -`MAX_PRIORITY`..=`MAX_PRIORITY` (`E_UI_PRIORITY`).
    fn priority(&mut self, ui: &Ui) {
        if let Some(n) = ui.priority
            && !(-MAX_PRIORITY..=MAX_PRIORITY).contains(&n)
        {
            self.err(
                "E_UI_PRIORITY",
                "ui.priority",
                format!("the priority is {n}, -{MAX_PRIORITY} to {MAX_PRIORITY}"),
            );
        }
    }

    fn document(&mut self, ui: &'a Ui) {
        if ui.catalog == 0 || ui.catalog > CATALOG {
            self.err(
                "E_UI_CATALOG",
                "ui.catalog",
                format!(
                    "catalog revision {} is not known (this platform knows 1..={CATALOG})",
                    ui.catalog
                ),
            );
        }
        if let Ok(s) = serde_json::to_string(ui)
            && s.len() > MAX_DOCUMENT
        {
            self.err(
                "E_UI_LIMIT",
                "ui",
                format!(
                    "the document is {}, at most {} (every locale's texts included)",
                    bytes(s.len()),
                    bytes(MAX_DOCUMENT)
                ),
            );
        }
        for (loc, m) in &ui.texts {
            let size: usize = m.iter().map(|(k, v)| k.len() + v.len()).sum();
            if size > MAX_TEXTS {
                self.err(
                    "E_UI_LIMIT",
                    format!("ui.texts[{loc}]"),
                    format!(
                        "the {loc} catalog is {}, at most {} (keys and texts)",
                        bytes(size),
                        bytes(MAX_TEXTS)
                    ),
                );
            }
        }
        if !ui.texts.is_empty() && !ui.texts.contains_key("en") {
            self.err(
                "E_UI_TEXT_LOCALE",
                "ui.texts",
                "a text catalog needs an en locale (the fallback)",
            );
        }
        if ui.screens.len() + ui.overlays.len() > MAX_SCREENS {
            self.err(
                "E_UI_LIMIT",
                "ui.screens",
                format!("at most {MAX_SCREENS} screens and overlays"),
            );
        }
        // document level: its queries and overlays are visible everywhere
        let mut doc = Scope::default();
        self.queries("ui", &ui.queries, &mut doc, &Scope::default());
        let mut ids = HashSet::new();
        for o in &ui.overlays {
            if !ids.insert(o.id.as_str()) {
                self.err(
                    "E_UI_DUP",
                    format!("ui.overlays[{}]", o.id),
                    format!("overlay {} is declared twice", o.id),
                );
            }
            doc.overlays.insert(&o.id);
        }
        let screens: HashMap<&str, &Screen> =
            ui.screens.iter().map(|s| (s.id.as_str(), s)).collect();
        let mut seen = HashSet::new();
        for s in &ui.screens {
            if !snake(&s.id) {
                self.err(
                    "E_UI_NAME",
                    format!("ui.screens[{}].id", s.id),
                    format!("{:?} is not a screen id (snake_case)", s.id),
                );
            }
            if !seen.insert(s.id.as_str()) {
                self.err(
                    "E_UI_DUP",
                    format!("ui.screens[{}]", s.id),
                    format!("screen {} is declared twice", s.id),
                );
            }
        }
        for s in &ui.screens {
            let p = format!("ui.screens[{}]", s.id);
            self.text(&s.title, &format!("{p}.title"));
            self.visible(s.visible.as_ref(), &p);
            let mut sc = doc.clone();
            self.params(&p, &s.params, &s.state, &mut sc);
            self.frame_form = self.form_request(&s.layout);
            self.queries(&p, &s.queries, &mut sc, &doc);
            self.frame_form = None;
            for o in &s.overlays {
                if !sc.overlays.insert(&o.id) {
                    self.err(
                        "E_UI_DUP",
                        format!("{p}.overlays[{}]", o.id),
                        format!("overlay {} is declared twice", o.id),
                    );
                }
            }
            self.action_names(&p, &s.actions, &mut sc);
            self.nodes = 0;
            self.begin_frame(true);
            for (i, n) in s.header.iter().enumerate() {
                self.node(
                    n,
                    &format!("{p}.header[{i}]"),
                    &sc,
                    &Ctx::default(),
                    &screens,
                );
            }
            self.node(
                &s.layout,
                &format!("{p}.layout"),
                &sc,
                &Ctx::default(),
                &screens,
            );
            self.end_frame(&p);
            for o in &s.overlays {
                self.overlay(&format!("{p}.overlays[{}]", o.id), o, &sc, &screens);
            }
            self.nodes_limit(&p);
            self.actions(&p, &s.actions, &sc, &screens);
        }
        for o in &ui.overlays {
            self.nodes = 0;
            self.overlay(&format!("ui.overlays[{}]", o.id), o, &doc, &screens);
            self.nodes_limit(&format!("ui.overlays[{}]", o.id));
        }
        self.sides(ui);
        // contributions
        self.landing(ui, &screens);
        self.priority(ui);
        for (i, g) in ui.nav.iter().enumerate() {
            let p = format!("ui.nav[{i}]");
            self.text(&g.title, &format!("{p}.title"));
            for (j, e) in g.entries.iter().enumerate() {
                self.nav_entry(e, &format!("{p}.entries[{j}]"), &doc, &screens);
            }
            if let Some(each) = &g.each {
                if !g.entries.is_empty() {
                    self.err(
                        "E_UI_SHAPE",
                        format!("{p}.entries"),
                        "a group per row has its entries in `each`, none of its own",
                    );
                }
                self.nav_each(each, &format!("{p}.each"), &doc, &screens);
            }
        }
        for (i, w) in ui.home.iter().enumerate() {
            let p = format!(
                "ui.home[{}]",
                if w.id.is_empty() {
                    i.to_string()
                } else {
                    w.id.clone()
                }
            );
            self.text(&w.title, &format!("{p}.title"));
            self.node(
                &w.node,
                &format!("{p}.node"),
                &doc,
                &Ctx::default(),
                &screens,
            );
            if let Some(t) = &w.open {
                self.target(
                    t,
                    &format!("{p}.open"),
                    &doc,
                    &Ctx::default(),
                    &screens,
                    false,
                );
            }
        }
        let mut seen = HashSet::new();
        for c in &ui.commands {
            let p = format!("ui.commands[{}]", c.id);
            if !seen.insert(c.id.as_str()) {
                self.err(
                    "E_UI_DUP",
                    &p,
                    format!("command {} is declared twice", c.id),
                );
            }
            self.text(&c.title, &format!("{p}.title"));
            self.visible(c.visible.as_ref(), &p);
            self.target(
                &c.target,
                &format!("{p}.target"),
                &doc,
                &Ctx::default(),
                &screens,
                true,
            );
        }
        for (i, src) in ui.search.iter().enumerate() {
            let p = format!("ui.search[{i}]");
            self.text(&src.title, &format!("{p}.title"));
            let Some(e) = self.endpoint(&src.endpoint, &format!("{p}.endpoint")) else {
                continue;
            };
            if !read_only(e) {
                self.err(
                    "E_UI_QUERY_MUTATES",
                    format!("{p}.endpoint"),
                    format!("{} may change data; a search reads", e.name),
                );
            }
            let (input, output) = (e.input.clone(), e.output.clone());
            if self
                .path(&input, &src.text)
                .is_none_or(|f| f.ty != "string")
            {
                self.err(
                    "E_UI_FIELD_UNKNOWN",
                    format!("{p}.text"),
                    format!("{input} has no string field {}", src.text),
                );
            }
            let msg = match self
                .path(&output, &src.rows)
                .map(|f| (f.repeated, FieldType::parse(&f.ty)))
            {
                Some((true, Some(FieldType::Message(m)))) => m,
                _ => {
                    self.err(
                        "E_UI_ROWS",
                        format!("{p}.rows"),
                        format!("{output}.{} is not a repeated message field", src.rows),
                    );
                    continue;
                }
            };
            let rc = Ctx {
                row: Some(msg.clone()),
                ..Default::default()
            };
            self.row_view(&src.item, &msg, &format!("{p}.item"), &doc, &rc);
            self.target(&src.open, &format!("{p}.open"), &doc, &rc, &screens, true);
            for (j, a) in src.actions.iter().enumerate() {
                let ap = format!("{p}.actions[{j}]");
                self.text(&a.title, &format!("{ap}.title"));
                self.target(
                    &a.target,
                    &format!("{ap}.target"),
                    &doc,
                    &rc,
                    &screens,
                    true,
                );
            }
        }
        for m in &ui.menus {
            let p = format!("ui.menus[{}]", m.message);
            if self.message(&m.message).is_none() {
                self.err(
                    "E_UI_FIELD_UNKNOWN",
                    format!("{p}.message"),
                    format!("message {} is not declared", m.message),
                );
            }
            let mut sc = doc.clone();
            self.action_names(&p, &m.actions, &mut sc);
            let ctx = Ctx {
                row: Some(m.message.clone()),
                ..Default::default()
            };
            for (i, it) in m.items.iter().enumerate() {
                self.menu_item(it, &format!("{p}.items[{i}]"), &sc, &ctx);
            }
            self.actions(&p, &m.actions, &sc, &screens);
        }
        // text keys
        let keys = collect_keys(ui);
        for (path, key) in keys {
            if !self.en.contains(key.as_str()) {
                self.err(
                    "E_UI_TEXT_UNKNOWN",
                    path,
                    format!("text key {key} is not in the en catalog"),
                );
            }
        }
    }

    fn nodes_limit(&mut self, p: &str) {
        if self.nodes > MAX_NODES {
            self.err(
                "E_UI_LIMIT",
                p,
                format!("{} nodes, at most {MAX_NODES}", self.nodes),
            );
        }
    }

    fn overlay(
        &mut self,
        p: &str,
        o: &'a Overlay,
        outer: &Scope<'a>,
        screens: &HashMap<&str, &'a Screen>,
    ) {
        if !snake(&o.id) {
            self.err(
                "E_UI_NAME",
                format!("{p}.id"),
                format!("{:?} is not an overlay id (snake_case)", o.id),
            );
        }
        self.text(&o.title, &format!("{p}.title"));
        let mut sc = outer.clone();
        sc.params.clear();
        sc.defaults.clear();
        sc.state.clear();
        sc.actions.clear();
        self.params(p, &o.params, &o.state, &mut sc);
        let base = outer.clone();
        self.frame_form = self.form_request(&o.layout);
        self.queries(p, &o.queries, &mut sc, &base);
        self.frame_form = None;
        self.action_names(p, &o.actions, &mut sc);
        self.begin_frame(false);
        for (i, n) in o.buttons.iter().enumerate() {
            self.node(
                n,
                &format!("{p}.buttons[{i}]"),
                &sc,
                &Ctx::default(),
                screens,
            );
        }
        self.node(
            &o.layout,
            &format!("{p}.layout"),
            &sc,
            &Ctx::default(),
            screens,
        );
        self.end_frame(p);
        self.actions(p, &o.actions, &sc, screens);
    }

    /// `side` marks a part of a record: only a direct child of a record stack has it (`E_UI_SIDE_PLACE`), at most one
    /// per record (`E_UI_SIDE_MANY`). Screens (header, layout, overlays), document overlays and home widgets.
    fn sides(&mut self, ui: &Ui) {
        fn walk(n: &Node, p: String, in_record: bool, records: bool, out: &mut Vec<Error>) {
            if n.side && !in_record {
                out.push(
                    Error::new(
                        "E_UI_SIDE_PLACE",
                        format!("{p}.side"),
                        "side belongs to a part of a record: a direct child of a stack that starts with its record_header",
                    )
                    .help("move the part into the record's stack, next to its fields, or drop .side()"),
                );
            }
            let record = records && is_record(n);
            let mut sides = 0;
            for (i, c) in children(&n.kind).into_iter().enumerate() {
                let cp = format!("{p}.{}[{i}]", n.kind.name());
                if record && c.side {
                    sides += 1;
                    if sides > 1 {
                        out.push(
                            Error::new(
                                "E_UI_SIDE_MANY",
                                format!("{cp}.side"),
                                "a record has one side part (another child of this record is side already)",
                            )
                            .help("put the parts that go beside the record in one stack and mark that stack side"),
                        );
                    }
                }
                walk(c, cp, record, records, out);
            }
            if let Some(f) = &n.fallback {
                walk(f, format!("{p}.fallback"), false, records, out);
            }
        }
        let mut out = vec![];
        let overlay = |o: &Overlay, p: String, out: &mut Vec<Error>| {
            walk(&o.layout, format!("{p}.layout"), false, true, out);
            for (i, b) in o.buttons.iter().enumerate() {
                walk(b, format!("{p}.buttons[{i}]"), false, true, out);
            }
        };
        for s in &ui.screens {
            let p = format!("ui.screens[{}]", s.id);
            walk(&s.layout, format!("{p}.layout"), false, true, &mut out);
            for (i, h) in s.header.iter().enumerate() {
                walk(h, format!("{p}.header[{i}]"), false, true, &mut out);
            }
            for o in &s.overlays {
                overlay(o, format!("{p}.overlays[{}]", o.id), &mut out);
            }
        }
        for o in &ui.overlays {
            overlay(o, format!("ui.overlays[{}]", o.id), &mut out);
        }
        // a home widget is not a record page: a side part there has no record to sit beside
        for w in &ui.home {
            walk(
                &w.node,
                format!("ui.home[{}].node", w.id),
                false,
                false,
                &mut out,
            );
        }
        self.errors.extend(out);
    }

    fn begin_frame(&mut self, screen: bool) {
        self.frame = Frame {
            screen,
            columns: vec![0],
            ..Frame::default()
        };
    }

    /// The frame's composers belong to its streams; one primary composer.
    fn end_frame(&mut self, p: &str) {
        let f = std::mem::take(&mut self.frame);
        for (path, id) in &f.fors {
            if !f.streams.contains(id) {
                self.err(
                    "E_UI_STREAM_UNKNOWN",
                    format!("{path}.for"),
                    format!("no stream of this frame has the id {id}"),
                );
            }
        }
        if f.primaries > 1 {
            self.err(
                "E_UI_DUP",
                p,
                format!("{} primary composers; a frame has one", f.primaries),
            );
        }
    }

    fn params(&mut self, p: &str, params: &'a [Param], state: &'a [State], sc: &mut Scope<'a>) {
        for x in params {
            if !snake(&x.name) {
                self.err(
                    "E_UI_NAME",
                    format!("{p}.params[{}]", x.name),
                    format!("{:?} is not a param name", x.name),
                );
            }
            if FieldType::parse(&x.ty).is_none() {
                self.err(
                    "E_UI_STATE_TYPE",
                    format!("{p}.params[{}].type", x.name),
                    format!("{:?} is not a type", x.ty),
                );
            }
            if sc.params.insert(&x.name, &x.ty).is_some() {
                self.err(
                    "E_UI_DUP",
                    format!("{p}.params[{}]", x.name),
                    format!("param {} is declared twice", x.name),
                );
            }
            if let Some(d) = &x.default {
                sc.defaults.insert(&x.name, d);
                if let Some(why) = self.param_default(&x.ty, d) {
                    self.err(
                        "E_UI_PARAM_DEFAULT",
                        format!("{p}.params[{}].default", x.name),
                        format!("the default of param {} {why}", x.name),
                    );
                }
            }
        }
        for x in state {
            if !snake(&x.name) {
                self.err(
                    "E_UI_NAME",
                    format!("{p}.state[{}]", x.name),
                    format!("{:?} is not a state name", x.name),
                );
            }
            if FieldType::parse(&x.ty).is_none() {
                self.err(
                    "E_UI_STATE_TYPE",
                    format!("{p}.state[{}].type", x.name),
                    format!("{:?} is not a type", x.ty),
                );
            }
            if sc.state.insert(&x.name, &x.ty).is_some() {
                self.err(
                    "E_UI_DUP",
                    format!("{p}.state[{}]", x.name),
                    format!("state {} is declared twice", x.name),
                );
            }
            if let Some(d) = &x.default {
                sc.state_defaults.insert(&x.name, d);
            }
            if let Some(d) = &x.phone_default
                && FieldType::parse(&x.ty).is_some()
                && !lit_fits(&x.ty, false, d)
            {
                self.err(
                    "E_UI_TYPE",
                    format!("{p}.state[{}].phone_default", x.name),
                    format!(
                        "the phone default of state {} is a {}, not {d}",
                        x.name, x.ty
                    ),
                );
            }
            for r in &x.reset {
                if !sc.params.contains_key(r.as_str()) {
                    self.err(
                        "E_UI_PARAM_UNKNOWN",
                        format!("{p}.state[{}].reset", x.name),
                        format!("param {r} is not declared"),
                    );
                }
            }
        }
    }

    /// What is wrong with a param's default, if anything. A default is what the param is when the link has none, so
    /// it is a value a link can carry: a string, a number or a boolean of the param's type, a value of its enum.
    fn param_default(&self, ty: &str, d: &serde_json::Value) -> Option<String> {
        use serde_json::Value as J;
        if !matches!(d, J::String(_) | J::Number(_) | J::Bool(_)) {
            return Some("is a string, a number or a boolean (a value a link can carry)".into());
        }
        if !lit_fits(ty, false, d) {
            return Some(format!("is a {ty}, not {d}"));
        }
        if let (Some(FieldType::Enum(e)), J::String(v)) = (FieldType::parse(ty), d)
            && let Some(known) = self.d.enums.iter().find(|x| x.name == e)
            && !known.values.contains(v)
        {
            return Some(format!("is a value of {e}, not {v:?}"));
        }
        None
    }

    fn queries(&mut self, p: &str, qs: &'a [Query], sc: &mut Scope<'a>, outer: &Scope<'a>) {
        if qs.len() > MAX_QUERIES {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.queries"),
                format!("at most {MAX_QUERIES} queries"),
            );
        }
        let mut followed = HashSet::new();
        for q in qs {
            let qp = format!("{p}.queries[{}]", q.name);
            if !snake(&q.name) {
                self.err(
                    "E_UI_NAME",
                    format!("{qp}.name"),
                    format!("{:?} is not a query name", q.name),
                );
            }
            if sc.queries.insert(&q.name, q).is_some()
                && !outer.queries.contains_key(q.name.as_str())
            {
                self.err(
                    "E_UI_DUP",
                    &qp,
                    format!("query {} is declared twice", q.name),
                );
            }
            let Some(e) = self.endpoint(&q.endpoint, &format!("{qp}.endpoint")) else {
                continue;
            };
            if !read_only(e) {
                self.errors.push(
                    Error::new("E_UI_QUERY_MUTATES", format!("{qp}.endpoint"), format!("{} may change data; a query runs by itself", e.name))
                        .help("queries call read-only endpoints (.read_only()); changes go through actions"),
                );
            }
            let ctx = Ctx {
                form: self.frame_form.clone(),
                ..Default::default()
            };
            for a in &q.args {
                self.arg(a, &e.input, &format!("{qp}.args[{}]", a.field), sc, &ctx);
            }
            if let Some(c) = &q.when {
                self.cond(c, &format!("{qp}.when"), sc, &ctx);
            }
            if let Some(r) = &q.rows {
                match self.path(&e.output, r) {
                    Some(f)
                        if f.repeated
                            && matches!(FieldType::parse(&f.ty), Some(FieldType::Message(_))) => {}
                    Some(_) => self.err(
                        "E_UI_ROWS",
                        format!("{qp}.rows"),
                        format!("{}.{r} is not a repeated message field", e.output),
                    ),
                    None => self.err(
                        "E_UI_FIELD_UNKNOWN",
                        format!("{qp}.rows"),
                        format!("{} has no field {r}", e.output),
                    ),
                }
            }
            if q.paged
                && (self.path(&e.input, "page_token").is_none()
                    || self.path(&e.output, "next_page_token").is_none())
            {
                self.err(
                    "E_UI_PAGED",
                    format!("{qp}.paged"),
                    format!(
                        "a paged query needs page_token in {} and next_page_token in {}",
                        e.input, e.output
                    ),
                );
            }
            if let Some(f) = &q.feed {
                if self.path(&e.input, &f.after).is_none() {
                    self.err(
                        "E_UI_FIELD_UNKNOWN",
                        format!("{qp}.feed.after"),
                        format!("{} has no field {}", e.input, f.after),
                    );
                }
                if self.path(&e.output, &f.cursor).is_none() {
                    self.err(
                        "E_UI_FIELD_UNKNOWN",
                        format!("{qp}.feed.cursor"),
                        format!("{} has no field {}", e.output, f.cursor),
                    );
                }
                if q.rows.is_none() {
                    self.err("E_UI_ROWS", format!("{qp}.feed"), "a feed needs rows");
                }
            }
            for (i, f) in q.follow.iter().enumerate() {
                followed.insert(f.topic.as_str());
                match self.d.topics.iter().find(|t| t.name == f.topic) {
                    None => self.err(
                        "E_UI_TOPIC_UNKNOWN",
                        format!("{qp}.follow[{i}]"),
                        format!("topic {} is not declared", f.topic),
                    ),
                    Some(t) => {
                        for a in &f.key {
                            self.arg(
                                a,
                                &t.key,
                                &format!("{qp}.follow[{i}].key[{}]", a.field),
                                sc,
                                &ctx,
                            );
                        }
                    }
                }
            }
            self.query_options(q, e, &qp);
            if let Some(s) = q.poll
                && s < MIN_POLL
            {
                self.err(
                    "E_UI_POLL",
                    format!("{qp}.poll"),
                    format!("poll every {s} s; at least {MIN_POLL}"),
                );
            }
        }
        if followed.len() > MAX_FOLLOWED {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.queries"),
                format!("{} topics followed, at most {MAX_FOLLOWED}", followed.len()),
            );
        }
    }

    fn action_names(&mut self, p: &str, actions: &'a [Action], sc: &mut Scope<'a>) {
        for a in actions {
            if !snake(&a.name) {
                self.err(
                    "E_UI_NAME",
                    format!("{p}.actions[{}]", a.name),
                    format!("{:?} is not an action name", a.name),
                );
            }
            if sc.actions.insert(&a.name, a).is_some() {
                self.err(
                    "E_UI_DUP",
                    format!("{p}.actions[{}]", a.name),
                    format!("action {} is declared twice", a.name),
                );
            }
        }
    }

    /// Validates the chains, each in the contexts it is used from (`row`, `form`).
    fn actions(
        &mut self,
        p: &str,
        actions: &'a [Action],
        sc: &Scope<'a>,
        screens: &HashMap<&str, &'a Screen>,
    ) {
        for a in actions {
            let ap = format!("{p}.actions[{}]", a.name);
            let ctxs = self
                .used
                .get(&(p.to_string(), a.name.as_str()))
                .cloned()
                .unwrap_or_else(|| vec![Ctx::default()]);
            let ctx = merge(&ctxs);
            // a drop value is read only where every use gives it (a board's move, not also a button)
            let reads_move = a.steps.iter().chain(&a.on_error).any(|s| match s {
                Step::Call(c) => c.args.iter().any(|x| matches!(x.value, Value::Move(_))),
                Step::Open(t) => t.args.iter().any(|x| matches!(x.value, Value::Move(_))),
                _ => false,
            });
            if reads_move && !ctx.moves.is_empty() && ctxs.iter().any(|c| c.moves.is_empty()) {
                self.errors.push(
                    Error::new(
                        "E_UI_MOVE_CONTEXT",
                        &ap,
                        format!(
                            "{} reads where a card was dropped, and is also run where nothing was",
                            a.name
                        ),
                    )
                    .help("declare a separate action for the button or menu item"),
                );
            }
            let mut c = ctx.clone();
            for (i, s) in a.steps.iter().enumerate() {
                self.step(s, &format!("{ap}.steps[{i}]"), sc, &mut c, screens);
            }
            let mut c = Ctx { error: true, ..ctx };
            for (i, s) in a.on_error.iter().enumerate() {
                self.step(s, &format!("{ap}.on_error[{i}]"), sc, &mut c, screens);
            }
        }
    }

    fn step(
        &mut self,
        s: &Step,
        p: &str,
        sc: &Scope<'a>,
        ctx: &mut Ctx,
        screens: &HashMap<&str, &'a Screen>,
    ) {
        match s {
            Step::Call(c) => {
                if let Some(q) = &c.pending
                    && !sc.queries.contains_key(q.as_str())
                {
                    self.err(
                        "E_UI_QUERY_UNKNOWN",
                        format!("{p}.pending"),
                        format!("query {q} is not declared here"),
                    );
                }
                if let Some(e) = self.endpoint(&c.endpoint, &format!("{p}.endpoint")) {
                    for a in &c.args {
                        self.arg(a, &e.input, &format!("{p}.args[{}]", a.field), sc, ctx);
                    }
                    if c.form {
                        match &ctx.form {
                            None => self.err(
                                "E_UI_REF_CONTEXT",
                                format!("{p}.form"),
                                "form values are only available to a form's submit action",
                            ),
                            // the call takes the form's message, or one with each of its fields (a draft)
                            Some(f) if *f != e.input && !self.covers(&e.input, f) => self.err(
                                "E_UI_ARG_TYPE",
                                format!("{p}.form"),
                                format!("the form fills {f}, the call takes {}", e.input),
                            ),
                            _ => {}
                        }
                    }
                    ctx.result = Some(e.output.clone());
                }
            }
            Step::Confirm(c) => {
                self.text(&c.title, &format!("{p}.title"));
                if let Some(t) = &c.text {
                    self.text(t, &format!("{p}.text"));
                }
                if let Some(v) = &c.typed {
                    self.value(v, &format!("{p}.typed"), sc, ctx);
                }
                for (k, t) in [("cancel_label", &c.cancel_label), ("summary", &c.summary)] {
                    if let Some(t) = t {
                        self.text(t, &format!("{p}.{k}"));
                    }
                }
            }
            Step::Open(t) => {
                if t.overlay.is_none() || t.screen.is_some() {
                    self.err("E_UI_TARGET", p, "open names an overlay");
                }
                self.target(t, p, sc, ctx, screens, true);
            }
            Step::Navigate(t) => {
                if t.screen.is_none() || t.overlay.is_some() {
                    self.err("E_UI_TARGET", p, "navigate names a screen");
                }
                self.target(t, p, sc, ctx, screens, false);
            }
            Step::Set(x) => {
                match (&x.state, &x.param) {
                    (Some(s), None) if !sc.state.contains_key(s.as_str()) => self.err(
                        "E_UI_STATE_UNKNOWN",
                        format!("{p}.state"),
                        format!("state {s} is not declared"),
                    ),
                    (None, Some(s)) if !sc.params.contains_key(s.as_str()) => self.err(
                        "E_UI_PARAM_UNKNOWN",
                        format!("{p}.param"),
                        format!("param {s} is not declared"),
                    ),
                    (Some(_), None) | (None, Some(_)) => {}
                    _ => self.err("E_UI_TARGET", p, "set names one state or one param"),
                }
                self.value(&x.value, &format!("{p}.value"), sc, ctx);
            }
            Step::Refresh { queries } => {
                for q in queries {
                    if !sc.queries.contains_key(q.as_str()) {
                        self.err(
                            "E_UI_QUERY_UNKNOWN",
                            format!("{p}.queries"),
                            format!("query {q} is not declared here"),
                        );
                    }
                }
            }
            Step::Toast(t) => {
                if let Some(x) = &t.text {
                    self.text(x, &format!("{p}.text"));
                }
                if let Some(x) = &t.description {
                    self.text(x, &format!("{p}.description"));
                }
                if let Some(a) = &t.action {
                    self.text(&a.label, &format!("{p}.action.label"));
                    if !sc.actions.contains_key(a.action.as_str()) {
                        self.err(
                            "E_UI_ACTION_UNKNOWN",
                            format!("{p}.action"),
                            format!("action {} is not declared here", a.action),
                        );
                    }
                }
                if t.error && !ctx.error {
                    self.err(
                        "E_UI_REF_CONTEXT",
                        format!("{p}.error"),
                        "an error toast belongs in on_error",
                    );
                }
            }
            Step::OpenUrl { value } => {
                if let Value::Lit(v) = value
                    && !v.as_str().is_some_and(|u| u.starts_with("https://"))
                {
                    self.err(
                        "E_UI_URL",
                        format!("{p}.value"),
                        "a URL is an https literal or a response field",
                    );
                }
                self.value(value, &format!("{p}.value"), sc, ctx);
            }
            Step::Draft { text } => self.text_val(text, &format!("{p}.text"), sc, ctx),
            Step::ReplyTo { name, key } => {
                self.value(name, &format!("{p}.name"), sc, ctx);
                self.value(key, &format!("{p}.key"), sc, ctx);
            }
            Step::ScrollTo { key } => {
                self.value(key, &format!("{p}.key"), sc, ctx);
            }
            Step::CopyValue(c) => match (&c.value, &c.link) {
                (Some(v), None) | (None, Some(v)) => {
                    self.value(v, p, sc, ctx);
                }
                _ => self.err("E_UI_SHAPE", p, "copy takes one of value and link"),
            },
            Step::Merge { query, row } => {
                let msg = self.rows_message(query, sc, p);
                let got = self.value(row, &format!("{p}.row"), sc, ctx);
                if let (Some(m), Some(g)) = (msg, got)
                    && let Some(FieldType::Message(x)) = FieldType::parse(&g)
                    && x != m
                {
                    self.err(
                        "E_UI_ARG_TYPE",
                        format!("{p}.row"),
                        format!("the rows of {query} are {m}, the value is {x}"),
                    );
                }
            }
            Step::Download(f) => self.download(f, p, ctx),
            Step::Close {} | Step::Back {} => {}
        }
    }

    /// A `download` step: a single `file` field of the answer of the call before it.
    fn download(&mut self, f: &str, p: &str, ctx: &Ctx) {
        let Some(m) = ctx.result.clone() else {
            self.err(
                "E_UI_REF_CONTEXT",
                p,
                "download reads a file of a call's answer: put it after a call",
            );
            return;
        };
        match self.path(&m, f) {
            None => self.err("E_UI_FIELD_UNKNOWN", p, format!("{m} has no field {f}")),
            Some(x) if !x.is_file() => self.err(
                "E_UI_ARG_TYPE",
                p,
                format!("{m}.{f} is {}; download takes a file field", x.ty),
            ),
            Some(x) if x.repeated => self.err(
                "E_UI_ARG_TYPE",
                p,
                format!("{m}.{f} is a list of files; download takes one file"),
            ),
            Some(_) => {}
        }
    }

    fn target(
        &mut self,
        t: &Target,
        p: &str,
        sc: &Scope<'a>,
        ctx: &Ctx,
        screens: &HashMap<&str, &'a Screen>,
        overlay_ok: bool,
    ) {
        if let Some(s) = &t.screen {
            match screens.get(s.as_str()) {
                None => self.err(
                    "E_UI_SCREEN_UNKNOWN",
                    format!("{p}.screen"),
                    format!("screen {s} is not declared"),
                ),
                Some(scr) => {
                    for a in &t.args {
                        if !scr.params.iter().any(|x| x.name == a.field) {
                            self.err(
                                "E_UI_PARAM_UNKNOWN",
                                format!("{p}.args[{}]", a.field),
                                format!("screen {s} has no param {}", a.field),
                            );
                        }
                        self.value(&a.value, &format!("{p}.args[{}]", a.field), sc, ctx);
                    }
                    for x in scr
                        .params
                        .iter()
                        .filter(|x| x.required && x.default.is_none())
                    {
                        if !t.args.iter().any(|a| a.field == x.name) {
                            self.err(
                                "E_UI_PARAM_MISSING",
                                format!("{p}.args"),
                                format!("screen {s} requires param {}", x.name),
                            );
                        }
                    }
                }
            }
        }
        if let Some(o) = &t.overlay {
            if !overlay_ok {
                self.err("E_UI_TARGET", p, "this target is a screen");
            }
            if !sc.overlays.contains(o.as_str()) {
                self.err(
                    "E_UI_OVERLAY_UNKNOWN",
                    format!("{p}.overlay"),
                    format!("overlay {o} is not declared here"),
                );
            }
            for a in &t.args {
                self.value(&a.value, &format!("{p}.args[{}]", a.field), sc, ctx);
            }
        }
        if t.screen.is_none() && t.overlay.is_none() {
            self.err("E_UI_TARGET", p, "a target names a screen or an overlay");
        }
    }

    fn nav_entry(
        &mut self,
        e: &'a NavEntry,
        p: &str,
        doc: &Scope<'a>,
        screens: &HashMap<&str, &'a Screen>,
    ) {
        self.text(&e.title, &format!("{p}.title"));
        self.visible(e.visible.as_ref(), p);
        if let Some(s) = &e.screen {
            let t = Target {
                screen: Some(s.clone()),
                overlay: None,
                args: e.args.clone(),
            };
            self.target(&t, p, doc, &Ctx::default(), screens, false);
        } else if e.children.is_empty() && e.rows.is_none() {
            self.err("E_UI_TARGET", p, "an entry opens a screen or has children");
        }
        if let Some(b) = &e.badge {
            self.value(b, &format!("{p}.badge"), doc, &Ctx::default());
        }
        for (i, c) in e.children.iter().enumerate() {
            if !c.children.is_empty() {
                self.err(
                    "E_UI_NAV_DEPTH",
                    format!("{p}.children[{i}]"),
                    "navigation has one level of children",
                );
            }
            self.nav_entry(c, &format!("{p}.children[{i}]"), doc, screens);
        }
        if let Some(r) = &e.rows {
            let rp = format!("{p}.rows");
            if let Some(msg) = self.rows_message(&r.query, doc, &rp) {
                for f in [Some(&r.label), r.badge.as_ref(), r.mentions.as_ref()]
                    .into_iter()
                    .flatten()
                {
                    if self.path(&msg, f).is_none() {
                        self.err("E_UI_FIELD_UNKNOWN", &rp, format!("{msg} has no field {f}"));
                    }
                }
                let ctx = Ctx {
                    row: Some(msg),
                    ..Default::default()
                };
                let t = Target {
                    screen: Some(r.screen.clone()),
                    overlay: None,
                    args: r.args.clone(),
                };
                self.target(&t, &rp, doc, &ctx, screens, false);
            }
            if !(1..=20).contains(&r.limit) {
                self.err(
                    "E_UI_LIMIT",
                    format!("{rp}.limit"),
                    "nav rows show 1 to 20 rows",
                );
            }
            if let Some(a) = &r.add
                && !doc.overlays.contains(a.overlay.as_str())
            {
                self.err(
                    "E_UI_OVERLAY_UNKNOWN",
                    format!("{rp}.add"),
                    format!("overlay {} is not a document overlay", a.overlay),
                );
            }
        }
    }

    fn nav_each(
        &mut self,
        each: &'a NavEach,
        p: &str,
        doc: &Scope<'a>,
        screens: &HashMap<&str, &'a Screen>,
    ) {
        if !(1..=20).contains(&each.limit) {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.limit"),
                "a sidebar shows 1 to 20 groups before \"Show all\"",
            );
        }
        if each.entries.is_empty() {
            self.err("E_UI_SHAPE", p, "a group per row has at least one entry");
        }
        let Some(msg) = self.rows_message(&each.query, doc, p) else {
            return;
        };
        for f in [Some(&each.label), each.avatar.as_ref()]
            .into_iter()
            .flatten()
        {
            if self.path(&msg, f).is_none() {
                self.err("E_UI_FIELD_UNKNOWN", p, format!("{msg} has no field {f}"));
            }
        }
        let ctx = Ctx {
            row: Some(msg),
            ..Default::default()
        };
        for (i, e) in each.entries.iter().enumerate() {
            let p = format!("{p}.entries[{i}]");
            self.text(&e.title, &format!("{p}.title"));
            self.visible(e.visible.as_ref(), &p);
            if let Some(b) = &e.badge {
                self.value(b, &format!("{p}.badge"), doc, &ctx);
            }
            if e.rows.is_some() || !e.children.is_empty() {
                self.err(
                    "E_UI_NAV_DEPTH",
                    &p,
                    "an entry of a group per row opens a screen: it has no rows or children",
                );
            }
            match &e.screen {
                Some(s) => {
                    let t = Target {
                        screen: Some(s.clone()),
                        overlay: None,
                        args: e.args.clone(),
                    };
                    self.target(&t, &p, doc, &ctx, screens, false);
                }
                None => self.err("E_UI_TARGET", &p, "an entry of a group per row opens a screen"),
            }
        }
    }

    fn menu_item(&mut self, it: &'a MenuItem, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        self.text(&it.label, &format!("{p}.label"));
        self.use_action(&it.action, p, sc, ctx);
        for c in [&it.visible, &it.enabled].into_iter().flatten() {
            self.cond(c, p, sc, ctx);
        }
    }

    fn use_action(&mut self, name: &str, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        match sc.actions.get_key_value(name) {
            None => self.err(
                "E_UI_ACTION_UNKNOWN",
                format!("{p}.action"),
                format!("action {name} is not declared here"),
            ),
            Some((k, _)) => {
                let scope = scope_path(p);
                self.used.entry((scope, k)).or_default().push(ctx.clone());
            }
        }
    }

    fn node(
        &mut self,
        n: &'a Node,
        p: &str,
        sc: &Scope<'a>,
        ctx: &Ctx,
        screens: &HashMap<&str, &'a Screen>,
    ) {
        self.nodes += 1;
        for c in [&n.visible, &n.enabled].into_iter().flatten() {
            self.cond(c, p, sc, ctx);
        }
        if let Some(f) = &n.fallback {
            if n.kind.interactive() {
                self.err(
                    "E_UI_FALLBACK",
                    format!("{p}.fallback"),
                    "only display primitives have a fallback",
                );
            }
            self.node(f, &format!("{p}.fallback"), sc, ctx, screens);
        }
        let k = n.kind.name();
        let p = format!("{p}.{k}");
        match &n.kind {
            Kind::Table(t) => {
                if let Some(msg) = self.rows_message(&t.query, sc, &p) {
                    for c in &t.columns {
                        self.text(&c.title, &format!("{p}.columns[{}].title", c.field));
                        self.row_field(&msg, &c.field, &format!("{p}.columns[{}]", c.field));
                        if let Some(by) = &c.sort {
                            self.sort_field(
                                &t.query,
                                by,
                                &format!("{p}.columns[{}].sort", c.field),
                                sc,
                            );
                        }
                        if let Some(Format::Money {
                            currency: Some(cur),
                            ..
                        }) = &c.format
                        {
                            self.row_field(&msg, cur, &format!("{p}.columns[{}].format", c.field));
                        }
                        if c.format == Some(Format::File {})
                            && let Some(f) = self.path(&msg, &c.field)
                            && !f.is_file()
                        {
                            self.err(
                                "E_UI_ARG_TYPE",
                                format!("{p}.columns[{}].format", c.field),
                                format!(
                                    "{} is {}; the file format shows a file field",
                                    c.field, f.ty
                                ),
                            );
                        }
                    }
                    let rc = Ctx {
                        row: Some(msg.clone()),
                        ..ctx.clone()
                    };
                    if let Some(a) = &t.open {
                        self.use_action(a, &format!("{p}.open"), sc, &rc);
                    }
                    for (i, b) in t.row_actions.iter().enumerate() {
                        self.node(b, &format!("{p}.row_actions[{i}]"), sc, &rc, screens);
                    }
                    for tw in &t.row_tone {
                        self.cond(&tw.when, &format!("{p}.row_tone"), sc, &rc);
                    }
                    for (i, c) in t.columns.iter().enumerate() {
                        for f in [c.subtitle.as_ref(), c.avatar.as_ref()]
                            .into_iter()
                            .flatten()
                        {
                            self.row_field(&msg, f, &format!("{p}.columns[{}]", c.field));
                        }
                        let cp = format!("{p}.columns[{}]", c.field);
                        if i > 0 && (c.cover.is_some() || c.cover_fallback.is_some()) {
                            self.err(
                                "E_UI_SHAPE",
                                format!("{cp}.cover"),
                                "a table's cover stands before its first column's value",
                            );
                        }
                        self.cover(&msg, c.cover.as_deref(), c.cover_fallback.as_ref(), &cp);
                    }
                    if let Some(v) = &t.compact {
                        self.row_view(v, &msg, &format!("{p}.compact"), sc, &rc);
                    }
                    if let Some(s) = &t.checks {
                        if !sc.state.contains_key(s.state.as_str()) {
                            self.err(
                                "E_UI_STATE_UNKNOWN",
                                format!("{p}.checks"),
                                format!("state {} is not declared", s.state),
                            );
                        }
                        self.row_field(&msg, &s.key, &format!("{p}.checks.key"));
                    }
                    if let Some(s) = &t.select {
                        if !sc.state.contains_key(s.state.as_str())
                            && !sc.params.contains_key(s.state.as_str())
                        {
                            self.err(
                                "E_UI_STATE_UNKNOWN",
                                format!("{p}.select"),
                                format!("state {} is not declared", s.state),
                            );
                        }
                        self.row_field(&msg, &s.key, &format!("{p}.select.key"));
                    }
                }
                for (i, b) in t.toolbar.iter().enumerate() {
                    self.node(b, &format!("{p}.toolbar[{i}]"), sc, ctx, screens);
                }
                if let Some(v) = &t.count {
                    self.value(v, &format!("{p}.count"), sc, ctx);
                }
                if let Some(l) = &t.count_label {
                    self.text(l, &format!("{p}.count_label"));
                }
            }
            Kind::List(l) => {
                if let Some(t) = &l.search {
                    self.text(t, &format!("{p}.search"));
                }
                if let Some(s) = &l.search_state {
                    self.state_of(s, "string", &format!("{p}.search_state"), sc);
                    if l.search.is_none() {
                        self.err(
                            "E_UI_LIST_SEARCH_STATE",
                            format!("{p}.search_state"),
                            "search_state takes what the search box holds: the list needs search (its placeholder)",
                        );
                    }
                }
                if let Some(t) = &l.group_label {
                    self.text_val(t, &format!("{p}.group_label"), sc, ctx);
                }
                if l.limit.is_some_and(|n| !(1..=100).contains(&n)) {
                    self.err(
                        "E_UI_LIMIT",
                        format!("{p}.limit"),
                        "a list's phone limit is 1 to 100 rows",
                    );
                }
                if let Some(msg) = self.rows_message(&l.query, sc, &p) {
                    for f in [
                        Some(&l.title),
                        l.subtitle.as_ref(),
                        l.meta.as_ref(),
                        l.avatar.as_ref(),
                        l.icon_field.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        self.row_field(&msg, f, &p);
                    }
                    if let Some(s) = &l.status {
                        self.row_field(&msg, &s.field, &format!("{p}.status"));
                    }
                    if let Some(f) = &l.online {
                        self.row_field(&msg, f, &format!("{p}.online"));
                    }
                    self.cover(&msg, l.cover.as_deref(), l.cover_fallback.as_ref(), &p);
                    if let Some(t) = &l.tile {
                        self.row_field(&msg, &t.icon, &format!("{p}.tile.icon"));
                        if let Some(e) = &t.engine {
                            self.row_field(&msg, e, &format!("{p}.tile.engine"));
                        }
                    }
                    if let Some(f) = &l.section {
                        self.row_field(&msg, f, &format!("{p}.section"));
                    }
                    if let Some(s) = &l.select {
                        if !sc.state.contains_key(s.state.as_str())
                            && !sc.params.contains_key(s.state.as_str())
                        {
                            self.err(
                                "E_UI_STATE_UNKNOWN",
                                format!("{p}.select"),
                                format!("state {} is not declared", s.state),
                            );
                        }
                        self.row_field(&msg, &s.key, &format!("{p}.select.key"));
                    }
                    let rc = Ctx {
                        row: Some(msg),
                        ..ctx.clone()
                    };
                    if let Some(a) = &l.open {
                        self.use_action(a, &format!("{p}.open"), sc, &rc);
                    }
                    for (i, b) in l.row_actions.iter().enumerate() {
                        self.node(b, &format!("{p}.row_actions[{i}]"), sc, &rc, screens);
                    }
                }
            }
            Kind::Split(x) => self.split(x, &p, sc),
            Kind::Header(h) => self.header(h, &p, sc, ctx),
            Kind::Stream(x) => self.stream(x, &p, sc, ctx),
            Kind::Process(x) => match &x.query {
                Some(q) => {
                    let out = sc
                        .queries
                        .get(q.as_str())
                        .and_then(|d| self.d.endpoints.iter().find(|e| e.name == d.endpoint))
                        .map(|e| e.output.clone());
                    match out {
                        Some(out) => self.process(x, &out, &[], &p, sc, ctx),
                        None => {
                            if !sc.queries.contains_key(q.as_str()) {
                                self.err(
                                    "E_UI_QUERY_UNKNOWN",
                                    format!("{p}.query"),
                                    format!("query {q} is not declared here"),
                                );
                            }
                        }
                    }
                }
                None => self.err(
                    "E_UI_SHAPE",
                    format!("{p}.query"),
                    "a process on its own reads a query",
                ),
            },
            Kind::Strip(x) => self.strip(x, &p, sc, ctx),
            Kind::Composer(x) => self.composer(x, &p, sc, ctx),
            Kind::Kanban(x) => self.kanban(x, &p, sc, ctx),
            Kind::Gallery(x) => self.gallery(x, &p, sc, ctx),
            Kind::Files(x) => self.files(x, &p, sc, ctx),
            Kind::Chart(c) => {
                if let Some(msg) = self.rows_message(&c.query, sc, &p) {
                    self.row_field(&msg, &c.x, &format!("{p}.x"));
                    for s in &c.series {
                        self.row_field(&msg, &s.field, &format!("{p}.series[{}]", s.field));
                    }
                }
            }
            Kind::Viz(v) => self.viz(v, &p, sc, ctx, screens),
            Kind::Board(b) => {
                if self.in_board {
                    self.errors.push(
                        Error::new(
                            "E_UI_BOARD_NESTED",
                            &p,
                            "a board is not nested in another board",
                        )
                        .help("put the cards on the one board: its grid is shared by all of them"),
                    );
                }
                if b.children.len() > BOARD_MAX_ITEMS {
                    self.err(
                        "E_UI_LIMIT",
                        format!("{p}.children"),
                        format!("{} items, at most {BOARD_MAX_ITEMS}", b.children.len()),
                    );
                }
                for (i, c) in b.children.iter().enumerate() {
                    if !(1..=BOARD_COLUMNS).contains(&c.span) {
                        self.err(
                            "E_UI_LIMIT",
                            format!("{p}.children[{i}].span"),
                            format!("a span is 1 to {BOARD_COLUMNS} columns, not {}", c.span),
                        );
                    }
                }
            }
            Kind::Chat(c) => {
                // the shape the client draws: the conversation's messages, the thread's replies, the run's steps
                let mut message: Option<String> = None;
                for (q, field, need) in [
                    (
                        Some(&c.channel),
                        "messages",
                        &["id", "author", "text", "time"][..],
                    ),
                    (
                        c.thread.as_ref(),
                        "replies",
                        &["id", "author", "text", "time"][..],
                    ),
                    (c.run.as_ref(), "steps", &["title", "state"][..]),
                    (c.members.as_ref(), "people", &["name"][..]),
                    (c.directory.as_ref(), "people", &["name"][..]),
                ] {
                    let Some(q) = q else { continue };
                    let Some(def) = sc.queries.get(q.as_str()) else {
                        self.err(
                            "E_UI_QUERY_UNKNOWN",
                            format!("{p}.query"),
                            format!("query {q} is not declared here"),
                        );
                        continue;
                    };
                    let Some(e) = self.d.endpoints.iter().find(|e| e.name == def.endpoint) else {
                        continue;
                    };
                    let rows =
                        self.path(&e.output, field)
                            .and_then(|f| match FieldType::parse(&f.ty) {
                                Some(FieldType::Message(m)) => Some(m),
                                _ => None,
                            });
                    match rows {
                        Some(m) => {
                            for n in need {
                                if self.path(&m, n).is_none() {
                                    self.err(
                                        "E_UI_FIELD_UNKNOWN",
                                        format!("{p}.{q}"),
                                        format!("{m} has no field {n}"),
                                    );
                                }
                            }
                            if field == "messages" {
                                message = Some(m);
                            }
                        }
                        None => self.err(
                            "E_UI_ROWS",
                            format!("{p}.{q}"),
                            format!("{} has no repeated message field {field}", e.output),
                        ),
                    }
                }
                if let Some(q) = &c.about {
                    match sc.queries.get(q.as_str()) {
                        None => self.err(
                            "E_UI_QUERY_UNKNOWN",
                            format!("{p}.about"),
                            format!("query {q} is not declared here"),
                        ),
                        Some(def) => {
                            if let Some(e) =
                                self.d.endpoints.iter().find(|e| e.name == def.endpoint)
                                && self.path(&e.output, "name").is_none()
                            {
                                self.err(
                                    "E_UI_FIELD_UNKNOWN",
                                    format!("{p}.about"),
                                    format!("{} has no field name", e.output),
                                );
                            }
                        }
                    }
                }
                // the bell's state: the thread view says whether the reader follows the thread
                if c.actions.follow.is_some() {
                    let thread = c.thread.as_ref().and_then(|q| sc.queries.get(q.as_str()));
                    match thread {
                        None => self.err(
                            "E_UI_QUERY_UNKNOWN",
                            format!("{p}.actions.follow"),
                            "a thread's follow needs the chat's thread query".to_string(),
                        ),
                        Some(def) => {
                            if let Some(e) =
                                self.d.endpoints.iter().find(|e| e.name == def.endpoint)
                                && self.path(&e.output, "following").is_none()
                            {
                                self.err(
                                    "E_UI_FIELD_UNKNOWN",
                                    format!("{p}.thread"),
                                    format!("{} has no field following", e.output),
                                );
                            }
                        }
                    }
                }
                let a = &c.actions;
                let row = Ctx {
                    row: message,
                    ..ctx.clone()
                };
                let form = Ctx {
                    form: Some(CHAT_FORM.into()),
                    ..ctx.clone()
                };
                let row_form = Ctx {
                    form: Some(CHAT_FORM.into()),
                    ..row.clone()
                };
                self.use_action(&a.send, &format!("{p}.actions.send"), sc, &form);
                for (name, act, cx) in [
                    ("reply", &a.reply, &form),
                    ("tell", &a.tell, &form),
                    ("members", &a.members, ctx),
                    ("close", &a.close, ctx),
                    ("stop", &a.stop, ctx),
                    ("pause", &a.pause, ctx),
                    ("start", &a.start, &form),
                    ("follow", &a.follow, &form),
                    ("edit", &a.edit, &row_form),
                    ("delete", &a.delete, &row),
                    ("pin", &a.pin, &row),
                    ("choose", &a.choose, &row_form),
                    ("thread", &a.thread, &row),
                    ("run", &a.run, &row),
                    ("approve", &a.approve, &row),
                    ("decline", &a.decline, &row),
                    ("undo", &a.undo, &row),
                    ("card", &a.card, &row),
                    ("react", &a.react, &row_form),
                ] {
                    if let Some(x) = act {
                        self.use_action(x, &format!("{p}.actions.{name}"), sc, cx);
                    }
                }
            }
            Kind::Conversation(c) => {
                if let Some(msg) = self.rows_message(&c.query, sc, &p) {
                    let card = c.card.as_ref();
                    for f in [
                        Some(&c.author),
                        Some(&c.text),
                        Some(&c.time),
                        c.avatar.as_ref(),
                        c.icon.as_ref(),
                        c.badge.as_ref(),
                        c.via.as_ref(),
                        c.tag.as_ref(),
                        c.receipt.as_ref().map(|r| &r.text),
                        c.receipt
                            .as_ref()
                            .and_then(|r| r.tone.as_ref())
                            .map(|t| &t.field),
                        card.map(|k| &k.title),
                        card.and_then(|k| k.text.as_ref()),
                        card.and_then(|k| k.band.as_ref()),
                        card.and_then(|k| k.aside.as_ref()),
                        card.and_then(|k| k.tone.as_ref()).map(|t| &t.field),
                        card.and_then(|k| k.footer.as_ref()),
                        card.and_then(|k| k.button.as_ref()),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        self.row_field(&msg, f, &p);
                    }
                    if let Some(a) = card.and_then(|k| k.action.as_ref()) {
                        let rc = Ctx {
                            row: Some(msg),
                            ..ctx.clone()
                        };
                        self.use_action(a, &format!("{p}.card.action"), sc, &rc);
                    }
                }
                if let Some(e) = &c.empty {
                    self.text(e, &format!("{p}.empty"));
                }
                if let Some(m) = &c.composer {
                    self.text(&m.placeholder, &format!("{p}.composer.placeholder"));
                    for (i, o) in m.to.iter().enumerate() {
                        self.text(&o.label, &format!("{p}.composer.to[{i}]"));
                    }
                    let mc = Ctx {
                        form: Some(THREAD_COMPOSER.into()),
                        ..ctx.clone()
                    };
                    self.use_action(&m.action, &format!("{p}.composer"), sc, &mc);
                }
            }
            Kind::Timeline(t) => {
                if let Some(msg) = self.rows_message(&t.query, sc, &p) {
                    for f in [
                        Some(&t.text),
                        Some(&t.time),
                        t.actor.as_ref(),
                        t.avatar.as_ref(),
                        t.icon.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        self.row_field(&msg, f, &p);
                    }
                }
            }
            Kind::Fields(f) => {
                for (i, it) in f.items.iter().enumerate() {
                    self.text(&it.label, &format!("{p}.items[{i}].label"));
                    self.value(&it.value, &format!("{p}.items[{i}].value"), sc, ctx);
                    if let Some(t) = &it.open {
                        self.target(t, &format!("{p}.items[{i}].open"), sc, ctx, screens, false);
                    }
                    if let Some(a) = &it.avatar {
                        self.value(a, &format!("{p}.items[{i}].avatar"), sc, ctx);
                    }
                }
            }
            Kind::Metric(m) => {
                self.text(&m.title, &format!("{p}.title"));
                self.value(&m.value, &format!("{p}.value"), sc, ctx);
                if let Some(d) = &m.delta {
                    self.value(d, &format!("{p}.delta"), sc, ctx);
                }
            }
            Kind::Status(s) => self.val(&s.value, &format!("{p}.value"), sc, ctx),
            Kind::Avatar(a) => self.val(&a.value, &format!("{p}.value"), sc, ctx),
            Kind::AvatarStack(a) => self.val(&a.value, &format!("{p}.value"), sc, ctx),
            Kind::Meter(m) => {
                self.value(&m.value, &format!("{p}.value"), sc, ctx);
                self.value(&m.max, &format!("{p}.max"), sc, ctx);
            }
            Kind::Progress(m) => self.val(&m.value, &format!("{p}.value"), sc, ctx),
            Kind::CopyField(c) => self.val(&c.value, &format!("{p}.value"), sc, ctx),
            Kind::Text(t) => self.text(&t.text, &format!("{p}.text")),
            Kind::Tag(t) => self.text(&t.text, &format!("{p}.text")),
            Kind::Form(f) => {
                if let Some(e) = self.endpoint(&f.endpoint, &format!("{p}.endpoint")) {
                    for s in &f.sections {
                        for i in &s.inputs {
                            self.input(
                                i,
                                &e.input,
                                &format!("{p}.inputs[{}]", i.name),
                                sc,
                                ctx,
                                false,
                            );
                        }
                    }
                    let fc = Ctx {
                        form: Some(e.input.clone()),
                        picks: f
                            .sections
                            .iter()
                            .flat_map(|s| &s.inputs)
                            .filter(|i| i.control == Control::Pick)
                            .map(|i| i.name.clone())
                            .collect(),
                        ..ctx.clone()
                    };
                    for (i, n) in f.notes.iter().enumerate() {
                        self.text_val(&n.text, &format!("{p}.notes[{i}].text"), sc, &fc);
                        if let Some(c) = &n.visible {
                            self.cond(c, &format!("{p}.notes[{i}].visible"), sc, &fc);
                        }
                    }
                    self.use_action(&f.submit, &format!("{p}.submit"), sc, &fc);
                    if let Some(b) = &f.alternate {
                        self.text(&b.label, &format!("{p}.alternate.label"));
                        self.use_action(&b.action, &format!("{p}.alternate"), sc, &fc);
                    }
                }
                self.text(&f.submit_label, &format!("{p}.submit_label"));
                if let Some(t) = &f.phone_submit_label {
                    self.text(t, &format!("{p}.phone_submit_label"));
                }
                if let Some(n) = &f.note {
                    self.text(n, &format!("{p}.note"));
                }
                if let Some(sm) = &f.summary {
                    self.text(&sm.title, &format!("{p}.summary.title"));
                    self.value(&sm.value, &format!("{p}.summary.value"), sc, ctx);
                }
            }
            Kind::FilterBar(f) => {
                for i in &f.inputs {
                    if !sc.params.contains_key(i.name.as_str()) {
                        self.err(
                            "E_UI_PARAM_UNKNOWN",
                            format!("{p}.inputs[{}]", i.name),
                            format!("param {} is not declared", i.name),
                        );
                    }
                    // several values live in one string param, joined with commas
                    if i.control == Control::MultiSelect
                        && sc
                            .params
                            .get(i.name.as_str())
                            .is_some_and(|ty| *ty != "string")
                    {
                        self.errors.push(
                            Error::new(
                                "E_UI_ARG_TYPE",
                                format!("{p}.inputs[{}]", i.name),
                                format!("a multi-select filter keeps its values in a string param; {} is not", i.name),
                            )
                            .help("declare the param as a string: it holds the chosen option values joined with commas"),
                        );
                    }
                    self.input(i, "", &format!("{p}.inputs[{}]", i.name), sc, ctx, true);
                }
            }
            Kind::Segmented(s) => {
                self.bind(&s.bind, &p, sc);
                // a param's default is what the switch shows on a link without the param: it is one of the options
                if let Bind::Param(name) = &s.bind
                    && let Some(d) = sc.defaults.get(name.as_str())
                    && !s
                        .options
                        .iter()
                        .any(|o| scalar_text(&o.value) == scalar_text(d))
                {
                    self.err(
                        "E_UI_PARAM_DEFAULT",
                        format!("{p}.options"),
                        format!("the default of param {name} ({d}) is not one of the options"),
                    );
                }
            }
            Kind::Tabs(t) => {
                if let Some(b) = &t.bind {
                    self.bind(b, &p, sc);
                }
            }
            Kind::Link(l) => {
                self.text(&l.text, &format!("{p}.text"));
                self.target(&l.target, &format!("{p}.target"), sc, ctx, screens, false);
            }
            Kind::Breadcrumbs(b) => {
                for (i, c) in b.items.iter().enumerate() {
                    if let Some(t) = &c.target {
                        self.target(t, &format!("{p}.items[{i}]"), sc, ctx, screens, false);
                    }
                }
            }
            Kind::Button(b) => {
                self.text(&b.label, &format!("{p}.label"));
                self.use_action(&b.action, &p, sc, ctx);
            }
            Kind::IconButton(b) => {
                self.text(&b.label, &format!("{p}.label"));
                if let Some(t) = &b.label_off {
                    self.text(t, &format!("{p}.label_off"));
                }
                match &b.pressed {
                    Some(v) => {
                        self.value(v, &format!("{p}.pressed"), sc, ctx);
                        let tc = Ctx {
                            form: Some(TOGGLE.into()),
                            picks: vec![],
                            ..ctx.clone()
                        };
                        self.use_action(&b.action, &p, sc, &tc);
                    }
                    None => self.use_action(&b.action, &p, sc, ctx),
                }
            }
            Kind::Menu(m) => {
                for (i, it) in m.items.iter().enumerate() {
                    self.menu_item(it, &format!("{p}.items[{i}]"), sc, ctx);
                }
            }
            Kind::Notice(x) => self.text(&x.text, &format!("{p}.text")),
            Kind::Empty(x) => self.text(&x.title, &format!("{p}.title")),
            Kind::Section(s) => {
                if let Some(t) = &s.title {
                    self.text(t, &format!("{p}.title"));
                }
            }
            Kind::Card(c) => {
                if let Some(v) = &c.trailing {
                    self.value(v, &format!("{p}.trailing"), sc, ctx);
                }
            }
            Kind::RecordHeader(h) => {
                self.text(&h.title, &format!("{p}.title"));
                for a in [&h.expand, &h.close].into_iter().flatten() {
                    self.use_action(a, &p, sc, ctx);
                }
                if let Some(m) = &h.menu {
                    for (i, it) in m.items.iter().enumerate() {
                        self.menu_item(it, &format!("{p}.menu.items[{i}]"), sc, ctx);
                    }
                }
                if let Some(v) = &h.cover
                    && let Some(ty) = self.value(v, &format!("{p}.cover"), sc, ctx)
                    && ty != crate::FILE_TYPE
                {
                    self.err(
                        "E_UI_ARG_TYPE",
                        format!("{p}.cover"),
                        format!("a cover is a single file, not {ty}"),
                    );
                }
                self.cover_fallback(
                    h.cover.is_some(),
                    h.cover_fallback.as_ref(),
                    &format!("{p}.cover_fallback"),
                );
            }
            Kind::AgentRun(r) => {
                let data = |f: &str| Value::Data {
                    query: r.query.clone(),
                    field: f.to_string(),
                };
                for f in [Some(&r.title), r.subtitle.as_ref(), Some(&r.status.field)]
                    .into_iter()
                    .flatten()
                {
                    self.value(&data(f), &p, sc, ctx);
                }
                if let Some(ty) = self.value(&data(&r.steps), &format!("{p}.steps"), sc, ctx) {
                    match FieldType::parse(&ty) {
                        Some(FieldType::Message(m)) => {
                            self.row_field(&m, &r.step_text, &format!("{p}.step_text"));
                            self.row_field(&m, &r.step_state, &format!("{p}.step_state"));
                        }
                        _ => self.err(
                            "E_UI_ROWS",
                            format!("{p}.steps"),
                            format!("{} is not a repeated message field", r.steps),
                        ),
                    }
                }
                if let Some(a) = &r.stop {
                    self.use_action(a, &format!("{p}.stop"), sc, ctx);
                }
                if let Some(c) = &r.stop_when {
                    self.cond(c, &format!("{p}.stop_when"), sc, ctx);
                }
                if let Some(m) = &r.message {
                    self.text(&m.placeholder, &format!("{p}.message.placeholder"));
                    // the action reads the typed text as `{form: text}`
                    let mc = Ctx {
                        form: Some(MESSAGE_BOX.into()),
                        ..ctx.clone()
                    };
                    self.use_action(&m.action, &format!("{p}.message"), sc, &mc);
                }
                if let Some(n) = &r.needs {
                    for f in [Some(&n.text), n.due.as_ref()].into_iter().flatten() {
                        self.value(&data(f), &format!("{p}.needs"), sc, ctx);
                    }
                    self.text(&n.label, &format!("{p}.needs.label"));
                    self.use_action(&n.action, &format!("{p}.needs"), sc, ctx);
                }
                if let Some(o) = &r.open {
                    self.text(&o.label, &format!("{p}.open.label"));
                    self.use_action(&o.action, &format!("{p}.open"), sc, ctx);
                }
                if let Some(c) = &r.changes {
                    self.text(&c.title, &format!("{p}.changes.title"));
                    if let Some(ty) = self.value(&data(&c.field), &format!("{p}.changes"), sc, ctx)
                    {
                        match FieldType::parse(&ty) {
                            Some(FieldType::Message(m)) => {
                                self.row_field(&m, &c.text, &format!("{p}.changes.text"));
                            }
                            _ => self.err(
                                "E_UI_ROWS",
                                format!("{p}.changes"),
                                format!("{} is not a repeated message field", c.field),
                            ),
                        }
                    }
                }
                if let Some(e) = &r.earlier {
                    self.value(&data(&e.text), &format!("{p}.earlier"), sc, ctx);
                    self.use_action(&e.action, &format!("{p}.earlier"), sc, ctx);
                }
                for (k, f) in [
                    ("icon", &r.icon),
                    ("engine", &r.engine),
                    ("status_label", &r.status_label),
                    ("step_label", &r.step_label),
                    ("elapsed", &r.elapsed),
                    ("note", &r.note),
                ] {
                    if let Some(f) = f {
                        self.value(&data(f), &format!("{p}.{k}"), sc, ctx);
                    }
                }
                if let Some(c) = &r.live_when {
                    self.cond(c, &format!("{p}.live_when"), sc, ctx);
                }
                if let Some(f) = &r.rights {
                    self.rights(&data(f), &format!("{p}.rights"), sc, ctx);
                }
                let step_fields = [
                    ("step_detail", &r.step_detail),
                    ("step_time", &r.step_time),
                    ("step_tool", &r.step_tool),
                    ("step_evidence", &r.step_evidence),
                    ("step_lines", &r.step_lines),
                ];
                if step_fields.iter().any(|(_, f)| f.is_some())
                    && let Some(def) = sc.queries.get(r.query.as_str())
                    && let Some(e) = self.d.endpoints.iter().find(|e| e.name == def.endpoint)
                    && let Some(steps) = self.path(&e.output, &r.steps)
                    && let Some(FieldType::Message(m)) = FieldType::parse(&steps.ty)
                {
                    for (k, f) in step_fields {
                        if let Some(f) = f {
                            self.row_field(&m, f, &format!("{p}.{k}"));
                        }
                    }
                }
            }
            _ => {}
        }
        // a viz draws its own card frame: as one of several children of a card or a section it is a frame in a frame
        let body = match &n.kind {
            Kind::Card(c) => Some((0, &c.children)),
            // a section's actions come before its children in the paths
            Kind::Section(s) => Some((s.actions.len(), &s.children)),
            _ => None,
        };
        if let Some((first, body)) = body.filter(|(_, b)| b.len() > 1) {
            for (i, c) in body.iter().enumerate() {
                if matches!(c.kind, Kind::Viz(_)) {
                    self.errors.push(
                        Error::new(
                            "E_UI_VIZ_FRAMED",
                            format!("{p}[{}]", first + i),
                            format!("a viz draws its own card: next to other children of a {k} it is a frame in a frame"),
                        )
                        .help("place it directly in a board, columns or a stack (or make it the only child)"),
                    );
                }
            }
        }
        // containers (and the row actions handled above are not walked twice)
        match &n.kind {
            Kind::Table(_) | Kind::List(_) => {}
            k => {
                let outer = self.in_board;
                self.in_board = outer || matches!(k, Kind::Board(_));
                // each side of a split is a column of its own (one bottom-anchored stream each)
                let split = matches!(k, Kind::Split(_));
                for (i, c) in children(k).into_iter().enumerate() {
                    if split {
                        self.frame.columns.push(0);
                    }
                    self.node(c, &format!("{p}[{i}]"), sc, ctx, screens);
                    if split {
                        self.frame.columns.pop();
                    }
                }
                self.in_board = outer;
            }
        }
    }

    /// A chart or figure: a known kind, options within the limit, binds over queries in scope and fields of their
    /// rows, a selection target of this frame, a link to a screen.
    fn viz(
        &mut self,
        v: &Viz,
        p: &str,
        sc: &Scope<'a>,
        ctx: &Ctx,
        screens: &HashMap<&str, &'a Screen>,
    ) {
        use crate::viz_kinds;
        if !viz_kinds::known(&v.family, &v.kind) {
            let help = match viz_kinds::kinds(&v.family) {
                Some(kinds) => format!("the kinds of {}: {}", v.family, kinds.join(", ")),
                None => format!(
                    "the families: {}",
                    viz_kinds::FAMILIES
                        .iter()
                        .map(|(f, _)| *f)
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            };
            self.errors.push(
                Error::new(
                    "E_UI_VIZ_KIND",
                    format!("{p}.kind"),
                    format!(
                        "{}.{} is not a kind of the charts catalogue",
                        v.family, v.kind
                    ),
                )
                .help(help),
            );
        }
        for (name, t) in [("title", &v.title), ("range", &v.range)] {
            if let Some(t) = t {
                self.text(t, &format!("{p}.{name}"));
            }
        }
        let size = serde_json::to_string(&v.options).map_or(0, |s| s.len());
        if size > VIZ_MAX_OPTIONS {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.options"),
                format!("the options are {size} bytes, at most {VIZ_MAX_OPTIONS}"),
            );
        }
        // texts in the options and the layers' options: their shape and the values their args read (their keys are
        // checked with every other key, by collect_keys)
        let layers = v
            .layers
            .iter()
            .enumerate()
            .map(|(i, l)| (format!("{p}.layers[{i}].options"), &l.options));
        for (op, options) in std::iter::once((format!("{p}.options"), &v.options)).chain(layers) {
            for (tp, t) in option_texts(options, &op) {
                match t {
                    Ok(t) => self.text_val(&t, &tp, sc, ctx),
                    Err(why) => self.err("E_UI_TEXT", tp, why),
                }
            }
        }
        // the kind is the one named (and checked) above: neither an option nor a bind replaces it
        if v.options.contains_key("kind") {
            self.err(
                "E_UI_VIZ_KIND",
                format!("{p}.options.kind"),
                "the kind is named by viz.kind, not by an option",
            );
        }
        if v.bind.len() > VIZ_MAX_BINDS {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.bind"),
                format!("{} binds, at most {VIZ_MAX_BINDS}", v.bind.len()),
            );
        }
        if let Some(h) = v.height
            && !(VIZ_MIN_HEIGHT..=VIZ_MAX_HEIGHT).contains(&h)
        {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.height"),
                format!("the height is {h} px, {VIZ_MIN_HEIGHT} to {VIZ_MAX_HEIGHT}"),
            );
        }
        for (i, b) in v.bind.iter().enumerate() {
            let bp = format!("{p}.bind[{i}]");
            if !b.to.split('.').all(option_name) {
                self.err(
                    "E_UI_VIZ_BIND",
                    format!("{bp}.to"),
                    format!("{:?} is not an option name or a dotted path of names", b.to),
                );
            } else if b.to.split('.').next() == Some("kind") {
                self.err(
                    "E_UI_VIZ_KIND",
                    format!("{bp}.to"),
                    "the kind is named by viz.kind, not by a bind",
                );
            }
            match &b.from {
                VizSource::Column { query, field, .. } => {
                    let fp = format!("{bp}.from.column");
                    if let Some(msg) = self.rows_message(query, sc, &fp) {
                        self.row_field(&msg, field, &format!("{fp}.field"));
                    }
                }
                VizSource::Series { query, fields } => {
                    let fp = format!("{bp}.from.series");
                    if fields.is_empty() {
                        self.err(
                            "E_UI_VIZ_BIND",
                            format!("{fp}.fields"),
                            "a series source names at least one field",
                        );
                    }
                    let msg = self.rows_message(query, sc, &fp);
                    for f in fields {
                        self.text(&f.label, &format!("{fp}.fields[{}].label", f.field));
                        if let Some(msg) = &msg {
                            self.row_field(msg, &f.field, &format!("{fp}.fields[{}]", f.field));
                        }
                    }
                }
                VizSource::Pivot {
                    query,
                    x,
                    series,
                    value,
                    ..
                } => {
                    let fp = format!("{bp}.from.pivot");
                    if let Some(msg) = self.rows_message(query, sc, &fp) {
                        for (name, f) in [("x", x), ("series", series), ("value", value)] {
                            self.row_field(&msg, f, &format!("{fp}.{name}"));
                        }
                    }
                }
                VizSource::Rows { query, map, text } => {
                    let fp = format!("{bp}.from.rows");
                    if map.is_empty() {
                        self.err(
                            "E_UI_VIZ_BIND",
                            format!("{fp}.map"),
                            "a rows source maps at least one key",
                        );
                    }
                    let msg = self.rows_message(query, sc, &fp);
                    for (key, f) in map {
                        if !option_name(key) {
                            self.err(
                                "E_UI_VIZ_BIND",
                                format!("{fp}.map[{key}]"),
                                format!("{key:?} is not a key name"),
                            );
                        }
                        if let Some(msg) = &msg {
                            self.row_field(msg, f, &format!("{fp}.map[{key}]"));
                        }
                    }
                    for key in text {
                        if !map.contains_key(key) {
                            self.err(
                                "E_UI_VIZ_BIND",
                                format!("{fp}.text"),
                                format!("{key} is not a key of the map"),
                            );
                        }
                    }
                }
                VizSource::Value(x) => {
                    // a bind writes data, never read as a text: a text to translate is a static option
                    if let Value::Lit(j) = x
                        && holds_option_text(j)
                    {
                        self.errors.push(
                            Error::new(
                                "E_UI_TEXT",
                                format!("{bp}.from.value"),
                                "a bound literal is data, not a text to translate",
                            )
                            .help(format!(
                                "give the text as a static option: .option({:?}, t(..))",
                                b.to
                            )),
                        );
                    }
                    self.val(x, &format!("{bp}.from.value"), sc, ctx)
                }
            }
        }
        match &v.select {
            Some(Bind::State(s)) if !sc.state.contains_key(s.as_str()) => self.err(
                "E_UI_STATE_UNKNOWN",
                format!("{p}.select"),
                format!("state {s} is not declared"),
            ),
            Some(Bind::Param(s)) if !sc.params.contains_key(s.as_str()) => self.err(
                "E_UI_PARAM_UNKNOWN",
                format!("{p}.select"),
                format!("param {s} is not declared"),
            ),
            _ => {}
        }
        if let Some(t) = &v.open {
            self.target(t, &format!("{p}.open"), sc, ctx, screens, false);
        }
        if self.buttons {
            self.viz_buttons(v, p, sc, ctx);
        }
        self.viz_map(v, p, sc);
        self.map_popups(v, p, sc, ctx);
        if let Some(t) = &v.time {
            self.viz_time(v, t, &format!("{p}.time"), sc);
        }
    }

    /// The buttons in a table's rows: their actions are declared here and run with the row of the query the table draws.
    fn viz_buttons(&mut self, v: &Viz, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        let row = viz_rows_query(v).and_then(|query| {
            let q = sc.queries.get(query)?;
            let e = self.d.endpoints.iter().find(|e| e.name == q.endpoint)?;
            let msg = self.repeated_message(&e.output, q.rows.as_deref()?)?;
            Some(self.row_ctx(query, msg, sc, ctx))
        });
        let ctx = row.as_ref().unwrap_or(ctx);
        for b in viz_buttons(v) {
            self.use_action(b.action, &format!("{p}.options.{}", b.path), sc, ctx);
        }
    }

    // ------------------------------------------------------------------------------------------ catalog 5

    /// A cover in a row template: a single `File` row field, and its fallback.
    fn cover(&mut self, msg: &str, f: Option<&str>, fb: Option<&CoverFallback>, p: &str) {
        if let Some(f) = f
            && let Some(field) = self.row_field(msg, f, &format!("{p}.cover"))
            && (!field.is_file() || field.repeated)
        {
            self.err(
                "E_UI_ARG_TYPE",
                format!("{p}.cover"),
                format!(
                    "{msg}.{f} is {}{}; a cover is a single file",
                    if field.repeated { "a list of " } else { "" },
                    field.ty
                ),
            );
        }
        self.cover_fallback(f.is_some(), fb, &format!("{p}.cover_fallback"));
    }

    /// A cover's fallback: an icon or the title's initials, exactly one, beside a cover.
    fn cover_fallback(&mut self, cover: bool, fb: Option<&CoverFallback>, p: &str) {
        let Some(fb) = fb else { return };
        if !cover {
            self.err("E_UI_SHAPE", p, "a cover's fallback stands beside a cover");
        }
        if fb.icon.is_some() == fb.initials {
            self.err(
                "E_UI_SHAPE",
                p,
                "a cover's fallback is an icon or the title's initials: one of the two",
            );
        }
    }

    /// The popups of a map's `points` layers: row fields of the layer's query, an action with `{row}`.
    fn map_popups(&mut self, v: &Viz, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        for (i, l) in v.layers.iter().enumerate() {
            let Some(pop) = &l.popup else { continue };
            let pp = format!("{p}.layers[{i}].popup");
            if l.kind != MapLayerKind::Points {
                self.err(
                    "E_UI_SHAPE",
                    &pp,
                    format!("a popup belongs to a points layer, not {}", l.kind.name()),
                );
                continue;
            }
            self.cover_fallback(
                l.fields.contains_key("cover"),
                pop.cover_fallback.as_ref(),
                &format!("{pp}.cover_fallback"),
            );
            let Some(q) = &l.query else { continue };
            if !sc.queries.contains_key(q.as_str()) {
                continue; // reported by the layer
            }
            let Some(msg) = self.rows_message(q, sc, &pp) else {
                continue;
            };
            self.row_field(&msg, &pop.title, &format!("{pp}.title"));
            if let Some(f) = &pop.subtitle {
                self.row_field(&msg, f, &format!("{pp}.subtitle"));
            }
            if let Some(a) = &pop.open {
                let rc = self.row_ctx(q, msg.clone(), sc, ctx);
                self.use_action(a, &format!("{pp}.open"), sc, &rc);
            }
        }
    }

    /// Whether an action's calls (or the overlay it opens, a move by dialog) pass this drop value in an argument.
    fn reads_move(&self, action: &str, m: MoveField, sc: &Scope<'a>) -> bool {
        sc.actions.get(action).is_some_and(|a| {
            a.steps.iter().any(|s| match s {
                Step::Call(c) => c.args.iter().any(|x| x.value == Value::Move(m)),
                Step::Open(t) => t.args.iter().any(|x| x.value == Value::Move(m)),
                _ => false,
            })
        })
    }

    /// A move by dialog (a board's `move` that opens an overlay before any call) calls nothing and ends with the
    /// `open`: the overlay's own action makes the move, and the card waits for it.
    fn move_dialog(&mut self, action: &str, p: &str, sc: &Scope<'a>) {
        let Some(a) = sc.actions.get(action) else {
            return;
        };
        let Some(open) = a.steps.iter().position(|s| matches!(s, Step::Open(_))) else {
            return;
        };
        if a.steps[..open].iter().any(|s| matches!(s, Step::Call(_))) {
            return; // a move that calls, then opens something: an ordinary move
        }
        if open + 1 != a.steps.len() {
            self.errors.push(
                Error::new(
                    "E_UI_MOVE_DIALOG",
                    p,
                    format!(
                        "the move action {action} opens an overlay and goes on after it; a move by dialog ends with \
                         the open"
                    ),
                )
                .help(
                    "let the overlay's action make the move (its call, then close), or call first and open after",
                ),
            );
        }
    }

    /// An option that holds a bool value (`editable`): its value's references, and its type.
    fn bool_value(&mut self, v: &Value, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        let got = self.value(v, p, sc, ctx);
        let bad = match v {
            Value::Lit(l) => (!l.is_boolean()).then(|| l.to_string()),
            _ => got.filter(|t| t != "bool"),
        };
        if let Some(t) = bad {
            self.err(
                "E_UI_ARG_TYPE",
                p,
                format!("editable is {t}; it holds a bool (true: the member may change it)"),
            );
        }
    }

    /// A board: its query and key, its columns and lanes, its rules, totals, paging, card and actions.
    fn kanban(&mut self, k: &'a Kanban, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        let msg = self.rows_message(&k.query, sc, p);
        let mut key_ty = None;
        if let Some(m) = &msg {
            key_ty = self
                .row_field(m, &k.key, &format!("{p}.key"))
                .map(|f| f.ty.clone());
        }
        let (col_ty, col_from) = self.groups(
            &k.columns,
            msg.as_deref(),
            &format!("{p}.columns"),
            true,
            sc,
            ctx,
        );
        if k.columns.fixed {
            self.err(
                "E_UI_SHAPE",
                format!("{p}.columns.fixed"),
                "fixed belongs to lanes: cards that never change lane",
            );
        }
        let lane_ty = k.lanes.as_ref().and_then(|l| {
            self.groups(l, msg.as_deref(), &format!("{p}.lanes"), false, sc, ctx)
                .0
        });
        let mut targets = vec![(MoveField::Column, col_ty.clone())];
        if k.lanes.is_some() {
            targets.push((MoveField::Lane, lane_ty.clone()));
        }
        let card = match &msg {
            Some(m) => self.row_ctx(&k.query, m.clone(), sc, ctx),
            None => ctx.clone(),
        };
        // the board's rules: the card, the target and (columns from a query) the target column's row
        let rules = Ctx {
            moves: targets.clone(),
            column: col_from,
            ..card.clone()
        };
        self.rules(&k.accepts, &format!("{p}.accepts"), sc, &rules);
        // the column's own rules (no column row: a listed column is its own)
        let col_rules = Ctx {
            moves: targets.clone(),
            column: None,
            ..card.clone()
        };
        for (i, g) in k.columns.list.iter().enumerate() {
            self.rules(
                &g.accepts,
                &format!("{p}.columns.list[{i}].accepts"),
                sc,
                &col_rules,
            );
        }
        if let Some(t) = &k.totals {
            let tp = format!("{p}.totals");
            if let Some(tm) = self.rows_message(&t.query, sc, &tp) {
                if let Some(f) = self.row_field(&tm, &t.value, &format!("{tp}.value"))
                    && let Some(ct) = &col_ty
                    && (f.repeated || !compatible(ct, &f.ty))
                {
                    self.err(
                        "E_UI_KANBAN_GROUP",
                        format!("{tp}.value"),
                        format!("{tm}.{} is {}, the columns' values are {ct}", t.value, f.ty),
                    );
                }
                if let Some(f) = self.row_field(&tm, &t.count, &format!("{tp}.count"))
                    && (f.repeated || !matches!(f.ty.as_str(), "int32" | "int64"))
                {
                    self.err(
                        "E_UI_ARG_TYPE",
                        format!("{tp}.count"),
                        format!("{tm}.{} is {}; a count is an int", t.count, f.ty),
                    );
                }
                if let Some(f) = &t.sum {
                    self.row_field(&tm, f, &format!("{tp}.sum"));
                }
                if let Some(Format::Money {
                    currency: Some(cur),
                    ..
                }) = &t.format
                {
                    self.row_field(&tm, cur, &format!("{tp}.format"));
                }
            }
        }
        if let Some(pg) = &k.page {
            let pp = format!("{p}.page");
            if !(1..=KANBAN_MAX_PAGE).contains(&pg.size) {
                self.err(
                    "E_UI_LIMIT",
                    format!("{pp}.size"),
                    format!(
                        "a column reads 1 to {KANBAN_MAX_PAGE} cards at a time, not {}",
                        pg.size
                    ),
                );
            }
            if let Some(q) = sc.queries.get(k.query.as_str()) {
                if !q.paged {
                    self.err(
                        "E_UI_SHAPE",
                        &pp,
                        format!(
                            "per-column pages read a paged query: {} is not paged",
                            k.query
                        ),
                    );
                }
                if let Some(e) = self.d.endpoints.iter().find(|e| e.name == q.endpoint) {
                    match self.path(&e.input, &pg.arg) {
                        None => self.err(
                            "E_UI_FIELD_UNKNOWN",
                            format!("{pp}.arg"),
                            format!("{} has no field {}", e.input, pg.arg),
                        ),
                        Some(f) => {
                            if let Some(ct) = &col_ty
                                && (f.repeated || !compatible(ct, &f.ty))
                            {
                                self.err(
                                    "E_UI_KANBAN_GROUP",
                                    format!("{pp}.arg"),
                                    format!(
                                        "{}.{} is {}, the columns' values are {ct}",
                                        e.input, pg.arg, f.ty
                                    ),
                                );
                            }
                        }
                    }
                }
            }
        }
        if let Some(m) = &msg {
            self.card(&k.card, m, &card, &format!("{p}.card"));
        }
        if let Some(a) = &k.open {
            self.use_action(a, &format!("{p}.open"), sc, &card);
        }
        if let Some(a) = &k.r#move {
            let mut moves = targets.clone();
            moves.extend([
                (MoveField::Before, key_ty.clone()),
                (MoveField::After, key_ty.clone()),
                (MoveField::Index, Some("int32".into())),
            ]);
            let mc = Ctx {
                moves,
                ..card.clone()
            };
            self.use_action(a, &format!("{p}.move"), sc, &mc);
            self.move_dialog(a, &format!("{p}.move"), sc);
            if sc.actions.contains_key(a.as_str()) {
                if !self.reads_move(a, MoveField::Column, sc) {
                    self.errors.push(
                        Error::new(
                            "E_UI_MOVE_CONTEXT",
                            format!("{p}.move"),
                            format!("the move action {a} passes no move.column to its call"),
                        )
                        .help("the plugin learns the target column from an argument set to move.column"),
                    );
                }
                if let Some(l) = &k.lanes
                    && !l.fixed
                    && !self.reads_move(a, MoveField::Lane, sc)
                {
                    self.errors.push(
                        Error::new(
                            "E_UI_MOVE_CONTEXT",
                            format!("{p}.move"),
                            format!(
                                "the move action {a} passes no move.lane, and cards may change lane"
                            ),
                        )
                        .help("pass move.lane to the call, or mark the lanes fixed"),
                    );
                }
            }
        }
        if let Some(a) = &k.add {
            let ac = Ctx {
                moves: targets.clone(),
                ..ctx.clone()
            };
            self.use_action(a, &format!("{p}.add"), sc, &ac);
        }
        if k.menu.len() > KANBAN_MAX_MENU {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.menu"),
                format!("{} menu items, at most {KANBAN_MAX_MENU}", k.menu.len()),
            );
        }
        for (i, it) in k.menu.iter().enumerate() {
            self.menu_item(it, &format!("{p}.menu[{i}]"), sc, &card);
        }
        if let Some(t) = &k.empty {
            self.text_val(t, &format!("{p}.empty"), sc, ctx);
        }
        if let Some(v) = &k.editable {
            self.bool_value(v, &format!("{p}.editable"), sc, ctx);
        }
    }

    /// The rules of a drop: at most [`KANBAN_MAX_RULES`], conditions and reasons in the rules' context.
    fn rules(&mut self, rules: &[Accept], p: &str, sc: &Scope<'a>, rc: &Ctx) {
        if rules.len() > KANBAN_MAX_RULES {
            self.err(
                "E_UI_LIMIT",
                p,
                format!("{} rules, at most {KANBAN_MAX_RULES}", rules.len()),
            );
        }
        for (i, r) in rules.iter().enumerate() {
            self.cond(&r.when, &format!("{p}[{i}].when"), sc, rc);
            self.text_val(&r.reason, &format!("{p}[{i}].reason"), sc, rc);
        }
    }

    /// A grouping (`columns` or `lanes`): the field's type, and the message of the rows of `from`.
    fn groups(
        &mut self,
        g: &'a Groups,
        msg: Option<&str>,
        p: &str,
        columns: bool,
        sc: &Scope<'a>,
        ctx: &Ctx,
    ) -> (Option<String>, Option<String>) {
        let mut ty = None;
        if let Some(m) = msg
            && let Some(f) = self.row_field(m, &g.by, &format!("{p}.by"))
        {
            let groupable = !f.repeated
                && matches!(
                    FieldType::parse(&f.ty),
                    Some(
                        FieldType::Scalar("string" | "bool" | "int32" | "int64" | "uuid" | "date")
                            | FieldType::Enum(_)
                            | FieldType::Ref { .. }
                    )
                );
            if groupable {
                ty = Some(f.ty.clone());
            } else {
                self.errors.push(
                    Error::new(
                        "E_UI_KANBAN_GROUP",
                        format!("{p}.by"),
                        format!(
                            "{m}.{} is {}{}; cards are grouped by a single value",
                            g.by,
                            if f.repeated { "a list of " } else { "" },
                            f.ty
                        ),
                    )
                    .help("an enum, string, bool, int32, int64, uuid, ref or date field"),
                );
            }
        }
        let what = if columns { "column" } else { "lane" };
        if g.list.is_empty() == g.from.is_none() {
            self.err(
                "E_UI_SHAPE",
                p,
                format!("the {what}s are a list or come from a query (from): one of the two"),
            );
        }
        if g.list.len() > KANBAN_MAX_GROUPS {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.list"),
                format!("{} {what}s, at most {KANBAN_MAX_GROUPS}", g.list.len()),
            );
        }
        let mut seen: Vec<String> = vec![];
        for (i, x) in g.list.iter().enumerate() {
            let gp = format!("{p}.list[{i}]");
            self.text_val(&x.label, &format!("{gp}.label"), sc, ctx);
            if let Some(t) = &ty
                && let Some(why) = self.param_default(t, &x.value)
            {
                self.err(
                    "E_UI_KANBAN_GROUP",
                    format!("{gp}.value"),
                    format!("a {what}'s value {why}"),
                );
            }
            let v = scalar_text(&x.value).to_lowercase();
            if seen.contains(&v) {
                self.err(
                    "E_UI_KANBAN_GROUP",
                    format!("{gp}.value"),
                    format!("two {what}s have the value {}", x.value),
                );
            }
            seen.push(v);
            if columns {
                if x.limit.as_ref().is_some_and(|l| l.max == 0) {
                    self.err(
                        "E_UI_LIMIT",
                        format!("{gp}.limit.max"),
                        "a column's limit is at least 1 card",
                    );
                }
            } else if x.limit.is_some() || x.add.is_some() || !x.accepts.is_empty() {
                self.err(
                    "E_UI_SHAPE",
                    &gp,
                    "limit, add and accepts are a column's, not a lane's",
                );
            }
        }
        let mut from_msg = None;
        if let Some(f) = &g.from {
            let fp = format!("{p}.from");
            if let Some(fm) = self.rows_message(&f.query, sc, &fp) {
                if let Some(v) = self.row_field(&fm, &f.value, &format!("{fp}.value"))
                    && let Some(t) = &ty
                    && (v.repeated || !compatible(t, &v.ty))
                {
                    self.err(
                        "E_UI_KANBAN_GROUP",
                        format!("{fp}.value"),
                        format!("{fm}.{} is {}, the cards' {} is {t}", f.value, v.ty, g.by),
                    );
                }
                self.row_field(&fm, &f.label, &format!("{fp}.label"));
                let typed: [(&str, &Option<String>, &[&str]); 6] = [
                    ("tone", &f.tone, &["string"]),
                    ("order", &f.order, &["int32", "int64"]),
                    ("collapsed", &f.collapsed, &["bool"]),
                    ("limit", &f.limit, &["int32", "int64"]),
                    ("limit_mode", &f.limit_mode, &["string"]),
                    ("add", &f.add, &["bool"]),
                ];
                for (name, field, want) in typed {
                    let Some(field) = field else { continue };
                    if let Some(x) = self.row_field(&fm, field, &format!("{fp}.{name}"))
                        && (x.repeated || !want.contains(&x.ty.as_str()))
                    {
                        self.err(
                            "E_UI_ARG_TYPE",
                            format!("{fp}.{name}"),
                            format!(
                                "{fm}.{field} is {}; {name} reads {}",
                                x.ty,
                                want.join(" or ")
                            ),
                        );
                    }
                }
                from_msg = Some(fm);
            }
            if !columns && (f.limit.is_some() || f.limit_mode.is_some() || f.add.is_some()) {
                self.err(
                    "E_UI_SHAPE",
                    &fp,
                    "limit, limit_mode and add are a column's, not a lane's",
                );
            }
        }
        (ty, from_msg)
    }

    /// A board's card: row fields by path.
    fn card(&mut self, c: &KanbanCard, msg: &str, rc: &Ctx, p: &str) {
        self.fields_in(
            rc,
            &[
                ("title", Some(&c.title)),
                ("subtitle", c.subtitle.as_ref()),
                ("member", c.member.as_ref()),
                ("avatar", c.avatar.as_ref()),
            ],
            p,
        );
        if c.member.is_some() && c.avatar.is_some() {
            self.err(
                "E_UI_SHAPE",
                format!("{p}.avatar"),
                "a card shows a member or an avatar: one of the two",
            );
        }
        if c.fields.len() > CARD_MAX_FIELDS {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.fields"),
                format!("{} fields, at most {CARD_MAX_FIELDS}", c.fields.len()),
            );
        }
        for (i, f) in c.fields.iter().enumerate() {
            let fp = format!("{p}.fields[{i}]");
            self.row_path(msg, &rc.joins, &f.field, &fp);
            if let Some(Format::Money {
                currency: Some(cur),
                ..
            }) = &f.format
            {
                self.row_path(msg, &rc.joins, cur, &format!("{fp}.format"));
            }
        }
        if c.badges.len() > CARD_MAX_BADGES {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.badges"),
                format!("{} badges, at most {CARD_MAX_BADGES}", c.badges.len()),
            );
        }
        for (i, b) in c.badges.iter().enumerate() {
            self.row_path(msg, &rc.joins, &b.field, &format!("{p}.badges[{i}]"));
        }
        self.cover(msg, c.cover.as_deref(), c.cover_fallback.as_ref(), p);
        if let Some(f) = &c.editable {
            let fp = format!("{p}.editable");
            if let Some(x) = self.row_field(msg, f, &fp)
                && (x.repeated || x.ty != "bool")
            {
                self.err(
                    "E_UI_ARG_TYPE",
                    &fp,
                    format!(
                        "{msg}.{f} is {}{}; editable is a bool field (true: the member may change the card)",
                        if x.repeated { "a list of " } else { "" },
                        x.ty
                    ),
                );
            }
        }
    }

    /// A gallery: its query, key, file, caption, cover, uploads, reorder and actions.
    fn gallery(&mut self, g: &'a Gallery, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        let msg = self.rows_message(&g.query, sc, p);
        let mut key_ty = None;
        let mut rc = ctx.clone();
        if let Some(m) = &msg {
            key_ty = self
                .row_field(m, &g.key, &format!("{p}.key"))
                .map(|f| f.ty.clone());
            if let Some(f) = self.row_field(m, &g.file, &format!("{p}.file"))
                && (!f.is_file() || f.repeated)
            {
                self.err(
                    "E_UI_GALLERY_FILE",
                    format!("{p}.file"),
                    format!(
                        "{m}.{} is {}{}; a gallery shows one file per row",
                        g.file,
                        if f.repeated { "a list of " } else { "" },
                        f.ty
                    ),
                );
            }
            let checks: [(&str, Option<&String>, &str); 2] = [
                ("caption", g.caption.as_ref(), "string"),
                ("cover", g.cover.as_ref().map(|c| &c.field), "bool"),
            ];
            for (name, f, want) in checks {
                let Some(f) = f else { continue };
                let fp = if name == "cover" {
                    format!("{p}.cover.field")
                } else {
                    format!("{p}.{name}")
                };
                if let Some(x) = self.row_field(m, f, &fp)
                    && (x.repeated || x.ty != want)
                {
                    self.err(
                        "E_UI_ARG_TYPE",
                        &fp,
                        format!("{m}.{f} is {}; the {name} is a {want}", x.ty),
                    );
                }
            }
            rc = self.row_ctx(&g.query, m.clone(), sc, ctx);
        }
        if let Some(c) = &g.cover {
            if let Some(a) = &c.action {
                self.use_action(a, &format!("{p}.cover"), sc, &rc);
            }
            if let Some(t) = &c.label {
                self.text_val(t, &format!("{p}.cover.label"), sc, ctx);
            }
        }
        if let Some(u) = &g.upload {
            self.upload(u, &format!("{p}.upload"), sc, ctx);
        }
        if let Some(a) = &g.reorder {
            let mc = Ctx {
                moves: vec![
                    (MoveField::Before, key_ty.clone()),
                    (MoveField::After, key_ty.clone()),
                    (MoveField::Index, Some("int32".into())),
                ],
                ..rc.clone()
            };
            self.use_action(a, &format!("{p}.reorder"), sc, &mc);
        }
        if g.actions.len() > GALLERY_MAX_ACTIONS {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.actions"),
                format!("{} actions, at most {GALLERY_MAX_ACTIONS}", g.actions.len()),
            );
        }
        for (i, it) in g.actions.iter().enumerate() {
            self.menu_item(it, &format!("{p}.actions[{i}]"), sc, &rc);
        }
        for (k, t) in [("empty", &g.empty), ("help", &g.help)] {
            if let Some(t) = t {
                self.text_val(t, &format!("{p}.{k}"), sc, ctx);
            }
        }
        if let Some(v) = &g.editable {
            self.bool_value(v, &format!("{p}.editable"), sc, ctx);
        }
    }

    /// An upload slot (a gallery's, a file store's): the action, its label, and the file field of its first call.
    fn upload(&mut self, u: &GalleryUpload, up: &str, sc: &Scope<'a>, ctx: &Ctx) {
        self.use_action(&u.action, up, sc, ctx);
        if let Some(t) = &u.label {
            self.text_val(t, &format!("{up}.label"), sc, ctx);
        }
        let call = sc.actions.get(u.action.as_str()).and_then(|a| {
            a.steps.iter().find_map(|s| match s {
                Step::Call(c) => Some(c),
                _ => None,
            })
        });
        match call {
            None if sc.actions.contains_key(u.action.as_str()) => self.err(
                "E_UI_SHAPE",
                format!("{up}.action"),
                format!(
                    "the upload action {} calls no endpoint for the files to go to",
                    u.action
                ),
            ),
            None => {}
            Some(call) => {
                if let Some(e) = self.d.endpoints.iter().find(|e| e.name == call.endpoint) {
                    match self.path(&e.input, &u.files) {
                        None => self.err(
                            "E_UI_FIELD_UNKNOWN",
                            format!("{up}.files"),
                            format!("{} has no field {}", e.input, u.files),
                        ),
                        Some(f) if !f.is_file() => self.err(
                            "E_UI_ARG_TYPE",
                            format!("{up}.files"),
                            format!(
                                "{}.{} is {}; uploads go in a file field",
                                e.input, u.files, f.ty
                            ),
                        ),
                        Some(_) => {}
                    }
                }
            }
        }
    }

    // ------------------------------------------------------------------------------------------ catalog 6

    /// The endpoint a query of this frame reads.
    fn query_endpoint(&self, query: &str, sc: &Scope<'a>) -> Option<&'a Endpoint> {
        let q = sc.queries.get(query)?;
        self.d.endpoints.iter().find(|e| e.name == q.endpoint)
    }

    /// A single row field of one of `want`'s types (`E_UI_ARG_TYPE` otherwise); `what` says what it is for.
    fn typed_row_field(
        &mut self,
        msg: &str,
        f: &str,
        want: &[&str],
        what: &str,
        p: &str,
    ) -> Option<&'a Field> {
        let x = self.row_field(msg, f, p)?;
        if x.repeated || !want.contains(&x.ty.as_str()) {
            self.err(
                "E_UI_ARG_TYPE",
                p,
                format!(
                    "{msg}.{f} is {}{}; {what}",
                    if x.repeated { "a list of " } else { "" },
                    x.ty
                ),
            );
        }
        Some(x)
    }

    /// A request field of a query's endpoint that gets a key (a folder's, an item's): present (`code` otherwise) and
    /// of the key's type.
    fn key_arg(
        &mut self,
        query: &str,
        arg: &str,
        key_ty: Option<&str>,
        code: &'static str,
        p: &str,
        sc: &Scope<'a>,
    ) {
        let Some(e) = self.query_endpoint(query, sc) else {
            return;
        };
        match self.path(&e.input, arg) {
            None => self.err(
                code,
                p,
                format!(
                    "{} has no field {arg} for the query to take the key in",
                    e.input
                ),
            ),
            Some(f) => {
                if let Some(k) = key_ty
                    && (f.repeated || !compatible(k, &f.ty))
                {
                    self.err(
                        "E_UI_ARG_TYPE",
                        p,
                        format!("{}.{arg} is {}, the keys are {k}", e.input, f.ty),
                    );
                }
            }
        }
    }

    /// A list column or a details field: a row field with its label and format.
    fn files_field(&mut self, x: &FilesField, rc: &Ctx, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        self.text_val(&x.label, &format!("{p}.label"), sc, ctx);
        let Some(msg) = rc.row.clone() else { return };
        self.row_path(&msg, &rc.joins, &x.field, p);
        if let Some(Format::Money {
            currency: Some(cur),
            ..
        }) = &x.format
        {
            self.row_path(&msg, &rc.joins, cur, &format!("{p}.format"));
        }
    }

    /// A file store: its query, key, name and file, folders, columns, uploads, moves, the Move to picker, actions,
    /// details, history, search, views and who may change it.
    fn files(&mut self, x: &'a Files, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        let msg = self.rows_message(&x.query, sc, p);
        let mut key_ty = None;
        let mut rc = ctx.clone();
        if let Some(m) = &msg {
            key_ty = self
                .row_field(m, &x.key, &format!("{p}.key"))
                .map(|f| f.ty.clone());
            self.typed_row_field(
                m,
                &x.name,
                &["string"],
                "the name is a string",
                &format!("{p}.name"),
            );
            if let Some(file) = &x.file
                && let Some(f) = self.row_field(m, file, &format!("{p}.file"))
                && (!f.is_file() || f.repeated)
            {
                self.err(
                    "E_UI_FILES_FILE",
                    format!("{p}.file"),
                    format!(
                        "{m}.{file} is {}{}; an item holds one file",
                        if f.repeated { "a list of " } else { "" },
                        f.ty
                    ),
                );
            }
            if let Some(f) = &x.row_editable {
                self.typed_row_field(
                    m,
                    f,
                    &["bool"],
                    "row_editable is a bool field (true: the member may change the item)",
                    &format!("{p}.row_editable"),
                );
            }
            rc = self.row_ctx(&x.query, m.clone(), sc, ctx);
        }
        // folders
        if let Some(fo) = &x.folder {
            let fp = format!("{p}.folder");
            if let Some(m) = &msg {
                self.typed_row_field(
                    m,
                    &fo.field,
                    &["bool"],
                    "it marks folder rows: a bool",
                    &format!("{fp}.field"),
                );
                if let Some(c) = &fo.count {
                    self.typed_row_field(
                        m,
                        c,
                        &["int32", "int64"],
                        "a count is an int",
                        &format!("{fp}.count"),
                    );
                }
            }
            self.key_arg(
                &x.query,
                &fo.arg,
                key_ty.as_deref(),
                "E_UI_SHAPE",
                &format!("{fp}.arg"),
                sc,
            );
            if let Some(e) = self.query_endpoint(&x.query, sc) {
                let pp = format!("{fp}.path");
                match self.path(&e.output, &fo.path) {
                    None => self.err(
                        "E_UI_FIELD_UNKNOWN",
                        &pp,
                        format!("{} has no field {}", e.output, fo.path),
                    ),
                    Some(f) => {
                        let crumb = match FieldType::parse(&f.ty) {
                            Some(FieldType::Message(c)) if f.repeated => Some(c),
                            _ => None,
                        };
                        let ok = crumb.as_ref().is_some_and(|c| {
                            let id = self.path(c, "id");
                            let name = self.path(c, "name");
                            id.is_some_and(|i| {
                                !i.repeated
                                    && key_ty.as_deref().is_none_or(|k| compatible(k, &i.ty))
                            }) && name.is_some_and(|n| !n.repeated && n.ty == "string")
                        });
                        if !ok {
                            self.err(
                                "E_UI_ARG_TYPE",
                                &pp,
                                format!(
                                    "{}.{} is {}{}; the path is a list of crumbs, each an id of the items' key type \
                                     and a string name",
                                    e.output,
                                    fo.path,
                                    if f.repeated { "a list of " } else { "" },
                                    f.ty
                                ),
                            );
                        }
                    }
                }
            }
        }
        let folder_moves = || match &x.folder {
            Some(_) => vec![(MoveField::Folder, key_ty.clone())],
            None => vec![],
        };
        // columns and details
        for (name, list, max) in [
            ("columns", &x.columns, FILES_MAX_COLUMNS),
            ("details", &x.details, FILES_MAX_DETAILS),
        ] {
            if list.len() > max {
                self.err(
                    "E_UI_LIMIT",
                    format!("{p}.{name}"),
                    format!("{} {name}, at most {max}", list.len()),
                );
            }
            for (i, f) in list.iter().enumerate() {
                self.files_field(f, &rc, &format!("{p}.{name}[{i}]"), sc, ctx);
            }
        }
        // writes
        if let Some(u) = &x.upload {
            let uc = Ctx {
                moves: folder_moves(),
                ..ctx.clone()
            };
            self.upload(u, &format!("{p}.upload"), sc, &uc);
        }
        for (name, a) in [("new_folder", &x.new_folder), ("move", &x.r#move)] {
            if a.is_some() && x.folder.is_none() {
                self.err(
                    "E_UI_SHAPE",
                    format!("{p}.{name}"),
                    format!("{name} needs folders: a flat store has none"),
                );
            }
        }
        if let Some(a) = &x.new_folder {
            let nc = Ctx {
                moves: folder_moves(),
                ..ctx.clone()
            };
            self.use_action(a, &format!("{p}.new_folder"), sc, &nc);
        }
        if let Some(a) = &x.r#move {
            let mc = Ctx {
                moves: folder_moves(),
                ..rc.clone()
            };
            self.use_action(a, &format!("{p}.move"), sc, &mc);
            if x.folder.is_some()
                && sc.actions.contains_key(a.as_str())
                && !self.reads_move(a, MoveField::Folder, sc)
            {
                self.errors.push(
                    Error::new(
                        "E_UI_MOVE_CONTEXT",
                        format!("{p}.move"),
                        format!("the move action {a} passes no move.folder to its call"),
                    )
                    .help(
                        "the plugin learns the target folder from an argument set to move.folder",
                    ),
                );
            }
        }
        if let Some(pk) = &x.picker {
            let pp = format!("{p}.picker");
            if x.r#move.is_none() {
                self.err(
                    "E_UI_SHAPE",
                    &pp,
                    "the picker is Move to's: it needs the store's move",
                );
            }
            if let Some(m) = self.rows_message(&pk.query, sc, &pp) {
                if let Some(k) = self.row_field(&m, &pk.key, &format!("{pp}.key"))
                    && let Some(want) = &key_ty
                    && (k.repeated || !compatible(want, &k.ty))
                {
                    self.err(
                        "E_UI_ARG_TYPE",
                        format!("{pp}.key"),
                        format!("{m}.{} is {}, the items' keys are {want}", pk.key, k.ty),
                    );
                }
                self.typed_row_field(
                    &m,
                    &pk.name,
                    &["string"],
                    "the name is a string",
                    &format!("{pp}.name"),
                );
            }
            self.key_arg(
                &pk.query,
                &pk.arg,
                key_ty.as_deref(),
                "E_UI_SHAPE",
                &format!("{pp}.arg"),
                sc,
            );
        }
        // actions
        if x.actions.len() > FILES_MAX_ACTIONS {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.actions"),
                format!("{} actions, at most {FILES_MAX_ACTIONS}", x.actions.len()),
            );
        }
        let mut keys: HashSet<String> = HashSet::new();
        for (i, it) in x.actions.iter().enumerate() {
            let ip = format!("{p}.actions[{i}]");
            self.text(&it.label, &format!("{ip}.label"));
            self.use_action(&it.action, &ip, sc, &rc);
            for c in [&it.visible, &it.enabled].into_iter().flatten() {
                self.cond(c, &ip, sc, &rc);
            }
            if let Some(k) = &it.shortcut {
                let letter = k.len() == 1 && k.as_bytes()[0].is_ascii_uppercase();
                let why = if !(letter || matches!(k.as_str(), "F2" | "Delete" | "Enter")) {
                    Some(format!(
                        "{k:?} is no shortcut: F2, Delete, Enter or a capital letter"
                    ))
                } else if !keys.insert(k.clone()) {
                    Some(format!("{k} is the shortcut of an earlier action"))
                } else if k == "M" && x.r#move.is_some() {
                    Some("M opens the client's Move to".to_string())
                } else {
                    None
                };
                if let Some(why) = why {
                    self.err("E_UI_SHAPE", format!("{ip}.shortcut"), why);
                }
            }
        }
        // the details' history
        if let Some(h) = &x.history {
            let hp = format!("{p}.history");
            if let Some(m) = self.rows_message(&h.query, sc, &hp) {
                self.row_field(&m, &h.member, &format!("{hp}.member"));
                self.typed_row_field(
                    &m,
                    &h.text,
                    &["string"],
                    "the text is a string",
                    &format!("{hp}.text"),
                );
                self.row_field(&m, &h.at, &format!("{hp}.at"));
            }
            match &h.arg {
                None => self.errors.push(
                    Error::new(
                        "E_UI_SHAPE",
                        &hp,
                        "the history has no arg: it reads one item's events",
                    )
                    .help("name the request field of the history's query that gets the item's key"),
                ),
                Some(a) => self.key_arg(
                    &h.query,
                    a,
                    key_ty.as_deref(),
                    "E_UI_FIELD_UNKNOWN",
                    &format!("{hp}.arg"),
                    sc,
                ),
            }
        }
        // search
        if let Some(se) = &x.search {
            let sp = format!("{p}.search");
            if let Some(e) = self.query_endpoint(&x.query, sc) {
                match self.path(&e.input, &se.arg) {
                    None => self.err(
                        "E_UI_FIELD_UNKNOWN",
                        format!("{sp}.arg"),
                        format!("{} has no field {}", e.input, se.arg),
                    ),
                    Some(f) if f.repeated || f.ty != "string" => self.err(
                        "E_UI_ARG_TYPE",
                        format!("{sp}.arg"),
                        format!(
                            "{}.{} is {}; the search text is a string",
                            e.input, se.arg, f.ty
                        ),
                    ),
                    Some(_) => {}
                }
            }
            if let Some(m) = &msg {
                let l = &se.location;
                self.typed_row_field(
                    m,
                    l,
                    &["string"],
                    "the location is a string",
                    &format!("{sp}.location"),
                );
            }
        }
        // views
        if let Some(v) = &x.views {
            let repeated = v.iter().enumerate().any(|(i, a)| v[..i].contains(a));
            if v.is_empty() || repeated {
                self.err(
                    "E_UI_SHAPE",
                    format!("{p}.views"),
                    "views lists list, grid or both, each once (absent: the list)",
                );
            }
        }
        for (k, t) in [
            ("notice", &x.notice),
            ("empty", &x.empty),
            ("help", &x.help),
        ] {
            if let Some(t) = t {
                self.text_val(t, &format!("{p}.{k}"), sc, ctx);
            }
        }
        if let Some(v) = &x.editable {
            self.bool_value(v, &format!("{p}.editable"), sc, ctx);
        }
    }

    // ------------------------------------------------------------------------------------------ catalog 4

    /// A state or a param of the frame, by a `Bind`; its type when it is declared.
    fn bound(&mut self, b: &Bind, p: &str, sc: &Scope<'a>) -> Option<&'a str> {
        let (name, found, code, what) = match b {
            Bind::State(n) => (n, sc.state.get(n.as_str()), "E_UI_STATE_UNKNOWN", "state"),
            Bind::Param(n) => (n, sc.params.get(n.as_str()), "E_UI_PARAM_UNKNOWN", "param"),
        };
        if found.is_none() {
            self.err(code, p, format!("{what} {name} is not declared"));
        }
        found.copied()
    }

    /// A row field a role reads, of the kind the role takes.
    fn typed_field(&mut self, msg: &str, f: &str, want: RoleType, p: &str) {
        let Some(field) = self.row_field(msg, f, p) else {
            return;
        };
        let ty = field.ty.as_str();
        let ok = match want {
            RoleType::Any => true,
            _ if field.repeated => false,
            RoleType::Number => matches!(ty, "double" | "decimal" | "int32" | "int64"),
            RoleType::Bool => ty == "bool",
            RoleType::Shape => matches!(ty, "json" | "string" | "geometry"),
            RoleType::File => field.is_file(),
        };
        if !ok {
            let need = match want {
                RoleType::Number => "a number (double, decimal, int32 or int64)",
                RoleType::Bool => "a bool",
                RoleType::Shape => {
                    "a GeoJSON geometry: a geometry field, a json field, or a string holding its text"
                }
                RoleType::File => "a single file",
                RoleType::Any => "",
            };
            self.err(
                "E_UI_ARG_TYPE",
                p,
                format!(
                    "{msg}.{f} is {}{ty}; this role reads {need}",
                    if field.repeated { "a list of " } else { "" }
                ),
            );
        }
    }

    /// The queries a `viz` reads: its binds' and its layers'.
    fn viz_queries(v: &Viz) -> Vec<&str> {
        let mut out: Vec<&str> = vec![];
        for b in &v.bind {
            match &b.from {
                VizSource::Column { query, .. }
                | VizSource::Series { query, .. }
                | VizSource::Pivot { query, .. }
                | VizSource::Rows { query, .. } => out.push(query),
                VizSource::Value(Value::Data { query, .. }) => out.push(query),
                VizSource::Value(_) => {}
            }
        }
        out.extend(v.layers.iter().filter_map(|l| l.query.as_deref()));
        out
    }

    /// Time travel: the periods are rows of a query in scope, `at`, `window` and `then` are distinct states or
    /// params of the frame, a query of the card passes `at`, and the kind can draw what is asked of it.
    fn viz_time(&mut self, v: &Viz, t: &VizTime, p: &str, sc: &Scope<'a>) {
        use crate::viz_kinds::{AXIS_KINDS, COMPARE_KINDS};
        let pp = format!("{p}.periods");
        if let Some(msg) = self.rows_message(&t.periods.query, sc, &pp) {
            self.typed_field(
                &msg,
                &t.periods.value,
                RoleType::Any,
                &format!("{pp}.value"),
            );
            self.typed_field(
                &msg,
                &t.periods.label,
                RoleType::Any,
                &format!("{pp}.label"),
            );
            for (name, f, want) in [
                ("date", &t.periods.date, RoleType::Any),
                ("track", &t.periods.track, RoleType::Number),
                ("partial", &t.periods.partial, RoleType::Bool),
            ] {
                if let Some(f) = f {
                    self.typed_field(&msg, f, want, &format!("{pp}.{name}"));
                }
            }
        }
        let at_declared = self.bound(&t.at, &format!("{p}.at"), sc).is_some();
        if let Some(w) = &t.window
            && let Some(ty) = self.bound(w, &format!("{p}.window"), sc)
            && !matches!(ty, "int32" | "int64")
        {
            self.err(
                "E_UI_ARG_TYPE",
                format!("{p}.window"),
                format!("the window is a number of periods: an int32 or int64, not {ty}"),
            );
        }
        if let Some(th) = &t.then {
            self.bound(th, &format!("{p}.then"), sc);
        }
        let upto_declared = t.upto.as_ref().map(|u| {
            let ty = self.bound(u, &format!("{p}.upto"), sc);
            if let Some(ty) = ty
                && !matches!(ty, "int32" | "int64")
            {
                self.err(
                    "E_UI_ARG_TYPE",
                    format!("{p}.upto"),
                    format!("the cut is a number of days: an int32 or int64, not {ty}"),
                );
            }
            ty.is_some()
        });
        let targets = [
            Some(&t.at),
            t.window.as_ref(),
            t.then.as_ref(),
            t.upto.as_ref(),
        ];
        let named: Vec<&Bind> = targets.into_iter().flatten().collect();
        if named
            .iter()
            .enumerate()
            .any(|(i, b)| named[..i].contains(b))
        {
            self.err(
                "E_UI_VIZ_TIME",
                p.to_string(),
                "at, window, then and upto are different states or params",
            );
        }
        // the period must reach the data: a query of the card passes `at` (and the cut, `upto`)
        let value_of = |b: &Bind| match b {
            Bind::State(n) => Value::State(n.clone()),
            Bind::Param(n) => Value::Param(n.clone()),
        };
        let queries = Self::viz_queries(v);
        let passed = |b: &Bind| {
            let value = value_of(b);
            queries.iter().any(|q| {
                sc.queries
                    .get(q)
                    .is_some_and(|q| q.args.iter().any(|a| a.value == value))
            })
        };
        let passes = passed(&t.at);
        // (an undeclared `at`, or a map without layers, is reported already)
        let no_reads = v.family == "geo" && v.layers.is_empty();
        let reported = !at_declared || no_reads;
        if let Some(u) = &t.upto
            && upto_declared == Some(true)
            && !no_reads
            && !passed(u)
        {
            self.errors.push(
                Error::new(
                    "E_UI_VIZ_TIME",
                    format!("{p}.upto"),
                    "no query this card reads passes the cut: the earlier period would be read whole",
                )
                .help("pass it in an argument of the card's query: .arg(Request::upto, upto)"),
            );
        }
        if !passes && !reported {
            self.errors.push(
                Error::new(
                    "E_UI_VIZ_TIME",
                    format!("{p}.at"),
                    "no query this card reads passes the shown period: moving it would change nothing",
                )
                .help("pass it in an argument of the card's query: .arg(Request::period, at)"),
            );
        }
        let kind = (v.family.as_str(), v.kind.as_str());
        let control = t.control.unwrap_or(TimeControl::Strip);
        if control == TimeControl::Axis && !AXIS_KINDS.contains(&kind) {
            self.err(
                "E_UI_VIZ_TIME",
                format!("{p}.control"),
                format!(
                    "{}.{} has no time axis of its own; the axis control is for {}",
                    v.family,
                    v.kind,
                    kind_list(AXIS_KINDS)
                ),
            );
        }
        if t.then.is_some() {
            if !COMPARE_KINDS.contains(&kind) {
                self.err(
                    "E_UI_VIZ_TIME",
                    format!("{p}.then"),
                    format!(
                        "{}.{} has no way to show a second period; these kinds have one: {}",
                        v.family,
                        v.kind,
                        kind_list(COMPARE_KINDS)
                    ),
                );
            }
            if matches!(control, TimeControl::Axis | TimeControl::Screen) {
                self.err(
                    "E_UI_VIZ_TIME",
                    format!("{p}.then"),
                    "a card on its own axis or on the screen's clock does not compare",
                );
            }
            if kind == ("table", "grid") && t.key.is_none() {
                self.err(
                    "E_UI_VIZ_TIME",
                    format!("{p}.key"),
                    "a grid that compares names the column its change column compares (key)",
                );
            }
        }
        if let Some(c) = t.compare {
            if t.then.is_none() {
                self.err(
                    "E_UI_VIZ_TIME",
                    format!("{p}.compare"),
                    "what Compare offers first needs the second pin (then)",
                );
            } else if c == TimeCompare::Year && t.grain.is_none() {
                self.err(
                    "E_UI_VIZ_TIME",
                    format!("{p}.compare"),
                    "a year before is counted in periods of the grain: name the grain",
                );
            }
        }
        if t.upto.is_some() {
            if t.read == TimeRead::State {
                self.err(
                    "E_UI_VIZ_TIME",
                    format!("{p}.upto"),
                    "a level on a date has no part of a period to cut",
                );
            }
            if t.periods.partial.is_none() {
                self.err(
                    "E_UI_VIZ_TIME",
                    format!("{p}.periods.partial"),
                    "the cut is of the running period: name it (partial)",
                );
            }
            if t.grain.is_none() {
                self.err(
                    "E_UI_VIZ_TIME",
                    format!("{p}.grain"),
                    "the cut counts days from the running period's start: name the grain",
                );
            }
        }
        if t.window.is_some() && t.read == TimeRead::State {
            self.err(
                "E_UI_VIZ_TIME",
                format!("{p}.window"),
                "a level on a date sums no window of periods",
            );
        }
        if t.read == TimeRead::Scheduled && t.periods.partial.is_none() {
            self.err(
                "E_UI_VIZ_TIME",
                format!("{p}.periods.partial"),
                "dates still to come need the running period (partial): the Today line is in it",
            );
        }
    }

    /// A map names a `maps` connection and has layers over queries in scope; no other kind has either.
    fn viz_map(&mut self, v: &Viz, p: &str, sc: &Scope<'a>) {
        let map = v.family == "geo";
        if !map {
            if v.connection.is_some() {
                self.err(
                    "E_UI_VIZ_CONNECTION",
                    format!("{p}.connection"),
                    "only a map (geo.map) names a connection",
                );
            }
            if !v.layers.is_empty() {
                self.err(
                    "E_UI_VIZ_LAYER",
                    format!("{p}.layers"),
                    "only a map (geo.map) has layers",
                );
            }
            return;
        }
        match v.connection.as_deref() {
            None => self.errors.push(
                Error::new(
                    "E_UI_VIZ_CONNECTION",
                    format!("{p}.connection"),
                    "a map names the maps connection its basemap comes from",
                )
                .help("declare Connection::maps(\"maps\") and name it: .connection(\"maps\")"),
            ),
            Some(c) => {
                if let Err(why) = self.maps_connection(c) {
                    self.errors.push(
                        Error::new("E_UI_VIZ_CONNECTION", format!("{p}.connection"), format!("{c:?} {why}"))
                            .help("a maps connection of this plugin by its name, or <dependency>.<connection> of a plugin in dependencies"),
                    );
                }
            }
        }
        if v.layers.is_empty() {
            self.err(
                "E_UI_VIZ_LAYER",
                format!("{p}.layers"),
                "a map draws at least one layer",
            );
        }
        if v.layers.len() > MAP_MAX_LAYERS {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.layers"),
                format!("{} layers, at most {MAP_MAX_LAYERS}", v.layers.len()),
            );
        }
        for (i, l) in v.layers.iter().enumerate() {
            let lp = format!("{p}.layers[{i}]");
            let ty = l.kind.name();
            if let Some(t) = &l.title {
                self.text(t, &format!("{lp}.title"));
            }
            let size = serde_json::to_string(&l.options).map_or(0, |s| s.len());
            if size > VIZ_MAX_OPTIONS {
                self.err(
                    "E_UI_LIMIT",
                    format!("{lp}.options"),
                    format!("the options are {size} bytes, at most {VIZ_MAX_OPTIONS}"),
                );
            }
            if let Some(b) = &l.select {
                if matches!(
                    l.kind,
                    MapLayerKind::Hex
                        | MapLayerKind::Flows
                        | MapLayerKind::Rings
                        | MapLayerKind::Share
                ) {
                    self.err(
                        "E_UI_VIZ_LAYER",
                        format!("{lp}.select"),
                        format!("nothing is picked on a {ty} layer"),
                    );
                } else {
                    self.bound(b, &format!("{lp}.select"), sc);
                }
            }
            if l.kind == MapLayerKind::Area {
                if l.query.is_some() || !l.fields.is_empty() {
                    self.err(
                        "E_UI_VIZ_LAYER",
                        format!("{lp}.query"),
                        "an area is drawn by the member: it reads no query",
                    );
                }
                if l.select.is_none() {
                    self.errors.push(
                        Error::new(
                            "E_UI_VIZ_LAYER",
                            format!("{lp}.select"),
                            "an area writes the drawn polygon into a state or a param (select)",
                        )
                        .help("the screen's queries pass it to filter by the area"),
                    );
                }
                continue;
            }
            let Some(query) = &l.query else {
                self.err(
                    "E_UI_VIZ_LAYER",
                    format!("{lp}.query"),
                    format!("a {ty} layer draws the rows of a query"),
                );
                continue;
            };
            let roles = l.kind.roles();
            for role in l.fields.keys() {
                if !roles.iter().any(|(r, _, _)| r == role) {
                    let names: Vec<&str> = roles.iter().map(|(r, _, _)| *r).collect();
                    self.errors.push(
                        Error::new(
                            "E_UI_VIZ_LAYER",
                            format!("{lp}.fields.{role}"),
                            format!("a {ty} layer has no role {role}"),
                        )
                        .help(format!("the roles of {ty}: {}", names.join(", "))),
                    );
                }
            }
            for (role, required, _) in roles {
                if *required && !l.fields.contains_key(*role) {
                    self.err(
                        "E_UI_VIZ_LAYER",
                        format!("{lp}.fields"),
                        format!("a {ty} layer needs the role {role}"),
                    );
                }
            }
            if let Some(msg) = self.rows_message(query, sc, &lp) {
                for (role, f) in &l.fields {
                    if let Some((_, _, want)) = roles.iter().find(|(r, _, _)| r == role) {
                        self.typed_field(&msg, f, *want, &format!("{lp}.fields.{role}"));
                    }
                }
            }
        }
    }

    /// A map's connection: `<name>` of a `maps` connection of this plugin, or `<dependency>.<name>` of a declared
    /// dependency (whose connections are checked when the plugin is installed and the screen reads it).
    fn maps_connection(&self, c: &str) -> Result<(), &'static str> {
        match c.split_once('.') {
            None => match self.d.connections.iter().find(|x| x.name == c) {
                None => Err("is not a connection of this plugin"),
                Some(x) if x.kind != "maps" => Err("is not a maps connection"),
                Some(_) => Ok(()),
            },
            Some((dep, name)) => {
                if !celobus_manifest::connection_name_ok(name) {
                    Err("is not <dependency>.<connection>")
                } else if !self.d.dependencies.iter().any(|d| d.plugin == dep) {
                    Err("names a plugin that is not in dependencies")
                } else {
                    Ok(())
                }
            }
        }
    }

    // ------------------------------------------------------------------------------------------ catalog 3

    /// `older`, `debounce_ms`, `join` of a query.
    fn query_options(&mut self, q: &Query, e: &Endpoint, qp: &str) {
        if let Some(o) = &q.older {
            if self.path(&e.output, &o.token).is_none() {
                self.err(
                    "E_UI_FIELD_UNKNOWN",
                    format!("{qp}.older.token"),
                    format!("{} has no field {}", e.output, o.token),
                );
            }
            if self.path(&e.input, &o.arg).is_none() {
                self.err(
                    "E_UI_FIELD_UNKNOWN",
                    format!("{qp}.older.arg"),
                    format!("{} has no field {}", e.input, o.arg),
                );
            }
            if q.rows.is_none() {
                self.err("E_UI_ROWS", format!("{qp}.older"), "older pages need rows");
            }
        }
        if let Some(ms) = q.debounce_ms
            && ms > MAX_DEBOUNCE_MS
        {
            self.err(
                "E_UI_LIMIT",
                format!("{qp}.debounce_ms"),
                format!("a query waits at most {MAX_DEBOUNCE_MS} ms, not {ms}"),
            );
        }
        let rows = q
            .rows
            .as_ref()
            .and_then(|r| self.path(&e.output, r))
            .and_then(|f| match FieldType::parse(&f.ty) {
                Some(FieldType::Message(m)) => Some(m),
                _ => None,
            });
        let mut names = HashSet::new();
        for j in &q.join {
            let jp = format!("{qp}.join[{}]", j.name);
            if !snake(&j.name) || !names.insert(j.name.as_str()) {
                self.err(
                    "E_UI_NAME",
                    &jp,
                    format!("{:?} is not a join name, or it is used twice", j.name),
                );
            }
            match self.repeated_message(&e.output, &j.rows) {
                Some(m) => {
                    self.row_field(&m, &j.key, &format!("{jp}.key"));
                }
                None => self.err(
                    "E_UI_ROWS",
                    format!("{jp}.rows"),
                    format!("{}.{} is not a repeated message field", e.output, j.rows),
                ),
            }
            match &rows {
                None => self.err("E_UI_ROWS", &jp, "a join needs the query's rows"),
                Some(r) => {
                    self.row_field(r, &j.by, &format!("{jp}.by"));
                    if self.path(r, &j.name).is_some() {
                        self.err(
                            "E_UI_NAME",
                            &jp,
                            format!("the join {} hides the row field {}", j.name, j.name),
                        );
                    }
                }
            }
        }
    }

    /// The message of a repeated message field of `msg`.
    fn repeated_message(&self, msg: &str, path: &str) -> Option<String> {
        let f = self.path(msg, path)?;
        match FieldType::parse(&f.ty) {
            Some(FieldType::Message(m)) if f.repeated => Some(m),
            _ => None,
        }
    }

    /// The row context of a query's rows: the message and the query's joins.
    fn row_ctx(&self, query: &str, msg: String, sc: &Scope<'a>, outer: &Ctx) -> Ctx {
        let joins = sc
            .queries
            .get(query)
            .and_then(|q| {
                let e = self.d.endpoints.iter().find(|e| e.name == q.endpoint)?;
                Some(
                    q.join
                        .iter()
                        .filter_map(|j| {
                            self.repeated_message(&e.output, &j.rows)
                                .map(|m| (j.name.clone(), m))
                        })
                        .collect(),
                )
            })
            .unwrap_or_default();
        Ctx {
            row: Some(msg),
            joins,
            ..outer.clone()
        }
    }

    /// A row field by path, through the query's joins (`who.name`).
    fn row_path(
        &mut self,
        msg: &str,
        joins: &[(String, String)],
        f: &str,
        p: &str,
    ) -> Option<&'a Field> {
        if let Some((head, rest)) = f.split_once('.')
            && let Some((_, m)) = joins.iter().find(|(n, _)| n == head)
        {
            let m = m.clone();
            return self.row_field(&m, rest, p);
        }
        self.row_field(msg, f, p)
    }

    /// Row fields of a template in its row context.
    fn fields_in(&mut self, rc: &Ctx, fields: &[(&str, Option<&String>)], p: &str) {
        let Some(msg) = rc.row.clone() else { return };
        for (k, f) in fields {
            if let Some(f) = f {
                self.row_path(&msg, &rc.joins, f, &format!("{p}.{k}"));
            }
        }
    }

    /// A text, and the values it reads.
    fn text_val(&mut self, t: &Text, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        match t {
            Text::Plain(_) => self.text(t, p),
            Text::Key { args, .. } => {
                for (k, v) in args {
                    self.value(v, &format!("{p}.args.{k}"), sc, ctx);
                }
            }
            Text::Value(v) => {
                self.value(v, p, sc, ctx);
            }
        }
    }

    /// The rows of a directory: a query's rows, or another repeated field of its answer.
    fn directory(
        &mut self,
        query: &str,
        rows: Option<&str>,
        sc: &Scope<'a>,
        p: &str,
    ) -> Option<String> {
        let Some(r) = rows else {
            return self.rows_message(query, sc, p);
        };
        let Some(q) = sc.queries.get(query) else {
            self.err(
                "E_UI_QUERY_UNKNOWN",
                format!("{p}.query"),
                format!("query {query} is not declared here"),
            );
            return None;
        };
        let out = self
            .d
            .endpoints
            .iter()
            .find(|e| e.name == q.endpoint)?
            .output
            .clone();
        let m = self.repeated_message(&out, r);
        if m.is_none() {
            self.err(
                "E_UI_ROWS",
                format!("{p}.rows"),
                format!("{out}.{r} is not a repeated message field"),
            );
        }
        m
    }

    /// A state of the frame of this type (`E_UI_STATE_UNKNOWN`, `E_UI_TYPE`).
    fn state_of(&mut self, name: &str, ty: &str, p: &str, sc: &Scope<'a>) {
        match sc.state.get(name) {
            None => self.err(
                "E_UI_STATE_UNKNOWN",
                p,
                format!("state {name} is not declared"),
            ),
            Some(t) if *t != ty => self.err(
                "E_UI_TYPE",
                p,
                format!("state {name} is {t}; this needs a {ty} state"),
            ),
            Some(_) => {}
        }
    }

    fn split(&mut self, x: &Split, p: &str, sc: &Scope<'a>) {
        if let Some(r) = &x.resize {
            let range = RESIZE_MIN..=RESIZE_MAX;
            let keep_ok = r.keep.is_none_or(|k| k <= RESIZE_MAX);
            if !range.contains(&r.min)
                || !range.contains(&r.max)
                || !range.contains(&r.default)
                || !(r.min <= r.default && r.default <= r.max)
                || !keep_ok
            {
                self.err(
                    "E_UI_LIMIT",
                    format!("{p}.resize"),
                    format!(
                        "a panel's width is {RESIZE_MIN} to {RESIZE_MAX} px with min ≤ default ≤ max (and keep ≤ \
                         {RESIZE_MAX})"
                    ),
                );
            }
        }
        if let Some(e) = &x.expand {
            self.state_of(&e.state, "bool", &format!("{p}.expand"), sc);
        }
        if let Some(b) = &x.sidebar {
            let bp = format!("{p}.sidebar");
            if !x.fill || x.resize.is_some() {
                self.err(
                    "E_UI_SPLIT_SIDEBAR",
                    &bp,
                    "a sidebar is a fill split's (fill: true), and its own min and max stand for resize",
                );
            }
            let range = SIDEBAR_MIN..=SIDEBAR_MAX;
            let ok = match (b.min, b.max) {
                (None, None) => range.contains(&b.width),
                (Some(lo), Some(hi)) => {
                    range.contains(&lo) && range.contains(&hi) && lo <= b.width && b.width <= hi
                }
                _ => false,
            };
            if !ok {
                self.err(
                    "E_UI_LIMIT",
                    &bp,
                    format!(
                        "a sidebar's width is {SIDEBAR_MIN} to {SIDEBAR_MAX} px; min and max come together, with \
                         min ≤ width ≤ max"
                    ),
                );
            }
        }
    }

    /// Whose rights a run acts with (`agent_run.rights`, `header.rights`; catalog 4): the people's names, a string
    /// or a list of strings (`E_UI_TYPE`).
    fn rights(&mut self, v: &Value, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        if let Some(ty) = self.value(v, p, sc, ctx)
            && ty != "string"
        {
            self.err(
                "E_UI_TYPE",
                p,
                format!(
                    "rights is {ty}; it holds the people's names, a string or a list of strings"
                ),
            );
        }
    }

    fn header(&mut self, h: &'a Header, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        self.text_val(&h.title, &format!("{p}.title"), sc, ctx);
        for (k, v) in [("title_icon", &h.title_icon), ("crumb_icon", &h.crumb_icon)] {
            if let Some(v) = v {
                self.value(v, &format!("{p}.{k}"), sc, ctx);
            }
        }
        if let Some(l) = &h.leading {
            let lp = format!("{p}.leading");
            match (&l.tile, &l.faces) {
                (Some(t), None) => {
                    self.value(&t.icon, &format!("{lp}.tile.icon"), sc, ctx);
                    if let Some(e) = &t.engine {
                        self.value(e, &format!("{lp}.tile.engine"), sc, ctx);
                    }
                }
                (None, Some(f)) => {
                    self.value(f, &format!("{lp}.faces"), sc, ctx);
                }
                _ => self.err("E_UI_SHAPE", &lp, "a leading is a tile or faces"),
            }
            if l.size.is_some_and(|s| !(16..=64).contains(&s)) {
                self.err(
                    "E_UI_LIMIT",
                    format!("{lp}.size"),
                    "a leading is 16 to 64 px",
                );
            }
        }
        for (i, g) in h.subtitle.iter().enumerate() {
            self.segment(g, &format!("{p}.subtitle[{i}]"), sc, ctx);
        }
        if let Some(a) = &h.subtitle_action {
            self.use_action(a, &format!("{p}.subtitle_action"), sc, ctx);
        }
        if let Some(t) = &h.context {
            self.text_val(t, &format!("{p}.context"), sc, ctx);
        }
        if let Some(v) = &h.rights {
            self.rights(v, &format!("{p}.rights"), sc, ctx);
        }
        if let Some(f) = &h.faces {
            let fp = format!("{p}.faces");
            self.value(&f.value, &format!("{fp}.value"), sc, ctx);
            if let Some(t) = &f.label {
                self.text_val(t, &format!("{fp}.label"), sc, ctx);
            }
            if let Some(t) = &f.aria_label {
                self.text_val(t, &format!("{fp}.aria_label"), sc, ctx);
            }
            if let Some(a) = &f.action {
                self.use_action(a, &fp, sc, ctx);
            }
            if let Some(c) = &f.visible {
                self.cond(c, &fp, sc, ctx);
            }
        }
        if h.buttons.len() > HEADER_MAX_BUTTONS {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.buttons"),
                format!("at most {HEADER_MAX_BUTTONS} buttons"),
            );
        }
        for (i, b) in h.buttons.iter().enumerate() {
            let bp = format!("{p}.buttons[{i}]");
            self.text_val(&b.label, &format!("{bp}.label"), sc, ctx);
            self.use_action(&b.action, &bp, sc, ctx);
            if let Some(c) = &b.visible {
                self.cond(c, &bp, sc, ctx);
            }
        }
        if h.icons.len() > HEADER_MAX_ICONS {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.icons"),
                format!("at most {HEADER_MAX_ICONS} icons"),
            );
        }
        for (i, n) in h.icons.iter().enumerate() {
            if !matches!(n.kind, Kind::IconButton(_)) {
                self.err(
                    "E_UI_SHAPE",
                    format!("{p}.icons[{i}]"),
                    "a header's icons are icon buttons",
                );
            }
        }
        if let Some(m) = &h.menu {
            for (i, it) in m.items.iter().enumerate() {
                self.menu_item(it, &format!("{p}.menu.items[{i}]"), sc, ctx);
            }
        }
        if let Some(t) = &h.tabs {
            let tp = format!("{p}.tabs");
            if let Some(l) = &t.label {
                self.text_val(l, &format!("{tp}.label"), sc, ctx);
            }
            if t.items.len() > HEADER_MAX_TABS {
                self.err(
                    "E_UI_LIMIT",
                    format!("{tp}.items"),
                    format!("at most {HEADER_MAX_TABS} tabs"),
                );
            }
            let mut ids = HashSet::new();
            for (i, it) in t.items.iter().enumerate() {
                let ip = format!("{tp}.items[{i}]");
                if !ids.insert(it.id.as_str()) {
                    self.err("E_UI_DUP", &ip, format!("tab {} is declared twice", it.id));
                }
                self.text_val(&it.title, &format!("{ip}.title"), sc, ctx);
                if let Some(b) = &it.badge {
                    self.value(b, &format!("{ip}.badge"), sc, ctx);
                }
                if let Some(a) = &it.action {
                    self.use_action(a, &ip, sc, ctx);
                }
            }
            self.bind(&t.bind, &tp, sc);
            let (ty, default) = match &t.bind {
                Bind::State(n) => (
                    sc.state.get(n.as_str()).copied(),
                    sc.state_defaults.get(n.as_str()).copied(),
                ),
                Bind::Param(n) => (
                    sc.params.get(n.as_str()).copied(),
                    sc.defaults.get(n.as_str()).copied(),
                ),
            };
            if ty.is_some_and(|t| t != "string") {
                self.err(
                    "E_UI_TYPE",
                    format!("{tp}.bind"),
                    "tabs are bound to a string",
                );
            }
            if let Some(d) = default
                && !t.items.iter().any(|it| scalar_text(d) == it.id)
            {
                self.err(
                    "E_UI_STATE_DEFAULT",
                    format!("{tp}.bind"),
                    format!("the default {d} is not one of the tabs' ids"),
                );
            }
        }
        if let Some(a) = &h.close {
            self.use_action(a, &format!("{p}.close"), sc, ctx);
        }
        if let Some(t) = &h.back {
            self.text_val(t, &format!("{p}.back"), sc, ctx);
        }
        if let Some(ph) = &h.phone {
            if let Some(t) = &ph.sub {
                self.text_val(t, &format!("{p}.phone.sub"), sc, ctx);
            }
            for a in &ph.icons {
                self.use_action(a, &format!("{p}.phone.icons"), sc, ctx);
            }
        }
    }

    fn segment(&mut self, g: &Segment, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        let n = [
            g.text.is_some(),
            g.dot.is_some(),
            g.value.is_some(),
            g.tone.is_some(),
        ]
        .iter()
        .filter(|x| **x)
        .count();
        if n != 1 {
            self.err(
                "E_UI_SHAPE",
                p,
                "a segment is one of text, dot, value and tone",
            );
        }
        if g.format.is_some() && g.value.is_none() || g.prefix.is_some() && g.value.is_none() {
            self.err(
                "E_UI_SHAPE",
                p,
                "format and prefix belong to a value segment",
            );
        }
        if let Some(t) = &g.text {
            self.text_val(t, &format!("{p}.text"), sc, ctx);
        }
        if let Some(v) = &g.value {
            self.value(v, &format!("{p}.value"), sc, ctx);
        }
        if let Some(t) = &g.prefix {
            self.text_val(t, &format!("{p}.prefix"), sc, ctx);
        }
        if let Some(c) = &g.visible {
            self.cond(c, p, sc, ctx);
        }
    }

    fn stream(&mut self, x: &'a Stream, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        if x.anchor == Anchor::Bottom
            && let Some(n) = self.frame.columns.last_mut()
        {
            *n += 1;
            if *n > 1 {
                self.err(
                    "E_UI_STREAM_TWICE",
                    p,
                    "a column has one bottom-anchored stream (others are anchor: top)",
                );
            }
        }
        if let Some(id) = &x.id
            && (!snake(id) || !self.frame.streams.insert(id.clone()))
        {
            self.err(
                "E_UI_DUP",
                format!("{p}.id"),
                format!("{id:?} is not a stream id, or another stream of the frame has it"),
            );
        }
        if let Some(c) = &x.carry {
            self.text_val(&c.title, &format!("{p}.carry.title"), sc, ctx);
            self.frame.carried += 1;
            if !self.frame.screen {
                self.err(
                    "E_UI_CARRY",
                    format!("{p}.carry"),
                    "only a screen's stream is carried (not one in an overlay or a home widget)",
                );
            } else if x.id.is_none() {
                self.err(
                    "E_UI_CARRY",
                    format!("{p}.carry"),
                    "a carried stream needs an id (its composers name it with `for`)",
                );
            } else if self.frame.carried > 1 {
                self.err(
                    "E_UI_CARRY",
                    format!("{p}.carry"),
                    "a screen carries one stream",
                );
            }
        }
        for (k, t) in [
            ("older_label", &x.older_label),
            ("jump_working", &x.jump_working),
            ("empty", &x.empty),
            ("phone_intro", &x.phone_intro),
            ("label", &x.label),
        ] {
            if let Some(t) = t {
                self.text_val(t, &format!("{p}.{k}"), sc, ctx);
            }
        }
        if let Some(v) = &x.unread {
            self.value(v, &format!("{p}.unread"), sc, ctx);
        }
        let Some(msg) = self.rows_message(&x.query, sc, p) else {
            return;
        };
        let rc = self.row_ctx(&x.query, msg.clone(), sc, ctx);
        self.row_path(&msg, &rc.joins, &x.key, &format!("{p}.key"));
        if let Some(d) = &x.days {
            self.row_path(&msg, &rc.joins, d, &format!("{p}.days"));
        }
        if let Some(k) = &x.kinds {
            self.row_path(&msg, &rc.joins, &k.field, &format!("{p}.kinds.field"));
            if let Some(l) = &k.line {
                self.fields_in(
                    &rc,
                    &[
                        ("author", l.author.as_ref()),
                        ("text", Some(&l.text)),
                        ("time", l.time.as_ref()),
                    ],
                    &format!("{p}.kinds.line"),
                );
            }
        }
        if let Some(t) = &x.tail {
            let tp = format!("{p}.tail");
            if let Some(m) = self.rows_message(&t.query, sc, &tp)
                && m != msg
            {
                self.err(
                    "E_UI_ROWS",
                    format!("{tp}.query"),
                    format!("the tail's rows are {m}, the stream's {msg}"),
                );
            }
        }
        if let Some(h) = &x.head {
            let hp = format!("{p}.head");
            let out = sc
                .queries
                .get(x.query.as_str())
                .and_then(|q| self.d.endpoints.iter().find(|e| e.name == q.endpoint))
                .map(|e| e.output.clone());
            if let Some(out) = out {
                match self
                    .path(&out, &h.row)
                    .map(|f| (f.repeated, FieldType::parse(&f.ty)))
                {
                    Some((false, Some(FieldType::Message(m)))) if m == msg => {}
                    Some(_) => self.err(
                        "E_UI_ROWS",
                        format!("{hp}.row"),
                        format!("{out}.{} is not one {msg}", h.row),
                    ),
                    None => self.err(
                        "E_UI_FIELD_UNKNOWN",
                        format!("{hp}.row"),
                        format!("{out} has no field {}", h.row),
                    ),
                }
            }
            if let Some(t) = &h.rule {
                self.text_val(t, &format!("{hp}.rule"), sc, ctx);
            }
        }
        if let Some(o) = &x.on_seen {
            self.use_action(&o.action, &format!("{p}.on_seen"), sc, &rc);
            if let Some(c) = &o.when {
                self.cond(c, &format!("{p}.on_seen.when"), sc, &rc);
            }
        }
        match &x.item {
            StreamItem::Post(post) => self.post(post, &format!("{p}.item.post"), sc, &rc),
        }
    }

    fn post(&mut self, x: &'a Post, p: &str, sc: &Scope<'a>, rc: &Ctx) {
        let pf = Ctx {
            form: Some(POST_FORM.into()),
            picks: vec![],
            ..rc.clone()
        };
        let a = x.avatar.as_ref();
        let tile = a.and_then(|a| a.tile.as_ref());
        let audio = x.audio.as_ref();
        let route = x.route.as_ref();
        let corr = x.correction.as_ref();
        let sum = x.summary.as_ref();
        self.fields_in(
            rc,
            &[
                ("author", Some(&x.author)),
                ("time", Some(&x.time)),
                ("avatar.url", a.and_then(|a| a.url.as_ref())),
                ("avatar.tile.icon", tile.map(|t| &t.icon)),
                ("avatar.tile.engine", tile.and_then(|t| t.engine.as_ref())),
                ("source", x.source.as_ref()),
                ("text.field", x.text.as_ref().map(|t| &t.field)),
                (
                    "text.writing",
                    x.text.as_ref().and_then(|t| t.writing.as_ref()),
                ),
                ("audio.duration", audio.map(|a| &a.duration)),
                ("audio.label", audio.and_then(|a| a.label.as_ref())),
                ("audio.url", audio.and_then(|a| a.url.as_ref())),
                ("audio.words", audio.and_then(|a| a.words.as_ref())),
                ("edited", x.edited.as_ref()),
                ("pinned.field", x.pinned.as_ref().map(|t| &t.field)),
                ("mine", x.mine.as_ref()),
                ("receipt.text", x.receipt.as_ref().map(|r| &r.text)),
                (
                    "receipt.tone",
                    x.receipt
                        .as_ref()
                        .and_then(|r| r.tone.as_ref())
                        .map(|t| &t.field),
                ),
                ("route.to", route.map(|r| &r.to)),
                ("route.status", route.and_then(|r| r.status.as_ref())),
                ("route.why", route.and_then(|r| r.why.as_ref())),
                ("correction.label", corr.map(|c| &c.label)),
                (
                    "correction.menu_label",
                    corr.and_then(|c| c.menu_label.as_ref()),
                ),
                ("correction.lead", corr.and_then(|c| c.lead.as_ref())),
                ("correction.icon", corr.and_then(|c| c.icon.as_ref())),
                ("correction.from", corr.map(|c| &c.from)),
                ("summary.count", sum.map(|s| &s.count)),
                ("summary.faces", sum.and_then(|s| s.faces.as_ref())),
                ("summary.last", sum.and_then(|s| s.last.as_ref())),
                ("summary.working", sum.and_then(|s| s.working.as_ref())),
                ("summary.since", sum.and_then(|s| s.since.as_ref())),
                ("summary.waiting", sum.and_then(|s| s.waiting.as_ref())),
            ],
            p,
        );
        if let Some(c) = tile.and_then(|t| t.when.as_ref()) {
            self.cond(c, &format!("{p}.avatar.tile.when"), sc, rc);
        }
        if let (Some(files), Some(msg)) = (&x.files, rc.row.clone())
            && let Some(f) = self.row_path(&msg, &rc.joins, files, &format!("{p}.files"))
            && !f.is_file()
        {
            self.err(
                "E_UI_ARG_TYPE",
                format!("{p}.files"),
                format!("{files} is {}; a post's files are a file field", f.ty),
            );
        }
        if let Some(b) = &x.badge {
            self.text_val(&b.text, &format!("{p}.badge.text"), sc, rc);
            if let Some(c) = &b.when {
                self.cond(c, &format!("{p}.badge.when"), sc, rc);
            }
        }
        if let Some(v) = x.pinned.as_ref().and_then(|t| t.mark.as_ref()) {
            self.value(v, &format!("{p}.pinned.mark"), sc, rc);
        }
        if let Some(c) = corr {
            self.use_action(&c.action, &format!("{p}.correction"), sc, rc);
            if c.window_ms > CORRECTION_MAX_WINDOW_MS {
                self.err(
                    "E_UI_LIMIT",
                    format!("{p}.correction.window_ms"),
                    format!("a correction stays inline at most {CORRECTION_MAX_WINDOW_MS} ms"),
                );
            }
        }
        if let Some(r) = &x.reactions {
            let rp = format!("{p}.reactions");
            if let Some(msg) = rc.row.clone() {
                let joins = rc.joins.clone();
                let item = self
                    .row_path(&msg, &joins, &r.field, &format!("{rp}.field"))
                    .and_then(|f| match FieldType::parse(&f.ty) {
                        Some(FieldType::Message(m)) if f.repeated => Some(m),
                        _ => None,
                    });
                match item {
                    Some(m) => {
                        for (k, f) in [
                            ("emoji", Some(&r.emoji)),
                            ("count", Some(&r.count)),
                            ("mine", r.mine.as_ref()),
                        ] {
                            if let Some(f) = f {
                                self.row_field(&m, f, &format!("{rp}.{k}"));
                            }
                        }
                    }
                    None => {
                        if self.path(&msg, &r.field).is_some() {
                            self.err(
                                "E_UI_ROWS",
                                format!("{rp}.field"),
                                format!("{msg}.{} is not a repeated message field", r.field),
                            );
                        }
                    }
                }
            }
            if let Some(a) = &r.action {
                self.use_action(a, &rp, sc, &pf);
            }
            if r.quick.len() > POST_MAX_QUICK {
                self.err(
                    "E_UI_LIMIT",
                    format!("{rp}.quick"),
                    format!("at most {POST_MAX_QUICK} quick reactions"),
                );
            }
        }
        if let Some(x) = &x.proposals {
            self.proposals(x, &format!("{p}.proposals"), sc, rc, &pf);
        }
        if let Some(s) = sum {
            self.use_action(&s.action, &format!("{p}.summary"), sc, rc);
            if let Some(t) = &s.label {
                self.text_val(t, &format!("{p}.summary.label"), sc, rc);
            }
        }
        if let Some(w) = &x.process
            && let Some(msg) = rc.row.clone()
        {
            let joins = rc.joins.clone();
            self.process(w, &msg, &joins, &format!("{p}.process"), sc, rc);
        }
        if let Some(e) = &x.edit {
            self.use_action(&e.action, &format!("{p}.edit"), sc, &pf);
            if let Some(c) = &e.when {
                self.cond(c, &format!("{p}.edit.when"), sc, rc);
            }
        }
        if let Some(c) = &x.actions_when {
            self.cond(c, &format!("{p}.actions_when"), sc, rc);
        }
        if let Some(k) = &x.card {
            let kp = format!("{p}.card");
            if let Some(msg) = self.rows_message(&k.query, sc, &kp) {
                for f in [
                    Some(&k.name),
                    k.avatar.as_ref(),
                    k.agent.as_ref(),
                    k.icon.as_ref(),
                    k.engine.as_ref(),
                    k.detail.as_ref(),
                ]
                .into_iter()
                .flatten()
                {
                    self.row_field(&msg, f, &kp);
                }
            }
            if let Some(a) = &k.action {
                self.use_action(a, &kp, sc, &pf);
            }
            if let Some(t) = &k.unknown {
                self.text(t, &format!("{kp}.unknown"));
            }
        }
        for (list, entries) in [("hover", &x.hover), ("menu", &x.menu), ("sheet", &x.sheet)] {
            if entries.len() > POST_MAX_ENTRIES {
                self.err(
                    "E_UI_LIMIT",
                    format!("{p}.{list}"),
                    format!("at most {POST_MAX_ENTRIES} entries"),
                );
            }
            for (i, e) in entries.iter().enumerate() {
                self.entry(e, x, list, &format!("{p}.{list}[{i}]"), sc, rc);
            }
        }
    }

    /// A post's proposals: a repeated message field of the row, its items' paths, the line items' `label` and
    /// `value`, the actions (run in the post's form context).
    fn proposals(&mut self, x: &PostProposals, pp: &str, sc: &Scope<'a>, rc: &Ctx, pf: &Ctx) {
        let paths = [
            ("key", Some(&x.key)),
            ("title", Some(&x.title)),
            ("lines", Some(&x.lines)),
            ("state", Some(&x.state)),
            ("note", x.note.as_ref()),
            ("can", x.can.as_ref()),
        ];
        let mut blank = false;
        for (k, f) in [("field", Some(&x.field))].into_iter().chain(paths) {
            if f.is_some_and(|f| f.trim().is_empty()) {
                blank = true;
                self.err(
                    "E_UI_FIELD_UNKNOWN",
                    format!("{pp}.{k}"),
                    format!("proposals.{k} names a field"),
                );
            }
        }
        if !blank && let Some(msg) = rc.row.clone() {
            let joins = rc.joins.clone();
            let item = self
                .row_path(&msg, &joins, &x.field, &format!("{pp}.field"))
                .and_then(|f| match FieldType::parse(&f.ty) {
                    Some(FieldType::Message(m)) if f.repeated => Some(m),
                    _ => None,
                });
            match item {
                Some(m) => {
                    for (k, f) in paths {
                        let Some(f) = f else { continue };
                        let Some(found) = self.row_field(&m, f, &format!("{pp}.{k}")) else {
                            continue;
                        };
                        let line = match FieldType::parse(&found.ty) {
                            Some(FieldType::Message(l)) if found.repeated => Some(l),
                            _ => None,
                        };
                        match (k, line) {
                            ("lines", Some(l)) => {
                                for part in ["label", "value"] {
                                    self.row_field(&l, part, &format!("{pp}.lines"));
                                }
                            }
                            ("lines", None) => self.errors.push(
                                Error::new(
                                    "E_UI_ROWS",
                                    format!("{pp}.lines"),
                                    format!("{m}.{f} is not a repeated message field"),
                                )
                                .help(
                                    "each line is a message with the string fields label and value",
                                ),
                            ),
                            ("can", _) if found.ty != "bool" || found.repeated => self.err(
                                "E_UI_ARG_TYPE",
                                format!("{pp}.can"),
                                format!("{m}.{f} is {}; proposals.can is a bool field", found.ty),
                            ),
                            _ => {}
                        }
                    }
                }
                None => {
                    if self.path(&msg, &x.field).is_some() {
                        self.err(
                            "E_UI_ROWS",
                            format!("{pp}.field"),
                            format!("{msg}.{} is not a repeated message field", x.field),
                        );
                    }
                }
            }
        }
        self.use_action(&x.confirm, &format!("{pp}.confirm"), sc, pf);
        if let Some(a) = &x.decline {
            self.use_action(a, &format!("{pp}.decline"), sc, pf);
        }
        for (k, t) in [
            ("confirm_label", x.confirm_label.as_ref()),
            ("decline_label", x.decline_label.as_ref()),
        ] {
            if let Some(t) = t {
                self.text_val(t, &format!("{pp}.{k}"), sc, rc);
            }
        }
    }

    fn entry(&mut self, e: &Entry, post: &Post, list: &str, p: &str, sc: &Scope<'a>, rc: &Ctx) {
        match (&e.builtin, &e.action) {
            (Some(b), None) => {
                let need = match b.as_str() {
                    "react" => post
                        .reactions
                        .as_ref()
                        .and_then(|r| r.action.as_ref())
                        .is_none()
                        .then_some("reactions with an action"),
                    "edit" => post.edit.is_none().then_some("edit"),
                    "correction" => post.correction.is_none().then_some("a correction"),
                    "play" => post.audio.is_none().then_some("audio"),
                    "more" => (list != "hover").then_some("the hover rail (more opens the menu)"),
                    x if POST_BUILTINS.contains(&x) => None,
                    _ => {
                        self.errors.push(
                            Error::new("E_UI_BUILTIN", p, format!("{b} is not a built-in entry"))
                                .help(format!("the built-ins: {}", POST_BUILTINS.join(", "))),
                        );
                        None
                    }
                };
                if let Some(need) = need {
                    self.err("E_UI_BUILTIN", p, format!("the built-in {b} needs {need}"));
                }
            }
            (None, Some(a)) => {
                match &e.label {
                    Some(t) => self.text_val(t, &format!("{p}.label"), sc, rc),
                    None => self.err("E_UI_TEXT", p, "an entry with an action has a label"),
                }
                self.use_action(a, p, sc, rc);
            }
            _ => self.err("E_UI_SHAPE", p, "an entry is a builtin or an action"),
        }
        if let Some(c) = &e.visible {
            self.cond(c, p, sc, rc);
        }
    }

    /// A process: paths in `msg` (a row with its joins, or a query's answer).
    fn process(
        &mut self,
        x: &Process,
        msg: &str,
        joins: &[(String, String)],
        p: &str,
        sc: &Scope<'a>,
        ctx: &Ctx,
    ) {
        for (k, f) in [
            ("state", Some(&x.state)),
            ("label", x.label.as_ref()),
            ("meta", x.meta.as_ref()),
            ("started", x.started.as_ref()),
            ("steps", x.steps.as_ref()),
            ("saying", x.saying.as_ref()),
            (
                "retry.label",
                x.retry.as_ref().and_then(|r| r.label.as_ref()),
            ),
            ("log.label", x.log.as_ref().and_then(|r| r.label.as_ref())),
        ] {
            if let Some(f) = f {
                self.row_path(msg, joins, f, &format!("{p}.{k}"));
            }
        }
        if let Some(r) = &x.rows {
            let rows =
                self.row_path(msg, joins, r, &format!("{p}.rows"))
                    .map(|f| match FieldType::parse(&f.ty) {
                        Some(FieldType::Message(m)) if f.repeated => Some(m),
                        _ => None,
                    });
            match rows {
                Some(Some(m)) => {
                    for f in ["kind", "title"] {
                        self.row_field(&m, f, &format!("{p}.rows"));
                    }
                }
                Some(None) => self.err(
                    "E_UI_ROWS",
                    format!("{p}.rows"),
                    format!("{r} is not a repeated message field"),
                ),
                None => {}
            }
        }
        for (k, a) in [("retry", &x.retry), ("log", &x.log)] {
            if let Some(a) = a {
                self.use_action(&a.action, &format!("{p}.{k}"), sc, ctx);
                if let Some(c) = &a.when {
                    self.cond(c, &format!("{p}.{k}.when"), sc, ctx);
                }
            }
        }
        if let Some(f) = &x.fetch_call {
            let fp = format!("{p}.fetch_call");
            let e = sc
                .queries
                .get(f.query.as_str())
                .and_then(|q| self.d.endpoints.iter().find(|e| e.name == q.endpoint));
            match e {
                None => {
                    if !sc.queries.contains_key(f.query.as_str()) {
                        self.err(
                            "E_UI_QUERY_UNKNOWN",
                            format!("{fp}.query"),
                            format!("query {} is not declared here", f.query),
                        );
                    }
                }
                Some(e) => {
                    let (input, output) = (e.input.clone(), e.output.clone());
                    for a in &f.args {
                        self.arg(a, &input, &format!("{fp}.args[{}]", a.field), sc, ctx);
                    }
                    if self.path(&input, &f.call).is_none() {
                        self.err(
                            "E_UI_FIELD_UNKNOWN",
                            format!("{fp}.call"),
                            format!("{input} has no field {}", f.call),
                        );
                    }
                    if self.path(&output, &f.field).is_none() {
                        self.err(
                            "E_UI_FIELD_UNKNOWN",
                            format!("{fp}.field"),
                            format!("{output} has no field {}", f.field),
                        );
                    }
                }
            }
        }
    }

    fn strip(&mut self, x: &'a Strip, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        for (k, t) in [
            ("label", &x.label),
            ("countdown_text", &x.countdown_text),
            ("aria_label", &x.aria_label),
        ] {
            if let Some(t) = t {
                self.text_val(t, &format!("{p}.{k}"), sc, ctx);
            }
        }
        let Some(msg) = self.directory(&x.query, x.rows.as_deref(), sc, p) else {
            return;
        };
        let rc = Ctx {
            row: Some(msg),
            joins: vec![],
            ..ctx.clone()
        };
        let tile = x.tile.as_ref();
        self.fields_in(
            &rc,
            &[
                ("key", Some(&x.key)),
                ("title", Some(&x.title)),
                ("tile.icon", tile.map(|t| &t.icon)),
                ("tile.engine", tile.and_then(|t| t.engine.as_ref())),
                ("state.field", x.state.as_ref().map(|s| &s.field)),
                ("since", x.since.as_ref()),
                ("until", x.until.as_ref()),
                ("sub", x.sub.as_ref()),
                ("jump.field", x.jump.as_ref().map(|j| &j.field)),
            ],
            p,
        );
        if let Some(c) = tile.and_then(|t| t.when.as_ref()) {
            self.cond(c, &format!("{p}.tile.when"), sc, &rc);
        }
        if let Some(j) = &x.jump {
            for (k, t) in [("label", &j.label), ("label_waiting", &j.label_waiting)] {
                if let Some(t) = t {
                    self.text_val(t, &format!("{p}.jump.{k}"), sc, &rc);
                }
            }
        }
        if let Some(a) = &x.open {
            self.use_action(a, &format!("{p}.open"), sc, &rc);
        }
        if x.buttons.len() > HEADER_MAX_BUTTONS {
            self.err(
                "E_UI_LIMIT",
                format!("{p}.buttons"),
                format!("at most {HEADER_MAX_BUTTONS} buttons"),
            );
        }
        for (i, b) in x.buttons.iter().enumerate() {
            let bp = format!("{p}.buttons[{i}]");
            self.text_val(&b.label, &format!("{bp}.label"), sc, &rc);
            self.use_action(&b.action, &bp, sc, &rc);
            if let Some(c) = &b.visible {
                self.cond(c, &bp, sc, &rc);
            }
        }
    }

    fn composer(&mut self, x: &'a ComposerNode, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        let mut names = HashSet::new();
        for (i, o) in x.options.iter().enumerate() {
            let op = format!("{p}.options[{i}]");
            if !snake(&o.name)
                || matches!(
                    o.name.as_str(),
                    "text" | "audio" | "duration" | "language" | "words" | "reply"
                )
                || !names.insert(o.name.as_str())
            {
                self.err(
                    "E_UI_NAME",
                    &op,
                    format!("{:?} is not an option name, is a form value of the composer, or is used twice", o.name),
                );
            }
            self.text_val(&o.label, &format!("{op}.label"), sc, ctx);
            if let Some(c) = &o.visible {
                self.cond(c, &op, sc, ctx);
            }
        }
        let mut options: Vec<&str> = x.options.iter().map(|o| o.name.as_str()).collect();
        if x.to.is_some() {
            if options.contains(&"to") {
                self.err(
                    "E_UI_NAME",
                    format!("{p}.options"),
                    "\"to\" is the composer's recipient (to), not an option name",
                );
            }
            options.push(COMPOSER_TO);
        }
        let fc = Ctx {
            form: Some(format!("{COMPOSER}:{}", options.join(","))),
            picks: vec![],
            ..ctx.clone()
        };
        self.use_action(&x.send, &format!("{p}.send"), sc, &fc);
        self.attach(x, p, sc);
        if let Some(s) = &x.stop {
            self.use_action(&s.action, &format!("{p}.stop"), sc, ctx);
            if let Some(c) = &s.when {
                self.cond(c, &format!("{p}.stop.when"), sc, ctx);
            }
            if let Some(t) = &s.label {
                self.text_val(t, &format!("{p}.stop.label"), sc, ctx);
            }
            if let Some(t) = &s.aria_label {
                self.text_val(t, &format!("{p}.stop.aria_label"), sc, ctx);
            }
        }
        if let Some(r) = &x.readonly {
            self.cond(&r.when, &format!("{p}.readonly.when"), sc, ctx);
            self.text_val(&r.reason, &format!("{p}.readonly.reason"), sc, ctx);
        }
        if let Some(t) = &x.placeholder {
            self.text_val(t, &format!("{p}.placeholder"), sc, ctx);
        }
        for (i, c) in x.caption.iter().enumerate() {
            self.text_val(&c.value, &format!("{p}.caption[{i}]"), sc, ctx);
        }
        if let Some(v) = x.dictation.as_ref().and_then(|d| d.vocabulary.as_ref()) {
            self.text_val(v, &format!("{p}.dictation.vocabulary"), sc, ctx);
        }
        if let Some(m) = &x.mentions {
            let mp = format!("{p}.mentions");
            if let Some(msg) = self.directory(&m.query, m.rows.as_deref(), sc, &mp) {
                for f in [
                    Some(&m.name),
                    m.avatar.as_ref(),
                    m.agent.as_ref(),
                    m.icon.as_ref(),
                    m.engine.as_ref(),
                    m.detail.as_ref(),
                    m.section.as_ref(),
                ]
                .into_iter()
                .flatten()
                {
                    self.row_field(&msg, f, &mp);
                }
            }
            if let Some(t) = &m.note {
                self.text_val(t, &format!("{mp}.note"), sc, ctx);
            }
        }
        if let Some(d) = &x.draft_state {
            self.state_of(d, "string", &format!("{p}.draft_state"), sc);
        }
        if let Some(r) = &x.to {
            let rp = format!("{p}.to");
            if let Some(msg) = self.directory(&r.query, r.rows.as_deref(), sc, &rp) {
                for f in [
                    Some(&r.value),
                    Some(&r.label),
                    r.icon.as_ref(),
                    r.engine.as_ref(),
                    r.avatar.as_ref(),
                ]
                .into_iter()
                .flatten()
                {
                    self.row_field(&msg, f, &rp);
                }
            }
            if let Some(v) = &r.default {
                self.value(v, &format!("{rp}.default"), sc, ctx);
            }
            if let Some(s) = &r.state {
                self.state_of(s, "string", &format!("{rp}.state"), sc);
            }
            if let Some(t) = &r.title {
                self.text_val(t, &format!("{rp}.title"), sc, ctx);
            }
        }
        if let Some(s) = &x.stream {
            self.frame.fors.push((p.to_string(), s.clone()));
        }
        if x.primary {
            self.frame.primaries += 1;
        }
    }

    /// The composer's `attach` tool and its `files`: a file field of the request of the send action's first call.
    fn attach(&mut self, x: &ComposerNode, p: &str, sc: &Scope<'a>) {
        let attach = x.tools.contains(&ComposerTool::Attach);
        let Some(field) = &x.files else {
            if attach {
                self.err(
                    "E_UI_SHAPE",
                    format!("{p}.tools"),
                    "the attach tool names the file field its files go in (files)",
                );
            }
            return;
        };
        let fp = format!("{p}.files");
        if !attach {
            self.err(
                "E_UI_SHAPE",
                &fp,
                "files belongs to the attach tool: add attach to tools",
            );
        }
        let call = sc.actions.get(x.send.as_str()).and_then(|a| {
            a.steps.iter().find_map(|s| match s {
                Step::Call(c) => Some(c),
                _ => None,
            })
        });
        let Some(call) = call else {
            if sc.actions.contains_key(x.send.as_str()) {
                self.err(
                    "E_UI_SHAPE",
                    &fp,
                    format!(
                        "the send action {} calls no endpoint for the files to go to",
                        x.send
                    ),
                );
            }
            return;
        };
        let Some(e) = self.d.endpoints.iter().find(|e| e.name == call.endpoint) else {
            return;
        };
        match self.path(&e.input, field) {
            None => self.err(
                "E_UI_FIELD_UNKNOWN",
                &fp,
                format!("{} has no field {field}", e.input),
            ),
            Some(f) if !f.is_file() => self.err(
                "E_UI_ARG_TYPE",
                &fp,
                format!(
                    "{}.{field} is {}; the attach tool fills a file field",
                    e.input, f.ty
                ),
            ),
            Some(_) => {}
        }
    }

    /// The request message of the first form in a frame's layout.
    fn form_request(&self, n: &Node) -> Option<String> {
        if let Kind::Form(f) = &n.kind {
            return self
                .d
                .endpoints
                .iter()
                .find(|e| e.name == f.endpoint)
                .map(|e| e.input.clone());
        }
        children(&n.kind)
            .into_iter()
            .find_map(|c| self.form_request(c))
    }

    fn row_view(&mut self, v: &RowView, msg: &str, p: &str, sc: &Scope<'a>, rc: &Ctx) {
        self.text(&v.title, &format!("{p}.title"));
        if let Some(t) = &v.subtitle {
            self.text(t, &format!("{p}.subtitle"));
        }
        if let Some(m) = &v.meta {
            self.value(m, &format!("{p}.meta"), sc, rc);
        }
        if let Some(a) = &v.avatar {
            self.row_field(msg, a, &format!("{p}.avatar"));
        }
        if let Some(s) = &v.status {
            self.row_field(msg, &s.field, &format!("{p}.status"));
        }
        self.cover(msg, v.cover.as_deref(), v.cover_fallback.as_ref(), p);
    }

    fn input(&mut self, i: &'a Input, req: &str, p: &str, sc: &Scope<'a>, ctx: &Ctx, param: bool) {
        self.text(&i.label, &format!("{p}.label"));
        if !param && !req.is_empty() {
            match self.path(req, &i.name) {
                None => self.err(
                    "E_UI_FIELD_UNKNOWN",
                    p,
                    format!("{req} has no field {}", i.name),
                ),
                Some(f) => {
                    if i.control == Control::Upload
                        && f.is_file()
                        && (i.multiple != f.repeated
                            || i.max_size != f.max_size
                            || i.accept != f.accept)
                    {
                        self.err(
                            "E_UI_ARG_TYPE",
                            p,
                            format!(
                                "an upload input carries its field's options: multiple {}, max_size {:?}, \
                                 accept {:?} (the field {})",
                                f.repeated, f.max_size, f.accept, i.name
                            ),
                        );
                    }
                    if (i.control == Control::Upload) != f.is_file() {
                        self.err(
                            "E_UI_ARG_TYPE",
                            p,
                            format!(
                                "an upload input fills a file field (File or a list of them), and a file field is \
                                 filled by an upload input; {} is {} and the input is {:?}",
                                i.name,
                                f.ty,
                                i.control
                            ),
                        );
                    }
                    if i.control == Control::Secret && (f.ty != "string" || f.repeated) {
                        self.err(
                            "E_UI_ARG_TYPE",
                            p,
                            format!(
                                "a secret input fills a string field; {} is {}",
                                i.name, f.ty
                            ),
                        );
                    }
                    if i.control == Control::Repeat {
                        let Some(FieldType::Message(m)) =
                            FieldType::parse(&f.ty).filter(|_| f.repeated)
                        else {
                            self.err(
                                "E_UI_ARG_TYPE",
                                p,
                                format!("repeat fills a repeated message field; {} is not", i.name),
                            );
                            return;
                        };
                        for x in &i.fields {
                            self.input(x, &m, &format!("{p}.fields[{}]", x.name), sc, ctx, false);
                        }
                    }
                }
            }
        }
        if i.control != Control::Upload
            && (i.multiple || i.max_size.is_some() || !i.accept.is_empty())
        {
            self.err(
                "E_UI_SHAPE",
                p,
                "multiple, max_size and accept belong to an upload input",
            );
        }
        if param && i.control == Control::Upload {
            self.err(
                "E_UI_SHAPE",
                p,
                "an upload input belongs to a form: it fills a file field of the form's request",
            );
        }
        if let Some(v) = &i.initial {
            self.value(v, &format!("{p}.initial"), sc, ctx);
        }
        if let Some(o) = &i.options_from
            && let Some(msg) = self.rows_message(&o.query, sc, &format!("{p}.options_from"))
        {
            self.row_field(&msg, &o.value, &format!("{p}.options_from.value"));
            self.row_field(&msg, &o.label, &format!("{p}.options_from.label"));
            if let Some(a) = &o.avatar {
                self.row_field(&msg, a, &format!("{p}.options_from.avatar"));
            }
            if let Some(c) = &o.count {
                self.row_field(&msg, c, &format!("{p}.options_from.count"));
            }
        }
        if i.options_from.as_ref().is_some_and(|o| o.count.is_some())
            && !(param && matches!(i.control, Control::Select | Control::MultiSelect))
        {
            self.err(
                "E_UI_SHAPE",
                format!("{p}.options_from.count"),
                "count belongs to a filter bar's select or multi-select",
            );
        }
        if let Some(a) = &i.avatar_from {
            if i.control != Control::Member || i.options_from.is_some() || !i.options.is_empty() {
                self.err(
                    "E_UI_SHAPE",
                    p,
                    "avatar_from belongs to a member input that picks among the workspace's members",
                );
            }
            if let Some(msg) = self.rows_message(&a.query, sc, &format!("{p}.avatar_from")) {
                self.row_field(&msg, &a.value, &format!("{p}.avatar_from.value"));
                self.row_field(&msg, &a.avatar, &format!("{p}.avatar_from.avatar"));
            }
        }
        if let Some(a) = &i.aside
            && let Some(msg) = self.rows_message(&a.query, sc, &format!("{p}.aside"))
        {
            self.row_field(&msg, &a.field, &format!("{p}.aside.field"));
        }
        match (i.control == Control::Pick, &i.pick) {
            (true, Some(k)) => {
                if !param
                    && !req.is_empty()
                    && self
                        .path(req, &i.name)
                        .is_some_and(|f| f.ty != "string" || f.repeated)
                {
                    self.err(
                        "E_UI_ARG_TYPE",
                        p,
                        format!("a pick fills a string field (the values joined with \", \"); {} is not", i.name),
                    );
                }
                let pp = format!("{p}.pick");
                if let Some(msg) = self.directory(&k.query, k.rows.as_deref(), sc, &pp) {
                    for f in [
                        Some(&k.value),
                        Some(&k.label),
                        k.avatar.as_ref(),
                        k.icon.as_ref(),
                        k.engine.as_ref(),
                        k.agent.as_ref(),
                        k.detail.as_ref(),
                        k.section.as_ref(),
                    ]
                    .into_iter()
                    .flatten()
                    {
                        self.row_field(&msg, f, &pp);
                    }
                }
                if let Some(v) = &k.exclude {
                    self.value(v, &format!("{pp}.exclude"), sc, ctx);
                }
                for (n, t) in [("empty", &k.empty), ("empty_done", &k.empty_done)] {
                    if let Some(t) = t {
                        self.text(t, &format!("{pp}.{n}"));
                    }
                }
            }
            (true, None) => self.err("E_UI_SHAPE", p, "a pick input names its directory (pick)"),
            (false, Some(_)) => self.err("E_UI_SHAPE", p, "pick belongs to a pick input"),
            (false, None) => {}
        }
    }

    fn bind(&mut self, b: &Bind, p: &str, sc: &Scope<'a>) {
        match b {
            Bind::State(s) if !sc.state.contains_key(s.as_str()) => self.err(
                "E_UI_STATE_UNKNOWN",
                format!("{p}.bind"),
                format!("state {s} is not declared"),
            ),
            Bind::Param(s) if !sc.params.contains_key(s.as_str()) => self.err(
                "E_UI_PARAM_UNKNOWN",
                format!("{p}.bind"),
                format!("param {s} is not declared"),
            ),
            _ => {}
        }
    }

    fn cond(&mut self, c: &Cond, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        match c {
            Cond::Eq(a, b) | Cond::Ne(a, b) | Cond::Gt(a, b) | Cond::Lt(a, b) => {
                self.value(a, p, sc, ctx);
                self.value(b, p, sc, ctx);
            }
            Cond::In { value, .. } | Cond::Empty(value) => self.val(value, p, sc, ctx),
            Cond::And(cs) | Cond::Or(cs) => cs.iter().for_each(|c| self.cond(c, p, sc, ctx)),
            Cond::Not(c) => self.cond(c, p, sc, ctx),
        }
    }

    fn val(&mut self, v: &Value, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        self.value(v, p, sc, ctx);
    }

    /// Checks a value's references; answers its descriptor type when it is known.
    fn value(&mut self, v: &Value, p: &str, sc: &Scope<'a>, ctx: &Ctx) -> Option<String> {
        match v {
            Value::Lit(_) => None,
            Value::Param(n) => match sc.params.get(n.as_str()) {
                Some(t) => Some(t.to_string()),
                None => {
                    self.err(
                        "E_UI_PARAM_UNKNOWN",
                        p,
                        format!("param {n} is not declared"),
                    );
                    None
                }
            },
            Value::State(n) => match sc.state.get(n.as_str()) {
                Some(t) => Some(t.to_string()),
                None => {
                    self.err(
                        "E_UI_STATE_UNKNOWN",
                        p,
                        format!("state {n} is not declared"),
                    );
                    None
                }
            },
            Value::Data { query, field } => {
                let q = sc.queries.get(query.as_str()).copied();
                match q {
                    None => {
                        self.err(
                            "E_UI_QUERY_UNKNOWN",
                            p,
                            format!("query {query} is not declared here"),
                        );
                        None
                    }
                    Some(q) => {
                        let out = self
                            .d
                            .endpoints
                            .iter()
                            .find(|e| e.name == q.endpoint)?
                            .output
                            .clone();
                        match self.path(&out, field) {
                            Some(f) => Some(f.ty.clone()),
                            None => {
                                self.err(
                                    "E_UI_FIELD_UNKNOWN",
                                    p,
                                    format!("{out} has no field {field}"),
                                );
                                None
                            }
                        }
                    }
                }
            }
            Value::Row(f) => match &ctx.row {
                None => {
                    self.err(
                        "E_UI_REF_CONTEXT",
                        p,
                        format!("row.{f} is only available inside a row"),
                    );
                    None
                }
                Some(m) => {
                    let (m, joins) = (m.clone(), ctx.joins.clone());
                    self.row_path(&m, &joins, f, p).map(|x| x.ty.clone())
                }
            },
            Value::Form(f) if ctx.form.as_deref().is_some_and(|x| x.starts_with(COMPOSER)) => {
                let options = ctx.form.as_deref().unwrap_or("")[COMPOSER.len()..]
                    .trim_start_matches(':')
                    .to_string();
                match f.as_str() {
                    "text" | "audio" | "duration" | "language" | "words" | "reply" => {
                        Some("string".into())
                    }
                    "to" if options.split(',').any(|x| x == COMPOSER_TO) => Some("string".into()),
                    o if options.split(',').any(|x| x == o) => Some("bool".into()),
                    _ => {
                        self.err(
                            "E_UI_FIELD_UNKNOWN",
                            p,
                            format!(
                                "a composer sends form.text, audio, duration, language, words, reply and its \
                                 options, not form.{f}"
                            ),
                        );
                        None
                    }
                }
            }
            Value::Form(f) if ctx.form.as_deref() == Some(POST_FORM) => {
                match f.as_str() {
                    "text" | "emoji" | "to" | "proposal" => Some("string".into()),
                    _ => {
                        self.err(
                        "E_UI_FIELD_UNKNOWN",
                        p,
                        format!("a post's actions read form.text, emoji, to and proposal, not form.{f}"),
                    );
                        None
                    }
                }
            }
            Value::Form(f) if ctx.form.as_deref() == Some(TOGGLE) => {
                if f == "pressed" {
                    Some("bool".into())
                } else {
                    self.err(
                        "E_UI_FIELD_UNKNOWN",
                        p,
                        format!("a toggle's action reads form.pressed, not form.{f}"),
                    );
                    None
                }
            }
            Value::Form(f)
                if f.split_once('.').is_some_and(|(n, d)| {
                    ctx.picks.iter().any(|x| x == n)
                        && matches!(d, "count" | "agents" | "first" | "query")
                }) =>
            {
                if f.ends_with(".first") || f.ends_with(".query") {
                    Some("string".into())
                } else {
                    Some("int64".into())
                }
            }
            Value::Form(f) if ctx.form.as_deref() == Some(CHAT_FORM) => match f.as_str() {
                "text" | "to" | "emoji" | "choice" | "audio" | "duration" | "language"
                | "words" => Some("string".into()),
                "also" | "follow" => Some("bool".into()),
                _ => {
                    self.err(
                        "E_UI_FIELD_UNKNOWN",
                        p,
                        format!(
                            "a chat's composer has form.text, to, also, emoji, choice, audio, duration, language, \
                             words and follow, not form.{f}"
                        ),
                    );
                    None
                }
            },
            Value::Form(f) if ctx.form.as_deref() == Some(THREAD_COMPOSER) => {
                if f == "text" || f == "to" {
                    Some("string".into())
                } else {
                    self.err(
                        "E_UI_FIELD_UNKNOWN",
                        p,
                        format!("a conversation's message box has only form.text and form.to, not form.{f}"),
                    );
                    None
                }
            }
            Value::Form(f) if ctx.form.as_deref() == Some(MESSAGE_BOX) => {
                if f == "text" {
                    Some("string".into())
                } else {
                    self.err(
                        "E_UI_FIELD_UNKNOWN",
                        p,
                        format!("a message box has only form.text, not form.{f}"),
                    );
                    None
                }
            }
            Value::Form(f) => match &ctx.form {
                None => {
                    self.err(
                        "E_UI_REF_CONTEXT",
                        p,
                        format!("form.{f} is only available to a form's submit action"),
                    );
                    None
                }
                Some(m) => {
                    let m = m.clone();
                    match self.path(&m, f) {
                        Some(x) => Some(x.ty.clone()),
                        None => {
                            self.err("E_UI_FIELD_UNKNOWN", p, format!("{m} has no field {f}"));
                            None
                        }
                    }
                }
            },
            Value::Result(f) => match &ctx.result {
                None => {
                    self.err(
                        "E_UI_REF_CONTEXT",
                        p,
                        format!("result.{f} is only available after a call"),
                    );
                    None
                }
                Some(m) => {
                    let m = m.clone();
                    match self.path(&m, f) {
                        Some(x) => Some(x.ty.clone()),
                        None => {
                            self.err("E_UI_FIELD_UNKNOWN", p, format!("{m} has no field {f}"));
                            None
                        }
                    }
                }
            },
            Value::Error(_) => {
                if !ctx.error {
                    self.err(
                        "E_UI_REF_CONTEXT",
                        p,
                        "error values are only available in on_error",
                    );
                }
                None
            }
            Value::Caller(_) => Some("string".into()),
            Value::Role(roles) => {
                const HELP: &str = "a role of this plugin by its name, or workspace.owner, workspace.admin, \
                                    workspace.member, each once";
                if roles.is_empty() {
                    self.errors.push(
                        Error::new("E_UI_ROLE", p, "role names no role: nobody would hold it")
                            .help(HELP),
                    );
                }
                if roles.len() > celobus_manifest::MAX_ROLE_REFS {
                    self.errors.push(
                        Error::new(
                            "E_UI_ROLE",
                            p,
                            format!(
                                "{} roles; a list holds at most {}",
                                roles.len(),
                                celobus_manifest::MAX_ROLE_REFS
                            ),
                        )
                        .help(HELP),
                    );
                }
                let d = self.d;
                for (j, r) in roles.iter().enumerate() {
                    if let Some(why) = celobus_manifest::role_ref_error(roles, j, |x| {
                        d.roles.iter().any(|dr| dr.name == x)
                    }) {
                        self.errors.push(
                            Error::new(
                                "E_UI_ROLE",
                                format!("{p}.role[{j}]"),
                                format!("role {r:?} {why}"),
                            )
                            .help(HELP),
                        );
                    }
                }
                Some("bool".into())
            }
            Value::Move(m) => match ctx.moves.iter().find(|(x, _)| x == m) {
                Some((_, ty)) => ty.clone(),
                None => {
                    self.errors.push(
                        Error::new(
                            "E_UI_MOVE_CONTEXT",
                            p,
                            format!("move.{} is not available here", m.name()),
                        )
                        .help(
                            "a board's move reads column, lane, before, after and index; its add and its rules \
                             column and lane (lane only with lanes); a gallery's reorder before, after and index; a file \
                             store's move, upload and new_folder: folder",
                        ),
                    );
                    None
                }
            },
            Value::Column(f) => match ctx.column.clone() {
                Some(m) => self.row_field(&m, f, p).map(|x| x.ty.clone()),
                None => {
                    self.errors.push(
                        Error::new(
                            "E_UI_MOVE_CONTEXT",
                            p,
                            format!("column.{f} is only available in a board's rules"),
                        )
                        .help("the board's accepts read the target column's row when its columns come from a query"),
                    );
                    None
                }
            },
        }
    }

    fn arg(&mut self, a: &Arg, msg: &str, p: &str, sc: &Scope<'a>, ctx: &Ctx) {
        let field = self.path(msg, &a.field).cloned();
        if field.is_none() {
            self.err(
                "E_UI_FIELD_UNKNOWN",
                p,
                format!("{msg} has no field {}", a.field),
            );
        }
        let got = self.value(&a.value, p, sc, ctx);
        if let (Some(f), Some(g)) = (&field, &got)
            && !compatible(&f.ty, g)
        {
            self.err(
                "E_UI_ARG_TYPE",
                p,
                format!("{msg}.{} is {}, the value is {g}", a.field, f.ty),
            );
        }
        if let (Some(f), Value::Lit(l)) = (&field, &a.value)
            && !lit_fits(&f.ty, f.repeated, l)
        {
            self.err(
                "E_UI_ARG_TYPE",
                p,
                format!("{msg}.{} is {}, the literal is {l}", a.field, f.ty),
            );
        }
    }

    fn text(&mut self, t: &Text, p: &str) {
        if let Text::Plain(s) = t
            && s.trim().is_empty()
        {
            self.err("E_UI_TEXT", p, "a text is not empty");
        }
    }

    fn endpoint(&mut self, name: &str, p: &str) -> Option<&'a Endpoint> {
        match self.d.endpoints.iter().find(|e| e.name == name) {
            None => {
                self.err(
                    "E_UI_ENDPOINT_UNKNOWN",
                    p,
                    format!("endpoint {name} is not declared"),
                );
                None
            }
            Some(e) if !e.ui => {
                self.errors.push(
                    Error::new("E_UI_ENDPOINT_NOT_UI", p, format!("endpoint {name} is not marked ui"))
                        .help("mark it .ui() so screens may call it; other endpoints stay out of a document's reach"),
                );
                None
            }
            Some(e) => Some(e),
        }
    }

    /// The message of a query's rows.
    fn rows_message(&mut self, query: &str, sc: &Scope<'a>, p: &str) -> Option<String> {
        let Some(q) = sc.queries.get(query) else {
            self.err(
                "E_UI_QUERY_UNKNOWN",
                format!("{p}.query"),
                format!("query {query} is not declared here"),
            );
            return None;
        };
        let Some(rows) = &q.rows else {
            self.err(
                "E_UI_ROWS",
                format!("{p}.query"),
                format!("query {query} has no rows"),
            );
            return None;
        };
        let e = self.d.endpoints.iter().find(|e| e.name == q.endpoint)?;
        let f = self.path(&e.output, rows)?;
        match FieldType::parse(&f.ty) {
            Some(FieldType::Message(m)) => Some(m),
            _ => None,
        }
    }

    /// A sortable column: `by` is a string field of the request of the table's query (the client passes `asc` or
    /// `desc` in it).
    fn sort_field(&mut self, query: &str, by: &str, p: &str, sc: &Scope<'a>) {
        let Some(e) = sc
            .queries
            .get(query)
            .and_then(|q| self.d.endpoints.iter().find(|e| e.name == q.endpoint))
        else {
            return;
        };
        match self.path(&e.input, by) {
            None => self.err(
                "E_UI_FIELD_UNKNOWN",
                p,
                format!("{} has no field {by}", e.input),
            ),
            Some(f) if f.ty != "string" || f.repeated => self.errors.push(
                Error::new(
                    "E_UI_ARG_TYPE",
                    p,
                    format!("{}.{by} is {}; a sort field is a string", e.input, f.ty),
                )
                .help("the client passes asc or desc in it"),
            ),
            Some(_) => {}
        }
    }

    fn row_field(&mut self, msg: &str, f: &str, p: &str) -> Option<&'a Field> {
        let r = self.path(msg, f);
        if r.is_none() {
            self.err("E_UI_FIELD_UNKNOWN", p, format!("{msg} has no field {f}"));
        }
        r
    }

    /// Whether request `req` has every field of `key` with the same type (the key is passed as the request).
    fn covers(&self, req: &str, key: &str) -> bool {
        let Some(k) = self.message(key) else {
            return false;
        };
        k.fields.iter().all(|f| {
            self.path(req, &f.name)
                .is_some_and(|r| r.ty == f.ty && r.repeated == f.repeated)
        })
    }

    fn message(&self, name: &str) -> Option<&'a crate::Message> {
        self.d.messages.iter().find(|m| m.name == name)
    }

    /// A field by path (`customer.name`) through nested messages.
    fn path(&self, msg: &str, path: &str) -> Option<&'a Field> {
        let mut m = self.message(msg)?;
        let mut parts = path.split('.').peekable();
        while let Some(part) = parts.next() {
            let f = m.fields.iter().find(|f| f.name == part)?;
            if parts.peek().is_none() {
                return Some(f);
            }
            match FieldType::parse(&f.ty)? {
                FieldType::Message(n) => m = self.message(&n)?,
                _ => return None,
            }
        }
        None
    }
}

/// The scope an action reference resolves in: the screen, overlay or menu path before `.layout`/`.header`/….
fn scope_path(p: &str) -> String {
    for cut in [".layout", ".header", ".buttons", ".items"] {
        if let Some(i) = p.find(cut) {
            // an overlay inside a screen: its own scope
            return p[..i].to_string();
        }
    }
    p.to_string()
}

fn merge(ctxs: &[Ctx]) -> Ctx {
    let mut out = Ctx::default();
    for c in ctxs {
        if out.row.is_none() {
            out.row = c.row.clone();
            out.joins = c.joins.clone();
        }
        if out.form.is_none() {
            out.form = c.form.clone();
            out.picks = c.picks.clone();
        }
        if out.moves.is_empty() {
            out.moves = c.moves.clone();
        }
        if out.column.is_none() {
            out.column = c.column.clone();
        }
    }
    out
}

/// A name of a `viz` option or of a key of its rows: letters, digits and `_` (an index in a path is a name too);
/// never a name a JavaScript object treats specially (the client writes the bound data under it).
/// `bar.bar, bar.column, …`
fn kind_list(kinds: &[(&str, &str)]) -> String {
    kinds
        .iter()
        .map(|(f, k)| format!("{f}.{k}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn option_name(s: &str) -> bool {
    (1..=63).contains(&s.len())
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !matches!(s, "__proto__" | "constructor" | "prototype")
}

fn snake(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=63).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// Whether a value of type `got` may fill a field of type `want` (numbers widen, refs are uuids).
fn compatible(want: &str, got: &str) -> bool {
    let norm = |t: &str| -> String {
        match t {
            "int32" | "int64" | "double" | "decimal" => "number".into(),
            t if t.starts_with("ref:") => "uuid".into(),
            t => t.to_string(),
        }
    };
    let (w, g) = (norm(want), norm(got));
    w == g
        || w == "string" && !matches!(g.as_str(), "bool" | "file") && !g.starts_with("message:")
        || w == "json"
}

/// A scalar as a link carries it (`30` and `"30"` are the same param value).
fn scalar_text(v: &serde_json::Value) -> String {
    match v {
        serde_json::Value::String(s) => s.clone(),
        v => v.to_string(),
    }
}

fn lit_fits(ty: &str, repeated: bool, v: &serde_json::Value) -> bool {
    use serde_json::Value as J;
    if repeated {
        return matches!(v, J::Array(_) | J::Null);
    }
    match (FieldType::parse(ty), v) {
        (_, J::Null) => true,
        (Some(FieldType::Scalar("bool")), J::Bool(_)) => true,
        (Some(FieldType::Scalar("bool")), _) => false,
        (Some(FieldType::Scalar("int32")), J::Number(n)) => n.is_i64() || n.is_u64(),
        (Some(FieldType::Scalar("int64")), J::Number(n)) => n.is_i64() || n.is_u64(),
        (Some(FieldType::Scalar("int64" | "decimal")), J::String(s)) => s.parse::<f64>().is_ok(),
        (Some(FieldType::Scalar("double" | "decimal")), J::Number(_)) => true,
        (Some(FieldType::Scalar("int32" | "int64" | "double" | "decimal")), _) => false,
        (
            Some(FieldType::Scalar("string" | "uuid" | "date" | "timestamp" | "bytes")),
            J::String(_),
        ) => true,
        (Some(FieldType::Scalar("string" | "uuid" | "date" | "timestamp" | "bytes")), _) => false,
        (Some(FieldType::Enum(_)), J::String(_)) => true,
        (Some(FieldType::Enum(_)), _) => false,
        (Some(FieldType::Ref { .. }), J::String(_)) => true,
        (Some(FieldType::Ref { .. }), _) => false,
        // a file the caller may read, by its id
        (Some(FieldType::Scalar("file")), J::Object(o)) => o.get("id").is_some_and(J::is_string),
        (Some(FieldType::Scalar("file")), _) => false,
        _ => true,
    }
}

/// Whether a literal holds an option text (`{"$text": …}`) anywhere.
fn holds_option_text(v: &serde_json::Value) -> bool {
    match v {
        serde_json::Value::Object(m) => {
            m.contains_key(OPTION_TEXT) || m.values().any(holds_option_text)
        }
        serde_json::Value::Array(a) => a.iter().any(holds_option_text),
        _ => false,
    }
}

/// Every text key used, with where.
fn collect_keys(ui: &Ui) -> Vec<(String, String)> {
    let mut out = vec![];
    let v = serde_json::to_value(ui).unwrap_or_default();
    fn walk(v: &serde_json::Value, path: String, viz: bool, out: &mut Vec<(String, String)>) {
        match v {
            serde_json::Value::Object(m) => {
                if m.len() <= 2
                    && let Some(serde_json::Value::String(k)) = m.get("key")
                    && m.keys().all(|x| x == "key" || x == "args")
                {
                    out.push((path.clone(), k.clone()));
                }
                for (k, x) in m {
                    // a viz's options and the key map of its rows are data of the plugin: only the option texts
                    // (`{"$text": …}`) in the options are texts
                    if viz
                        && k == "options"
                        && let serde_json::Value::Object(o) = x
                    {
                        for (p, t) in option_texts(o, &format!("{path}.{k}")) {
                            if let Ok(Text::Key { key, .. }) = t {
                                out.push((p, key));
                            }
                        }
                        continue;
                    }
                    if k == "texts" || viz && (k == "options" || k == "map") {
                        continue;
                    }
                    walk(x, format!("{path}.{k}"), viz || k == "viz", out);
                }
            }
            serde_json::Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    walk(x, format!("{path}[{i}]"), viz, out);
                }
            }
            _ => {}
        }
    }
    walk(&v, "ui".into(), false, &mut out);
    out
}

/// The keys of the catalog texts (`{key}`, `{key, args}`) anywhere in `v`, with their paths under `path`: a settings
/// form's labels, sections, help, placeholders and options.
pub fn text_keys(v: &serde_json::Value, path: &str) -> Vec<(String, String)> {
    fn walk(v: &serde_json::Value, path: String, out: &mut Vec<(String, String)>) {
        match v {
            serde_json::Value::Object(m) => {
                if let Some(serde_json::Value::String(k)) = m.get("key")
                    && m.keys().all(|x| x == "key" || x == "args")
                {
                    out.push((path.clone(), k.clone()));
                }
                for (k, x) in m {
                    walk(x, format!("{path}.{k}"), out);
                }
            }
            serde_json::Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    walk(x, format!("{path}[{i}]"), out);
                }
            }
            _ => {}
        }
    }
    let mut out = vec![];
    walk(v, path.into(), &mut out);
    out
}

/// A locale tag in its canonical form (`es-mx`, `es_MX` → `es-MX`, `zh-hant-tw` → `zh-Hant-TW`): a language of 2 or
/// 3 letters, then an optional script of 4 letters and an optional region of 2 letters or 3 digits. `None` when the
/// text is not such a tag (`spanish`, `en-US-x-foo`).
pub fn canonical_tag(tag: &str) -> Option<String> {
    let mut parts = tag.split(['-', '_']);
    let lang = parts.next()?;
    if !(2..=3).contains(&lang.len()) || !lang.chars().all(|c| c.is_ascii_alphabetic()) {
        return None;
    }
    let mut out = lang.to_ascii_lowercase();
    let mut script = false;
    let mut region = false;
    for p in parts {
        if !script && !region && p.len() == 4 && p.chars().all(|c| c.is_ascii_alphabetic()) {
            script = true;
            out.push('-');
            out.push_str(&p[..1].to_ascii_uppercase());
            out.push_str(&p[1..].to_ascii_lowercase());
        } else if !region
            && ((p.len() == 2 && p.chars().all(|c| c.is_ascii_alphabetic()))
                || (p.len() == 3 && p.chars().all(|c| c.is_ascii_digit())))
        {
            region = true;
            out.push('-');
            out.push_str(&p.to_ascii_uppercase());
        } else {
            return None;
        }
    }
    Some(out)
}

/// The problem of a text template, when it is outside the subset of ICU MessageFormat the client draws (the web
/// client reads the same grammar):
///
/// - `{name}`: the value (a number in the locale's format, anything else as written);
/// - `{name, number}`: the value as a number;
/// - `{name, plural, =0 {..} one {..} other {..}}`: `=N` or `zero`, `one`, `two`, `few`, `many`, `other`, with `#`
///   for the number;
/// - `{name, select, a {..} other {..}}`.
///
/// `other` is required, each option once; a `{` and a `}` pair up; apostrophes are plain text. A name is one or more
/// characters other than white space and `{ } , #`.
pub fn template_problem(template: &str) -> Option<String> {
    let mut r = Tpl {
        s: template.chars().collect(),
        i: 0,
    };
    let res = r.message(false).and_then(|()| {
        if r.i < r.s.len() {
            Err(format!("a \"}}\" at {} closes nothing", r.i + 1))
        } else {
            Ok(())
        }
    });
    res.err()
}

struct Tpl {
    s: Vec<char>,
    i: usize,
}

impl Tpl {
    fn name_ok(n: &str) -> bool {
        !n.is_empty()
            && n.chars()
                .all(|c| !c.is_whitespace() && !matches!(c, '{' | '}' | ',' | '#'))
    }

    fn message(&mut self, nested: bool) -> Result<(), String> {
        while self.i < self.s.len() {
            match self.s[self.i] {
                '}' if nested => return Ok(()),
                '}' => return Err(format!("a \"}}\" at {} closes nothing", self.i + 1)),
                '{' => self.arg()?,
                _ => self.i += 1,
            }
        }
        Ok(())
    }

    /// The text up to the first of `stops`; the end of the template is an unclosed `{` at `open`.
    fn until(&mut self, stops: &[char], open: usize) -> Result<String, String> {
        let from = self.i;
        while self.i < self.s.len() && !stops.contains(&self.s[self.i]) {
            self.i += 1;
        }
        if self.i >= self.s.len() {
            return Err(format!("the \"{{\" at {} is not closed", open + 1));
        }
        Ok(self.s[from..self.i].iter().collect())
    }

    fn arg(&mut self) -> Result<(), String> {
        let open = self.i;
        self.i += 1;
        let name = self.until(&[',', '}'], open)?.trim().to_string();
        if !Self::name_ok(&name) {
            return Err(if name.is_empty() {
                format!("an empty \"{{}}\" at {}", open + 1)
            } else {
                format!("\"{name}\" at {} is not an argument name", open + 1)
            });
        }
        if self.s[self.i] == '}' {
            self.i += 1;
            return Ok(());
        }
        self.i += 1;
        let kind = self.until(&[',', '}'], open)?.trim().to_string();
        if kind == "number" {
            if self.s[self.i] != '}' {
                return Err(format!("{{{name}, number}} at {} takes no style", open + 1));
            }
            self.i += 1;
            return Ok(());
        }
        if kind != "plural" && kind != "select" {
            return Err(format!(
                "{{{name}, {kind}}} at {} is not supported: use {{{name}}}, {{{name}, number}}, plural or select",
                open + 1
            ));
        }
        if self.s[self.i] != ',' {
            return Err(format!("{{{name}, {kind}}} at {} has no options", open + 1));
        }
        self.i += 1;
        let mut seen = HashSet::new();
        loop {
            while self.i < self.s.len() && self.s[self.i].is_whitespace() {
                self.i += 1;
            }
            if self.i >= self.s.len() {
                return Err(format!("the \"{{\" at {} is not closed", open + 1));
            }
            if self.s[self.i] == '}' {
                break;
            }
            let at = self.i;
            let sel = self.until(&['{', '}'], open)?.trim().to_string();
            if self.s[self.i] != '{' {
                return Err(format!("the option \"{sel}\" at {} has no {{…}}", at + 1));
            }
            let ok = if kind == "plural" {
                matches!(
                    sel.as_str(),
                    "zero" | "one" | "two" | "few" | "many" | "other"
                ) || sel.strip_prefix('=').is_some_and(exact_number)
            } else {
                Self::name_ok(&sel)
            };
            if !ok {
                return Err(if kind == "plural" {
                    format!(
                        "\"{sel}\" at {} is not a plural form (=N, zero, one, two, few, many, other)",
                        at + 1
                    )
                } else {
                    format!("\"{sel}\" at {} is not a select option", at + 1)
                });
            }
            if !seen.insert(sel.clone()) {
                return Err(format!("the option \"{sel}\" at {} is given twice", at + 1));
            }
            self.i += 1;
            self.message(true)?;
            if self.i >= self.s.len() {
                return Err(format!(
                    "the \"{{\" of option \"{sel}\" at {} is not closed",
                    at + 1
                ));
            }
            self.i += 1;
        }
        if !seen.contains("other") {
            return Err(format!(
                "{{{name}, {kind}}} at {} has no \"other\" option",
                open + 1
            ));
        }
        self.i += 1;
        Ok(())
    }
}

/// `1`, `-2`, `1.5`: the number of an exact plural option `=N`.
fn exact_number(n: &str) -> bool {
    let n = n.strip_prefix('-').unwrap_or(n);
    let (int, frac) = n.split_once('.').unwrap_or((n, "0"));
    !int.is_empty()
        && !frac.is_empty()
        && int.chars().all(|c| c.is_ascii_digit())
        && frac.chars().all(|c| c.is_ascii_digit())
}

/// The text catalogs checked as `celobus plugin check` and publishing check them (not when a published version is
/// loaded, so a version published before these rules keeps its screens):
///
/// - `E_I18N_LOCALE`: a locale that is not a canonical tag (`es-mx` → `es-MX`, `spanish`);
/// - `E_I18N_KEY_UNKNOWN`: a key of another locale that the `en` catalog doesn't have (a misspelled key);
/// - `E_UI_TEXT_TEMPLATE`: a template, of any locale, outside the subset the client draws ([`template_problem`]);
/// - `E_UI_TEXT_UNKNOWN`: a key the settings form uses that the `en` catalog doesn't have.
pub fn validate_texts(d: &Descriptor) -> Vec<Error> {
    let mut out = vec![];
    let empty = BTreeMap::new();
    let texts = d.ui.as_ref().map(|u| &u.texts).unwrap_or(&empty);
    let en = texts.get("en");
    for (loc, catalog) in texts {
        match canonical_tag(loc) {
            None => out.push(Error::new(
                "E_I18N_LOCALE",
                format!("ui.texts[{loc}]"),
                format!(
                    "{loc} is not a locale tag: name a catalog by its language (es) or language and region (es-MX)"
                ),
            )),
            Some(c) if c != *loc => out.push(Error::new(
                "E_I18N_LOCALE",
                format!("ui.texts[{loc}]"),
                format!("{loc} is not the canonical form of the tag: write {c}"),
            )),
            Some(_) => {}
        }
        for (key, template) in catalog {
            if loc != "en"
                && let Some(en) = en
                && !en.contains_key(key)
            {
                out.push(Error::new(
                    "E_I18N_KEY_UNKNOWN",
                    format!("ui.texts[{loc}][{key}]"),
                    format!("the {loc} catalog has key {key}, which the en catalog doesn't have (a misspelled key?)"),
                ));
            }
            if let Some(why) = template_problem(template) {
                out.push(Error::new(
                    "E_UI_TEXT_TEMPLATE",
                    format!("ui.texts[{loc}][{key}]"),
                    format!("the template {template:?} is not drawn: {why}"),
                ));
            }
        }
    }
    if let Some(s) = &d.settings
        && let Ok(form) = serde_json::to_value(&s.form)
    {
        for (path, key) in text_keys(&form, "settings.form") {
            if !en.is_some_and(|en| en.contains_key(&key)) {
                out.push(Error::new(
                    "E_UI_TEXT_UNKNOWN",
                    path,
                    format!("text key {key} is not in the en catalog"),
                ));
            }
        }
    }
    out
}
