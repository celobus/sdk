//! `Ctx`: what a handler gets with its request. The caller, the request, the plugin, calls to
//! dependencies, the plugin's entities and declared transactions (`db`, `transaction`: `crate::db`), reads of a
//! dependency's entities and declared SQL (`query`, `sql`: `crate::sql`), the system context (`as_system`), the
//! workspace directory, the runs of the plugin's agents, notifications (`notifications`: `crate::notify`), background
//! jobs (`jobs`, and `job` in a job's handler: `crate::jobs`); `events` answer `unavailable`.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bytes::Bytes;
use celobus_proto as pb;
use pb::{plugin_message, syscall, syscall_result};
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};

use crate::error::{Error, Result};
use crate::identity::{Role, Scope};
use crate::message::{Call, Message};
use crate::platform::{Group, User};
use crate::types::Id;

const EVENTS_UNAVAILABLE: &str = "events are not available";

/// The admission refusals the platform answers a syscall with (`<code>: <message>`), as 403 with that code: an
/// invoke of a dependency endpoint the plugin did not declare is `call_undeclared`, one the caller may not use
/// `missing_role` or `missing_scope`.
pub(crate) const DENIALS: &[&str] = &[
    "call_undeclared",
    "missing_role",
    "missing_scope",
    "reach",
    "not_a_member",
];

/// What the platform refuses an `agent_*` syscall with, and the status each code answers: an agent, a run or a group
/// the plugin does not have is 404, a run that ended the platform's `run_ended` conflict, and so are a group that
/// has a live run of the agent already (`agent_in_group`) or its eight live runs (`group_full`). A caller short of one
/// of the agent's `call_scopes` is `missing_scope`. A start of, or a message to, another plugin's agent the plugin does
/// not declare (`agents:call`) is 403 `capability_missing`, a code of the db's table. Delegated mode adds a
/// mode the agent does not declare (`mode_not_declared`), a start or message with no person to act for
/// (`speaker_required`), a person who may not drive the agent (`speaker_not_allowed`) or who left the workspace
/// (`speaker_left`), a call of a turn that has ended (`turn_ended`), a start across modes (`mode_not_supported`), a
/// message between runs that serve different people (`mode_mismatch`), and a run with 50 waiting inputs
/// (`run_busy`).
pub(crate) const AGENT_REFUSALS: &[(&str, u16)] = &[
    ("unknown_agent", 404),
    ("not_found", 404),
    ("unknown_group", 404),
    ("run_ended", 409),
    ("agent_in_group", 409),
    ("group_full", 409),
    ("bad_request", 400),
    ("forbidden", 403),
    ("missing_scope", 403),
    ("mode_not_declared", 400),
    ("speaker_required", 400),
    ("speaker_not_allowed", 403),
    ("speaker_left", 403),
    ("turn_ended", 409),
    ("mode_not_supported", 409),
    ("mode_mismatch", 409),
    ("run_busy", 429),
];

/// What the platform refuses a `Db*` or `Tx*` syscall with, and the status each code answers.
pub(crate) const DB_REFUSALS: &[(&str, u16)] = &[
    ("not_found", 404),
    ("version_conflict", 409),
    ("unique_conflict", 409),
    ("transaction_conflict", 409),
    ("conflict", 409),
    ("row_locked", 409),
    ("append_only", 400),
    ("invalid", 400),
    ("spatial_engine", 400),
    ("query_rows_limit", 422),
    ("bulk_limit", 422),
    ("transaction_timeout", 504),
    ("permission_denied", 403),
    ("guard_denied", 403),
    ("capability_missing", 403),
    ("query_invalid", 500),
    ("query_size_limit", 422),
    ("query_join_limit", 422),
    ("query_response_limit", 422),
    ("analytic_time_limit", 422),
    ("analytic_memory_limit", 422),
    ("analytic_busy", 503),
    ("lake_rows_limit", 422),
    ("lake_time_limit", 422),
    ("lake_memory_limit", 422),
    ("lake_busy", 503),
    ("lake_model_rows_limit", 422),
    ("lake_partitions_limit", 422),
    ("lake_model_parse", 422),
    ("lake_model_changed", 409),
    ("lake_duplicate_key", 422),
    ("lake_model_duplicate", 422),
    ("not_loaded", 409),
    ("analytic_load_limit", 429),
    ("analytic_load_busy", 503),
    ("analytic_load_pending", 503),
];

/// A db refusal as the typed error: `version_conflict` carries `details.current`, `unique_conflict`
/// `details.column`; `conflict` (a deletion for good that refs to the row hold up, their `on_delete` `restrict` or
/// `no_action`) `details.held_by`, the referring entity (`<plugin>.<entity>`), and `details.count`, its referring rows
/// (`{ "live", "deleted" }`: not deleted and in the trash) when the caller may read that entity.
fn db_refusal(error: &str, details: Option<&pb::DbErrorDetails>) -> Option<Error> {
    let (code, message) = error.split_once(": ")?;
    let (code, status) = DB_REFUSALS.iter().find(|(c, _)| *c == code)?;
    let mut e = Error::new(*status, *code, message);
    if let Some(d) = details {
        if *code == "version_conflict" {
            e = e.detail("current", d.current_version);
        }
        if *code == "unique_conflict" {
            e = e.detail("column", d.column.clone());
        }
        // an invalid value of a write (a geometry): its row, from 1, and its column
        if *code == "invalid" && d.row > 0 {
            e = e.detail("row", d.row).detail("column", d.column.clone());
        }
        // a lake write's taken keys: the first ones, and how many
        if matches!(*code, "lake_duplicate_key" | "lake_model_duplicate") {
            let keys: Vec<Vec<String>> = d.keys.iter().map(|k| k.parts.clone()).collect();
            e = e
                .detail("keys", serde_json::json!(keys))
                .detail("duplicates", d.duplicates);
        }
        // a deletion that referring rows hold up: their entity, and how many when the caller may read it
        if *code == "conflict" && !d.held_by.is_empty() {
            e = e.detail("held_by", d.held_by.clone());
            if let Some(c) = &d.count {
                e = e.detail(
                    "count",
                    serde_json::json!({ "live": c.live, "deleted": c.deleted }),
                );
            }
        }
    }
    Some(e)
}

