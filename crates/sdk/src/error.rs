//! Runtime errors: one `Error` type, mapped to an HTTP status and `{"code", "message", "details"}`.

use std::borrow::Cow;
use std::fmt;

use serde_json::{Map, Value};

/// The result of a handler and of every `ctx` call.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// An error a handler returns: a status, a stable code, a message and details.
///
/// `invalid` 400 (with `details.fields`), `unauthenticated` 401, `forbidden` 403, `not_found` 404,
/// `conflict` 409, a domain error (`ErrorCode::error`) with its own code and status, `unavailable` 503,
/// `deadline_exceeded` 504, `internal` 500 (its message is logged, never sent). `?` on an
/// `anyhow::Error`, an I/O or a JSON error gives `internal`.
///
/// In a job's handler an error fails the attempt, and the run is retried unless the error is permanent
/// ([`Error::is_permanent`]): [`Error::permanent`], an error marked with [`Error::into_permanent`], a refusal the
/// platform classes permanent ([`Error::class`]: `lake_duplicate_key`, the size limits, …), or an input-class error
/// (`invalid`, `not_found`, `permission_denied`, `payload_invalid`).
#[derive(Debug, Clone)]
pub struct Error {
    status: u16,
    code: Cow<'static, str>,
    message: String,
    details: Map<String, Value>,
    permanent: bool,
    class: ErrorClass,
}

/// What a refusal of the platform says about calling again ([`Error::class`]).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum ErrorClass {
    /// Not said: the plugin's own error, or a refusal the platform does not class (judge it by its code).
    #[default]
    Unspecified,
    /// The call may succeed later (`unavailable`, `lake_busy`, `lake_time_limit`).
    Transient,
    /// The same call fails the same way again (`invalid`, `lake_duplicate_key`, `lake_model_duplicate`,
    /// `lake_model_parse`, the size limits such as `lake_rows_limit`): a job's run failing with it is not retried.
    Permanent,
    /// The plugin called too often: the call may succeed after a pause.
    Throttled,
}

impl ErrorClass {
    pub(crate) fn from_wire(v: i32) -> Self {
        match celobus_proto::ErrorClass::try_from(v) {
            Ok(celobus_proto::ErrorClass::Transient) => Self::Transient,
            Ok(celobus_proto::ErrorClass::Permanent) => Self::Permanent,
            Ok(celobus_proto::ErrorClass::Throttled) => Self::Throttled,
            _ => Self::Unspecified,
        }
    }
}

/// How many rows of the entity [`Error::held_by`] names refer to a row whose deletion was refused
/// ([`Error::held_count`]): those not deleted, and those in the trash (a soft-delete entity's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldCount {
    pub live: u64,
    pub deleted: u64,
}

/// The codes of input-class errors: a job's attempt failing with one of them is not retried.
const PERMANENT_CODES: &[&str] = &[
    "invalid",
    "not_found",
    "permission_denied",
    "payload_invalid",
];

