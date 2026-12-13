//! Identity declarations: roles, scopes, capabilities and agents.

/// A role of the plugin (`<plugin>.<name>` outside code), or a base role of the workspace
/// (`Role::WORKSPACE_ADMIN`, `workspace.admin`).
///
/// ```
/// use celobus_sdk::prelude::*;
/// pub const MANAGER: Role = Role::new("manager").title("Order manager").strict();
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Role {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    strict: bool,
    default_for: DefaultFor,
}

/// Who gets a role without being assigned it: nobody (default), every member, or admins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DefaultFor {
    #[default]
    None,
    Member,
    Admin,
}

impl DefaultFor {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            DefaultFor::None => "none",
            DefaultFor::Member => "member",
            DefaultFor::Admin => "admin",
        }
    }
}

impl Role {
    pub const WORKSPACE_OWNER: Role = Role::new("workspace.owner");
    pub const WORKSPACE_ADMIN: Role = Role::new("workspace.admin");
    pub const WORKSPACE_MEMBER: Role = Role::new("workspace.member");
    pub const WORKSPACE_GUEST: Role = Role::new("workspace.guest");

    /// A role of this plugin: `^[a-z][a-z0-9_]{1,31}$`.
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            title: "",
            description: "",
            strict: false,
            default_for: DefaultFor::None,
        }
    }

    pub const fn title(mut self, title: &'static str) -> Self {
        self.title = title;
        self
    }

    pub const fn describe(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }

    /// Only an explicit assignment grants it: `workspace.admin` does not substitute.
    pub const fn strict(mut self) -> Self {
        self.strict = true;
        self
    }

    pub const fn default_for(mut self, who: DefaultFor) -> Self {
        self.default_for = who;
        self
    }

    /// The name as declared: `manager`, or `workspace.admin` for a base role.
    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn get_title(&self) -> &'static str {
        self.title
    }

    pub const fn description(&self) -> &'static str {
        self.description
    }

    pub const fn is_strict(&self) -> bool {
        self.strict
    }

    pub const fn get_default_for(&self) -> DefaultFor {
        self.default_for
    }

    /// A base role of the workspace (`workspace.*`), not one the plugin declares.
    pub fn is_workspace(&self) -> bool {
        self.name.starts_with("workspace.")
    }

    /// The role as the caller holds it: `<plugin>.<name>`, or the name when it is already full.
    pub(crate) fn full_name(&self, plugin: &str) -> String {
        if self.name.contains('.') {
            self.name.to_string()
        } else {
            format!("{plugin}.{}", self.name)
        }
    }
}

/// A scope of the plugin (`<plugin>:<name>` in tokens). `read` and `write` always exist; declare them
/// only to give them a title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    name: &'static str,
    title: &'static str,
    description: &'static str,
    sensitive: bool,
}

impl Scope {
    pub const READ: Scope = Scope::new("read");
    pub const WRITE: Scope = Scope::new("write");

    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            title: "",
            description: "",
            sensitive: false,
        }
    }

    /// Consent text.
    pub const fn title(mut self, title: &'static str) -> Self {
        self.title = title;
        self
    }

    pub const fn describe(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }

    /// Asked for separately at consent.
    pub const fn sensitive(mut self) -> Self {
        self.sensitive = true;
        self
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }

    pub const fn get_title(&self) -> &'static str {
        self.title
    }

    pub const fn description(&self) -> &'static str {
        self.description
    }

    pub const fn is_sensitive(&self) -> bool {
        self.sensitive
    }

    pub(crate) fn full_name(&self, plugin: &str) -> String {
        if self.name.contains(':') {
            self.name.to_string()
        } else {
            format!("{plugin}:{}", self.name)
        }
    }
}

/// A power beyond the plugin's own data, approved at install; declared with a reason
/// (`.capability(Capability::PUSH_SEND, "Reminds clerks of their unpaid orders.")`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Capability {
    name: &'static str,
}