/// What the platform refuses a `notify_*` syscall with besides the db codes (`invalid`, `capability_missing`).
pub(crate) const NOTIFY_REFUSALS: &[(&str, u16)] = &[("follow_limit", 409), ("rate_limited", 429)];

/// What the platform refuses a job call with besides the db codes (`invalid`, `not_found`): a full queue, a payload
/// over 64 KiB, and a call whose request or run has ended or was stopped (`cancelled`, as are role-checked calls such
/// as `ctx.connection`).
pub(crate) const JOB_REFUSALS: &[(&str, u16)] = &[
    ("queue_full", 429),
    ("payload_too_large", 413),
    ("cancelled", 503),
];

/// What the platform refuses a `files_*` call (and a `File` the plugin puts in a call, a job or a run) with besides
/// `not_found` and `bad_request`.
pub(crate) const FILE_REFUSALS: &[(&str, u16)] = &[
    ("file_gone", 410),
    ("file_too_large", 413),
    ("quota_exceeded", 507),
    ("too_much_unattached", 507),
    ("too_many_unattached", 429),
    ("file_size_mismatch", 409),
    ("file_not_uploaded", 409),
    ("file_unknown", 409),
    ("read_only", 409),
];

fn denied(error: &str) -> Option<Error> {
    let (code, message) = error.split_once(": ")?;
    if let Some(code) = DENIALS.iter().find(|c| **c == code) {
        return Some(Error::new(403, *code, message));
    }
    let (code, status) = AGENT_REFUSALS
        .iter()
        .chain(NOTIFY_REFUSALS)
        .chain(JOB_REFUSALS)
        .chain(FILE_REFUSALS)
        .chain(crate::connections::CONNECTION_REFUSALS)
        .find(|(c, _)| *c == code)?;
    Some(Error::new(*status, *code, message))
}

/// The live session with the platform, shared by every `Ctx` of it: syscalls go out on `tx` and their
/// results come back through `pending`.
pub(crate) struct Link {
    tx: mpsc::Sender<pb::PluginMessage>,
    pending: Mutex<HashMap<u64, oneshot::Sender<pb::SyscallResult>>>,
    next: AtomicU64,
}

impl Link {
    pub(crate) fn new(tx: mpsc::Sender<pb::PluginMessage>) -> Self {
        Self {
            tx,
            pending: Mutex::new(HashMap::new()),
            next: AtomicU64::new(1),
        }
    }

    /// A link to no session: every syscall answers `unavailable` (unit tests of handlers).
    pub(crate) fn detached() -> Self {
        let (tx, _) = mpsc::channel(1);
        Self::new(tx)
    }

    /// Delivers a syscall result to the call waiting for it.
    pub(crate) fn complete(&self, result: pb::SyscallResult) {
        let waiter = self
            .pending
            .lock()
            .expect("pending syscalls")
            .remove(&result.id);
        if let Some(waiter) = waiter {
            let _ = waiter.send(result);
        }
    }

    pub(crate) async fn syscall(
        &self,
        call: syscall::Call,
    ) -> Result<Option<syscall_result::Result>> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending
            .lock()
            .expect("pending syscalls")
            .insert(id, tx);
        let msg = pb::PluginMessage {
            kind: Some(plugin_message::Kind::Syscall(pb::Syscall {
                id,
                call: Some(call),
            })),
        };
        if self.tx.send(msg).await.is_err() {
            self.pending.lock().expect("pending syscalls").remove(&id);
            return Err(Error::unavailable(
                "the session with the platform is closed",
            ));
        }
        let res = rx.await.map_err(|_| {
            Error::unavailable("the session with the platform closed during the call")
        })?;
        if !res.error.is_empty() {
            // whatever the code maps to, the class the platform gave it (an unknown code's too)
            let class = crate::error::ErrorClass::from_wire(res.error_class);
            return Err(match res.error.as_str() {
                "not found" => Error::not_found(res.error),
                _ => db_refusal(&res.error, res.error_details.as_ref())
                    .or_else(|| denied(&res.error))
                    .unwrap_or_else(|| Error::unavailable(res.error)),
            }
            .with_class(class));
        }
        Ok(res.result)
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        // waiters see their channel closed: `unavailable`
        if let Ok(mut pending) = self.pending.lock() {
            pending.clear();
        }
    }
}

/// What a handler gets: cheap to clone (an `Arc`).
#[derive(Clone)]
pub struct Ctx {
    inner: Arc<CtxInner>,
    /// the declared transaction its repository calls are part of (0: none)
    tx: u64,
    /// the reason of a system context (`as_system`); none: the caller's
    system: Option<Arc<str>>,
    /// a context of an analytic query: it sends queries only (a read of the workspace's data is refused)
    analytic: bool,
}

struct CtxInner {
    link: Arc<Link>,
    plugin: Arc<PluginInfo>,
    request: RequestInfo,
    caller: Caller,
    /// the run, in a job's handler
    job: Option<crate::jobs::JobInfo>,
    /// the lake appends made so far (a run's default write key is its id and the append's number)
    appends: std::sync::atomic::AtomicU32,
    /// where `ctx.files()` reads and writes bytes
    files: crate::files::Store,
}

/// The plugin serving the request.
#[derive(Debug, Clone)]
pub struct PluginInfo {
    id: String,
    version: String,
    /// its jobs' keys by payload message; `None` for a test context, which takes the payload's name in snake_case
    jobs: Option<HashMap<&'static str, String>>,
    /// its settings as the platform last sent them (`ctx.settings()`)
    settings: Arc<crate::settings::SettingsCache>,
    /// its text catalogs (`ui.texts` of its descriptor), for `ctx.text`
    texts: Arc<crate::texts::Catalogs>,
}

