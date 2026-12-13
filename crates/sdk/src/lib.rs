//! The celobus plugin SDK for Rust.
//!
//! A plugin is plain Rust: `#[derive(Message)]` and `#[derive(Entity)]` on its types, builder calls for
//! its identity and endpoints, and `async fn(Ctx, XRequest) -> Result<Y>` handlers. `serve()` prints the
//! descriptor with `--describe`, otherwise keeps a session with the platform
//! (at `$CELOBUS_ADDR`) and serves the endpoints as `POST /<id>.v1.<Service>/<Name>`
//! with JSON bodies in the protobuf JSON mapping, and the raw endpoints (`Plugin::raw`) at the same kind of path
//! with the HTTP request as it came.
//!
//! ```no_run
//! use celobus_sdk::prelude::*;
//!
//! pub const CLERK: Role = Role::new("clerk").title("Order clerk");
//!
//! #[derive(Message, Clone, Debug)]
//! pub struct HelloRequest { pub name: String }
//! #[derive(Message, Clone, Debug)]
//! pub struct HelloReply { pub text: String }
//!
//! async fn hello(_ctx: Ctx, req: HelloRequest) -> Result<HelloReply> {
//!     Ok(HelloReply { text: format!("Hello, {}!", req.name) })
//! }
//!
//! fn main() {
//!     Plugin::new("hello", env!("CARGO_PKG_VERSION"))
//!         .title("Hello")
//!         .role(CLERK)
//!         .endpoint(Endpoint::new(hello).roles([CLERK]).describe("Greets."))
//!         .serve()
//! }
//! ```

extern crate self as celobus_sdk;

pub mod access;
pub mod agents;
pub mod connections;
#[cfg(test)]
mod connections_tests;
pub mod ctx;
pub mod db;
#[cfg(test)]
mod db_tests;
pub mod descriptor;
pub mod endpoint;
pub mod error;
pub mod files;
#[cfg(test)]
mod files_tests;
pub mod geo;
#[cfg(test)]
mod history_tests;
pub mod http;
pub mod identity;
pub mod introspect;
pub mod jobs;
#[cfg(test)]
mod jobs_tests;
pub mod lake;
#[cfg(test)]
mod lake_model_tests;
#[cfg(test)]
mod lake_tests;
#[cfg(test)]
mod load_tests;
pub mod message;
pub mod notify;
#[cfg(test)]
mod notify_tests;
pub mod platform;
pub mod plugin;
pub mod query;
pub mod runlog;
mod session;
pub mod settings;
#[cfg(test)]
mod settings_tests;
pub mod sql;
pub mod texts;
pub mod types;
pub mod ui;
pub mod webhook;
pub mod workspace;
#[cfg(test)]
mod workspace_tests;

pub use agents::{
    AgentActor, AgentEvent, AgentEvents, AgentPartial, AgentPartialMessage, AgentRun,
    AgentRunError, AgentRunStatus, AvailableAgent, RunChange, RunOptions, SendInput, StartRun,
};
pub use celobus_sdk_derive::{Entity, LakeTable, Message, View};
pub use connections::ConnectionAuth;
pub use ctx::{Caller, CallerActor, CallerKind, Ctx, PluginInfo, RequestInfo};
pub use db::{
    Aggregate, Db, Filter, Find, Get, Grouped, Include, Inverse, Nav, Order, Page, Patch, Row, Tx,
    TxDb, TxOptions,
};
pub use descriptor::{DescribeError, DescribeErrors, Descriptor};
pub use endpoint::{Auth, Endpoint, Idempotency, Method, Raw};
pub use error::{Error, ErrorClass, ErrorCode, HeldCount, Result};
pub use files::{FileInfo, FileReader, FileWriter, Files};
pub use http::{BodyFormat, Form, HttpRequest, HttpResponse};
pub use identity::{
    Agent, AgentEngine, AgentMode, Capability, Connection, ConnectionKind, DefaultFor, OAuth, Role,
    Scope,
};
pub use jobs::{Enqueued, Job, JobInfo, Jobs, Retry, RunState};
pub use lake::{
    Lake, LakeColumn, LakeRows, LakeSql, Layer, Load, Loaded, Model, OnDuplicate, Refresh,
    RefreshPolicy, Refreshed, Snapshot, Ticket, TicketState, TicketStatus, VisibilityToken,
    Visible, WaitVisible, Written,
};
pub use message::{Call, Entity, Enum, FieldValue, Message};
pub use notify::Notifications;
pub use plugin::Plugin;
pub use query::Query;
pub use runlog::run_log_layer;
pub use settings::{Secret, Settings, SettingsChange};
pub use sql::{Exported, Read, Sql};
pub use texts::{Text, TextArg, TextRef};
pub use types::{Date, Decimal, File, Id, Json, Timestamp, Uuid};
pub use workspace::{
    CreatedGroup, Invitation, InvitationsCreated, SkippedInvitation, Workspace, WorkspaceReply,
};