impl Capability {
    pub const AUTHZ_BYPASS: Capability = Capability::new("authz:bypass");
    pub const IDENTITY_MANAGE: Capability = Capability::new("identity:manage");
    pub const PUSH_SEND: Capability = Capability::new("push:send");
    pub const SQL_WRITE: Capability = Capability::new("sql:write");
    pub const SQL_UNSAFE: Capability = Capability::new("sql:unsafe");
    pub const BLOBS_USE: Capability = Capability::new("blobs:use");
    pub const MCP_TOOLS: Capability = Capability::new("mcp:tools");
    /// Starts and messages agents of other plugins, those `Plugin::calls_agents` names; its own agents need no
    /// capability.
    pub const AGENTS_CALL: Capability = Capability::new("agents:call");
    /// Runs SQL over the lake as its caller (`ctx.lake().sql(..)`): what the caller's roles let it read, nothing more.
    pub const LAKE_SQL: Capability = Capability::new("lake:sql");

    /// The capabilities the platform knows (`E_CAPABILITY_UNKNOWN` for any other).
    pub const KNOWN: &'static [Capability] = &[
        Self::AUTHZ_BYPASS,
        Self::IDENTITY_MANAGE,
        Self::PUSH_SEND,
        Self::SQL_WRITE,
        Self::SQL_UNSAFE,
        Self::BLOBS_USE,
        Self::MCP_TOOLS,
        Self::AGENTS_CALL,
        Self::LAKE_SQL,
    ];

    pub const fn new(name: &'static str) -> Self {
        Self { name }
    }

    pub const fn name(&self) -> &'static str {
        self.name
    }
}

/// The coding-agent CLI that runs an agent (`.engine(AgentEngine::Codex)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentEngine {
    /// Claude Code: the engine of an agent that names none.
    Claude,
    Codex,
    Pi,
}

impl AgentEngine {
    pub const fn name(self) -> &'static str {
        match self {
            AgentEngine::Claude => "claude",
            AgentEngine::Codex => "codex",
            AgentEngine::Pi => "pi",
        }
    }
}

/// How an agent's run acts (`Agent::modes`, `RunOptions::mode`). In both modes the run holds only the scopes both its
/// agent ([`Agent::scopes`]) and whoever wrote into the turn it serves hold: a person holds every scope, another
/// agent's run its own. A scope never grants anything by itself; it narrows what passes.
///
/// - `Service`: as the agent's own account, with the agent's roles, whoever asked: the rows it reads and writes are
///   what its roles allow.
/// - `Delegated`: for one person at a time, the speaker: whoever wrote the turn it serves (`AgentRun::speaker`). Each
///   turn serves the inputs of one person, in the order they came, and the speaker changes only between turns. Every
///   call acts as the speaker, with all of their roles and the run's scopes, checked on every call, so a change of
///   the person's rights applies to the next one; a speaker who left the workspace has that call refused (403
///   `speaker_left`), and a call of a turn that has ended is 409 `turn_ended`. A run started from it acts for the same
///   person. What it writes is the person's, made via the agent: history entries name the person and the agent
///   (`HistoryRow::via`), and the plugin's handlers see the person as the caller (kind
///   [`crate::CallerKind::Delegated`]) with the agents it came through as [`crate::Caller::actors`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum AgentMode {
    #[default]
    Service,
    Delegated,
}

impl AgentMode {
    /// The mode's name: `service`, `delegated`.
    pub const fn name(self) -> &'static str {
        match self {
            AgentMode::Service => "service",
            AgentMode::Delegated => "delegated",
        }
    }

    /// The mode by its name; any other name (a newer platform's) is `Service`.
    pub(crate) fn parse(name: &str) -> Self {
        match name {
            "delegated" => AgentMode::Delegated,
            _ => AgentMode::Service,
        }
    }

    pub(crate) fn from_pb(mode: i32) -> Self {
        match celobus_proto::AgentMode::try_from(mode) {
            Ok(celobus_proto::AgentMode::Delegated) => AgentMode::Delegated,
            _ => AgentMode::Service,
        }
    }

    pub(crate) fn to_pb(self) -> i32 {
        match self {
            AgentMode::Service => celobus_proto::AgentMode::Service as i32,
            AgentMode::Delegated => celobus_proto::AgentMode::Delegated as i32,
        }
    }
}

impl std::fmt::Display for AgentMode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

/// What a connection connects to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionKind {
    /// A language model provider, for the plugin's agents (and its dependents').
    Llm,
    /// Speech recognition, for the workspace's dictation.
    Stt,
    /// A basemap provider, for the plugin's maps (and its dependents').
    Maps,
    /// An outside API the plugin's code (`ctx.connection(..)`) and its agents call, for the roles it names
    /// (`Connection::roles`).
    Api,
}