impl PluginInfo {
    pub(crate) fn new(id: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            version: version.into(),
            jobs: None,
            settings: Default::default(),
            texts: Default::default(),
        }
    }

    /// With the plugin's text catalogs (its descriptor's `ui.texts`).
    pub(crate) fn with_texts(mut self, texts: crate::texts::Catalogs) -> Self {
        self.texts = Arc::new(texts);
        self
    }

    /// With the settings message the plugin declares (`Plugin::settings`), whose values the platform sends.
    pub(crate) fn with_settings_message(mut self, message: Option<&'static str>) -> Self {
        self.settings = Arc::new(crate::settings::SettingsCache::declared(message));
        self
    }

    pub(crate) fn settings_cache(&self) -> &crate::settings::SettingsCache {
        &self.settings
    }

    /// With the plugin's declared jobs: (payload message, job key).
    pub(crate) fn with_jobs(
        mut self,
        jobs: impl IntoIterator<Item = (&'static str, String)>,
    ) -> Self {
        self.jobs = Some(jobs.into_iter().collect());
        self
    }

    /// The key of the job whose payload is `message`.
    pub(crate) fn job_for(&self, message: &'static str) -> Result<String> {
        match &self.jobs {
            None => Ok(crate::jobs::job_key(message)),
            Some(jobs) => jobs.get(message).cloned().ok_or_else(|| {
                Error::invalid(format!(
                    "no job of the plugin takes {message}: declare one with Plugin::job(Job::new(..))"
                ))
            }),
        }
    }

    pub fn id(&self) -> &str {
        &self.id
    }

    pub fn version(&self) -> &str {
        &self.version
    }
}

/// The request being handled.
#[derive(Debug, Clone)]
pub struct RequestInfo {
    id: u64,
    deadline: Instant,
    idempotency_key: Option<String>,
    client_address: String,
    url: String,
    body_format: crate::http::BodyFormat,
    /// the workspace's language, canonical; empty: English
    locale: String,
}

impl RequestInfo {
    pub(crate) fn new(id: u64, timeout: Duration, idempotency_key: Option<String>) -> Self {
        Self {
            id,
            deadline: Instant::now() + timeout,
            idempotency_key,
            client_address: String::new(),
            url: String::new(),
            body_format: crate::http::BodyFormat::Unspecified,
            locale: String::new(),
        }
    }

    /// With the workspace's language the platform sent (`Request.locale`, `JobRun.locale`).
    pub(crate) fn with_locale(mut self, locale: &str) -> Self {
        self.locale = celobus_descriptor::ui_check::canonical_tag(locale).unwrap_or_default();
        self
    }

    /// With what the platform's edge saw of the request: the client's address, the public URL, the body's format.
    pub(crate) fn with_http(
        mut self,
        client_address: String,
        url: String,
        body_format: crate::http::BodyFormat,
    ) -> Self {
        self.client_address = client_address;
        self.url = url;
        self.body_format = body_format;
        self
    }

    /// The client's address as the platform's edge saw it; forwarding headers never reach the handler, so this is
    /// the one to trust. `None` for a call from inside the platform and in unit tests.
    pub fn client_address(&self) -> Option<&str> {
        (!self.client_address.is_empty()).then_some(self.client_address.as_str())
    }

    /// The public URL the request was made to (scheme, host, path and query); `None` for a call from inside the
    /// platform and in unit tests.
    pub fn url(&self) -> Option<&str> {
        (!self.url.is_empty()).then_some(self.url.as_str())
    }

    /// What the caller sent: JSON, or a form the platform turned into the request message's JSON
    /// (`application/x-www-form-urlencoded`, or the plain parts of `multipart/form-data`).
    pub fn body_format(&self) -> crate::http::BodyFormat {
        self.body_format
    }

    /// The platform's id of the request (dependency calls carry it).
    pub fn id(&self) -> u64 {
        self.id
    }

    /// When the endpoint's timeout passes; pass it to the plugin's own I/O.
    pub fn deadline(&self) -> Instant {
        self.deadline
    }

    /// The `Idempotency-Key` header, when the caller sent one.
    pub fn idempotency_key(&self) -> Option<&str> {
        self.idempotency_key.as_deref()
    }
}

/// What kind of principal calls: a person, a service account, the system (no member), a person through an agent's
/// delegated run, or the anonymous caller of a public endpoint.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CallerKind {
    User,
    Service,
    #[default]
    System,
    /// A person, through an agent's run in delegated mode ([`crate::AgentMode::Delegated`]): `user_id`,
    /// `display_name`, the roles and the groups are the person's the call acts for (the speaker: who wrote the turn
    /// the run serves), all of their roles; [`Caller::actors`] the agents it came through, the last one making it;
    /// the scopes only those the run holds. Never taken for `User`: a check that admits people only
    /// ([`Caller::is_person`]) refuses it.
    Delegated,
    /// The caller of a public endpoint ([`crate::Auth::Public`]) who sent no token: no user, roles, groups or scopes.
    /// Never the system: its reads see only what is granted `public`, and its writes (entities, the lake, files),
    /// jobs and workspace operations are refused (403 `forbidden`) until the handler switches to
    /// `ctx.as_system(reason)`, which records the reason and the client's address. Calls to other plugins carry it,
    /// and reach only their public endpoints.
    Anonymous,
}

/// An agent a call came through (`Caller::actors`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallerActor {
    /// The agent's account.
    pub user_id: Id<User>,
    /// The agent's title.
    pub display_name: String,
    /// `<plugin>.<name>`.
    pub agent: String,
}

/// Who calls, resolved by the platform from the workspace's members (never by the plugin).
#[derive(Debug, Clone, Default)]
pub struct Caller {
    user_id: Option<Id<User>>,
    kind: CallerKind,
    display_name: String,
    roles: Vec<String>,
    groups: Vec<Id<Group>>,
    scopes: Vec<String>,
    plugin: String,
    agent_run: Option<String>,
    actors: Vec<CallerActor>,
}

impl Caller {
    pub(crate) fn from_principal(p: Option<pb::Principal>, plugin: &str) -> Self {
        let Some(p) = p else {
            return Self {
                plugin: plugin.into(),
                ..Default::default()
            };
        };
        let kind = match pb::principal::Kind::try_from(p.kind) {
            // whatever else it carries, an anonymous caller has no user, roles, groups or scopes
            Ok(pb::principal::Kind::Anonymous) => return Self::anonymous(plugin),
            Ok(pb::principal::Kind::Person) => CallerKind::User,
            Ok(pb::principal::Kind::Service) => CallerKind::Service,
            Ok(pb::principal::Kind::Delegated) => CallerKind::Delegated,
            _ if p.user_id.is_empty() => CallerKind::System,
            _ => CallerKind::User,
        };
        Self {
            user_id: (!p.user_id.is_empty()).then(|| Id::new(p.user_id)),
            kind,
            display_name: p.display_name,
            roles: p.roles,
            groups: p.groups.into_iter().map(Id::new).collect(),
            scopes: p.scopes,
            plugin: plugin.into(),
            agent_run: (!p.agent_run.is_empty()).then_some(p.agent_run),
            actors: p
                .actors
                .into_iter()
                .map(|a| CallerActor {
                    user_id: Id::new(a.user_id),
                    display_name: a.display_name,
                    agent: a.agent,
                })
                .collect(),
        }
    }

