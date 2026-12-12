//! `ctx.agents()`: the runs of the plugin's own agents, from its code.
//!
//! An endpoint starts a run of an agent the plugin declares and answers its id; the screen reads the run through
//! another endpoint of the plugin and re-reads when the agent's topic is invalidated (`Agent::topic`).
//!
//! ```no_run
//! # use celobus_sdk::prelude::*;
//! # async fn ask(ctx: Ctx, question: String) -> Result<String> {
//! let run = ctx.agents().run("assistant", question).await?;
//! // later, in the endpoint the screen reads:
//! let page = ctx.agents().events(&run.id, 0, 0).await?;
//! let answer = page.run.result.clone().unwrap_or_else(|| page.partial.text());
//! # Ok(answer)
//! # }
//! ```
//!
//! A plugin reaches the runs its code started, every run of a group its code founded (`AgentRun::group`: the runs its
//! agents start there and the agents they hand off to, at any depth) and the runs of its own agents in service mode,
//! whoever started them: its endpoints decide whom to show which run. A run in delegated mode outside the groups it
//! founded no plugin sees, not even its agent's. Who starts a run, and sends a message, is the context
//! (`AgentRun::started_by`): the caller of the request being handled; the member a job's run runs as; or — with no
//! caller (a scheduled job, a job that runs as the system, the run-change hook) or in `ctx.as_system(..)` — **the
//! plugin itself**, for its own agents only, as the agent's own account. A run the plugin itself starts works for no
//! one unless `RunOptions::on_behalf_of` names a member, who is then told of its end and sees it; in service mode the
//! agent still works with its own roles. Whoever starts a run, it holds only the scopes both its agent and that
//! starter hold (the plugin itself, a person: the agent's).
//!
//! ```no_run
//! # use celobus_sdk::prelude::*;
//! # async fn digest(ctx: Ctx, owner: Id<celobus_sdk::platform::User>) -> Result<()> {
//! // a scheduled job: no caller, so the plugin starts its own agent, for the record's owner
//! let options = RunOptions::default().on_behalf_of(&owner).notify();
//! ctx.agents().run_with("assistant", "Summarise this week's deals.", options).await?;
//! # Ok(())
//! # }
//! ```
//!
//! The agents of the workspace's other plugins are started by `<plugin>.<name>`, for a caller who reaches that
//! plugin (`available()` lists them), never for a caller that is an agent's account; the plugin follows such a run
//! through a topic of its own (`RunOptions::topic`, or one key of it: `RunOptions::topic_key`), since the agent's
//! topic is its plugin's.
//!
//! ```no_run
//! # use celobus_sdk::prelude::*;
//! # #[derive(Message, Clone, Debug)] pub struct ThreadKey { pub thread: String }
//! # use celobus_sdk::ui::Topic;
//! # const THREAD: Topic<ThreadKey> = Topic::new("thread");
//! # async fn mention(ctx: Ctx) -> Result<()> {
//! let agents = ctx.agents().available().await?;
//! if let Some(creator) = agents.iter().find(|a| a.agent == "crm.assistant") {
//!     let key = ThreadKey { thread: "t-1".into() };
//!     let options = RunOptions::default().topic_key(THREAD, &key);
//!     ctx.agents().run_with(&creator.agent, "Make a plugin for leave requests.", options).await?;
//! }
//! # Ok(())
//! # }
//! ```
//!
//! Every run belongs to a group (`AgentRun::group`): a run started without one founds
//! it (one in service mode started while serving a delegated run's call joins that run's group and ends with it),
//! and the plugin adds runs of its other agents to it with `RunOptions::group`. The agents of a group write to each
//! other by name; bringing an agent into the group, and writing to another run of it, is a call like any other: the
//! calling run must pass the agent's `callers` and `call_scopes`. Only a run's answer to the run that started it is
//! not a call.
//!
//! ```no_run
//! # use celobus_sdk::prelude::*;
//! # async fn both(ctx: Ctx) -> Result<()> {
//! let first = ctx.agents().run("fulfilment", "What is unpaid?").await?;
//! let options = RunOptions::default().group(&first.group);
//! let second = ctx.agents().run_with("release", "Draft the notes.", options).await?;
//! assert_eq!(second.group, first.group);
//! # Ok(())
//! # }
//! ```