impl ConnectionKind {
    pub const fn name(self) -> &'static str {
        match self {
            ConnectionKind::Llm => "llm",
            ConnectionKind::Stt => "stt",
            ConnectionKind::Maps => "maps",
            ConnectionKind::Api => "api",
        }
    }
}

/// A connection the plugin declares: installing the plugin creates it, not set up, in the
/// workspace, and an owner or admin fills it in (provider, key, models; for an `api` one its URL, token, secret
/// headers or OAuth 2.0 sign-in). An agent names an `llm` one (`Agent::connection`), an `stt` one serves the
/// workspace's dictation, a map names a `maps` one (`viz::geo::map().connection(..)`), and the plugin's code and its
/// agents read an `api` one's credentials (`ctx.connection(name)`) when they hold one of its roles.
///
/// ```
/// use celobus_sdk::prelude::*;
/// let anthropic = Connection::llm("anthropic")
///     .title("Shared Anthropic")
///     .describe("The Anthropic account the workspace's agents run on.");
/// pub const RELEASE: Role = Role::new("release");
/// let github = Connection::api("github")
///     .title("GitHub")
///     .base_url("https://api.github.com")
///     .oauth(OAuth::device_code().scopes(["repo"]))
///     .roles([RELEASE, Role::WORKSPACE_ADMIN]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connection {
    pub(crate) name: String,
    pub(crate) kind: ConnectionKind,
    pub(crate) title: String,
    pub(crate) description: String,
    pub(crate) base_url: String,
    pub(crate) oauth: Option<OAuth>,
    pub(crate) roles: Vec<String>,
}

impl Connection {
    /// A connection named `name` (snake_case) of this kind.
    pub fn new(name: impl Into<String>, kind: ConnectionKind) -> Self {
        Self {
            name: name.into(),
            kind,
            title: String::new(),
            description: String::new(),
            base_url: String::new(),
            oauth: None,
            roles: Vec::new(),
        }
    }

    /// A language model provider for agents.
    pub fn llm(name: impl Into<String>) -> Self {
        Self::new(name, ConnectionKind::Llm)
    }

    /// Speech recognition for dictation.
    pub fn stt(name: impl Into<String>) -> Self {
        Self::new(name, ConnectionKind::Stt)
    }

    /// A basemap provider for maps: a map (`viz::geo::map().connection(..)`) names it. Not set up, it draws
    /// OpenStreetMap; an owner or admin may choose another provider and give its key.
    pub fn maps(name: impl Into<String>) -> Self {
        Self::new(name, ConnectionKind::Maps)
    }

    /// An outside API the plugin's code and its agents call with the credentials an owner or admin sets up. It
    /// names the roles that may use it ([`roles`](Self::roles)).
    pub fn api(name: impl Into<String>) -> Self {
        Self::new(name, ConnectionKind::Api)
    }

    /// `api` (required): who may read its credentials, a role of this plugin or a workspace role
    /// (`Role::WORKSPACE_ADMIN`; at most 32, each once). `ctx.connection(..)` answers a caller holding one of them
    /// (code with no caller always) and refuses anyone else with `missing_role`; an agent reaches it when its own
    /// roles include one. Only a new version of the plugin changes the list; whoever installs it sees the list.
    /// Other kinds take no roles: the platform itself uses them.
    pub fn roles(mut self, roles: impl IntoIterator<Item = Role>) -> Self {
        self.roles
            .extend(roles.into_iter().map(|r| r.name().to_string()));
        self
    }

    /// `api`: the API's URL (`https://api.github.com`), when the plugin knows it: an http(s) URL without a query. An
    /// owner or admin may change it; `ctx.connection(..)` gives the one in effect.
    pub fn base_url(mut self, url: impl Into<String>) -> Self {
        self.base_url = url.into();
        self
    }

    /// `api`: the API signs in with OAuth 2.0 (an OpenID Connect provider or any OAuth 2.0 server): what the plugin's
    /// calls need, the grant, the scopes and the audience, defaults an owner or admin may change. The provider (where
    /// it is: a discovery URL, an issuer or the endpoints) and the client (its id and secret) are set up by the
    /// workspace's owner or admin; the platform signs in, keeps the tokens and refreshes them.
    pub fn oauth(mut self, oauth: OAuth) -> Self {
        self.oauth = Some(oauth);
        self
    }