    fn anonymous(plugin: &str) -> Self {
        Self {
            kind: CallerKind::Anonymous,
            plugin: plugin.into(),
            ..Default::default()
        }
    }

    /// The anonymous caller of a public endpoint, for unit tests of handlers.
    pub fn test_anonymous() -> Self {
        Self::anonymous("")
    }

    /// A caller for unit tests of handlers: a person with this id, no roles and no scopes. On the platform a person
    /// holds every scope; give a test caller the ones a handler tests with [`Caller::with_scopes`].
    pub fn test_user(user_id: impl Into<String>) -> Self {
        Self {
            user_id: Some(Id::new(user_id.into())),
            kind: CallerKind::User,
            display_name: "Test User".into(),
            ..Default::default()
        }
    }

    /// Adds full role names (`workspace.admin`, `<plugin>.<role>`); for tests.
    pub fn with_roles<S: Into<String>>(mut self, roles: impl IntoIterator<Item = S>) -> Self {
        self.roles.extend(roles.into_iter().map(Into::into));
        self
    }

    /// Adds full scope names (`<plugin>:<scope>`); for tests.
    pub fn with_scopes<S: Into<String>>(mut self, scopes: impl IntoIterator<Item = S>) -> Self {
        self.scopes.extend(scopes.into_iter().map(Into::into));
        self
    }

    /// The calling user, or 401 `unauthenticated` when nobody is signed in.
    pub fn user(&self) -> Result<Id<User>> {
        self.user_id
            .clone()
            .ok_or_else(|| Error::unauthenticated("this request has no signed-in caller"))
    }

    pub fn user_id(&self) -> Option<&Id<User>> {
        self.user_id.as_ref()
    }

    pub fn kind(&self) -> CallerKind {
        self.kind
    }

    /// The caller is a person calling themselves (kind `User`): false for a service account, the system, and a person
    /// through an agent's delegated run (`Delegated`), so a check meant for people acting in person refuses an agent
    /// acting for them.
    pub fn is_person(&self) -> bool {
        self.kind == CallerKind::User
    }

    /// The caller of a public endpoint who sent no token (kind `Anonymous`): no user, roles, groups or scopes.
    pub fn is_anonymous(&self) -> bool {
        self.kind == CallerKind::Anonymous
    }

    /// The agents the call came through, in delegation order: the first is the agent the person (or the plugin)
    /// started first, the last the agent making this call. In a delegated call (kind `Delegated`) `user_id` is the
    /// person the call acts for (the speaker: who wrote the turn the run serves); in a call of a run in service mode
    /// the last actor is the agent itself, whose account is also `user_id`. Empty for a call that does not come from
    /// an agent's run.
    pub fn actors(&self) -> &[CallerActor] {
        &self.actors
    }

    /// The same caller as this person through agents' delegated runs; for tests. `agents` are `<plugin>.<name>` in
    /// delegation order, the last one making the call (each actor's account id and title are its name). The roles
    /// stay the person's; narrow the scopes with [`Caller::with_scopes`].
    /// `Caller::test_user("u1").with_roles(["crm.broker"]).via_agents(["crm.assistant"]).with_scopes(["crm:read"])`.
    pub fn via_agents<S: Into<String>>(mut self, agents: impl IntoIterator<Item = S>) -> Self {
        self.kind = CallerKind::Delegated;
        self.actors = agents
            .into_iter()
            .map(|a| {
                let agent: String = a.into();
                CallerActor {
                    user_id: Id::new(agent.clone()),
                    display_name: agent.clone(),
                    agent,
                }
            })
            .collect();
        self
    }

    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    /// When the caller is an agent working on a run: that run's id. An agent calls the endpoints of the plugin
    /// whose code started its run only from that run, so a handler may tie what the agent does to the record the
    /// run was started for.
    pub fn agent_run(&self) -> Option<&str> {
        self.agent_run.as_deref()
    }

    /// The same caller as an agent working on this run; for tests.
    pub fn with_agent_run(mut self, run: impl Into<String>) -> Self {
        self.agent_run = Some(run.into());
        self
    }

    /// Effective roles: `workspace.*` (expanded) and plugin roles `<plugin>.<role>`.
    pub fn roles(&self) -> &[String] {
        &self.roles
    }

    /// Holds the role: one of this plugin's (`MANAGER` → `<plugin>.manager`) or `Role::WORKSPACE_*`. Through an
    /// agent's delegated run, a role of the person the call acts for.
    pub fn has(&self, role: &Role) -> bool {
        let full = role.full_name(&self.plugin);
        self.roles.contains(&full)
    }

    pub fn groups(&self) -> &[Id<Group>] {
        &self.groups
    }

    /// The caller's scopes for this plugin, `<plugin>:<scope>`: a person holds every scope, a service account its
    /// token's, a call from an agent's run (either mode) only those both the run's caller and the agent hold.
    pub fn scopes(&self) -> &[String] {
        &self.scopes
    }

    /// Holds the scope: one of this plugin's (`PROPOSE` → `<plugin>:propose`).
    pub fn has_scope(&self, scope: &Scope) -> bool {
        let full = scope.full_name(&self.plugin);
        self.scopes.contains(&full)
    }
}

/// `/<plugin>.v1.<Service>/<Name>`; the service is the id in PascalCase.
pub(crate) fn endpoint_path(plugin: &str, name: &str) -> String {
    format!("/{plugin}.v1.{}/{name}", service_name(plugin))
}

pub(crate) fn service_name(plugin: &str) -> String {
    plugin
        .split(['_', '-'])
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(c) => c.to_uppercase().chain(chars).collect::<String>(),
                None => String::new(),
            }
        })
        .collect()
}

impl Ctx {
    pub(crate) fn new(
        link: Arc<Link>,
        plugin: Arc<PluginInfo>,
        request: RequestInfo,
        caller: Caller,
    ) -> Self {
        Self {
            inner: Arc::new(CtxInner {
                link,
                plugin,
                request,
                caller,
                job: None,
                appends: Default::default(),
                files: Default::default(),
            }),
            tx: 0,
            system: None,
            analytic: false,
        }
    }

