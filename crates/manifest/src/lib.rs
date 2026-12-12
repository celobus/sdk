//! Plugin manifest: what a plugin declares about itself (roles, scopes, agents, dependencies, permissions,
//! method requirements). It is installed into a workspace with the plugin and checked by the platform
//! against the running plugin (`manifest.json` next to the plugin, `Register.manifest_digest`).
//!
//! JSON form (`manifest.json`):
//! ```json
//! { "roles": [{ "name": "manager", "title": "Manager", "description": "...", "default_for": "member" }],
//!   "scopes": [{ "name": "deals_read", "title": "Read deals", "sensitive": false }],
//!   "connections": [{ "name": "models", "kind": "llm", "title": "Models", "description": "..." },
//!                   { "name": "github", "kind": "api", "roles": ["manager", "workspace.admin"] }],
//!   "agents": [{ "name": "scorer", "roles": ["scorer"], "modes": ["service", "delegated"],
//!                "scopes": ["deals_read", "catalog:read"], "call_scopes": ["deals_read"],
//!                "connection": "models", "ssh_key": true, "admin": true, "callers": ["manager"] }],
//!   "depends": ["catalog"], "permissions": ["members.email"],
//!   "requires": [{ "method": "/crm.v1.Crm/ListDeals", "scope": "deals_read", "any_role": ["manager", "workspace.admin"] }] }
//! ```

use celobus_proto as pb;
use prost::Message;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    #[serde(default)]
    pub roles: Vec<Role>,
    #[serde(default)]
    pub scopes: Vec<Scope>,
    #[serde(default)]
    pub agents: Vec<Agent>,
    #[serde(default)]
    pub depends: Vec<String>,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub requires: Vec<Requirement>,
    /// The dependency endpoints the plugin calls (`/<dep>.v1.<Service>/<Method>`): an invoke of another endpoint
    /// of a dependency listed here is refused.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calls: Vec<String>,
    /// The connections the plugin declares: installing it creates them, not set up, in the
    /// workspace. Written only when declared, so a plugin without them keeps its manifest and its digest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub connections: Vec<Connection>,
    /// The `api` connections of its dependencies the plugin's code reads (`<dependency>.<name>`). Whoever installs
    /// the plugin sees them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub uses_connections: Vec<String>,
    /// The workspace operations the plugin's code does as its callers (`workspace_call`): names of the operations
    /// table (`invitations_create`, `groups_add_member`, …). Whoever installs the plugin sees them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspace_operations: Vec<String>,
    /// The agents of other plugins the plugin's code starts and writes to (the capability `agents:call`): `*` (any
    /// agent of any installed plugin) or `<plugin>.<name>`, each once, at most [`MAX_CALLS_AGENTS`]. A start of, or
    /// a message to, another plugin's agent that is not listed is refused (`capability_missing`); its own agents need
    /// no entry. Whoever installs the plugin sees them. Written only when declared, so a plugin without them keeps its
    /// manifest and its digest.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub calls_agents: Vec<String>,
}

/// The most entries of `calls_agents` (the agents a plugin's code starts and writes to, `agents:call`).
pub const MAX_CALLS_AGENTS: usize = 32;

/// An agent's name: snake_case, `[a-z][a-z0-9_]{0,62}`.
fn agent_name_ok(s: &str) -> bool {
    let b = s.as_bytes();
    (1..=63).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// What is wrong with entry `i` of the agents a plugin's code starts and writes to (`calls_agents`, the capability
/// `agents:call`), to follow the entry: `*` alone (every agent of every installed plugin), or `<plugin>.<name>` of an
/// agent of another plugin, each once. `own` is the plugin's own id when it is known: its own agents need no entry.
pub fn calls_agent_error(entries: &[String], i: usize, own: Option<&str>) -> Option<&'static str> {
    let s = entries[i].as_str();
    if entries[..i].iter().any(|x| x == s) {
        return Some("is listed twice");
    }
    if s == "*" {
        return (entries.len() > 1)
            .then_some("stands alone: \"*\" already names every agent of every installed plugin");
    }
    match s.split_once('.') {
        Some((plugin, "*")) if plugin_name_shape_ok(plugin) => Some(
            "names every agent of a plugin: name each agent (<plugin>.<agent>), or \"*\" for all",
        ),
        Some((plugin, name)) if plugin_name_ok(plugin) && agent_name_ok(name) => {
            if own == Some(plugin) {
                Some("is an agent of this plugin: its own agents need no entry")
            } else {
                None
            }
        }
        _ => Some("is not \"*\" or <plugin>.<agent>"),
    }
}

/// The modes an agent's runs may act in (`Agent::modes`): `service` (as the agent's own account, with its roles) and
/// `delegated` (for the person who wrote each turn, with all their roles). The agent's scopes narrow both.
pub const AGENT_MODES: &[&str] = &["service", "delegated"];

/// The most scopes an agent declares (`Agent::scopes`).
pub const MAX_AGENT_SCOPES: usize = 32;

impl Agent {
    /// The modes it declares (none declared: service only).
    pub fn declared_modes(&self) -> Vec<&str> {
        if self.modes.is_empty() {
            vec!["service"]
        } else {
            self.modes.iter().map(String::as_str).collect()
        }
    }

    /// It declares delegated mode: its account calls only from its own live runs, and never `/sys` directly.
    pub fn delegated_mode(&self) -> bool {
        self.modes.iter().any(|m| m == "delegated")
    }

    /// The full names of its scopes (see [`resolve_scope`]); empty when it declares none.
    pub fn resolved_scopes(&self, plugin: &str) -> Vec<String> {
        resolve_scopes(plugin, &self.scopes)
    }

    /// The full names of its call scopes (see [`resolve_scope`]).
    pub fn resolved_call_scopes(&self, plugin: &str) -> Vec<String> {
        resolve_scopes(plugin, &self.call_scopes)
    }
}

/// A scope reference's full name: a scope of the plugin by its bare name (`read`) as `<plugin>:<scope>`
/// (`deals:read`), a dependency's (`crm:read`) as it is.
pub fn resolve_scope(plugin: &str, scope: &str) -> String {
    if scope.contains(':') {
        scope.to_string()
    } else {
        format!("{plugin}:{scope}")
    }
}

/// The full names of a scope list (see [`resolve_scope`]).
pub fn resolve_scopes(plugin: &str, scopes: &[String]) -> Vec<String> {
    scopes.iter().map(|s| resolve_scope(plugin, s)).collect()
}

/// What is wrong with entry `i` of an agent's `scopes`, to follow its name: a scope the plugin declares (`own`) by
/// its bare name, or `<dependency>:<scope>` of a declared dependency (`dependency`), each once. Whether the
/// dependency declares the scope is checked against its contract where it is known.
pub fn agent_scope_error(
    scopes: &[String],
    i: usize,
    own: impl Fn(&str) -> bool,
    dependency: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    let s = scopes[i].as_str();
    if scopes[..i].iter().any(|x| x == s) {
        return Some("is listed twice");
    }
    match s.split_once(':') {
        Some((plugin, name)) if !plugin_name_shape_ok(plugin) || !name_ok(name) => {
            Some("is not <dependency>:<scope>")
        }
        Some((_, "use")) | None if s == "use" || s.ends_with(":use") => {
            Some("is not a scope: the agent reaches its plugin and its dependencies without it")
        }
        Some((plugin, _)) if !dependency(plugin) => {
            Some("names a plugin that is not a declared dependency")
        }
        Some(_) => None,
        None if !own(s) => Some("is not a scope of this plugin"),
        None => None,
    }
}

