//! `ctx.workspace()`: workspace operations — invitations, groups, role grants — done as the caller of the request.
//!
//! An operation is done as the person who called, never as the plugin: their workspace permissions apply (an admin's,
//! or those of an owner), and the workspace's audit log names them, the plugin and, when the call comes from an agent's
//! run, the chain of agents it came through. From a delegated run it is done for the person the run acts for (the
//! speaker), by their own base role and permissions; the agent's own workspace permissions add nothing. The plugin
//! declares each operation
//! it does (`Plugin::workspace_operation`); one it does not declare, and any call without a signed-in caller (a job,
//! `ctx.as_system(..)`), is 403 `forbidden`. Each call is kept under a key, the request and the call's place in it (or
//! the plugin's own: `Workspace::call_with_key`): a repeated key answers the first result for 24 hours.
//!
//! ```no_run
//! # use celobus_sdk::prelude::*;
//! # async fn onboard(ctx: Ctx, team: Id<platform::Group>, user: Id<platform::User>) -> Result<()> {
//! // Plugin::new(..).workspace_operation("groups_add_member").workspace_operation("invitations_create")
//! ctx.workspace().groups().add_member(&team, &user).await?;
//! let sent = ctx
//!     .workspace()
//!     .invitations()
//!     .create(["sarah@example.com"], Role::WORKSPACE_MEMBER, [], [team])
//!     .await?;
//! # let _ = sent;
//! # Ok(())
//! # }
//! ```
//!
//! The operation's own refusals come back as errors with its status and code (`forbidden`, `not_found`, `taken`,
//! `seat_limit`, …). 503 `unavailable` means the outcome is unknown: the operation may have been done.

use celobus_proto as pb;
use pb::{syscall, syscall_result};
use serde_json::{Value, json};

use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::identity::Role;
use crate::platform::{Group, User};
use crate::types::Id;

/// What a workspace operation answered (`Workspace::call`): its HTTP status (2xx) and its body.
#[derive(Debug, Clone, PartialEq)]
pub struct WorkspaceReply {
    pub status: u16,
    pub body: Value,
}

/// One invitation sent (`Invitations::create`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invitation {
    pub id: String,
    pub email: String,
    /// The base role the person gets: `member` or `admin`.
    pub role: String,
    /// When it expires, RFC 3339.
    pub expires_at: String,
}

/// An address not invited (`Invitations::create`), and why: `invalid`, `member` (already a member) or `invited`
/// (already invited).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkippedInvitation {
    pub email: String,
    pub reason: String,
}

/// What `Invitations::create` did: the invitations sent and the addresses skipped.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InvitationsCreated {
    pub invited: Vec<Invitation>,
    pub skipped: Vec<SkippedInvitation>,
}

/// A group `Groups::create` made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreatedGroup {
    pub id: Id<Group>,
    pub name: String,
}

/// Workspace operations as the caller of the request (`ctx.workspace()`).
pub struct Workspace<'a> {
    ctx: &'a Ctx,
}

impl<'a> Workspace<'a> {
    pub(crate) fn new(ctx: &'a Ctx) -> Self {
        Self { ctx }
    }

    /// Invitations: `create`, `revoke`.
    pub fn invitations(&self) -> Invitations<'a> {
        Invitations { ctx: self.ctx }
    }

    /// Groups: `create`, `rename`, `delete`, `add_member`, `remove_member`.
    pub fn groups(&self) -> Groups<'a> {
        Groups { ctx: self.ctx }
    }

    /// Role grants: `grant`, `revoke`.
    pub fn access(&self) -> Access<'a> {
        Access { ctx: self.ctx }
    }

    /// Any workspace operation the plugin declares, by its name (`groups_list`, `members_access`, …) with its input:
    /// a JSON object of its path's placeholders and its body's fields, as the workspace API describes the operation.
    /// A status other than 2xx is an error with the operation's status and code.
    pub async fn call(&self, operation: &str, input: Value) -> Result<WorkspaceReply> {
        call_keyed(self.ctx, operation, input, String::new()).await
    }

    /// `call` with an idempotency key of the plugin's: a repeated key answers the first call's result for 24 hours
    /// (`call` keys each call by the request and the call's place in it). After 503 `unavailable` (the outcome is
    /// unknown), calling again with the same key answers what was done.
    pub async fn call_with_key(
        &self,
        operation: &str,
        input: Value,
        idempotency_key: &str,
    ) -> Result<WorkspaceReply> {
        call_keyed(self.ctx, operation, input, idempotency_key.into()).await
    }
}