    /// The context of a job's run.
    pub(crate) fn for_run(
        link: Arc<Link>,
        plugin: Arc<PluginInfo>,
        request: RequestInfo,
        caller: Caller,
        job: crate::jobs::JobInfo,
    ) -> Self {
        Self {
            inner: Arc::new(CtxInner {
                link,
                plugin,
                request,
                caller,
                job: Some(job),
                appends: Default::default(),
                files: Default::default(),
            }),
            tx: 0,
            system: None,
            analytic: false,
        }
    }

    /// The run, in a job's handler: its id, attempt, attempts allowed and scheduled time. Outside a job's run: an
    /// empty run id and attempt 0 ([`crate::jobs::JobInfo::is_run`]).
    pub fn job(&self) -> &crate::jobs::JobInfo {
        self.inner
            .job
            .as_ref()
            .unwrap_or_else(|| crate::jobs::JobInfo::none())
    }

    /// The number of this context's next lake append (1 first), counted per request or run.
    pub(crate) fn next_append(&self) -> u32 {
        self.inner
            .appends
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
            + 1
    }

    /// The transaction this context's repository calls are part of (0: none).
    pub(crate) fn tx(&self) -> u64 {
        self.tx
    }

    /// The same context inside a declared transaction.
    pub(crate) fn in_transaction(&self, tx: u64) -> Self {
        Self {
            inner: self.inner.clone(),
            tx,
            system: self.system.clone(),
            analytic: false,
        }
    }

    /// The same context with the system's rights on the plugin's own entities: its repository calls (and the
    /// transactions it begins) bypass the access rules within the scope the plugin declares for `authz:bypass`
    /// (`plugin.bypass::<E>([..])`; outside it, 403 `capability_missing`), read masked columns, and are recorded in
    /// the workspace's audit with the caller, the request and `reason`. Its `agents().run`/`send` act as the plugin
    /// itself, on its own agents (`RunOptions::on_behalf_of`).
    pub fn as_system(&self, reason: &str) -> Self {
        Self {
            inner: self.inner.clone(),
            tx: self.tx,
            system: Some(reason.into()),
            analytic: false,
        }
    }

    /// The reason of the system context, empty for the caller's own.
    pub(crate) fn system(&self) -> String {
        self.system.as_deref().unwrap_or_default().to_string()
    }

    /// A context without a session, for unit tests of handlers: the caller is the system (see
    /// [`Ctx::with_caller`]), every call to the platform answers `unavailable`, and `ctx.files()` keeps files in
    /// memory (`create` a file, then `open` it; the contexts made from this one share them).
    pub fn test(plugin: &str, version: &str) -> Self {
        Self::new(
            Arc::new(Link::detached()),
            Arc::new(PluginInfo::new(plugin, version)),
            RequestInfo::new(0, Duration::from_secs(30), None),
            Caller::from_principal(None, plugin),
        )
        .with_files(crate::files::Store::Memory(Default::default()))
    }

    /// The same context with its files elsewhere (a test context's memory, a fake store in the SDK's tests).
    pub(crate) fn with_files(&self, files: crate::files::Store) -> Self {
        Self {
            inner: Arc::new(CtxInner {
                link: self.inner.link.clone(),
                plugin: self.inner.plugin.clone(),
                request: self.inner.request.clone(),
                caller: self.inner.caller.clone(),
                job: self.inner.job.clone(),
                appends: Default::default(),
                files,
            }),
            tx: self.tx,
            system: self.system.clone(),
            analytic: self.analytic,
        }
    }

    pub(crate) fn files_backend(&self) -> crate::files::Backend {
        self.inner.files.backend()
    }

    /// The same context with these settings (unit tests of handlers that read `ctx.settings::<S>()`); the contexts made
    /// from it share them.
    pub fn with_settings<S: Message>(&self, settings: S) -> Self {
        let mut plugin = (*self.inner.plugin).clone();
        plugin.settings = Arc::new(crate::settings::SettingsCache::with(settings.to_json()));
        Self {
            inner: Arc::new(CtxInner {
                link: self.inner.link.clone(),
                plugin: Arc::new(plugin),
                request: self.inner.request.clone(),
                caller: self.inner.caller.clone(),
                job: self.inner.job.clone(),
                appends: Default::default(),
                files: self.inner.files.clone(),
            }),
            tx: self.tx,
            system: self.system.clone(),
            analytic: self.analytic,
        }
    }

    /// The same context with another caller (unit tests).
    pub fn with_caller(&self, mut caller: Caller) -> Self {
        caller.plugin = self.inner.plugin.id.clone();
        Self {
            inner: Arc::new(CtxInner {
                link: self.inner.link.clone(),
                plugin: self.inner.plugin.clone(),
                request: self.inner.request.clone(),
                caller,
                job: self.inner.job.clone(),
                appends: Default::default(),
                files: self.inner.files.clone(),
            }),
            tx: self.tx,
            system: self.system.clone(),
            analytic: false,
        }
    }

    /// The same context as a job's run (unit tests of job handlers): `ctx.job()` answers this run id and attempt,
    /// scheduled now.
    pub fn with_run(&self, run_id: impl Into<String>, attempt: u32, max_attempts: u32) -> Self {
        Self {
            inner: Arc::new(CtxInner {
                link: self.inner.link.clone(),
                plugin: self.inner.plugin.clone(),
                request: self.inner.request.clone(),
                caller: self.inner.caller.clone(),
                job: Some(crate::jobs::JobInfo {
                    job: String::new(),
                    run_id: run_id.into(),
                    attempt,
                    max_attempts,
                    scheduled_at: chrono::Utc::now(),
                }),
                appends: Default::default(),
                files: self.inner.files.clone(),
            }),
            tx: self.tx,
            system: self.system.clone(),
            analytic: false,
        }
    }

    pub fn caller(&self) -> &Caller {
        &self.inner.caller
    }

    /// The workspace's language as a canonical tag (`es`, `pt-BR`): the one its screens speak, sent with every call
    /// the plugin handles (endpoints, job runs, the settings check, agents' calls). `en` when the workspace has none.
    pub fn locale(&self) -> &str {
        match self.inner.request.locale.as_str() {
            "" => celobus_descriptor::i18n::DEFAULT_LOCALE,
            l => l,
        }
    }