/// What is wrong with entry `i` of an agent's `call_scopes`, to follow its name: a scope the plugin declares
/// (`own`) by its bare name, each once.
pub fn call_scope_error(
    scopes: &[String],
    i: usize,
    own: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    let s = scopes[i].as_str();
    if scopes[..i].iter().any(|x| x == s) {
        Some("is listed twice")
    } else if s.contains(':') {
        Some(
            "is not a scope of this plugin: a caller carries the agent's own plugin's scopes, by their bare names",
        )
    } else if !own(s) {
        Some("is not a scope of this plugin")
    } else {
        None
    }
}

/// The kinds of a connection: a language model provider for agents, speech recognition for dictation, a basemap
/// provider for the plugin's maps, an outside API the plugin's code and its agents call.
pub const CONNECTION_KINDS: &[&str] = &["llm", "stt", "maps", "api"];

/// The OAuth 2.0 grants a connection signs in with.
pub const OAUTH_GRANTS: &[&str] = &["authorization_code", "device_code", "client_credentials"];

/// A connection a plugin declares; an owner or admin of the workspace fills it in.
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Connection {
    /// snake_case, at most 32 characters, unique in the plugin
    pub name: String,
    /// one of [`CONNECTION_KINDS`]
    pub kind: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// `api`: the outside API's URL, when the plugin knows it (an owner or admin may change it)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub base_url: String,
    /// `api`: OAuth 2.0 as the plugin expects it, defaults an owner or admin may change
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub oauth: Option<OAuth>,
    /// `api` (required, non-empty): the roles that may read its credentials, role references (see
    /// [`role_ref_error`]); refused on the other kinds. Only a new version changes them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<String>,
}

/// The base roles a role list may name besides the plugin's own roles.
pub const BASE_ROLES: &[&str] = &["workspace.owner", "workspace.admin", "workspace.member"];

/// The most entries of a role list (a connection's `roles`, an agent's `callers`, a job's `roles`).
pub const MAX_ROLE_REFS: usize = 32;

/// A role reference's full name: a base role (`workspace.admin`) as it is, a role of the plugin by its bare name
/// (`release`) as `<plugin>.<role>` (`deploy.release`).
pub fn resolve_role(plugin: &str, role: &str) -> String {
    if role.contains('.') {
        role.to_string()
    } else {
        format!("{plugin}.{role}")
    }
}

/// The full names of a role list (see [`resolve_role`]).
pub fn resolve_roles(plugin: &str, roles: &[String]) -> Vec<String> {
    roles.iter().map(|r| resolve_role(plugin, r)).collect()
}

/// What is wrong with entry `i` of a role list, to follow its name: a role reference is a role the plugin declares
/// (`declared`) by its bare name, or one of [`BASE_ROLES`], each once.
pub fn role_ref_error(
    roles: &[String],
    i: usize,
    declared: impl Fn(&str) -> bool,
) -> Option<&'static str> {
    let r = roles[i].as_str();
    if roles[..i].iter().any(|x| x == r) {
        Some("is listed twice")
    } else if r.contains('.') {
        (!BASE_ROLES.contains(&r)).then_some(
            "is not a role of this plugin or workspace.owner, workspace.admin, workspace.member",
        )
    } else if !declared(r) {
        Some("is not declared by this plugin")
    } else {
        None
    }
}

/// What is wrong with a role list (the first problem): at most [`MAX_ROLE_REFS`] entries, each a role reference
/// (see [`role_ref_error`]).
pub fn role_refs_check(roles: &[String], declared: impl Fn(&str) -> bool) -> Result<(), String> {
    if roles.len() > MAX_ROLE_REFS {
        return Err(format!("at most {MAX_ROLE_REFS} roles"));
    }
    for (i, r) in roles.iter().enumerate() {
        if let Some(why) = role_ref_error(roles, i, &declared) {
            return Err(format!("role {r:?} {why}"));
        }
    }
    Ok(())
}

/// The OAuth 2.0 a connection's calls need, as its plugin declares it: the grant, the scopes and the audience of its
/// tokens. Where the provider is and the client are always the workspace's own (an owner or admin sets them up).
#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct OAuth {
    /// one of [`OAUTH_GRANTS`]
    pub grant: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub audience: String,
}

/// A discovery document's URL: http(s), a query allowed (Azure AD B2C's `?p=<policy>`), no fragment.
pub fn discovery_url_ok(s: &str) -> bool {
    match s.split_once('?') {
        Some((base, query)) => {
            http_url_ok(base)
                && query.len() <= 512
                && !query.contains(['#', ' ', '@'])
                && query.bytes().all(|b| (0x21..0x7f).contains(&b))
        }
        None => http_url_ok(s),
    }
}

/// An http(s) URL without a query or fragment, as a declaration gives one.
pub fn http_url_ok(s: &str) -> bool {
    let rest = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"));
    rest.is_some_and(|r| {
        !r.is_empty()
            && !r.starts_with('/')
            && s.len() <= 512
            && !s.contains(['?', '#', ' ', '@'])
            && s.bytes().all(|b| (0x21..0x7f).contains(&b))
    })
}

/// An OAuth scope: printable ASCII without spaces or quotes, at most 256 characters.
pub fn oauth_scope_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 256
        && s.bytes()
            .all(|b| (0x21..0x7f).contains(&b) && b != b'"' && b != b'\\')
}