use std::future::IntoFuture;
use std::time::Duration;

use celobus_proto as pb;
use futures::future::BoxFuture;
use pb::{syscall, syscall_result};
use serde_json::{Map, Value};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::identity::{AgentEngine, AgentMode};
use crate::platform::User;
use crate::types::{File, Id};

/// Where a run is: `Starting` (the run is being set up) → `Running` ⇄ `Idle` (a session between turns) → one of
/// the four ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum AgentRunStatus {
    Starting,
    Running,
    Idle,
    Succeeded,
    Failed,
    Cancelled,
    TimedOut,
    /// A status this SDK does not know (a newer platform).
    Unknown,
}

impl AgentRunStatus {
    fn parse(s: &str) -> Self {
        match s {
            "starting" | "queued" => Self::Starting,
            "running" => Self::Running,
            "idle" => Self::Idle,
            "succeeded" => Self::Succeeded,
            "failed" => Self::Failed,
            "cancelled" => Self::Cancelled,
            "timed_out" => Self::TimedOut,
            _ => Self::Unknown,
        }
    }

    /// The platform's name of the status (`timed_out`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Idle => "idle",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
            Self::TimedOut => "timed_out",
            Self::Unknown => "unknown",
        }
    }

    /// The run is over: nothing more is written to it.
    pub const fn ended(self) -> bool {
        matches!(
            self,
            Self::Succeeded | Self::Failed | Self::Cancelled | Self::TimedOut
        )
    }
}

impl std::fmt::Display for AgentRunStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Who started a run, or sent it a message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentActor {
    pub user_id: Id<User>,
    pub display_name: String,
}

/// Why a run failed or timed out (`start_timeout`, `lost`, `agent_failed`, `agent_run_timed_out`, …).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentRunError {
    pub code: String,
    pub message: String,
}

/// A run of one of the plugin's agents, or one its code started.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentRun {
    pub id: String,
    /// The agent's name in its plugin (`plugin`).
    pub agent: String,
    pub plugin: String,
    pub engine: String,
    /// `None`: the engine's own model.
    pub model: Option<String>,
    pub status: AgentRunStatus,
    /// The run waits for follow-up messages after every turn.
    pub session: bool,
    /// The task it was started with.
    pub input: String,
    /// The result of the last finished turn.
    pub result: Option<String>,
    pub error: Option<AgentRunError>,
    /// The caller of the request (or the member of the job's run) the run was started in, or of the HTTP call that
    /// started it; the agent's own account when the plugin itself started it (`started_by_plugin` names the plugin).
    pub started_by: AgentActor,
    /// The plugin whose code started it; `None`: started over HTTP (the CLI, a client).
    pub started_by_plugin: Option<String>,
    /// Unix milliseconds, like the two below.
    pub created_at: i64,
    pub updated_at: i64,
    pub deadline_at: i64,
    pub turn: u32,
    /// The sequence number of the run's last event.
    pub last_seq: u64,
    /// Where the run executes, as the platform last reported it.
    pub pod: String,
    /// The group the run belongs to: the id of the group's first run (its own id for a run that founded one).
    pub group: String,
    /// The agent run that started this one; `None`: a person or a plugin's code did.
    pub parent: Option<String>,
    /// The agent of that run, as `<plugin>.<name>`.
    pub parent_agent: Option<String>,
    /// The person at the root: who started the run, the member its start named (`RunOptions::on_behalf_of`), or the
    /// one the run that started it works for; the agent's own account for a run the plugin itself started for no one.
    pub on_behalf_of: AgentActor,
    /// How the run acts: as its agent's own account (service mode), or for the person who wrote the turn it serves
    /// (delegated mode), narrowed by the agent's scopes either way ([`AgentMode`]).
    pub mode: AgentMode,
    /// Delegated mode: the person the current turn acts for (the speaker: who wrote the inputs it serves), with all
    /// of their roles. It changes only between turns (`turn`). `None` in service mode.
    pub speaker: Option<AgentActor>,
    /// The agents of the chain of hand-offs that started the run, `<plugin>.<name>`, in delegation order: the agent
    /// started first, then each agent it handed off to, the run's own agent last (only it, for a run a person or a
    /// plugin's code started).
    pub chain: Vec<String>,
}