    /// A text the plugin's code builds, in the workspace's language ([`Ctx::locale`]): a declared text
    /// ([`text!`](crate::text!)) or a key of the plugin's catalogs, its arguments by name. The template is the one of
    /// the exact tag in the plugin's texts (`locales/<tag>.yaml`), else of its language, else the English one, else
    /// the key; plural forms follow the rules of the language the template is written in, numbers the workspace's
    /// format. A template outside the subset the screens draw falls back to the English one, then to the template as
    /// it is: this never fails.
    ///
    /// ```ignore
    /// celobus_sdk::text!(LEADS = "leads.caption", "{n, plural, one {# lead} other {# leads}} · oldest first");
    /// let caption = ctx.text(LEADS, &[("n", leads.len().into())]); // "4 leads · oldest first", "4 Leads · …"
    /// ```
    pub fn text(
        &self,
        text: impl crate::texts::TextRef,
        args: &[(&str, crate::texts::TextArg)],
    ) -> String {
        self.inner
            .plugin
            .texts
            .render(self.locale(), text.key(), text.en(), args)
    }

    /// The same context in another workspace language (unit tests of handlers that build texts): `ctx.locale()`
    /// answers its canonical form (`en` for one that is not a tag).
    pub fn with_locale(&self, locale: &str) -> Self {
        let mut request = self.inner.request.clone();
        request = request.with_locale(locale);
        self.rebuilt(self.inner.plugin.clone(), request)
    }

    /// The same context with the plugin's texts (unit tests): `ctx.text` reads its translations, from the files of
    /// the locales it registers (`Plugin::locale`). Panics when the plugin has definition errors.
    pub fn with_texts(&self, plugin: &crate::Plugin) -> Self {
        let d = plugin
            .descriptor()
            .unwrap_or_else(|e| panic!("the plugin has definition errors:\n{e}"));
        let info = (*self.inner.plugin)
            .clone()
            .with_texts(crate::texts::Catalogs::of_ui(d.ui.as_ref()));
        self.rebuilt(Arc::new(info), self.inner.request.clone())
    }

    fn rebuilt(&self, plugin: Arc<PluginInfo>, request: RequestInfo) -> Self {
        Self {
            inner: Arc::new(CtxInner {
                link: self.inner.link.clone(),
                plugin,
                request,
                caller: self.inner.caller.clone(),
                job: self.inner.job.clone(),
                appends: Default::default(),
                files: self.inner.files.clone(),
            }),
            tx: self.tx,
            system: self.system.clone(),
            analytic: self.analytic,
        }
    }

    pub fn request(&self) -> &RequestInfo {
        &self.inner.request
    }

    pub fn plugin(&self) -> &PluginInfo {
        &self.inner.plugin
    }

    /// When the endpoint's timeout passes (`ctx.request().deadline()`).
    pub fn deadline(&self) -> Instant {
        self.inner.request.deadline
    }

    /// Calls an endpoint of a dependency, as this request's caller: the request type names the
    /// endpoint (`GetCustomerRequest` → `GetCustomer`) and its `#[message(response = ..)]` the answer.
    /// The dependency's error comes back as it answered (status, code, details).
    pub async fn call<R: Call>(&self, plugin: &str, req: &R) -> Result<R::Response> {
        let name = R::NAME
            .strip_suffix("Request")
            .filter(|n| !n.is_empty())
            .ok_or_else(|| {
                Error::internal(format!(
                    "{} does not name an endpoint (no `Request` suffix)",
                    R::NAME
                ))
            })?;
        let body = self.call_raw(plugin, name, req.to_json()).await?;
        R::Response::from_json(&body, "").map_err(|e| {
            Error::internal(format!(
                "{plugin}.{name} answered a body this plugin cannot read: {e}"
            ))
        })
    }

    /// Calls a dependency's endpoint by name with typed messages: what the clients `celobus plugin add`
    /// generates (`src/deps/`) call, `deps::catalog::get_product(&ctx, &req)`.
    pub async fn invoke<Req: Message, Resp: Message>(
        &self,
        plugin: &str,
        endpoint: &str,
        req: &Req,
    ) -> Result<Resp> {
        let body = self.call_raw(plugin, endpoint, req.to_json()).await?;
        Resp::from_json(&body, "").map_err(|e| {
            Error::internal(format!(
                "{plugin}.{endpoint} answered a body this plugin cannot read: {e}"
            ))
        })
    }

    /// Calls an endpoint of a dependency by name with a JSON body (protobuf JSON mapping).
    pub async fn call_raw(&self, plugin: &str, endpoint: &str, body: Value) -> Result<Value> {
        let request = pb::Request {
            method: "POST".into(),
            path: endpoint_path(plugin, endpoint),
            headers: vec![pb::Header {
                name: "content-type".into(),
                value: "application/json".into(),
            }],
            body: Bytes::from(serde_json::to_vec(&body)?),
            ..Default::default()
        };
        let invoke = pb::Invoke {
            plugin: plugin.into(),
            request: Some(request),
            request_id: self.inner.request.id,
        };
        let resp = match self
            .inner
            .link
            .syscall(syscall::Call::Invoke(invoke))
            .await?
        {
            Some(syscall_result::Result::InvokeResponse(r)) => r,
            _ => {
                return Err(Error::internal(
                    "the platform answered an invoke with something else",
                ));
            }
        };
        if !(200..300).contains(&resp.status) {
            return Err(Error::from_answer(resp.status as u16, &resp.body));
        }
        if resp.body.is_empty() {
            return Ok(Value::Object(Default::default()));
        }
        serde_json::from_slice(&resp.body)
            .map_err(|e| Error::internal(format!("{plugin}.{endpoint} answered invalid JSON: {e}")))
    }