/// What is wrong with a declaration's OAuth, to follow `oauth:`.
pub fn oauth_check(o: &OAuth) -> Result<(), String> {
    if !OAUTH_GRANTS.contains(&o.grant.as_str()) {
        return Err(format!(
            "the grant is {}, not {:?}",
            OAUTH_GRANTS.join(", "),
            o.grant
        ));
    }
    if o.scopes.len() > 32 {
        return Err("at most 32 scopes".into());
    }
    for (i, sc) in o.scopes.iter().enumerate() {
        if !oauth_scope_ok(sc) {
            return Err(format!("{sc:?} is not a scope"));
        }
        if o.scopes[..i].contains(sc) {
            return Err(format!("scope {sc} is listed twice"));
        }
    }
    if o.audience.len() > 512 || o.audience.contains(char::is_whitespace) {
        return Err("the audience is at most 512 characters without spaces".into());
    }
    Ok(())
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Role {
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// none | member | admin
    #[serde(default)]
    pub default_for: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Scope {
    pub name: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// The scope reaches sensitive data or acts on someone's behalf: install screens call it out. Not part of
    /// the protobuf form, so it never changes the digest.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sensitive: bool,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Agent {
    pub name: String,
    #[serde(default)]
    pub roles: Vec<String>,
    /// The workspace permissions the agent asks for (`members.write`, `plugins.install`, …): with one, it does the
    /// workspace operations that take it as a workspace admin would. Whoever installs the plugin sees them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub workspace: Vec<String>,
    /// The `llm` connection its runs use: `<name>` of a connection of this plugin, or `<dependency>.<name>`.
    /// Empty: none. Whoever installs the plugin sees it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub connection: String,
    /// The agent has an SSH key of its own, given to its runs. Whoever installs the plugin sees it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ssh_key: bool,
    /// The agent's service account asks for base role admin instead of member: only an owner installs or
    /// upgrades to a version that asks for it, and whoever installs the plugin sees it. Written only when declared.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub admin: bool,
    /// Who may start the agent and write to its runs, on every path (the web client, the CLI, plugin code, A2A,
    /// another agent): role references (see [`role_ref_error`]). Empty: nobody (the plugin's own code with no
    /// caller may still start it). Whoever installs the plugin sees them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub callers: Vec<String>,
    /// How its runs may act ([`AGENT_MODES`]): `service` (as the agent's own account, with its `roles`),
    /// `delegated` (for the person who wrote each turn, with all their roles). Empty: service only. Whoever
    /// installs the plugin sees them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub modes: Vec<String>,
    /// The scopes that narrow what its runs may do, in both modes: the plugin's own by their bare names (`read`), a
    /// dependency's as `<dependency>:<scope>` (`crm:read`); a run holds only those its caller holds too. Empty: no
    /// narrowing (service mode only; delegated mode needs them). At most [`MAX_AGENT_SCOPES`]. Whoever installs
    /// the plugin sees them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scopes: Vec<String>,
    /// The plugin's own scopes, by their bare names, a caller must carry to start the agent or write to its runs.
    /// Empty: none. Whoever installs the plugin sees them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub call_scopes: Vec<String>,
}

#[derive(Serialize, Deserialize, Default, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Requirement {
    pub method: String,
    #[serde(default)]
    pub scope: String,
    #[serde(default)]
    pub any_role: Vec<String>,
}

/// Names a plugin may never take: the platform's own scope areas (`core:write`, `system:admin`, ...), other
/// reserved ids and the platform's own words (`api`, `app`, `sdk`, ...). Plugin scopes under them are
/// refused, so a plugin scope can never stand in for a platform scope.
pub const RESERVED_PLUGIN_NAMES: &[&str] = &[
    "core",
    "system",
    "workspace",
    "mcp",
    "lake",
    "olap",
    "dev",
    "registry",
    "realtime",
    "graphql",
    "platform",
    "admin",
    "push",
    "celobus",
    "ui",
    "placement",
    "organization",
    "id",
    "plugin",
    "sys",
    "api",
    "app",
    "auth",
    "sdk",
    "cell",
    "public",
    "internal",
];

/// Every plugin name starting with one of these is reserved too (`pg`: the database's own namespace).
pub const RESERVED_PLUGIN_PREFIXES: &[&str] = &["pg"];

/// A role or scope name: `[a-z][a-z0-9_-]{0,62}`, the grammar of the part after `<plugin>:`.
fn name_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 63
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'_' | b'-'))
}

/// A connection name: snake_case, `[a-z][a-z0-9_]{0,31}`.
pub fn connection_name_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty()
        && b.len() <= 32
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// The shape of a workspace permission: `<area>.<verb>`, lowercase words (`service_accounts.write`). Which ones
/// exist is the platform's list, checked where a manifest is installed.
pub fn workspace_permission_ok(s: &str) -> bool {
    let word = |w: &str| {
        !w.is_empty()
            && w.len() <= 32
            && w.starts_with(|c: char| c.is_ascii_lowercase())
            && w.chars().all(|c| c.is_ascii_lowercase() || c == '_')
    };
    matches!(s.split_once('.'), Some((area, verb)) if word(area) && word(verb))
}

/// The plugin-name grammar alone: `[a-z][a-z0-9]{1,15}`.
pub fn plugin_name_shape_ok(s: &str) -> bool {
    let b = s.as_bytes();
    (2..=16).contains(&b.len())
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit())
}

/// A reserved plugin name: one of [`RESERVED_PLUGIN_NAMES`] or starting with a [`RESERVED_PLUGIN_PREFIXES`] entry.
pub fn plugin_name_reserved(s: &str) -> bool {
    RESERVED_PLUGIN_NAMES.contains(&s) || RESERVED_PLUGIN_PREFIXES.iter().any(|p| s.starts_with(p))
}

/// A plugin name: `[a-z][a-z0-9]{1,15}` and not reserved, so `<plugin>:<scope>` is a valid
/// plugin scope.
pub fn plugin_name_ok(s: &str) -> bool {
    plugin_name_shape_ok(s) && !plugin_name_reserved(s)
}

impl Manifest {
    pub fn from_json(bytes: &[u8]) -> Result<Self, String> {
        let m: Manifest =
            serde_json::from_slice(bytes).map_err(|e| format!("invalid manifest: {e}"))?;
        m.validate()?;
        Ok(m)
    }

    pub fn validate(&self) -> Result<(), String> {
        for r in &self.roles {
            if !name_ok(&r.name) {
                return Err(format!("invalid role name {:?}", r.name));
            }
            if !matches!(
                r.default_for.as_deref(),
                None | Some("none" | "member" | "admin")
            ) {
                return Err(format!(
                    "role {}: default_for must be none, member or admin",
                    r.name
                ));
            }
        }
        for s in &self.scopes {
            if !name_ok(&s.name) {
                return Err(format!("invalid scope name {:?}", s.name));
            }
            if s.name == "use" {
                return Err("scope \"use\" is implicit: every plugin has <plugin>:use".into());
            }
        }
        for d in &self.depends {
            if !plugin_name_ok(d) {
                return Err(format!("invalid dependency name {d:?}"));
            }
        }
        for (i, c) in self.connections.iter().enumerate() {
            if !connection_name_ok(&c.name) {
                return Err(format!("invalid connection name {:?}", c.name));
            }
            if !CONNECTION_KINDS.contains(&c.kind.as_str()) {
                return Err(format!(
                    "connection {}: kind must be llm, stt, maps or api, not {:?}",
                    c.name, c.kind
                ));
            }
            if !c.base_url.is_empty() && (c.kind != "api" || !http_url_ok(&c.base_url)) {
                return Err(format!(
                    "connection {}: base_url is an http(s) URL without a query, of an api connection",
                    c.name
                ));
            }
            if let Some(o) = &c.oauth {
                if c.kind != "api" {
                    return Err(format!(
                        "connection {}: only an api connection declares oauth",
                        c.name
                    ));
                }
                oauth_check(o).map_err(|why| format!("connection {}: oauth: {why}", c.name))?;
            }
            if c.kind == "api" && c.roles.is_empty() {
                return Err(format!(
                    "connection {}: an api connection names the roles that may use it",
                    c.name
                ));
            }
            if c.kind != "api" && !c.roles.is_empty() {
                return Err(format!(
                    "connection {}: only an api connection takes roles",
                    c.name
                ));
            }
            self.role_refs_check(&c.roles)
                .map_err(|why| format!("connection {}: {why}", c.name))?;
            if self.connections[..i].iter().any(|x| x.name == c.name) {
                return Err(format!("connection {} is declared twice", c.name));
            }
            if c.title.chars().count() > 80 || c.description.chars().count() > 500 {
                return Err(format!(
                    "connection {}: a title is at most 80 characters, a description 500",
                    c.name
                ));
            }
        }
        for a in &self.agents {
            if !name_ok(&a.name) {
                return Err(format!("invalid agent name {:?}", a.name));
            }
            for r in &a.roles {
                // agents get only the plugin's own roles (never workspace.* or another plugin's)
                if !self.roles.iter().any(|d| &d.name == r) {
                    return Err(format!(
                        "agent {}: role {r:?} is not declared by this plugin",
                        a.name
                    ));
                }
            }
            for (i, p) in a.workspace.iter().enumerate() {
                if !workspace_permission_ok(p) {
                    return Err(format!(
                        "agent {}: invalid workspace permission {p:?} (<area>.<verb>)",
                        a.name
                    ));
                }
                if a.workspace[..i].contains(p) {
                    return Err(format!(
                        "agent {}: workspace permission {p:?} is listed twice",
                        a.name
                    ));
                }
            }
            for (i, m) in a.modes.iter().enumerate() {
                if !AGENT_MODES.contains(&m.as_str()) {
                    return Err(format!(
                        "agent {}: mode {m:?} is not service or delegated",
                        a.name
                    ));
                }
                if a.modes[..i].contains(m) {
                    return Err(format!("agent {}: mode {m:?} is listed twice", a.name));
                }
            }
            self.agent_scopes_check(a)
                .map_err(|why| format!("agent {}: scopes: {why}", a.name))?;
            for (i, s) in a.call_scopes.iter().enumerate() {
                if let Some(why) = call_scope_error(&a.call_scopes, i, |x| self.declares_scope(x)) {
                    return Err(format!("agent {}: call_scopes: {s:?} {why}", a.name));
                }
            }
            if !a.connection.is_empty()
                && let Err(why) = self.agent_connection_ok(&a.connection)
            {
                return Err(format!(
                    "agent {}: connection {:?} {why}",
                    a.name, a.connection
                ));
            }
            self.role_refs_check(&a.callers)
                .map_err(|why| format!("agent {}: callers: {why}", a.name))?;
        }
        for (i, u) in self.uses_connections.iter().enumerate() {
            if let Err(why) = self.api_connection_ok(u, false) {
                return Err(format!("uses_connections {u:?} {why}"));
            }
            if self.uses_connections[..i].contains(u) {
                return Err(format!("uses_connections {u:?} is listed twice"));
            }
        }
        if self.calls_agents.len() > MAX_CALLS_AGENTS {
            return Err(format!(
                "calls_agents lists {} agents; at most {MAX_CALLS_AGENTS}",
                self.calls_agents.len()
            ));
        }
        for (i, a) in self.calls_agents.iter().enumerate() {
            if let Some(why) = calls_agent_error(&self.calls_agents, i, None) {
                return Err(format!("calls_agents {a:?} {why}"));
            }
        }
        for q in &self.requires {
            if !q.method.starts_with('/') {
                return Err(format!(
                    "requirement method {:?} must look like /pkg.Service/Method",
                    q.method
                ));
            }
            if !q.scope.is_empty() && !self.scopes.iter().any(|s| s.name == q.scope) {
                return Err(format!(
                    "requirement {}: scope {:?} is not declared",
                    q.method, q.scope
                ));
            }
        }
        for c in &self.calls {
            let target = call_target(c);
            if target.is_none_or(|t| !self.depends.iter().any(|d| d == t)) {
                return Err(format!(
                    "call {c:?} must be /<dependency>.v1.<Service>/<Method> of a declared dependency"
                ));
            }
        }
        Ok(())
    }