impl AgentRun {
    fn from_pb(r: pb::AgentRun) -> Self {
        let text = |s: String| Some(s).filter(|s| !s.is_empty());
        let by = r.started_by.unwrap_or_default();
        let started_by = AgentActor {
            user_id: Id::new(by.user_id),
            display_name: by.display_name,
        };
        let actor = |a: pb::AgentRunActor| AgentActor {
            user_id: Id::new(a.user_id),
            display_name: a.display_name,
        };
        Self {
            mode: AgentMode::from_pb(r.mode),
            speaker: r.speaker.filter(|s| !s.user_id.is_empty()).map(actor),
            chain: r.chain,
            agent: r.agent,
            plugin: r.plugin,
            engine: r.engine,
            model: text(r.model),
            status: AgentRunStatus::parse(&r.status),
            session: r.session,
            input: r.input,
            result: text(r.result),
            error: r.error.map(|e| AgentRunError {
                code: e.code,
                message: e.message,
            }),
            // a platform of an earlier release names no group: the run is its own
            group: if r.group.is_empty() {
                r.id.clone()
            } else {
                r.group
            },
            id: r.id,
            parent: text(r.parent),
            parent_agent: text(r.parent_agent),
            on_behalf_of: match r.on_behalf_of {
                Some(p) => actor(p),
                None => started_by.clone(),
            },
            started_by,
            started_by_plugin: text(r.started_by_plugin),
            created_at: r.created_at,
            updated_at: r.updated_at,
            deadline_at: r.deadline_at,
            turn: r.turn,
            last_seq: r.last_seq,
            pod: r.pod,
        }
    }

    /// The run is over (`status.ended()`).
    pub fn ended(&self) -> bool {
        self.status.ended()
    }
}

/// One event of a run: `kind` is its type (`message`, `tool`, `turn`, `status`, `progress`, `error`, `result`,
/// `handoff`), `data` the whole event as the platform keeps it, with the fields of its type.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentEvent {
    pub seq: u64,
    /// Unix milliseconds.
    pub at: i64,
    pub kind: String,
    pub data: Map<String, Value>,
}

impl AgentEvent {
    /// A string field of the event (`text`, `role`, `name`, `phase`, `summary`, `status`, `code`, `message`).
    pub fn str(&self, field: &str) -> Option<&str> {
        self.data.get(field).and_then(Value::as_str)
    }

    /// The text of a `message`, `status` or `progress` event.
    pub fn text(&self) -> Option<&str> {
        self.str("text")
    }
}

/// The text of one message while the agent writes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentPartialMessage {
    pub message_id: String,
    pub text: String,
}

/// The messages being written right now: text, not events. The finished message arrives as an event and takes
/// their place. `rev` counts the changes (0: nothing was written yet).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct AgentPartial {
    pub rev: u64,
    pub messages: Vec<AgentPartialMessage>,
}

impl AgentPartial {
    /// The unfinished text, the messages joined by blank lines.
    pub fn text(&self) -> String {
        self.messages
            .iter()
            .map(|m| m.text.as_str())
            .collect::<Vec<_>>()
            .join("\n\n")
    }
}

/// A run with its events after a sequence number and its unfinished text.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentEvents {
    pub run: AgentRun,
    /// Oldest first.
    pub events: Vec<AgentEvent>,
    pub partial: AgentPartial,
}