    /// Its display name (at most 80 characters).
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// What it is for, in a sentence (at most 500 characters).
    pub fn describe(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }
}

/// The OAuth 2.0 an `api` connection signs in with (`Connection::oauth`): what the plugin's calls need, the grant,
/// the scopes and the audience. The provider itself, where it is (a discovery URL, an issuer or the endpoints) and the
/// client, is set up by the workspace's owner or admin on the connection.
///
/// ```
/// use celobus_sdk::prelude::*;
/// let jira = OAuth::authorization_code()
///     .scopes(["read:jira-work", "offline_access"])
///     .audience("api.atlassian.com");
/// let internal = OAuth::client_credentials().audience("api");
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OAuth {
    pub(crate) grant: &'static str,
    pub(crate) scopes: Vec<String>,
    pub(crate) audience: String,
}

impl OAuth {
    fn grant(grant: &'static str) -> Self {
        Self {
            grant,
            scopes: Vec::new(),
            audience: String::new(),
        }
    }

    /// A person signs in in the browser (authorization code with PKCE).
    pub fn authorization_code() -> Self {
        Self::grant("authorization_code")
    }

    /// A person signs in on another device with a short code (the device authorization grant).
    pub fn device_code() -> Self {
        Self::grant("device_code")
    }

    /// No person signs in: the workspace's client gets its own tokens (client credentials).
    pub fn client_credentials() -> Self {
        Self::grant("client_credentials")
    }

    /// The scopes asked for, each once (at most 32).
    pub fn scopes<S: Into<String>>(mut self, scopes: impl IntoIterator<Item = S>) -> Self {
        self.scopes.extend(scopes.into_iter().map(Into::into));
        self
    }

    /// The `audience` sent with the token requests, for providers that take one.
    pub fn audience(mut self, audience: impl Into<String>) -> Self {
        self.audience = audience.into();
        self
    }
}

/// An agent of the plugin: a service account with the roles it holds, how its runs act (service or delegated
/// mode), the scopes that narrow them, who may call it, and how its runs are made. Its system prompt, its skills and
/// its extra MCP servers are files of the plugin: `agents/<name>/soul.md`, `agents/<name>/skills/<skill>/SKILL.md`,
/// `agents/<name>/mcp.json`.
///
/// ```
/// use celobus_sdk::prelude::*;
/// pub const MANAGER: Role = Role::new("manager");
/// pub const PROPOSE: Scope = Scope::new("propose").title("Propose changes");
/// let assistant = Agent::new("assistant")
///     .roles([MANAGER])
///     .describe("Answers questions about products and prices.")
///     .engine(AgentEngine::Claude)
///     .skills(["money"])
///     .modes([AgentMode::Service, AgentMode::Delegated])
///     .scopes([Scope::READ, PROPOSE])
///     .dependency_scopes("crm", ["read"])
///     .call_scopes([PROPOSE])
///     .callers([MANAGER, Role::WORKSPACE_ADMIN]);
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    pub(crate) name: String,
    pub(crate) roles: Vec<String>,
    pub(crate) workspace: Vec<String>,
    pub(crate) connection: String,
    pub(crate) ssh_key: bool,
    pub(crate) admin: bool,
    pub(crate) callers: Vec<String>,
    pub(crate) modes: Vec<AgentMode>,
    pub(crate) scopes: Vec<String>,
    pub(crate) call_scopes: Vec<String>,
    pub(crate) title: String,
    pub(crate) description: String,
    pub(crate) icon: String,
    pub(crate) engine: Option<AgentEngine>,
    pub(crate) model: String,
    pub(crate) session: bool,
    pub(crate) timeout: Option<std::time::Duration>,
    pub(crate) skills: Vec<String>,
    pub(crate) topic: String,
}