    /// The manifest declares this scope (bare name).
    pub fn declares_scope(&self, scope: &str) -> bool {
        self.scopes.iter().any(|s| s.name == scope)
    }

    /// What is wrong with an agent's `scopes` (the first problem): at most [`MAX_AGENT_SCOPES`], each a scope
    /// reference (see [`agent_scope_error`]), and declared when the agent declares delegated mode.
    pub fn agent_scopes_check(&self, a: &Agent) -> Result<(), String> {
        if a.scopes.len() > MAX_AGENT_SCOPES {
            return Err(format!("at most {MAX_AGENT_SCOPES} scopes"));
        }
        for (i, s) in a.scopes.iter().enumerate() {
            if let Some(why) = agent_scope_error(
                &a.scopes,
                i,
                |x| self.declares_scope(x),
                |p| self.depends.iter().any(|d| d == p),
            ) {
                return Err(format!("{s:?} {why}"));
            }
        }
        if a.delegated_mode() && a.scopes.is_empty() {
            return Err(
                "an agent that acts in delegated mode declares the scopes it may use".into(),
            );
        }
        Ok(())
    }

    /// An agent's connection: `<name>` of an `llm` connection of this plugin, or `<dependency>.<name>` of a declared
    /// dependency (whether that plugin declares it is checked where the manifest is installed). The error is what
    /// is wrong with it, to follow its name.
    pub fn agent_connection_ok(&self, connection: &str) -> Result<(), &'static str> {
        match connection.split_once('.') {
            None => match self.connections.iter().find(|c| c.name == connection) {
                None => Err("is not a connection of this plugin"),
                Some(c) if c.kind != "llm" => Err("is not an llm connection"),
                Some(_) => Ok(()),
            },
            Some((plugin, name)) if !connection_name_ok(name) || !plugin_name_shape_ok(plugin) => {
                Err("is not <dependency>.<connection>")
            }
            Some((plugin, _)) if !self.depends.iter().any(|d| d == plugin) => {
                Err("names a plugin that is not a declared dependency")
            }
            Some(_) => Ok(()),
        }
    }

    /// A role list of this manifest (see [`role_refs_check`]).
    pub fn role_refs_check(&self, roles: &[String]) -> Result<(), String> {
        role_refs_check(roles, |r| self.roles.iter().any(|d| d.name == r))
    }

    /// The `api` connections an agent of this plugin reaches (each still checked against the connection's roles):
    /// its own `api` connections by their names, and the dependencies' it lists in `uses_connections`.
    pub fn agent_api_connections(&self) -> Vec<String> {
        self.connections
            .iter()
            .filter(|c| c.kind == "api")
            .map(|c| c.name.clone())
            .chain(self.uses_connections.iter().cloned())
            .collect()
    }

    /// An `api` connection an agent's MCP server names (`own`: `<name>` of this plugin's, or `<dependency>.<name>`)
    /// or the plugin's code reads of a dependency (`<dependency>.<name>` only). Whether the dependency declares it is checked where
    /// the manifest is installed. The error is what is wrong with it, to follow its name.
    pub fn api_connection_ok(&self, connection: &str, own: bool) -> Result<(), &'static str> {
        match connection.split_once('.') {
            None if !own => {
                Err("is not <dependency>.<connection>: the plugin reads its own without an entry")
            }
            None => match self.connections.iter().find(|c| c.name == connection) {
                None => Err("is not a connection of this plugin"),
                Some(c) if c.kind != "api" => Err("is not an api connection"),
                Some(_) => Ok(()),
            },
            Some((plugin, name)) if !connection_name_ok(name) || !plugin_name_shape_ok(plugin) => {
                Err("is not <dependency>.<connection>")
            }
            Some((plugin, _)) if !self.depends.iter().any(|d| d == plugin) => {
                Err("names a plugin that is not a declared dependency")
            }
            Some(_) => Ok(()),
        }
    }

    pub fn to_pb(&self) -> pb::PluginManifest {
        pb::PluginManifest {
            roles: self
                .roles
                .iter()
                .map(|r| pb::RoleDecl {
                    name: r.name.clone(),
                    title: r.title.clone(),
                    description: r.description.clone(),
                    default_for: match r.default_for.as_deref() {
                        Some("member") => pb::role_decl::Default::Member as i32,
                        Some("admin") => pb::role_decl::Default::Admin as i32,
                        _ => pb::role_decl::Default::None as i32,
                    },
                })
                .collect(),
            scopes: self
                .scopes
                .iter()
                .map(|s| pb::ScopeDecl {
                    name: s.name.clone(),
                    title: s.title.clone(),
                    description: s.description.clone(),
                })
                .collect(),
            agents: self
                .agents
                .iter()
                .map(|a| pb::AgentDecl {
                    name: a.name.clone(),
                    roles: a.roles.clone(),
                    workspace: a.workspace.clone(),
                    connection: a.connection.clone(),
                    ssh_key: a.ssh_key,
                    admin: a.admin,
                    callers: a.callers.clone(),
                    modes: a
                        .modes
                        .iter()
                        .map(|m| match m.as_str() {
                            "service" => pb::AgentMode::Service as i32,
                            "delegated" => pb::AgentMode::Delegated as i32,
                            _ => pb::AgentMode::Unspecified as i32,
                        })
                        .collect(),
                    scopes: a.scopes.clone(),
                    call_scopes: a.call_scopes.clone(),
                })
                .collect(),
            depends: self.depends.clone(),
            permissions: self.permissions.clone(),
            requires: self
                .requires
                .iter()
                .map(|q| pb::MethodRequirement {
                    method: q.method.clone(),
                    scope: q.scope.clone(),
                    any_role: q.any_role.clone(),
                })
                .collect(),
            calls: self.calls.clone(),
            connections: self
                .connections
                .iter()
                .map(|c| pb::ConnectionDecl {
                    name: c.name.clone(),
                    kind: c.kind.clone(),
                    title: c.title.clone(),
                    description: c.description.clone(),
                    base_url: c.base_url.clone(),
                    oauth: c.oauth.as_ref().map(|o| pb::OAuthDecl {
                        grant: o.grant.clone(),
                        scopes: o.scopes.clone(),
                        audience: o.audience.clone(),
                    }),
                    roles: c.roles.clone(),
                })
                .collect(),
            uses_connections: self.uses_connections.clone(),
            workspace_operations: self.workspace_operations.clone(),
            calls_agents: self.calls_agents.clone(),
        }
    }

    /// sha256 of the protobuf encoding (fields in declaration order, no maps: deterministic).
    pub fn digest(&self) -> String {
        digest_pb(&self.to_pb())
    }
}