/// A change of a run the plugin sees, as the run-change hook tells it ([`crate::Plugin::on_run_change`]): a run its
/// code started, any run of a group its code founded, or a run of one of its agents in service mode. It names the run,
/// where it stands and where it belongs (`group`, `parent`, `chain`: a run an agent of the group started is attached
/// by them); the handler reads the rest with `ctx.agents()`. Delivered at least once and coalesced (the latest state
/// of a burst): handle it idempotently, and read the run rather than trust the order of deliveries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunChange {
    pub run_id: String,
    /// The agent's name in its plugin.
    pub agent: String,
    /// The agent's plugin.
    pub plugin: String,
    pub status: AgentRunStatus,
    pub turn: u32,
    /// The sequence number of the run's last event.
    pub last_seq: u64,
    /// The topic the start named (`RunOptions::topic`; empty: none), and its canonical key (empty: every key): only
    /// for a run this plugin's code started.
    pub topic: String,
    pub topic_key: String,
    /// The run is over: nothing more is written to it.
    pub ended: bool,
    /// How the run acts; a delegated run whose speaker changed is told here too (read the run for its `speaker`).
    pub mode: AgentMode,
    /// The group the run belongs to, as `AgentRun::group`.
    pub group: String,
    /// The agent run that started this one, as `AgentRun::parent`; `None`: a person or a plugin's code did.
    pub parent: Option<String>,
    /// The agents of the chain of hand-offs that started the run, as `AgentRun::chain`: its own agent last.
    pub chain: Vec<String>,
}

impl RunChange {
    /// Reads the hook's body (`{run_id, agent, plugin, status, turn, last_seq, topic, topic_key, ended, mode, group,
    /// parent, chain}`).
    pub(crate) fn from_json(v: &Value) -> Result<Self> {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap_or(0);
        let run_id = s("run_id");
        if run_id.is_empty() {
            return Err(Error::invalid("run_id is required"));
        }
        let status = AgentRunStatus::parse(&s("status"));
        Ok(Self {
            agent: s("agent"),
            plugin: s("plugin"),
            status,
            turn: n("turn") as u32,
            last_seq: n("last_seq"),
            topic: s("topic"),
            topic_key: s("topic_key"),
            ended: v
                .get("ended")
                .and_then(Value::as_bool)
                .unwrap_or(status.ended()),
            mode: AgentMode::parse(&s("mode")),
            // a platform of an earlier release names no group: the run is its own
            group: Some(s("group"))
                .filter(|g| !g.is_empty())
                .unwrap_or_else(|| run_id.clone()),
            parent: Some(s("parent")).filter(|p| !p.is_empty()),
            chain: v
                .get("chain")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(Value::as_str)
                        .map(str::to_string)
                        .collect()
                })
                .unwrap_or_default(),
            run_id,
        })
    }
}

/// How a run is started, when it differs from what the agent declares:
/// `RunOptions::default().session(true).timeout(Duration::from_secs(600))`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunOptions {
    engine: Option<AgentEngine>,
    model: Option<String>,
    session: Option<bool>,
    timeout: Option<Duration>,
    group: Option<String>,
    notify: bool,
    notify_link: Option<crate::notify::Link>,
    topic: Option<String>,
    topic_key: String,
    files: Vec<File>,
    on_behalf_of: Option<Id<User>>,
    mode: Option<AgentMode>,
}

impl RunOptions {
    /// How the run acts: one of the modes the agent declares (`Agent::modes`; 400 `mode_not_declared` otherwise).
    /// Unset: service mode when the agent declares it, else delegated mode. A delegated run's first speaker is the
    /// person of the context: the caller of the request, the member of the job's run, or `on_behalf_of` (400
    /// `speaker_required` without one); they must be an active person who reaches the agent's plugin and holds one
    /// of its callers (403 `speaker_not_allowed`).
    ///
    /// A start made while the plugin serves a call of a delegated run acts for the person that run serves: an agent
    /// that declares delegated mode runs in delegated mode; one that declares only service mode runs as itself, and
    /// only when that person holds one of its callers (403 `speaker_not_allowed`); its result returns to the run
    /// that started it. Either way the new run holds only the scopes both its agent and the starting run hold.
    pub fn mode(mut self, mode: AgentMode) -> Self {
        self.mode = Some(mode);
        self
    }

    /// The member the run works for (`AgentRun::on_behalf_of`). In a request or a member's job run it may name only
    /// that caller (400 `bad_request` otherwise). When the plugin itself starts the run (no caller, or
    /// `ctx.as_system(..)`) it names an active person of the workspace who reaches the plugin (400 `bad_request`
    /// otherwise): they are told of the run's end (`notify`), see the run and its events with their own sign-in and
    /// may stop it. Without it such a run works for no one, and `notify`/`notify_link` are 400 `bad_request`. In
    /// service mode it never changes what the agent may do: the agent works as its own account, with its own roles;
    /// in delegated mode they are the run's first speaker.
    pub fn on_behalf_of(mut self, user: &Id<User>) -> Self {
        self.on_behalf_of = Some(user.clone());
        self
    }