    /// The workspace's members.
    pub fn members(&self) -> Members<'_> {
        Members { ctx: self }
    }

    /// The workspace's groups.
    pub fn groups(&self) -> Groups<'_> {
        Groups { ctx: self }
    }

    /// The bytes of the plugin's files: `open` one to read it as a stream, `create` a new one, `head` what is known
    /// of one (`crate::files`).
    pub fn files(&self) -> crate::files::Files {
        crate::files::Files::new(self.clone())
    }

    /// The runs of this plugin's agents: start one, read it and its events, write to it, stop it.
    pub fn agents(&self) -> crate::agents::Agents<'_> {
        crate::agents::Agents::new(self)
    }

    /// Workspace operations done as this request's caller (`crate::workspace`): invitations, groups, role grants.
    pub fn workspace(&self) -> crate::workspace::Workspace<'_> {
        crate::workspace::Workspace::new(self)
    }

    /// A syscall of this request's session.
    pub(crate) async fn syscall(
        &self,
        call: syscall::Call,
    ) -> Result<Option<syscall_result::Result>> {
        if self.analytic && !matches!(call, syscall::Call::Query(_)) {
            return Err(crate::error::Error::internal(
                "ctx.analytics().query(): get, find, count_where, exists and aggregate read the workspace's data; use ctx.query()",
            ));
        }
        self.inner.link.syscall(call).await
    }

    /// This context for the reads of an analytic query: a repository read through it is refused, never answered from
    /// the workspace's data.
    pub(crate) fn analytic(&self) -> Ctx {
        Ctx {
            analytic: true,
            ..self.clone()
        }
    }

    /// Events: not available, `emit` answers `unavailable`.
    pub fn events(&self) -> Events {
        Events { _private: () }
    }

    /// The plugin's background jobs: `enqueue` a run, `cancel` one. On a declared transaction's context
    /// (`tx.jobs()`) an enqueue is part of the transaction.
    pub fn jobs(&self) -> crate::jobs::Jobs {
        crate::jobs::Jobs::new(self.clone())
    }

    /// Tells the screens following `topic` for `key` to re-read (plugin UI). An endpoint that declares
    /// `.invalidates(..)` needs no call: the platform emits those after its 2xx answer. This is for the rest: a change
    /// made by a job, or a key the endpoint's response does not carry. Sent once the session has room; nothing is
    /// awaited, and a screen that misses it re-reads within its maximum data age.
    pub fn invalidate<K: Message>(&self, topic: crate::ui::Topic<K>, key: &K) {
        let msg = pb::PluginMessage {
            kind: Some(plugin_message::Kind::Invalidate(pb::Invalidate {
                topic: topic.name().into(),
                key: canonical_key(&key.to_json()),
            })),
        };
        let _ = self.inner.link.tx.try_send(msg);
    }

    /// Every key of `topic` re-reads.
    pub fn invalidate_all<K: Message>(&self, topic: crate::ui::Topic<K>) {
        let msg = pb::PluginMessage {
            kind: Some(plugin_message::Kind::Invalidate(pb::Invalidate {
                topic: topic.name().into(),
                key: String::new(),
            })),
        };
        let _ = self.inner.link.tx.try_send(msg);
    }
}

/// A topic key as the platform and the clients match it: the key message's fields by their snake_case names, sorted,
/// values as strings (`{"id":"1048"}`); an empty key message is "" (every key).
pub(crate) fn canonical_key(json: &Value) -> String {
    let Some(o) = json.as_object() else {
        return String::new();
    };
    let mut fields: Vec<(String, String)> = o
        .iter()
        .filter_map(|(k, v)| {
            let v = match v {
                Value::String(s) => s.clone(),
                Value::Number(n) => n.to_string(),
                Value::Bool(b) => b.to_string(),
                _ => return None,
            };
            Some((snake(k), v))
        })
        .collect();
    if fields.is_empty() {
        return String::new();
    }
    fields.sort();
    let m: serde_json::Map<String, Value> = fields
        .into_iter()
        .map(|(k, v)| (k, Value::String(v)))
        .collect();
    Value::Object(m).to_string()
}

fn snake(camel: &str) -> String {
    let mut out = String::with_capacity(camel.len() + 4);
    for c in camel.chars() {
        if c.is_ascii_uppercase() {
            out.push('_');
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

fn user_of(m: pb::Member) -> User {
    User {
        id: Id::new(m.user_id),
        kind: match pb::principal::Kind::try_from(m.kind) {
            Ok(pb::principal::Kind::Service) => CallerKind::Service,
            _ => CallerKind::User,
        },
        display_name: m.display_name,
        roles: m.roles,
        groups: m.groups.into_iter().map(Id::new).collect(),
        email: m.email,
        avatar_url: m.avatar_url,
        last_active: m.last_active,
        locale: m.locale,
    }
}

/// The workspace's members (answered by the platform).
pub struct Members<'a> {
    ctx: &'a Ctx,
}

impl Members<'_> {
    /// Every member (pages through the directory).
    pub async fn list(&self) -> Result<Vec<User>> {
        let mut out = Vec::new();
        let mut page_token = String::new();
        loop {
            let call = syscall::Call::MembersList(pb::MembersList {
                page_token,
                limit: 500,
            });
            match self.ctx.inner.link.syscall(call).await? {
                Some(syscall_result::Result::MembersPage(p)) => {
                    out.extend(p.members.into_iter().map(user_of));
                    if p.next_page_token.is_empty() {
                        return Ok(out);
                    }
                    page_token = p.next_page_token;
                }
                _ => {
                    return Err(Error::internal(
                        "the platform answered members_list with something else",
                    ));
                }
            }
        }
    }

    /// One member, `None` when the id is not a member.
    pub async fn get(&self, id: &Id<User>) -> Result<Option<User>> {
        let call = syscall::Call::MemberGet(pb::MemberGet {
            user_id: id.key().clone(),
        });
        match self.ctx.inner.link.syscall(call).await {
            Ok(Some(syscall_result::Result::Member(m))) => Ok(Some(user_of(m))),
            Ok(_) => Err(Error::internal(
                "the platform answered member_get with something else",
            )),
            Err(e) if e.status() == 404 => Ok(None),
            Err(e) => Err(e),
        }
    }
}

/// The workspace's groups.
pub struct Groups<'a> {
    ctx: &'a Ctx,
}

impl Groups<'_> {
    pub async fn list(&self) -> Result<Vec<Group>> {
        let mut out = Vec::new();
        let mut page_token = String::new();
        loop {
            let call = syscall::Call::GroupsList(pb::GroupsList {
                page_token,
                limit: 500,
            });
            match self.ctx.inner.link.syscall(call).await? {
                Some(syscall_result::Result::GroupsPage(p)) => {
                    out.extend(p.groups.into_iter().map(|g| Group {
                        id: Id::new(g.id),
                        name: g.name,
                        members: g.members.into_iter().map(Id::new).collect(),
                    }));
                    if p.next_page_token.is_empty() {
                        return Ok(out);
                    }
                    page_token = p.next_page_token;
                }
                _ => {
                    return Err(Error::internal(
                        "the platform answered groups_list with something else",
                    ));
                }
            }
        }
    }
}