async fn call(ctx: &Ctx, operation: &str, input: Value) -> Result<WorkspaceReply> {
    call_keyed(ctx, operation, input, String::new()).await
}

async fn call_keyed(
    ctx: &Ctx,
    operation: &str,
    input: Value,
    idempotency_key: String,
) -> Result<WorkspaceReply> {
    if !ctx.system().is_empty() {
        return Err(Error::forbidden(format!(
            "{operation}: a workspace operation is done as the caller of the request, never in ctx.as_system(..)"
        )));
    }
    if !input.is_object() {
        return Err(Error::invalid(format!(
            "the input of {operation} is a JSON object"
        )));
    }
    let request = pb::WorkspaceCall {
        operation: operation.into(),
        input_json: input.to_string(),
        idempotency_key,
        request_id: ctx.request().id(),
    };
    let Some(syscall_result::Result::WorkspaceCall(r)) =
        ctx.syscall(syscall::Call::WorkspaceCall(request)).await?
    else {
        return Err(Error::internal(
            "the platform answered workspace_call with something else",
        ));
    };
    let status = u16::try_from(r.status).unwrap_or(500);
    if !(200..300).contains(&status) {
        return Err(Error::from_answer(status, r.body_json.as_bytes()));
    }
    let body = if r.body_json.trim().is_empty() {
        Value::Object(Default::default())
    } else {
        serde_json::from_str(&r.body_json).map_err(|e| {
            Error::internal(format!("{operation} answered a body that is not JSON: {e}"))
        })?
    };
    Ok(WorkspaceReply { status, body })
}

/// A role as the workspace names it: `<plugin>.<role>` (this plugin's own by its name).
fn role_name(ctx: &Ctx, role: &Role) -> String {
    role.full_name(ctx.plugin().id())
}

fn text(v: &Value, key: &str) -> String {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string()
}

/// Invitations as the caller (`ctx.workspace().invitations()`); the caller needs the permission to invite.
pub struct Invitations<'a> {
    ctx: &'a Ctx,
}

impl Invitations<'_> {
    /// Invites people by email, 1 to 20 addresses (`invitations_create`): each invitation is mailed, reserves a seat
    /// and expires after 30 days. `role` is the base role they get, `Role::WORKSPACE_MEMBER` or
    /// `Role::WORKSPACE_ADMIN` (only an owner invites admins); `grants` the plugin roles they get on accepting (this
    /// plugin's by their constant, another plugin's as `Role::new("crm.manager")`); `groups` the groups they join.
    /// Answers the invitations sent and the addresses skipped (invalid, already members, already invited).
    pub async fn create<S: Into<String>>(
        &self,
        emails: impl IntoIterator<Item = S>,
        role: Role,
        grants: impl IntoIterator<Item = Role>,
        groups: impl IntoIterator<Item = Id<Group>>,
    ) -> Result<InvitationsCreated> {
        let base = match role.name() {
            "workspace.member" => "member",
            "workspace.admin" => "admin",
            other => other,
        };
        let input = json!({
            "emails": emails.into_iter().map(Into::into).collect::<Vec<String>>(),
            "role": base,
            "grants": grants.into_iter().map(|r| role_name(self.ctx, &r)).collect::<Vec<_>>(),
            "groups": groups.into_iter().map(|g| g.to_string()).collect::<Vec<_>>(),
        });
        let reply = call(self.ctx, "invitations_create", input).await?;
        let list = |key: &str| {
            reply
                .body
                .get(key)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        Ok(InvitationsCreated {
            invited: list("invited")
                .iter()
                .map(|i| Invitation {
                    id: text(i, "id"),
                    email: text(i, "email"),
                    role: text(i, "role"),
                    expires_at: text(i, "expires_at"),
                })
                .collect(),
            skipped: list("skipped")
                .iter()
                .map(|i| SkippedInvitation {
                    email: text(i, "email"),
                    reason: text(i, "reason"),
                })
                .collect(),
        })
    }

    /// Revokes a pending invitation by its id (`invitations_revoke`): it can no longer be accepted and its seat is
    /// free again.
    pub async fn revoke(&self, invitation: &str) -> Result<()> {
        call(
            self.ctx,
            "invitations_revoke",
            json!({ "invitation": invitation }),
        )
        .await
        .map(drop)
    }
}