    /// Files the run is given: the plugin's own files (409 `file_unknown` otherwise), kept while the run lives. The
    /// task lists them, a line each with the name, type, size and id; the agent downloads the ones it needs.
    pub fn files(mut self, files: &[File]) -> Self {
        self.files = files.to_vec();
        self
    }

    /// The run joins this group instead of founding one: the `group` of a run this plugin's code started
    /// without one. 404 `unknown_group` when the platform no longer remembers the group's first run or another
    /// plugin's code founded it, 409 `agent_in_group` when the agent has a live run there already, 409
    /// `group_full` when the group has its eight live runs.
    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(group.into());
        self
    }

    pub fn engine(mut self, engine: AgentEngine) -> Self {
        self.engine = Some(engine);
        self
    }

    pub fn model(mut self, model: impl Into<String>) -> Self {
        self.model = Some(model.into());
        self
    }

    /// The run is a session (it waits for follow-up messages after every turn), or is not.
    pub fn session(mut self, session: bool) -> Self {
        self.session = Some(session);
        self
    }

    /// The longest the run takes, from a minute to six hours.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = Some(timeout);
        self
    }

    /// Tell the person the run works for, in their inbox, when it finishes (a run that fails or runs out of time
    /// always tells them).
    pub fn notify(mut self) -> Self {
        self.notify = true;
        self
    }

    /// Where the notification of the run's end opens: a screen or overlay of this plugin's UI (400
    /// `bad_request` when the UI has no such target or params).
    pub fn notify_link(mut self, link: crate::notify::Link) -> Self {
        self.notify_link = Some(link);
        self
    }

    /// A topic of this plugin (declared with `Plugin::topic`) the platform invalidates, for every key, whenever the run
    /// changes, as it does the topic the agent declares: how a plugin follows the runs it starts of another plugin's
    /// agent. 400 `bad_request` when the plugin declares no such topic.
    pub fn topic<K: crate::message::Message>(mut self, topic: crate::ui::Topic<K>) -> Self {
        self.topic = Some(topic.name().to_string());
        self.topic_key.clear();
        self
    }

    /// Like `topic`, for one key of it only: the screens that follow the topic for `key` re-read when the run
    /// changes, and no other (a conversation's screens, not every screen of the plugin).
    pub fn topic_key<K: crate::message::Message>(
        mut self,
        topic: crate::ui::Topic<K>,
        key: &K,
    ) -> Self {
        self.topic = Some(topic.name().to_string());
        self.topic_key = crate::ctx::canonical_key(&key.to_json());
        self
    }
}

/// An agent of the workspace the caller of the request may start a run of (`ctx.agents().available()`), as its
/// installed package describes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AvailableAgent {
    /// `<plugin>.<name>`: what `run` takes.
    pub agent: String,
    pub plugin: String,
    pub name: String,
    /// Its display name: the declared title, else its name.
    pub title: String,
    /// What it is for, in a sentence (empty: not said).
    pub description: String,
    /// Its glyph, a lucide icon name.
    pub icon: Option<String>,
    /// The engine its runs get in this workspace when a start names none: an owner's or admin's choice, else the one
    /// it declares, else its connection's; `None`: none can be resolved (it has no connection).
    pub engine: Option<String>,
    /// Its runs are sessions by its declaration.
    pub session: bool,
    /// Its plugin's title, else the plugin's id.
    pub plugin_title: String,
}

impl AvailableAgent {
    fn from_pb(a: pb::AvailableAgent) -> Self {
        let text = |s: String| Some(s).filter(|s| !s.is_empty());
        Self {
            agent: a.agent,
            plugin: a.plugin,
            name: a.name,
            title: a.title,
            description: a.description,
            icon: text(a.icon),
            engine: text(a.engine),
            session: a.session,
            plugin_title: a.plugin_title,
        }
    }
}

/// The runs of the plugin's agents (`ctx.agents()`).
pub struct Agents<'a> {
    ctx: &'a Ctx,
}

fn unexpected(what: &str) -> Error {
    Error::internal(format!("the platform answered {what} with something else"))
}