impl Error {
    /// An error with any status and code (prefer the constructors below).
    pub fn new(
        status: u16,
        code: impl Into<Cow<'static, str>>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            status,
            code: code.into(),
            message: message.into(),
            details: Map::new(),
            permanent: false,
            class: ErrorClass::Unspecified,
        }
    }

    /// 422 `permanent`: in a job, the attempt fails and the run is not retried (bad input that a retry cannot fix).
    pub fn permanent(message: impl Into<String>) -> Self {
        Self::new(422, "permanent", message).into_permanent()
    }

    /// The same error, marked permanent: a job's run that fails with it is not retried.
    pub fn into_permanent(mut self) -> Self {
        self.permanent = true;
        self
    }

    /// Whether a job's run that fails with this error is not retried: marked permanent, a refusal the platform
    /// classes permanent, or an input-class error (`invalid`, `not_found`, `permission_denied`, `payload_invalid`).
    pub fn is_permanent(&self) -> bool {
        self.permanent
            || self.class == ErrorClass::Permanent
            || PERMANENT_CODES.contains(&self.code.as_ref())
    }

    /// What the platform said of calling again, when it refused a call ([`ErrorClass::Unspecified`] for the plugin's
    /// own errors and the refusals it does not class).
    pub fn class(&self) -> ErrorClass {
        self.class
    }

    /// The same error with the class the platform gave its refusal.
    pub(crate) fn with_class(mut self, class: ErrorClass) -> Self {
        self.class = class;
        self
    }

    /// `lake_duplicate_key`, `lake_model_duplicate`: the first taken keys (each its values as text, in the order of
    /// the table's key columns), from `details.keys`; empty for other errors.
    pub fn duplicate_keys(&self) -> Vec<Vec<String>> {
        self.details
            .get("keys")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .map(|k| {
                k.as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| p.as_str().unwrap_or_default().to_string())
                    .collect()
            })
            .collect()
    }

    /// `lake_duplicate_key`, `lake_model_duplicate`: how many keys were taken in all (`details.duplicates`).
    pub fn duplicates(&self) -> u64 {
        self.details
            .get("duplicates")
            .and_then(Value::as_u64)
            .unwrap_or(0)
    }

    /// `conflict` (409: a deletion for good of a row that refs of another entity hold, their `on_delete` `restrict`
    /// or `no_action`): the referring entity, `<plugin>.<entity>` (`details.held_by`); `None` for other errors.
    pub fn held_by(&self) -> Option<&str> {
        self.details.get("held_by").and_then(Value::as_str)
    }

    /// With [`Error::held_by`]: how many of that entity's rows refer to the row, those not deleted and those in the
    /// trash (`details.count`); `None` when the caller may not read that entity, and for other errors.
    pub fn held_count(&self) -> Option<HeldCount> {
        let c = self.details.get("count")?;
        Some(HeldCount {
            live: c.get("live").and_then(Value::as_u64).unwrap_or(0),
            deleted: c.get("deleted").and_then(Value::as_u64).unwrap_or(0),
        })
    }

    /// 400 `invalid`; name the fields with [`Error::field`].
    pub fn invalid(message: impl Into<String>) -> Self {
        Self::new(400, "invalid", message)
    }

    /// 401 `unauthenticated`.
    pub fn unauthenticated(message: impl Into<String>) -> Self {
        Self::new(401, "unauthenticated", message)
    }

    /// 403 `forbidden`.
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(403, "forbidden", message)
    }

    /// 404 `not_found`.
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(404, "not_found", message)
    }

    /// 409 `conflict`.
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(409, "conflict", message)
    }

    /// 503 `unavailable`: the platform, or an outside service the plugin calls, did not answer.
    pub fn unavailable(message: impl fmt::Display) -> Self {
        Self::new(503, "unavailable", message.to_string())
    }

    /// 504 `deadline_exceeded`.
    pub fn deadline_exceeded(message: impl Into<String>) -> Self {
        Self::new(504, "deadline_exceeded", message)
    }

    /// 500 `internal`: the message is logged, the caller gets "internal error".
    pub fn internal(message: impl fmt::Display) -> Self {
        Self::new(500, "internal", message.to_string())
    }

    /// Adds `details.fields[path] = message` (an `invalid` error names the fields it is about).
    pub fn field(mut self, path: impl Into<String>, message: impl Into<String>) -> Self {
        let fields = self
            .details
            .entry("fields")
            .or_insert_with(|| Value::Object(Map::new()));
        if let Value::Object(fields) = fields {
            fields.insert(path.into(), Value::String(message.into()));
        }
        self
    }

    /// Adds a detail (`details[key] = value`).
    pub fn detail(mut self, key: impl Into<String>, value: impl Into<Value>) -> Self {
        self.details.insert(key.into(), value.into());
        self
    }

    pub fn status(&self) -> u16 {
        self.status
    }

    pub fn code(&self) -> &str {
        &self.code
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub fn details(&self) -> &Map<String, Value> {
        &self.details
    }

    /// The `invalid` error's field messages (`details.fields`).
    pub fn fields(&self) -> impl Iterator<Item = (&str, &str)> {
        self.details
            .get("fields")
            .and_then(Value::as_object)
            .into_iter()
            .flatten()
            .filter_map(|(k, v)| Some((k.as_str(), v.as_str()?)))
    }

    /// The wire body: `{"code", "message", "details"}`; an internal error's message is hidden.
    pub fn body(&self) -> Value {
        let message = if self.status >= 500 && self.code == "internal" {
            "internal error".to_string()
        } else {
            self.message.clone()
        };
        serde_json::json!({
            "code": self.code,
            "message": message,
            "details": Value::Object(self.details.clone()),
        })
    }

    /// An error answer of another plugin (`ctx.call`): its status and its `{"code", "message",
    /// "details"}` body, kept as they are.
    pub(crate) fn from_answer(status: u16, body: &[u8]) -> Self {
        let parsed: Option<Map<String, Value>> = serde_json::from_slice(body).ok();
        match parsed {
            Some(obj) if obj.get("code").and_then(Value::as_str).is_some() => {
                let code = obj["code"].as_str().unwrap_or_default().to_string();
                let message = obj
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                let mut err = Self::new(status, code, message);
                if let Some(Value::Object(details)) = obj.get("details") {
                    err.details = details.clone();
                }
                err
            }
            _ => Self::new(
                status,
                default_code(status),
                String::from_utf8_lossy(body)
                    .chars()
                    .take(500)
                    .collect::<String>(),
            ),
        }
    }
}

