//! The credentials of the plugin's `api` connections (`ctx.connection(name)`): what a call to
//! the outside API sends, fresh.

use std::collections::BTreeMap;

use celobus_proto as pb;
use pb::{syscall, syscall_result};

use crate::ctx::Ctx;
use crate::error::{Error, Result};

/// What the platform refuses `ctx.connection(..)` with besides `unavailable`, and the status each code answers.
pub(crate) const CONNECTION_REFUSALS: &[(&str, u16)] = &[
    ("unknown_connection", 404),
    ("not_set_up", 409),
    ("needs_sign_in", 409),
];

/// The credentials of a connection, fresh: the URL of the API and every header a call to it sends (the auth's
/// `Authorization`, the secret headers and the plain ones). Never log them.
#[derive(Clone, PartialEq, Eq)]
pub struct ConnectionAuth {
    /// The connection as asked: `github`, or `jira.cloud` of a dependency.
    pub name: String,
    /// The API's URL in effect (an owner's or admin's, else the declared one); empty: none set.
    pub base_url: String,
    /// The headers a call sends, by name.
    pub headers: BTreeMap<String, String>,
    /// When the headers stop being good, in unix milliseconds; 0: no expiry. Ask again before then, or after the
    /// API answers 401.
    pub expires_at_ms: i64,
}

impl std::fmt::Debug for ConnectionAuth {
    // the header values are secrets: only their names are shown
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConnectionAuth")
            .field("name", &self.name)
            .field("base_url", &self.base_url)
            .field("headers", &self.headers.keys().collect::<Vec<_>>())
            .field("expires_at_ms", &self.expires_at_ms)
            .finish()
    }
}

impl Ctx {
    /// The credentials of an `api` connection, fresh: `<name>` of one of the plugin's connections, or
    /// `<dependency>.<name>` of one it declares with `Plugin::uses_connection`. A connection on OAuth 2.0 is
    /// refreshed by the platform; the plugin never sees a refresh token or a client secret. The plugin's code calls
    /// the API itself:
    ///
    /// ```no_run
    /// # use celobus_sdk::prelude::*;
    /// # async fn repos(ctx: Ctx) -> Result<()> {
    /// let gh = ctx.connection("github").await?;
    /// let url = format!("{}/user/repos", gh.base_url);
    /// let auth = gh.headers.get("Authorization"); // "Bearer …"
    /// # let _ = (url, auth);
    /// # Ok(())
    /// # }
    /// ```
    ///
    /// The caller of the request or job run must hold one of the connection's roles (`Connection::roles`; a
    /// dependency's connection: one of the roles the dependency lists); code with no caller (a schedule, a job run as
    /// the system) always may.
    ///
    /// Errors: 404 `unknown_connection` (not a connection the plugin may read), 403 `missing_role` (the caller holds
    /// none of the connection's roles), 409 `not_set_up` (an owner or admin has not filled it in), 409
    /// `needs_sign_in` (an owner or admin has to sign in to it again: tell the person so), 503 `cancelled` (the
    /// request or run has ended), 503 `unavailable` (try again in a moment).
    pub async fn connection(&self, name: &str) -> Result<ConnectionAuth> {
        let call = syscall::Call::Connection(pb::ConnectionGet {
            name: name.into(),
            request_id: self.request().id(),
        });
        let answer = self.syscall(call).await.map_err(|e| {
            // an `unavailable` refusal comes as `unavailable: <why>`: keep the why
            match e.message().strip_prefix("unavailable: ") {
                Some(why) if e.code() == "unavailable" => Error::unavailable(why),
                _ => e,
            }
        })?;
        let Some(syscall_result::Result::Connection(c)) = answer else {
            return Err(Error::internal(
                "the platform answered connection with something else",
            ));
        };
        Ok(ConnectionAuth {
            name: if c.name.is_empty() {
                name.to_string()
            } else {
                c.name
            },
            base_url: c.base_url,
            headers: c.headers.into_iter().collect(),
            expires_at_ms: c.expires_at_ms,
        })
    }
}