impl<'a> Agents<'a> {
    pub(crate) fn new(ctx: &'a Ctx) -> Self {
        Self { ctx }
    }

    async fn run_of(&self, what: &str, call: syscall::Call) -> Result<AgentRun> {
        match self.ctx.syscall(call).await? {
            Some(syscall_result::Result::AgentRun(r)) => Ok(AgentRun::from_pb(r)),
            _ => Err(unexpected(what)),
        }
    }

    /// Starts a run of the agent `agent` with the task `input`, as the agent declares its runs: the plugin's own
    /// agent by its name (`assistant`), or an agent of another plugin of the workspace as `<plugin>.<name>`. It
    /// founds a group (`AgentRun::group`). It is started by this request's caller, who must hold one of the agent's
    /// callers (`Agent::callers`; none: nobody may), or in a job's run by the member it runs as, likewise. With no
    /// caller (a scheduled job, a job that runs as the system, the run-change hook) or in `ctx.as_system(..)` the
    /// plugin itself starts it, as the agent's own account, with no callers to hold: its own agents only. 404
    /// `unknown_agent` when there is no such agent, 403 `missing_role` when the caller holds none of its callers, 403
    /// `missing_scope` when the caller does not carry every one of its call scopes (`Agent::call_scopes`; a person
    /// carries every scope, an agent's run only its own), 403 `forbidden` when the caller does not reach another plugin's agent's plugin or is the account of an agent, and
    /// for another plugin's agent from a job's run or without a caller. Another plugin's agent needs the capability
    /// `agents:call` naming it (`Plugin::calls_agents`), and so does each plugin whose call led to this code, unless it
    /// is the agent's own: 403 `capability_missing` otherwise.
    /// `.files(&[..])` gives the run files (`RunOptions::files`).
    pub fn run(&self, agent: &str, input: impl Into<String>) -> StartRun<'a> {
        StartRun {
            ctx: self.ctx,
            agent: agent.into(),
            input: input.into(),
            options: RunOptions::default(),
        }
    }

    /// Starts a run with another engine, model, session or time than the agent declares, or in a group the
    /// plugin's code founded (`RunOptions::group`); refused as `run` is (`capability_missing` without `agents:call` for
    /// another plugin's agent).
    pub async fn run_with(
        &self,
        agent: &str,
        input: impl Into<String>,
        options: RunOptions,
    ) -> Result<AgentRun> {
        let call = syscall::Call::AgentRun(pb::AgentRunStart {
            agent: agent.into(),
            input: input.into(),
            engine: options
                .engine
                .map(|e| e.name().to_string())
                .unwrap_or_default(),
            model: options.model.unwrap_or_default(),
            session: options.session,
            timeout_s: options
                .timeout
                .map(|t| t.as_secs().min(u32::MAX as u64) as u32)
                .unwrap_or(0),
            request_id: self.ctx.request().id(),
            group: options.group.unwrap_or_default(),
            notify: options.notify,
            notify_link: options.notify_link.as_ref().map(crate::notify::Link::wire),
            topic: options.topic.unwrap_or_default(),
            topic_key: options.topic_key,
            files: options.files.iter().map(file_to_pb).collect(),
            on_behalf_of: options
                .on_behalf_of
                .map(|u| u.to_string())
                .unwrap_or_default(),
            as_system: self.ctx.system(),
            mode: options.mode.map(AgentMode::to_pb).unwrap_or_default(),
        });
        self.run_of("agent_run", call).await
    }

    /// The agents of the workspace this request's caller may start a run of: those of the plugins they reach, this
    /// plugin's own among them, whose callers (`Agent::callers`) name a role the caller holds, sorted by plugin and
    /// name; of other plugins' agents, only those the plugin declares (`agents:call`, `Plugin::calls_agents`). 403
    /// `forbidden` outside a request of a signed-in caller and for the account of an agent.
    pub async fn available(&self) -> Result<Vec<AvailableAgent>> {
        let call = syscall::Call::AgentsAvailable(pb::AgentsAvailable {
            request_id: self.ctx.request().id(),
        });
        match self.ctx.syscall(call).await? {
            Some(syscall_result::Result::AgentsAvailable(page)) => Ok(page
                .agents
                .into_iter()
                .map(AvailableAgent::from_pb)
                .collect()),
            _ => Err(unexpected("agents_available")),
        }
    }

    /// The run; 404 `not_found` when the plugin does not see it: neither a run its code started, nor one of a group its
    /// code founded, nor a run of its agents in service mode.
    pub async fn get(&self, run_id: &str) -> Result<AgentRun> {
        let call = syscall::Call::AgentGet(pb::AgentRunGet {
            run_id: run_id.into(),
        });
        self.run_of("agent_get", call).await
    }

    /// The run, its events after the sequence number `after` (0: from the first; oldest first, at most `limit`,
    /// 0: all the run keeps) and the text being written. Answered at once: follow the agent's topic to know when
    /// to read again.
    pub async fn events(&self, run_id: &str, after: u64, limit: u32) -> Result<AgentEvents> {
        let call = syscall::Call::AgentEvents(pb::AgentRunEvents {
            run_id: run_id.into(),
            after,
            limit,
        });
        let Some(syscall_result::Result::AgentEvents(page)) = self.ctx.syscall(call).await? else {
            return Err(unexpected("agent_events"));
        };
        let events = page
            .events
            .into_iter()
            .map(|e| AgentEvent {
                seq: e.seq,
                at: e.at,
                kind: e.r#type,
                data: serde_json::from_slice(&e.json).unwrap_or_default(),
            })
            .collect();
        let partial = page.partial.unwrap_or_default();
        Ok(AgentEvents {
            run: AgentRun::from_pb(page.run.ok_or_else(|| unexpected("agent_events"))?),
            events,
            partial: AgentPartial {
                rev: partial.rev,
                messages: partial
                    .messages
                    .into_iter()
                    .map(|m| AgentPartialMessage {
                        message_id: m.message_id,
                        text: m.text,
                    })
                    .collect(),
            },
        })
    }

    /// The recent runs the plugin sees (its code started them, they belong to a group its code founded, or they are its
    /// agents' runs in service mode), newest first: of one agent
    /// (`Some("assistant")`, or `Some("<plugin>.<name>")` of another plugin's) or of all, at most `limit` (0: 50;
    /// the platform keeps 200).
    pub async fn list(&self, agent: Option<&str>, limit: u32) -> Result<Vec<AgentRun>> {
        self.runs(pb::AgentRunList {
            agent: agent.unwrap_or_default().into(),
            limit,
            group: String::new(),
        })
        .await
    }

    /// The runs of one group the plugin sees (`AgentRun::group`), newest first: who works together on one
    /// conversation. Of a group its code founded, every run, whichever agent and however it joined.
    pub async fn group(&self, group: &str) -> Result<Vec<AgentRun>> {
        self.runs(pb::AgentRunList {
            agent: String::new(),
            limit: 0,
            group: group.into(),
        })
        .await
    }

    async fn runs(&self, list: pb::AgentRunList) -> Result<Vec<AgentRun>> {
        match self.ctx.syscall(syscall::Call::AgentRuns(list)).await? {
            Some(syscall_result::Result::AgentRuns(page)) => {
                Ok(page.runs.into_iter().map(AgentRun::from_pb).collect())
            }
            _ => Err(unexpected("agent_runs")),
        }
    }

    /// Sends a follow-up message to a run that has not ended, as whoever starts runs in this context (`run`); the
    /// sequence number of the input. `.files(&[..])` gives the run more files, as `RunOptions::files` does. A caller
    /// or member must hold one of the run's agent's callers (`Agent::callers`): 403 `missing_role` otherwise, and
    /// carry its call scopes (`Agent::call_scopes`): 403 `missing_scope` otherwise; the plugin itself writes to the runs of its own agents only (403 `forbidden` otherwise), as the agent's account.
    /// 409 `run_ended` when the run is over. A run of another plugin's agent takes messages only from a plugin that
    /// declares the capability `agents:call` naming it (`Plugin::calls_agents`), as `run` starts it: 403
    /// `capability_missing` otherwise.
    ///
    /// Delegated mode: the person of this request (its caller, also in `ctx.as_system(..)`) wrote the message and
    /// is its speaker: the turn that serves it acts for them. Forward each person's message in that person's own
    /// request. Without a person (a job, the run-change hook) name them with `.on_behalf_of(..)` (400
    /// `speaker_required` otherwise). They must be an active person who reaches the agent's plugin and holds one of
    /// its callers (403 `speaker_not_allowed`). Sent from a call of another delegated run, the message is that run's
    /// speaker's and is taken only by a run serving the same person (409 `mode_mismatch` otherwise, as for a message
    /// into a service-mode run working for someone else). 429 `run_busy` when 50 inputs wait already. Each turn
    /// serves the inputs of one person, in the order they came; the speaker changes only between turns. The turn
    /// holds only the scopes both the agent and every input of it hold (a person's input: the agent's).
    pub fn send(&self, run_id: &str, text: impl Into<String>) -> SendInput<'a> {
        SendInput {
            ctx: self.ctx,
            run_id: run_id.into(),
            text: text.into(),
            files: vec![],
            on_behalf_of: None,
        }
    }

    /// Stops the run now; a run that ended stays as it is.
    pub async fn cancel(&self, run_id: &str) -> Result<AgentRun> {
        let call = syscall::Call::AgentCancel(pb::AgentRunCancel {
            run_id: run_id.into(),
        });
        self.run_of("agent_cancel", call).await
    }

    /// Ends a session after the turn in progress.
    pub async fn close(&self, run_id: &str) -> Result<AgentRun> {
        let call = syscall::Call::AgentClose(pb::AgentRunClose {
            run_id: run_id.into(),
        });
        self.run_of("agent_close", call).await
    }
}