fn default_code(status: u16) -> &'static str {
    match status {
        400 => "invalid",
        401 => "unauthenticated",
        403 => "forbidden",
        404 => "not_found",
        409 => "conflict",
        503 => "unavailable",
        504 => "deadline_exceeded",
        _ => "internal",
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {}: {}", self.status, self.code, self.message)
    }
}

impl std::error::Error for Error {}

impl From<anyhow::Error> for Error {
    fn from(e: anyhow::Error) -> Self {
        Self::internal(format!("{e:#}"))
    }
}

/// An I/O error, `internal`; an SDK error carried through I/O (a file's reader or writer) comes back as it was.
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        if e.get_ref().is_some_and(|inner| inner.is::<Error>()) {
            return match e.into_inner().map(|inner| inner.downcast::<Error>()) {
                Some(Ok(err)) => *err,
                _ => Self::internal("an I/O error"),
            };
        }
        Self::internal(e)
    }
}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Self::internal(e)
    }
}

/// A domain error of the plugin: a code and the status it answers with (400–422).
///
/// ```
/// use celobus_sdk::prelude::*;
/// pub const NOT_CANCELLABLE: ErrorCode = ErrorCode::new("not_cancellable", 409).describe("The order is no longer placed.");
/// let err = NOT_CANCELLABLE.error("order SO-1 is shipped");
/// assert_eq!((err.status(), err.code()), (409, "not_cancellable"));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ErrorCode {
    code: &'static str,
    status: u16,
    description: &'static str,
}

impl ErrorCode {
    pub const fn new(code: &'static str, status: u16) -> Self {
        Self {
            code,
            status,
            description: "",
        }
    }

    /// 400.
    pub const fn invalid(code: &'static str) -> Self {
        Self::new(code, 400)
    }

    /// 403.
    pub const fn forbidden(code: &'static str) -> Self {
        Self::new(code, 403)
    }

    /// 404.
    pub const fn not_found(code: &'static str) -> Self {
        Self::new(code, 404)
    }

    /// 409.
    pub const fn conflict(code: &'static str) -> Self {
        Self::new(code, 409)
    }

    /// 422.
    pub const fn unprocessable(code: &'static str) -> Self {
        Self::new(code, 422)
    }

    pub const fn describe(mut self, description: &'static str) -> Self {
        self.description = description;
        self
    }

    pub const fn code(&self) -> &'static str {
        self.code
    }

    pub const fn status(&self) -> u16 {
        self.status
    }

    pub const fn description(&self) -> &'static str {
        self.description
    }

    /// The error, with this code and status.
    pub fn error(&self, message: impl Into<String>) -> Error {
        Error::new(self.status, self.code, message)
    }
}