/// Events: not available, `emit` answers `unavailable`.
pub struct Events {
    _private: (),
}

impl Events {
    pub async fn emit<M: Message>(&self, event: M) -> Result<()> {
        drop(event);
        Err(Error::unavailable(EVENTS_UNAVAILABLE))
    }
}

#[cfg(test)]
mod denial_tests {
    #[test]
    fn admission_refusals_are_403_with_their_code() {
        let e = super::denied(
            "call_undeclared: the calling plugin does not declare /c.v1.C/D among its calls",
        )
        .unwrap();
        assert_eq!((e.status(), e.code()), (403, "call_undeclared"));
        assert!(super::denied("membership_stale: the member table is not current").is_none());
        assert!(super::denied("not found").is_none());
    }

    #[test]
    fn db_refusals_keep_their_code_and_details() {
        let details = celobus_proto::DbErrorDetails {
            current_version: 7,
            column: "number".into(),
            row: 0,
            ..Default::default()
        };
        let e = super::db_refusal("version_conflict: at version 7", Some(&details)).unwrap();
        assert_eq!(
            (e.status(), e.code(), e.message()),
            (409, "version_conflict", "at version 7")
        );
        assert_eq!(e.details()["current"], 7);
        let e = super::db_refusal("unique_conflict: taken", Some(&details)).unwrap();
        assert_eq!(e.details()["column"], "number");
        let invalid = celobus_proto::DbErrorDetails {
            current_version: 0,
            column: "geom".into(),
            row: 1834,
            ..Default::default()
        };
        let e = super::db_refusal(
            "invalid: row 1834: geom: ring 0 crosses itself near -118.24312 34.05384",
            Some(&invalid),
        )
        .unwrap();
        assert_eq!((e.status(), e.details()["row"].clone()), (400, 1834.into()));
        assert_eq!(e.details()["column"], "geom");
        let e = super::db_refusal(
            "spatial_engine: a spatial condition runs on the analytic copy or the lake",
            None,
        )
        .unwrap();
        assert_eq!((e.status(), e.code()), (400, "spatial_engine"));
        // a lake write's taken keys: the first ones and how many, read back typed
        let taken = celobus_proto::DbErrorDetails {
            keys: vec![
                celobus_proto::KeyTuple {
                    parts: vec!["2026-11-20".into(), "s1".into()],
                },
                celobus_proto::KeyTuple {
                    parts: vec!["2026-11-20".into(), "s2".into()],
                },
            ],
            duplicates: 12,
            ..Default::default()
        };
        for code in ["lake_duplicate_key", "lake_model_duplicate"] {
            let e = super::db_refusal(&format!("{code}: 12 keys"), Some(&taken)).unwrap();
            assert_eq!((e.status(), e.code()), (422, code));
            assert_eq!(
                e.duplicate_keys(),
                [["2026-11-20", "s1"], ["2026-11-20", "s2"]]
            );
            assert_eq!(e.duplicates(), 12);
        }
        assert!(crate::Error::invalid("x").duplicate_keys().is_empty());
        // a deletion referring rows hold up: their entity, and how many when the caller may read it
        let held = celobus_proto::DbErrorDetails {
            held_by: "crm.lead".into(),
            count: Some(celobus_proto::RowCount {
                live: 3,
                deleted: 1,
            }),
            ..Default::default()
        };
        let e = super::db_refusal("conflict: held", Some(&held)).unwrap();
        assert_eq!((e.status(), e.code()), (409, "conflict"));
        assert_eq!(e.held_by(), Some("crm.lead"));
        assert_eq!(
            e.held_count(),
            Some(crate::HeldCount {
                live: 3,
                deleted: 1
            })
        );
        assert_eq!(e.details()["count"]["live"], 3);
        let unread = celobus_proto::DbErrorDetails {
            held_by: "crm.lead".into(),
            ..Default::default()
        };
        let e = super::db_refusal("conflict: held", Some(&unread)).unwrap();
        assert_eq!(
            (e.held_by(), e.held_count()),
            (Some("crm.lead"), None)
        );
        assert_eq!(crate::Error::invalid("x").held_by(), None);
        for (error, status) in [
            ("not_found: no note 1", 404),
            ("query_rows_limit: more", 422),
            ("bulk_limit: more", 422),
            ("transaction_timeout: late", 504),
            ("transaction_conflict: retry", 409),
            ("invalid: bad", 400),
            ("permission_denied: not yours", 403),
            ("guard_denied: not so", 403),
            ("capability_missing: no bypass", 403),
        ] {
            assert_eq!(
                super::db_refusal(error, None).unwrap().status(),
                status,
                "{error}"
            );
        }
        assert!(super::db_refusal("unavailable: down", None).is_none());
    }

    #[test]
    fn agent_refusals_keep_the_platforms_code() {
        for (error, status, code) in [
            (
                "unknown_agent: the plugin shop declares no agent x",
                404,
                "unknown_agent",
            ),
            ("not_found: no such run", 404, "not_found"),
            ("run_ended: the run has ended", 409, "run_ended"),
            (
                "unknown_group: the platform remembers no group run-1",
                404,
                "unknown_group",
            ),
            (
                "agent_in_group: shop.helper works in this group already",
                409,
                "agent_in_group",
            ),
            ("group_full: the group has 8 live runs", 409, "group_full"),
            ("bad_request: input is empty", 400, "bad_request"),
            ("forbidden: not a member", 403, "forbidden"),
        ] {
            let e = super::denied(error).unwrap();
            assert_eq!((e.status(), e.code()), (status, code));
        }
        assert_eq!(
            super::denied("run_ended: the run has ended")
                .unwrap()
                .message(),
            "the run has ended"
        );
        assert!(super::denied("store: the store is away").is_none());
    }
}

#[cfg(test)]
mod key_tests {
    use super::canonical_key;
    use serde_json::json;

    #[test]
    fn keys_are_snake_sorted_strings() {
        assert_eq!(
            canonical_key(&json!({"orderId": "1048", "line": 2, "open": true})),
            r#"{"line":"2","open":"true","order_id":"1048"}"#
        );
        assert_eq!(canonical_key(&json!({})), "");
    }
}