fn file_to_pb(f: &File) -> pb::File {
    pb::File {
        id: f.id.clone(),
        name: f.name.clone(),
        content_type: f.content_type.clone(),
        size: f.size,
    }
}

/// A run being started (`ctx.agents().run(agent, input)`); `.await` starts it.
pub struct StartRun<'a> {
    ctx: &'a Ctx,
    agent: String,
    input: String,
    options: RunOptions,
}

impl StartRun<'_> {
    /// Files the run is given (`RunOptions::files`).
    pub fn files(mut self, files: &[File]) -> Self {
        self.options = self.options.files(files);
        self
    }
}

impl<'a> IntoFuture for StartRun<'a> {
    type Output = Result<AgentRun>;
    type IntoFuture = BoxFuture<'a, Result<AgentRun>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            Agents::new(self.ctx)
                .run_with(&self.agent, self.input, self.options)
                .await
        })
    }
}

/// A follow-up message being sent to a run (`ctx.agents().send(run_id, text)`); `.await` sends it and answers the
/// sequence number of the input.
pub struct SendInput<'a> {
    ctx: &'a Ctx,
    run_id: String,
    text: String,
    files: Vec<File>,
    on_behalf_of: Option<Id<User>>,
}

impl SendInput<'_> {
    /// Files the run is given with the message: the plugin's own files (409 `file_unknown` otherwise), kept while
    /// the run lives.
    pub fn files(mut self, files: &[File]) -> Self {
        self.files = files.to_vec();
        self
    }

    /// Delegated mode, from code with no person (a job, the run-change hook): the person who wrote the message, its
    /// speaker. With a caller of the request it may name only that caller (400 `bad_request` otherwise).
    pub fn on_behalf_of(mut self, user: &Id<User>) -> Self {
        self.on_behalf_of = Some(user.clone());
        self
    }
}

impl<'a> IntoFuture for SendInput<'a> {
    type Output = Result<u64>;
    type IntoFuture = BoxFuture<'a, Result<u64>>;

    fn into_future(self) -> Self::IntoFuture {
        Box::pin(async move {
            let call = syscall::Call::AgentSend(pb::AgentRunSend {
                run_id: self.run_id,
                text: self.text,
                request_id: self.ctx.request().id(),
                files: self.files.iter().map(file_to_pb).collect(),
                as_system: self.ctx.system(),
                on_behalf_of: self.on_behalf_of.map(|u| u.to_string()).unwrap_or_default(),
            });
            match self.ctx.syscall(call).await? {
                Some(syscall_result::Result::AgentInput(i)) => Ok(i.seq),
                _ => Err(unexpected("agent_send")),
            }
        })
    }
}