/// The plugin a call names: `/catalog.v1.Catalog/GetProduct` → `catalog`.
pub fn call_target(method: &str) -> Option<&str> {
    let rest = method.strip_prefix('/')?;
    let (pkg, _) = rest.split_once('/')?;
    pkg.split('.').next().filter(|p| !p.is_empty())
}

pub fn digest_pb(m: &pb::PluginManifest) -> String {
    hex::encode(Sha256::digest(m.encode_to_vec()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_idp_grammar() {
        assert!(plugin_name_ok("crm"));
        assert!(plugin_name_ok("catalog2"));
        assert!(!plugin_name_ok("c"));
        assert!(!plugin_name_ok("core"));
        assert!(!plugin_name_ok("my-crm"));
        assert!(!plugin_name_ok("averyveryverylongname"));
        for reserved in [
            "api", "app", "auth", "sdk", "cell", "public", "internal", "pg", "pgcrypto",
        ] {
            assert!(!plugin_name_ok(reserved), "{reserved}");
        }
        for name in [
            "catalog",
            "customers",
            "orders",
            "billing",
            "storefront",
            "crm",
            "page",
        ] {
            assert!(plugin_name_ok(name), "{name}");
        }
        assert!(Manifest::from_json(br#"{"scopes":[{"name":"deals.read"}]}"#).is_err());
        assert!(Manifest::from_json(br#"{"scopes":[{"name":"use"}]}"#).is_err());
        assert!(Manifest::from_json(br#"{"depends":["core"]}"#).is_err());
    }

    #[test]
    fn a_declaration_names_what_its_calls_need_never_the_provider() {
        let m = Manifest::from_json(
            br#"{"connections":[{"name":"idp","kind":"api","oauth":{"grant":"device_code",
            "scopes":["openid","repo"],"audience":"api://crm"},"roles":["workspace.member"]}]}"#,
        )
        .unwrap();
        let o = m.to_pb().connections[0].oauth.clone().unwrap();
        assert_eq!(
            (o.grant.as_str(), o.scopes.len(), o.audience.as_str()),
            ("device_code", 2, "api://crm")
        );
        // where the provider is, is the workspace's
        for field in [
            "issuer",
            "discovery_url",
            "token_endpoint",
            "authorization_endpoint",
        ] {
            let json = format!(
                r#"{{"connections":[{{"name":"idp","kind":"api","oauth":{{"grant":"device_code","{field}":"https://id.example.com"}}}}]}}"#
            );
            assert!(Manifest::from_json(json.as_bytes()).is_err(), "{field}");
        }
        assert!(discovery_url_ok(
            "https://acme.b2clogin.com/acme/v2.0/.well-known/openid-configuration?p=B2C_1_signin"
        ));
        assert!(!discovery_url_ok("https://id.example.com/x#frag"));
    }

    #[test]
    fn parse_and_digest() {
        let m = Manifest::from_json(br#"{"roles":[{"name":"manager","default_for":"admin"}],
            "scopes":[{"name":"deals_read"}],
            "requires":[{"method":"/crm.v1.Crm/ListDeals","scope":"deals_read","any_role":["manager"]}]}"#)
        .unwrap();
        assert_eq!(m.digest(), m.clone().digest());
        assert_eq!(
            m.to_pb().roles[0].default_for,
            pb::role_decl::Default::Admin as i32
        );
    }

    #[test]
    fn sensitive_is_optional_and_outside_the_digest() {
        let plain = Manifest::from_json(br#"{"scopes":[{"name":"deals_read"}]}"#).unwrap();
        let marked =
            Manifest::from_json(br#"{"scopes":[{"name":"deals_read","sensitive":true}]}"#).unwrap();
        assert!(marked.scopes[0].sensitive && !plain.scopes[0].sensitive);
        assert_eq!(plain.digest(), marked.digest());
        // an unmarked scope serializes without the field
        assert!(!serde_json::to_string(&plain).unwrap().contains("sensitive"));
    }

    #[test]
    fn agents_ask_for_well_formed_workspace_permissions_once() {
        let m = Manifest::from_json(
            br#"{"agents":[{"name":"a","workspace":["plugins.install","service_accounts.write"]}]}"#,
        )
        .unwrap();
        assert_eq!(
            m.agents[0].workspace,
            ["plugins.install", "service_accounts.write"]
        );
        assert_eq!(m.to_pb().agents[0].workspace, m.agents[0].workspace);
        // an agent without permissions keeps the manifest, and so its digest, as it was
        let bare = Manifest::from_json(br#"{"agents":[{"name":"a"}]}"#).unwrap();
        assert_eq!(
            serde_json::to_string(&bare.agents[0]).unwrap(),
            r#"{"name":"a","roles":[]}"#
        );
        for bad in [
            "admin",
            "Members.write",
            "members.",
            "members.write.all",
            "*.*",
        ] {
            let json = format!(r#"{{"agents":[{{"name":"a","workspace":["{bad}"]}}]}}"#);
            assert!(Manifest::from_json(json.as_bytes()).is_err(), "{bad}");
        }
        let twice = br#"{"agents":[{"name":"a","workspace":["audit.read","audit.read"]}]}"#;
        assert!(Manifest::from_json(twice).unwrap_err().contains("twice"));
    }

    #[test]
    fn agents_declare_modes_scopes_and_call_scopes_in_the_digest() {
        let m = Manifest::from_json(
            br#"{"depends":["crm"],"scopes":[{"name":"read"},{"name":"write"},{"name":"propose"}],
                "agents":[{"name":"a","modes":["service","delegated"],"scopes":["read","propose","crm:read"],
                           "call_scopes":["propose"]}]}"#,
        )
        .unwrap();
        let a = &m.agents[0];
        assert_eq!(a.declared_modes(), ["service", "delegated"]);
        assert!(a.delegated_mode());
        assert_eq!(
            a.resolved_scopes("deals"),
            ["deals:read", "deals:propose", "crm:read"]
        );
        assert_eq!(a.resolved_call_scopes("deals"), ["deals:propose"]);
        let pb = m.to_pb();
        assert_eq!(
            pb.agents[0].modes,
            [
                pb::AgentMode::Service as i32,
                pb::AgentMode::Delegated as i32
            ]
        );
        assert_eq!(pb.agents[0].scopes, a.scopes);
        assert_eq!(pb.agents[0].call_scopes, a.call_scopes);
        assert_eq!(
            serde_json::to_string(a).unwrap(),
            r#"{"name":"a","roles":[],"modes":["service","delegated"],"scopes":["read","propose","crm:read"],"call_scopes":["propose"]}"#
        );
        // none declared: service mode only, and the manifest (so its digest) as it was
        let bare = Manifest::from_json(br#"{"agents":[{"name":"a"}]}"#).unwrap();
        assert_eq!(bare.agents[0].declared_modes(), ["service"]);
        assert!(!bare.agents[0].delegated_mode());
        let empty = Manifest::from_json(
            br#"{"agents":[{"name":"a","modes":[],"scopes":[],"call_scopes":[]}]}"#,
        )
        .unwrap();
        assert_eq!(bare.digest(), empty.digest());
        assert_eq!(
            serde_json::to_string(&empty.agents[0]).unwrap(),
            r#"{"name":"a","roles":[]}"#
        );
        // each is what whoever installs the plugin reviews: part of the digest
        let base = r#"{"depends":["crm"],"scopes":[{"name":"read"},{"name":"propose"}],"agents":[{"name":"a"}]}"#;
        let digest = |json: &str| Manifest::from_json(json.as_bytes()).unwrap().digest();
        for changed in [
            base.replace(r#""name":"a""#, r#""name":"a","scopes":["read"]"#),
            base.replace(r#""name":"a""#, r#""name":"a","scopes":["crm:read"]"#),
            base.replace(r#""name":"a""#, r#""name":"a","call_scopes":["propose"]"#),
            base.replace(r#""name":"a""#, r#""name":"a","modes":["service"]"#),
        ] {
            assert_ne!(digest(base), digest(&changed), "{changed}");
        }
        let many: Vec<String> = (0..33).map(|i| format!("\"s{i}\"")).collect();
        let declared: Vec<String> = (0..33).map(|i| format!(r#"{{"name":"s{i}"}}"#)).collect();
        for (agent, why) in [
            (
                r#""modes":["own"]"#.to_string(),
                "mode \"own\" is not service or delegated",
            ),
            (
                r#""modes":["service","service"]"#.to_string(),
                "listed twice",
            ),
            (
                r#""modes":["delegated"]"#.to_string(),
                "declares the scopes it may use",
            ),
            (
                r#""scopes":["ghost"]"#.to_string(),
                "scopes: \"ghost\" is not a scope of this plugin",
            ),
            (r#""scopes":["read","read"]"#.to_string(), "listed twice"),
            (
                r#""scopes":["shop:read"]"#.to_string(),
                "not a declared dependency",
            ),
            (r#""scopes":["crm:"]"#.to_string(), "<dependency>:<scope>"),
            (
                r#""scopes":["Crm:read"]"#.to_string(),
                "<dependency>:<scope>",
            ),
            (
                r#""scopes":["use"]"#.to_string(),
                "is not a scope: the agent reaches",
            ),
            (
                r#""scopes":["crm:use"]"#.to_string(),
                "is not a scope: the agent reaches",
            ),
            (
                format!(r#""scopes":[{}]"#, many.join(",")),
                "at most 32 scopes",
            ),
            (
                r#""call_scopes":["ghost"]"#.to_string(),
                "call_scopes: \"ghost\" is not a scope of this plugin",
            ),
            (
                r#""call_scopes":["crm:read"]"#.to_string(),
                "own plugin's scopes",
            ),
            (
                r#""call_scopes":["read","read"]"#.to_string(),
                "listed twice",
            ),
        ] {
            let json = format!(
                r#"{{"depends":["crm"],"scopes":[{{"name":"read"}},{}],"agents":[{{"name":"a",{agent}}}]}}"#,
                declared.join(",")
            );
            let err = Manifest::from_json(json.as_bytes()).unwrap_err();
            assert!(err.contains(why), "{agent}: {err}");
        }
        assert!(
            Manifest::from_json(br#"{"agents":[{"name":"a","delegates":["b"]}]}"#)
                .unwrap_err()
                .contains("unknown field `delegates`")
        );
        assert!(
            Manifest::from_json(br#"{"agents":[{"name":"a","a2a_callers":[]}]}"#)
                .unwrap_err()
                .contains("unknown field `a2a_callers`")
        );
    }

    #[test]
    fn scope_references_resolve_to_full_names() {
        assert_eq!(resolve_scope("deals", "read"), "deals:read");
        assert_eq!(resolve_scope("deals", "crm:read"), "crm:read");
        assert_eq!(
            resolve_scopes("deals", &["propose".into(), "crm:read".into()]),
            ["deals:propose", "crm:read"]
        );
    }

    #[test]
    fn connections_are_declared_once_and_named_by_agents() {
        let m = Manifest::from_json(
            br#"{"depends":["ai"],
                "connections":[{"name":"research","kind":"llm","title":"Research model"},{"name":"speech","kind":"stt"},
                               {"name":"basemap","kind":"maps","title":"Maps"}],
                "agents":[{"name":"a","connection":"research","ssh_key":true},{"name":"b","connection":"ai.anthropic"}]}"#,
        )
        .unwrap();
        let pb = m.to_pb();
        assert_eq!(pb.connections[1].kind, "stt");
        assert_eq!(pb.connections[2].kind, "maps");
        assert_eq!(
            (pb.agents[0].connection.as_str(), pb.agents[0].ssh_key),
            ("research", true)
        );
        // the connections and an agent's connection and key are what whoever installs the plugin reviews
        let bare = Manifest::from_json(br#"{"depends":["ai"],"connections":[{"name":"research","kind":"llm"}],"agents":[{"name":"a"}]}"#).unwrap();
        let keyed = Manifest::from_json(br#"{"depends":["ai"],"connections":[{"name":"research","kind":"llm"}],"agents":[{"name":"a","ssh_key":true}]}"#).unwrap();
        assert_ne!(bare.digest(), keyed.digest());
        // a plugin without connections keeps its manifest, and so its digest, as it was
        let none = Manifest::from_json(br#"{"agents":[{"name":"a"}]}"#).unwrap();
        assert_eq!(
            serde_json::to_string(&none).unwrap(),
            r#"{"roles":[],"scopes":[],"agents":[{"name":"a","roles":[]}],"depends":[],"permissions":[],"requires":[]}"#
        );
        for (json, why) in [
            (
                r#"{"connections":[{"name":"Research","kind":"llm"}]}"#,
                "invalid connection name",
            ),
            (
                r#"{"connections":[{"name":"r","kind":"tts"}]}"#,
                "llm, stt, maps or api",
            ),
            (
                r#"{"connections":[{"name":"r","kind":"llm"},{"name":"r","kind":"stt"}]}"#,
                "twice",
            ),
            (
                r#"{"connections":[{"name":"s","kind":"stt"}],"agents":[{"name":"a","connection":"s"}]}"#,
                "not an llm",
            ),
            (
                r#"{"connections":[{"name":"m","kind":"maps"}],"agents":[{"name":"a","connection":"m"}]}"#,
                "not an llm",
            ),
            (
                r#"{"agents":[{"name":"a","connection":"ghost"}]}"#,
                "not a connection of this plugin",
            ),
            (
                r#"{"agents":[{"name":"a","connection":"shop.models"}]}"#,
                "not a declared dependency",
            ),
            (
                r#"{"depends":["shop"],"agents":[{"name":"a","connection":"shop.Models"}]}"#,
                "<dependency>.<connection>",
            ),
        ] {
            let err = Manifest::from_json(json.as_bytes()).unwrap_err();
            assert!(err.contains(why), "{json}: {err}");
        }
    }

    #[test]
    fn api_connections_declare_a_url_and_oauth() {
        let m = Manifest::from_json(
            br#"{"depends":["jira"],"uses_connections":["jira.cloud"],"roles":[{"name":"release"}],
                "connections":[{"name":"model","kind":"llm"},
                  {"name":"github","kind":"api","base_url":"https://api.github.com",
                   "oauth":{"grant":"device_code","scopes":["repo","read:org"]},"roles":["release","workspace.admin"]},
                  {"name":"internal","kind":"api","oauth":{"grant":"client_credentials","audience":"api"},
                   "roles":["workspace.member"]},
                  {"name":"status","kind":"api","roles":["workspace.member"]}],
                "agents":[{"name":"a","connection":"model"}]}"#,
        )
        .unwrap();
        let pb = m.to_pb();
        assert_eq!(pb.connections[1].base_url, "https://api.github.com");
        let o = pb.connections[1].oauth.as_ref().unwrap();
        assert_eq!((o.grant.as_str(), o.scopes.len()), ("device_code", 2));
        assert_eq!(pb.connections[2].oauth.as_ref().unwrap().audience, "api");
        assert!(pb.connections[3].oauth.is_none());
        assert_eq!(pb.connections[1].roles, ["release", "workspace.admin"]);
        assert_eq!(pb.uses_connections, ["jira.cloud"]);
        assert_eq!(
            m.agent_api_connections(),
            ["github", "internal", "status", "jira.cloud"]
        );
        // whoever installs the plugin reviews them: each is part of the digest
        let base = r#"{"depends":["jira"],"roles":[{"name":"release"}],
            "connections":[{"name":"github","kind":"api","roles":["workspace.member"]}],"agents":[{"name":"a"}]}"#;
        let digest = |json: &str| Manifest::from_json(json.as_bytes()).unwrap().digest();
        for changed in [
            base.replace(
                r#""kind":"api""#,
                r#""kind":"api","base_url":"https://api.github.com""#,
            ),
            base.replace(
                r#""kind":"api""#,
                r#""kind":"api","oauth":{"grant":"authorization_code"}"#,
            ),
            base.replace(r#"["workspace.member"]"#, r#"["release"]"#),
            base.replace(
                r#""depends""#,
                r#""uses_connections":["jira.cloud"],"depends""#,
            ),
        ] {
            assert_ne!(digest(base), digest(&changed), "{changed}");
        }
        // a manifest without them keeps its encoding, and so its digest, as it was
        let plain = Manifest::from_json(
            br#"{"connections":[{"name":"model","kind":"llm","title":"Model"}],"agents":[{"name":"a","connection":"model"}]}"#,
        )
        .unwrap();
        let explicit = Manifest::from_json(
            br#"{"uses_connections":[],"calls_agents":[],"connections":[{"name":"model","kind":"llm","title":"Model","base_url":""}],
                "agents":[{"name":"a","connection":"model","callers":[],"scopes":[],"call_scopes":[]}]}"#,
        )
        .unwrap();
        assert_eq!(plain.digest(), explicit.digest());
        assert_eq!(
            serde_json::to_string(&explicit).unwrap(),
            r#"{"roles":[],"scopes":[],"agents":[{"name":"a","roles":[],"connection":"model"}],"depends":[],"permissions":[],"requires":[],"connections":[{"name":"model","kind":"llm","title":"Model","description":""}]}"#
        );
        // the new fields add nothing to the encoding when absent: the old encoding, field by field
        let old = pb::PluginManifest {
            connections: vec![pb::ConnectionDecl {
                name: "model".into(),
                kind: "llm".into(),
                title: "Model".into(),
                ..Default::default()
            }],
            agents: vec![pb::AgentDecl {
                name: "a".into(),
                connection: "model".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        assert_eq!(plain.digest(), digest_pb(&old));
    }

    #[test]
    fn calls_agents_name_other_plugins_agents_in_the_digest() {
        let m = Manifest::from_json(br#"{"calls_agents":["crm.helper","billing.clerk"]}"#).unwrap();
        assert_eq!(m.to_pb().calls_agents, ["crm.helper", "billing.clerk"]);
        let json = serde_json::to_string(&m).unwrap();
        assert!(json.contains(r#""calls_agents":["crm.helper","billing.clerk"]"#));
        assert_eq!(Manifest::from_json(json.as_bytes()).unwrap(), m);
        let any = Manifest::from_json(br#"{"calls_agents":["*"]}"#).unwrap();
        assert_eq!(any.to_pb().calls_agents, ["*"]);
        // whoever installs the plugin reviews them: part of the digest
        let bare = Manifest::from_json(b"{}").unwrap();
        assert_ne!(bare.digest(), m.digest());
        assert_ne!(any.digest(), m.digest());
        // none declared: the manifest, its JSON and its digest as they were
        let empty = Manifest::from_json(br#"{"calls_agents":[]}"#).unwrap();
        assert_eq!(empty.digest(), bare.digest());
        assert_eq!(bare.digest(), digest_pb(&pb::PluginManifest::default()));
        assert_eq!(
            serde_json::to_string(&empty).unwrap(),
            r#"{"roles":[],"scopes":[],"agents":[],"depends":[],"permissions":[],"requires":[]}"#
        );
    }

    #[test]
    fn calls_agents_are_checked() {
        for (agents, why) in [
            (r#"["crm.*"]"#, "names every agent of a plugin"),
            (r#"["crm"]"#, "is not \"*\" or <plugin>.<agent>"),
            (r#"["helper"]"#, "is not \"*\" or <plugin>.<agent>"),
            (r#"["platform.helper"]"#, "is not \"*\" or <plugin>.<agent>"),
            (r#"["crm.Helper"]"#, "is not \"*\" or <plugin>.<agent>"),
            (r#"["crm.helper","crm.helper"]"#, "listed twice"),
            (r#"["*","crm.helper"]"#, "stands alone"),
        ] {
            let json = format!(r#"{{"calls_agents":{agents}}}"#);
            let err = Manifest::from_json(json.as_bytes()).unwrap_err();
            assert!(err.contains(why), "{json}: {err}");
        }
        let many: Vec<String> = (0..=MAX_CALLS_AGENTS)
            .map(|i| format!("crm.a{i}"))
            .collect();
        let m = Manifest {
            calls_agents: many.clone(),
            ..Default::default()
        };
        assert!(m.validate().unwrap_err().contains("at most 32"));
        let m = Manifest {
            calls_agents: many[..MAX_CALLS_AGENTS].to_vec(),
            ..Default::default()
        };
        m.validate().unwrap();
        // the plugin's own agents need no entry, where its id is known
        let own = ["orders.sync".to_string()];
        assert!(calls_agent_error(&own, 0, None).is_none());
        assert!(
            calls_agent_error(&own, 0, Some("orders"))
                .unwrap()
                .contains("its own agents need no entry")
        );
    }

    #[test]
    fn api_connections_are_checked() {
        for (json, why) in [
            (
                r#"{"connections":[{"name":"m","kind":"llm","base_url":"https://x.example.com"}]}"#,
                "base_url",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","base_url":"ftp://x.example.com"}]}"#,
                "base_url",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","base_url":"https://x.example.com/?a=1"}]}"#,
                "base_url",
            ),
            (
                r#"{"connections":[{"name":"s","kind":"stt","oauth":{"grant":"device_code"}}]}"#,
                "only an api connection declares oauth",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","oauth":{"grant":"password"}}]}"#,
                "the grant is",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","oauth":{"grant":"device_code","issuer":"https://id.example.com"}}]}"#,
                "unknown field `issuer`",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","oauth":{"grant":"device_code","scopes":["repo","repo"]}}]}"#,
                "listed twice",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","oauth":{"grant":"device_code","scopes":["a b"]}}]}"#,
                "not a scope",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","oauth":{"grant":"device_code","audience":"a b"}}]}"#,
                "audience",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","oauth":{"scopes":[]}}]}"#,
                "grant",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api"}]}"#,
                "an api connection names the roles that may use it",
            ),
            (
                r#"{"connections":[{"name":"m","kind":"llm","roles":["workspace.member"]}]}"#,
                "only an api connection takes roles",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","roles":["ghost"]}]}"#,
                "role \"ghost\" is not declared by this plugin",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","roles":["workspace.guest"]}]}"#,
                "is not a role of this plugin or workspace.owner",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","roles":["crm.manager"]}]}"#,
                "is not a role of this plugin or workspace.owner",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","roles":["workspace.admin","workspace.admin"]}]}"#,
                "listed twice",
            ),
            (
                r#"{"agents":[{"name":"a","uses":["g"]}]}"#,
                "unknown field `uses`",
            ),
            (
                r#"{"connections":[{"name":"g","kind":"api","roles":["workspace.member"]}],"uses_connections":["g"]}"#,
                "reads its own without an entry",
            ),
            (
                r#"{"uses_connections":["jira.cloud"]}"#,
                "not a declared dependency",
            ),
            (
                r#"{"depends":["jira"],"uses_connections":["jira.cloud","jira.cloud"]}"#,
                "twice",
            ),
        ] {
            let err = Manifest::from_json(json.as_bytes()).unwrap_err();
            assert!(err.contains(why), "{json}: {err}");
        }
    }

    #[test]
    fn an_agent_asks_for_base_role_admin_in_the_digest() {
        let admin = Manifest::from_json(br#"{"agents":[{"name":"a","admin":true}]}"#).unwrap();
        assert!(admin.agents[0].admin && admin.to_pb().agents[0].admin);
        // an agent that does not ask keeps the manifest, and so its digest, as it was
        let bare = Manifest::from_json(br#"{"agents":[{"name":"a"}]}"#).unwrap();
        let no = Manifest::from_json(br#"{"agents":[{"name":"a","admin":false}]}"#).unwrap();
        assert_eq!(bare.digest(), no.digest());
        assert_eq!(
            serde_json::to_string(&no.agents[0]).unwrap(),
            r#"{"name":"a","roles":[]}"#
        );
        // whoever installs the plugin reviews it: it is part of the digest
        assert_ne!(bare.digest(), admin.digest());
        assert_eq!(
            serde_json::to_string(&admin.agents[0]).unwrap(),
            r#"{"name":"a","roles":[],"admin":true}"#
        );
        // a base role is admin or nothing: never owner
        assert!(Manifest::from_json(br#"{"agents":[{"name":"a","admin":"owner"}]}"#).is_err());
        assert!(Manifest::from_json(br#"{"agents":[{"name":"a","role":"owner"}]}"#).is_err());
    }

    #[test]
    fn agents_name_their_callers_in_the_digest() {
        let m = Manifest::from_json(
            br#"{"roles":[{"name":"release"}],
                "agents":[{"name":"a","callers":["release","workspace.admin"]}]}"#,
        )
        .unwrap();
        let pb = m.to_pb();
        assert_eq!(pb.agents[0].callers, ["release", "workspace.admin"]);
        assert_eq!(
            serde_json::to_string(&m.agents[0]).unwrap(),
            r#"{"name":"a","roles":[],"callers":["release","workspace.admin"]}"#
        );
        let digest = |json: &str| Manifest::from_json(json.as_bytes()).unwrap().digest();
        let base = r#"{"roles":[{"name":"release"}],"agents":[{"name":"a"}]}"#;
        assert_eq!(
            digest(base),
            digest(r#"{"roles":[{"name":"release"}],"agents":[{"name":"a","callers":[]}]}"#)
        );
        assert_ne!(
            digest(base),
            digest(
                r#"{"roles":[{"name":"release"}],"agents":[{"name":"a","callers":["release"]}]}"#
            )
        );
        // the digest is the same on every encoding of the same manifest
        assert_eq!(m.digest(), m.clone().digest());
        let too_many: Vec<String> = (0..33).map(|i| format!("\"r{i}\"")).collect();
        let roles: Vec<String> = (0..33).map(|i| format!(r#"{{"name":"r{i}"}}"#)).collect();
        for (json, why) in [
            (
                r#"{"agents":[{"name":"a","callers":["ghost"]}]}"#.to_string(),
                "agent a: callers: role \"ghost\" is not declared by this plugin",
            ),
            (
                r#"{"agents":[{"name":"a","callers":["workspace.guest"]}]}"#.to_string(),
                "agent a: callers: role \"workspace.guest\" is not a role",
            ),
            (
                r#"{"agents":[{"name":"a","callers":["workspace.admin","workspace.admin"]}]}"#
                    .to_string(),
                "listed twice",
            ),
            (
                format!(
                    r#"{{"roles":[{}],"agents":[{{"name":"a","callers":[{}]}}]}}"#,
                    roles.join(","),
                    too_many.join(",")
                ),
                "at most 32 roles",
            ),
        ] {
            let err = Manifest::from_json(json.as_bytes()).unwrap_err();
            assert!(err.contains(why), "{json}: {err}");
        }
    }

    #[test]
    fn role_references_resolve_to_full_names() {
        assert_eq!(resolve_role("deploy", "release"), "deploy.release");
        assert_eq!(resolve_role("deploy", "workspace.admin"), "workspace.admin");
        assert_eq!(
            resolve_roles("deploy", &["release".into(), "workspace.owner".into()]),
            ["deploy.release", "workspace.owner"]
        );
        let declared = |r: &str| r == "release";
        let list: Vec<String> = ["release", "workspace.member", "release", "ghost", "x.y"]
            .map(String::from)
            .into();
        let why: Vec<_> = (0..list.len())
            .map(|i| role_ref_error(&list, i, declared))
            .collect();
        assert_eq!(why[..2], [None, None]);
        assert_eq!(why[2], Some("is listed twice"));
        assert_eq!(why[3], Some("is not declared by this plugin"));
        assert!(why[4].is_some());
        assert!(role_refs_check(&list[..2], declared).is_ok());
    }

    #[test]
    fn agents_only_own_roles() {
        let err = Manifest::from_json(br#"{"agents":[{"name":"a","roles":["workspace.admin"]}]}"#)
            .unwrap_err();
        assert!(err.contains("not declared"));
    }
}