/// Groups as the caller (`ctx.workspace().groups()`); the caller needs the permission to change groups. Reading them
/// needs none: `ctx.groups().list()`.
pub struct Groups<'a> {
    ctx: &'a Ctx,
}

impl Groups<'_> {
    /// Creates an empty group (`groups_create`) and answers it. A name is used once per workspace (409 `taken`), 1
    /// to 80 characters; a workspace has at most 200 groups.
    pub async fn create(&self, name: &str) -> Result<CreatedGroup> {
        let reply = call(self.ctx, "groups_create", json!({ "name": name })).await?;
        match reply.body.get("id").and_then(Value::as_str) {
            Some(id) => Ok(CreatedGroup {
                id: Id::new(id.to_string()),
                name: text(&reply.body, "name"),
            }),
            None => Err(Error::internal("groups_create answered no id")),
        }
    }

    /// Gives a group a new name (`groups_rename`); its members and the roles granted to it stay.
    pub async fn rename(&self, group: &Id<Group>, name: &str) -> Result<()> {
        let input = json!({ "group": group.to_string(), "name": name });
        call(self.ctx, "groups_rename", input).await.map(drop)
    }

    /// Deletes a group (`groups_delete`) and the roles granted to it, so its members lose the access they had only
    /// through it.
    pub async fn delete(&self, group: &Id<Group>) -> Result<()> {
        let input = json!({ "group": group.to_string() });
        call(self.ctx, "groups_delete", input).await.map(drop)
    }

    /// Puts an active member into a group (`groups_add_member`), which gives them the roles granted to it; one who is
    /// in it already changes nothing.
    pub async fn add_member(&self, group: &Id<Group>, user: &Id<User>) -> Result<()> {
        let input = json!({ "group": group.to_string(), "user": user.to_string() });
        call(self.ctx, "groups_add_member", input).await.map(drop)
    }

    /// Takes a member out of a group (`groups_remove_member`); they lose the roles they had only through it.
    pub async fn remove_member(&self, group: &Id<Group>, user: &Id<User>) -> Result<()> {
        let input = json!({ "group": group.to_string(), "user": user.to_string() });
        call(self.ctx, "groups_remove_member", input)
            .await
            .map(drop)
    }
}

/// Role grants as the caller (`ctx.workspace().access()`); the caller needs the permission to grant roles.
pub struct Access<'a> {
    ctx: &'a Ctx,
}

impl Access<'_> {
    /// Grants a plugin role to a member (`access_grant`): this plugin's by its constant, another plugin's as
    /// `Role::new("crm.manager")`. Granting what is granted already changes nothing; the `workspace.*` roles cannot be
    /// granted. A group's grants: `ctx.workspace().call("access_grant", ..)` with `subject.kind` `group`.
    pub async fn grant(&self, user: &Id<User>, role: Role) -> Result<()> {
        self.change("access_grant", user, &role).await
    }

    /// Removes a member's grant of a plugin role (`access_revoke`). A member who also holds it through a group or as
    /// the plugin's default for everyone keeps it.
    pub async fn revoke(&self, user: &Id<User>, role: Role) -> Result<()> {
        self.change("access_revoke", user, &role).await
    }

    async fn change(&self, operation: &str, user: &Id<User>, role: &Role) -> Result<()> {
        let input = json!({
            "role": role_name(self.ctx, role),
            "subject": { "kind": "member", "id": user.to_string() },
        });
        call(self.ctx, operation, input).await.map(drop)
    }
}