/// `use celobus_sdk::prelude::*;`: everything a plugin file needs.
pub mod prelude {
    pub use crate::access::{Access, Grant, Perm, Rel, Relation};
    pub use crate::agents::{
        AgentEvent, AgentEvents, AgentRun, AgentRunStatus, AvailableAgent, RunChange, RunOptions,
    };
    pub use crate::connections::ConnectionAuth;
    pub use crate::ctx::{Caller, CallerActor, CallerKind, Ctx};
    pub use crate::db::{Filter, Page, Patch, Row, Tx, TxOptions};
    pub use crate::endpoint::{Auth, Endpoint, Idempotency, Method, Raw};
    pub use crate::error::{Error, ErrorClass, ErrorCode, Result};
    pub use crate::files::{FileInfo, FileReader, FileWriter};
    pub use crate::http::{BodyFormat, Form, HttpRequest, HttpResponse};
    pub use crate::identity::{
        Agent, AgentEngine, AgentMode, Capability, Connection, ConnectionKind, DefaultFor, OAuth,
        Role, Scope,
    };
    pub use crate::introspect::{
        AccessExplain, AccessHolder, AccessList, AccessPerm, AccessReason, HolderKind, ReasonKind,
        Who,
    };
    pub use crate::jobs::{Job, Retry};
    pub use crate::lake::{
        LakeTable, Layer, Load, Model, OnDuplicate, RefreshPolicy, VisibilityToken,
    };
    pub use crate::message::{Call, Entity, Enum, Message};
    pub use crate::platform;
    pub use crate::plugin::Plugin;
    pub use crate::query::{ColumnCompare, Spatial, View, days_ago};
    pub use crate::settings::{Secret, Settings, SettingsChange};
    pub use crate::sql::{Exported, Read, Sql};
    pub use crate::texts::{Text, TextArg};
    pub use crate::types::{Date, Decimal, File, Id, Json, Timestamp, Uuid};
    pub use celobus_sdk_derive::{Entity, LakeTable, Message, View};
    /// `read_to_end`, `write_all` and the rest on a file's reader and writer.
    pub use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _};
}

/// Used by the code the derives generate; not a public API.
#[doc(hidden)]
pub mod __private {
    pub use crate::db::Row;
    pub use crate::error::{Error, Result};
    pub use crate::lake::{LakeTable, Layer};
    pub use crate::message::{
        Call, Entity, EntityInfo, Enum, FieldType, FieldValue, HistoryInfo, IndexInfo, Message,
        MessageInfo, Registry, decode_enum, decode_field, encode_field, encode_field_trimmed,
        object,
    };
    pub use crate::query::{Nullable, QueryRow, Queryable};
    pub use crate::types::{Id, Uuid};
    pub use serde;
    pub use serde_json::{Map, Value};
}