impl Agent {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            roles: Vec::new(),
            workspace: Vec::new(),
            connection: String::new(),
            ssh_key: false,
            admin: false,
            callers: Vec::new(),
            modes: Vec::new(),
            scopes: Vec::new(),
            call_scopes: Vec::new(),
            title: String::new(),
            description: String::new(),
            icon: String::new(),
            engine: None,
            model: String::new(),
            session: false,
            timeout: None,
            skills: Vec::new(),
            topic: String::new(),
        }
    }

    /// The workspace permissions the agent asks for (`"plugins.install"`, `"members.write"`, …): with one, the
    /// agent does the workspace operations that take it as a workspace admin would, in service mode. In delegated
    /// mode a workspace operation is the speaker's, by their own role and permissions, and this list adds nothing.
    /// Whoever installs the plugin sees the list; without any, the agent is an ordinary member.
    pub fn workspace<S: Into<String>>(mut self, permissions: impl IntoIterator<Item = S>) -> Self {
        self.workspace
            .extend(permissions.into_iter().map(Into::into));
        self
    }

    /// The `llm` connection its runs use: a connection of this plugin by its name (`"research"`), or
    /// `<dependency>.<name>` (`"ai.anthropic"`). An owner or admin may choose another one of the plugin or its
    /// dependencies in the agent's settings. Whoever installs the plugin sees it.
    pub fn connection(mut self, connection: impl Into<String>) -> Self {
        self.connection = connection.into();
        self
    }

    /// Who may start the agent and write to its runs, on every path (the web client, the CLI, `ctx.agents()`, A2A,
    /// another agent bringing it into its group or writing to it): a role of this plugin or a workspace role
    /// (`Role::WORKSPACE_MEMBER`; at most 32, each once). The caller is the person, or for a call of an agent's run
    /// that run's principal now (in service mode the agent's account, in delegated mode the speaker). Without any,
    /// nobody may (the plugin's own code with no caller still may). Owners and admins are not exempt: name
    /// `Role::WORKSPACE_ADMIN` to let them in. The pickers show a person only the agents they may start. A caller
    /// holding none is refused 403 `missing_role`.
    pub fn callers(mut self, roles: impl IntoIterator<Item = Role>) -> Self {
        self.callers
            .extend(roles.into_iter().map(|r| r.name().to_string()));
        self
    }

    /// The scopes of this plugin a caller must carry to start the agent or write to its runs, besides holding one of
    /// its [`callers`](Self::callers): every one of them (a person carries every scope; another agent's run carries
    /// only its own scopes, a service account's token its token's). Without any, none is needed. A caller short of
    /// one is refused 403 `missing_scope`. Each once; only this plugin's scopes (`read`, `write` or declared ones).
    pub fn call_scopes(mut self, scopes: impl IntoIterator<Item = Scope>) -> Self {
        self.call_scopes
            .extend(scopes.into_iter().map(|s| s.name().to_string()));
        self
    }

    /// How its runs may act ([`AgentMode`]): `[AgentMode::Service]`, `[AgentMode::Delegated]` or both, each once
    /// (none declared: service only). Whoever installs the plugin sees them ("acts as: the agent / the person").
    ///
    /// A run is started in one of the declared modes (`RunOptions::mode`; a start naming another is 400
    /// `mode_not_declared`); a start that names none is service mode when the agent declares it, else delegated mode.
    /// Only the plugin's code starts an agent declaring both in service mode: people starting it themselves (the web
    /// client, the CLI, A2A) get delegated mode. A run started while serving a call of a delegated run acts for that
    /// run's person: in delegated mode when the agent declares it, else as itself, when that person holds one of its
    /// callers. Either way the new run holds only the scopes both its agent and the run that started it hold.
    ///
    /// An agent that declares `Delegated` declares its [`scopes`](Self::scopes), calls the workspace only from its
    /// own live runs, and does workspace operations only through its plugin's code (`ctx.workspace()`), never
    /// directly.
    pub fn modes(mut self, modes: impl IntoIterator<Item = AgentMode>) -> Self {
        self.modes.extend(modes);
        self
    }

    /// The scopes of this plugin that narrow what its runs may do, in both modes (`[Scope::READ, PROPOSE]`): a run
    /// holds only the scopes both the agent and its caller hold, so an endpoint, a column or a guarded change that
    /// needs another scope is refused to it (403 `missing_scope`), whatever the roles. A scope never grants anything
    /// by itself. Without any (service mode only): no narrowing beyond what the agent's account reaches; an agent
    /// that declares [`AgentMode::Delegated`] declares them. A dependency's scopes are added with
    /// [`dependency_scopes`](Self::dependency_scopes). At most 32 in all, each once.
    pub fn scopes(mut self, scopes: impl IntoIterator<Item = Scope>) -> Self {
        self.scopes
            .extend(scopes.into_iter().map(|s| s.name().to_string()));
        self
    }

    /// Scopes of a dependency the agent's runs may use when the plugin's code calls it while serving them
    /// (`.dependency_scopes("crm", ["read"])`, `crm:read`): a call into a dependency carries the run's scopes, so an
    /// endpoint of `crm` that needs `crm:write` refuses a run without it (403 `missing_scope`). The plugin declares
    /// the dependency (`Plugin::depends_on`), and the dependency must declare the scope (`read` and `write` always
    /// exist), checked against its contract in `celobus.lock`.
    pub fn dependency_scopes<S: Into<String>>(
        mut self,
        dependency: impl Into<String>,
        scopes: impl IntoIterator<Item = S>,
    ) -> Self {
        let dependency = dependency.into();
        self.scopes.extend(
            scopes
                .into_iter()
                .map(|s| format!("{dependency}:{}", s.into())),
        );
        self
    }

    /// The agent has an SSH key of its own (ed25519, one per workspace), in `~/.ssh` of its runs: its public key is
    /// shown in the workspace's settings, to add to the agent's account at GitHub or GitLab.
    pub fn ssh_key(mut self) -> Self {
        self.ssh_key = true;
        self
    }

    /// The agent's service account asks for base role admin instead of member: it does whatever a workspace admin
    /// does, not only the operations of its [`workspace`](Self::workspace) permissions. Only an owner installs or
    /// upgrades to a version that asks for it, and whoever installs the plugin sees it; an owner may still change the
    /// account's role. Never owner.
    pub fn admin(mut self) -> Self {
        self.admin = true;
        self
    }

    /// The roles of the agent's own account: what its runs read and write in service mode. In delegated mode the
    /// speaker's roles apply instead; the account's roles still decide what the account itself is given (the `api`
    /// connections whose roles name one of them).
    pub fn roles(mut self, roles: impl IntoIterator<Item = Role>) -> Self {
        self.roles
            .extend(roles.into_iter().map(|r| r.name().to_string()));
        self
    }

    /// The agent's display name.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// What the agent is for, in a sentence.
    pub fn describe(mut self, description: impl Into<String>) -> Self {
        self.description = description.into();
        self
    }

    /// The agent's own glyph, a lucide icon's name (`"rocket"`, `"git-pull-request"`): the client draws it over its
    /// engine's mark wherever the agent is shown, so two agents on one engine are told apart.
    pub fn icon(mut self, icon: impl Into<String>) -> Self {
        self.icon = icon.into();
        self
    }

    /// The engine of the agent's runs, unless whoever starts one names another (default: the one its connection's
    /// protocol picks: Claude Code for `anthropic`, Codex for `openai_responses`, Pi for `openai_chat`).
    pub fn engine(mut self, engine: AgentEngine) -> Self {
        self.engine = Some(engine);
        self
    }

    /// The model of its runs (`"claude-opus-5-5"`) when its connection lists it, unless whoever starts a run or the
    /// workspace's settings name another (default: the connection's default model).
    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.model = model.into();
        self
    }

    /// Runs of this agent are sessions: they wait for follow-up messages after every turn.
    pub fn session(mut self) -> Self {
        self.session = true;
        self
    }

    /// The longest a run takes, in whole seconds from a minute to six hours (default: 30 minutes).
    pub fn timeout(mut self, timeout: std::time::Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// The shared skills of the plugin (`skills/<name>/`) the agent has besides its own.
    pub fn skills<S: Into<String>>(mut self, skills: impl IntoIterator<Item = S>) -> Self {
        self.skills.extend(skills.into_iter().map(Into::into));
        self
    }

    /// A topic of the plugin (declared with `Plugin::topic`) the platform invalidates, for every key, whenever a
    /// run of the agent changes: its status, a new event, the text being written. Screens that follow the topic
    /// re-read the run through the plugin's endpoints (`ctx.agents().get(..)`, `.events(..)`).
    pub fn topic<K: crate::message::Message>(mut self, topic: crate::ui::Topic<K>) -> Self {
        self.topic = topic.name().to_string();
        self
    }
}
