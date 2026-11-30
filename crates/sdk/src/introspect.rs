//! Access introspection (`ctx.access()`): who holds a permission on one row of the plugin's own entity, and why;
//! and whether one member does. The answer is exactly the people the entity's access rules admit: the members who
//! read the row (or change it, or act on it) themselves, people and service accounts alike, an agent's account
//! named as one.
//!
//! ```no_run
//! # use celobus_sdk::prelude::*;
//! # #[derive(Entity, Clone, Debug)] pub struct Project { pub id: Id<Project> }
//! # async fn f(ctx: Ctx, id: Id<Project>, user: Id<platform::User>) -> Result<()> {
//! let who = ctx.access().who::<Project>(&id, Perm::READ).await?;
//! for p in &who.people {
//!     let why: Vec<&str> = p.reasons.iter().map(|r| r.text.as_str()).collect();
//!     println!("{} ({})", p.name, why.join("; "));
//! }
//! // a mention directory: the readers whose name contains "ann", at most 20
//! let some = ctx.access().who_with::<Project>(&id, Perm::READ, Who::default().search("ann").limit(20)).await?;
//! // who reads a masked field
//! let paid = ctx.access().who::<Project>(&id, Who::mask("salary")).await?;
//! // why one member may (or may not) edit it
//! let why = ctx.access().explain::<Project>(&id, Perm::UPDATE, &user).await?;
//! # let _ = (some, paid, why);
//! # Ok(())
//! # }
//! ```
//!
//! Who may ask: a caller who holds the same permission on the row (anyone else gets 404, as a read of a hidden row
//! does), a workspace admin about any row, and the system context (`ctx.as_system(..)`, within the plugin's
//! `authz:bypass` scope of the entity's `read`, recorded in the audit) about any row. Code with no caller and no
//! system context holds nothing. The call sees committed rows only (it is never part of a transaction): ask about a
//! row a transaction creates after it commits. Errors: 400 `invalid` (an unknown action or field, `Perm::CREATE`), 404 `not_found`
//! (no such row, a deleted one, or one the caller does not hold the permission on), 403 `capability_missing`, 503
//! `unavailable`.

use celobus_proto as pb;
use pb::{syscall, syscall_result};

use crate::access::Perm;
use crate::ctx::Ctx;
use crate::error::{Error, Result};
use crate::message::Entity;
use crate::platform;
use crate::types::Id;

/// What access introspection asks about: an operation (`Perm::READ`, `UPDATE`, `DELETE`), an action of the entity
/// (`Perm::new("edit")`), or who reads a masked field ([`Who::mask`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessPerm(String);

impl AccessPerm {
    /// As the platform names it: `read`, `update`, `delete`, the action's name, `mask:<field>`.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<Perm> for AccessPerm {
    fn from(p: Perm) -> Self {
        AccessPerm(p.name().to_string())
    }
}

/// The options of [`AccessIntrospection::who_with`]: a search over names and how many people to list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Who {
    search: String,
    limit: u32,
}

impl Who {
    /// Only the people whose name contains `text` (case-insensitive).
    pub fn search(mut self, text: impl Into<String>) -> Self {
        self.search = text.into();
        self
    }

    /// At most this many people (default 100, at most 500); `total` still counts them all.
    pub fn limit(mut self, n: u32) -> Self {
        self.limit = n;
        self
    }

    /// Who reads the masked `field` of the row: who reads the row and holds one of the mask's roles (a field without
    /// a mask: who reads the row).
    pub fn mask(field: &str) -> AccessPerm {
        AccessPerm(format!("mask:{field}"))
    }
}

/// What a reason is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReasonKind {
    /// every member (`authenticated`), or everyone (`public`)
    Everyone,
    /// a role of the plugin or of the workspace
    Role,
    /// a relation of the row names them, or a group of theirs
    Relation,
    /// through a row the row refers to (`via`)
    Via,
    /// through an action's grant (`holds`)
    Holds,
    /// a workspace admin, standing in for a role that is not strict
    Admin,
}

/// One reason a member holds a permission (or, in [`AccessExplain`] of one who does not, a grant they fail).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessReason {
    /// For a person to read: `role crm.owner`, `leader_id → employee.oversee → supervisor`.
    pub text: String,
    pub kind: ReasonKind,
    /// Through a `via`: each hop (`leader_id → employee.oversee`), then the reason on the last row; empty otherwise.
    pub path: Vec<String>,
}

/// What kind of account a holder is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HolderKind {
    Person,
    /// a service account
    Service,
    /// the account of a plugin's agent
    Agent,
}

/// A member who holds the permission, with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessHolder {
    pub user: Id<platform::User>,
    pub name: String,
    pub kind: HolderKind,
    /// `<plugin>.<agent>` for an agent's account.
    pub agent: Option<String>,
    pub reasons: Vec<AccessReason>,
}

/// Who holds a permission: at most the limit, sorted by name, of `total`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessList {
    pub people: Vec<AccessHolder>,
    /// How many hold it (of those the search keeps).
    pub total: u32,
    /// More hold it than `people` lists.
    pub truncated: bool,
}

/// Whether one member holds a permission: why, or which grants they fail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccessExplain {
    pub allowed: bool,
    pub reasons: Vec<AccessReason>,
}

/// Access introspection of the plugin's own entities (`ctx.access()`).
pub struct AccessIntrospection<'a> {
    ctx: &'a Ctx,
}

impl Ctx {
    /// Access introspection: who holds a permission on a row of the plugin's own entity, and why
    /// ([`AccessIntrospection`]).
    pub fn access(&self) -> AccessIntrospection<'_> {
        AccessIntrospection { ctx: self }
    }
}

fn own<E: Entity>() -> Result<()> {
    if E::PLUGIN.is_some() {
        return Err(Error::invalid(format!(
            "access introspection is of the plugin's own entities, not {}",
            E::ENTITY
        )));
    }
    Ok(())
}

fn reason(r: pb::AccessReason) -> AccessReason {
    use pb::access_reason::Kind as K;
    AccessReason {
        kind: match K::try_from(r.kind).unwrap_or(K::Everyone) {
            K::Everyone => ReasonKind::Everyone,
            K::Role => ReasonKind::Role,
            K::Relation => ReasonKind::Relation,
            K::Via => ReasonKind::Via,
            K::Holds => ReasonKind::Holds,
            K::Admin => ReasonKind::Admin,
        },
        text: r.text,
        path: r.path,
    }
}

pub(crate) fn list(l: pb::AccessList) -> AccessList {
    use pb::access_holder::Kind as K;
    AccessList {
        people: l
            .people
            .into_iter()
            .map(|h| AccessHolder {
                user: Id::new(h.user_id),
                name: h.name,
                kind: match K::try_from(h.kind).unwrap_or(K::Person) {
                    K::Person => HolderKind::Person,
                    K::Service => HolderKind::Service,
                    K::Agent => HolderKind::Agent,
                },
                agent: (!h.agent.is_empty()).then_some(h.agent),
                reasons: h.reasons.into_iter().map(reason).collect(),
            })
            .collect(),
        total: l.total,
        truncated: l.truncated,
    }
}

impl AccessIntrospection<'_> {
    /// Every active member who holds `perm` on the row, sorted by name (at most 100), with why.
    pub async fn who<E: Entity>(
        &self,
        id: &Id<E>,
        perm: impl Into<AccessPerm>,
    ) -> Result<AccessList> {
        self.who_with(id, perm, Who::default()).await
    }

    /// [`Self::who`] with a search over names and a limit.
    pub async fn who_with<E: Entity>(
        &self,
        id: &Id<E>,
        perm: impl Into<AccessPerm>,
        options: Who,
    ) -> Result<AccessList> {
        own::<E>()?;
        let call = syscall::Call::AccessWho(pb::AccessWho {
            request_id: self.ctx.request().id(),
            entity: E::ENTITY.into(),
            id: id.to_string(),
            perm: perm.into().0,
            search: options.search,
            limit: options.limit,
            as_system: self.ctx.system(),
        });
        match self.ctx.syscall(call).await? {
            Some(syscall_result::Result::AccessList(l)) => Ok(list(l)),
            _ => Err(Error::internal(
                "the platform answered access.who with something else",
            )),
        }
    }

    /// Whether the member `user` holds `perm` on the row: the reasons they hold it, or the grants they fail. A user
    /// who is no active member holds nothing.
    pub async fn explain<E: Entity>(
        &self,
        id: &Id<E>,
        perm: impl Into<AccessPerm>,
        user: &Id<platform::User>,
    ) -> Result<AccessExplain> {
        own::<E>()?;
        let call = syscall::Call::AccessWhy(pb::AccessWhy {
            request_id: self.ctx.request().id(),
            entity: E::ENTITY.into(),
            id: id.to_string(),
            perm: perm.into().0,
            user_id: user.key().clone(),
            as_system: self.ctx.system(),
        });
        match self.ctx.syscall(call).await? {
            Some(syscall_result::Result::AccessExplanation(x)) => Ok(AccessExplain {
                allowed: x.allowed,
                reasons: x.reasons.into_iter().map(reason).collect(),
            }),
            _ => Err(Error::internal(
                "the platform answered access.explain with something else",
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn permissions_and_options_are_named_as_the_platform_names_them() {
        assert_eq!(AccessPerm::from(Perm::READ).as_str(), "read");
        assert_eq!(AccessPerm::from(Perm::new("edit")).as_str(), "edit");
        assert_eq!(Who::mask("salary").as_str(), "mask:salary");
        let w = Who::default().search("ann").limit(20);
        assert_eq!((w.search.as_str(), w.limit), ("ann", 20));
    }

    #[test]
    fn an_answer_maps_kinds_agents_and_paths() {
        let l = list(pb::AccessList {
            people: vec![pb::AccessHolder {
                user_id: "u1".into(),
                name: "Sarah".into(),
                kind: pb::access_holder::Kind::Agent as i32,
                agent: "crm.assistant".into(),
                reasons: vec![pb::AccessReason {
                    text: "leader_id → employee.oversee → supervisor".into(),
                    kind: pb::access_reason::Kind::Via as i32,
                    path: vec!["leader_id → employee.oversee".into(), "supervisor".into()],
                }],
            }],
            total: 3,
            truncated: true,
        });
        assert_eq!(l.total, 3);
        assert!(l.truncated);
        let p = &l.people[0];
        assert_eq!(p.user.key(), "u1");
        assert_eq!(p.kind, HolderKind::Agent);
        assert_eq!(p.agent.as_deref(), Some("crm.assistant"));
        assert_eq!(p.reasons[0].kind, ReasonKind::Via);
        assert_eq!(p.reasons[0].path.len(), 2);
    }

    #[tokio::test]
    async fn a_test_context_answers_unavailable() {
        #[derive(Debug)]
        struct Note;
        impl Entity for Note {
            type Key = String;
            const ENTITY: &'static str = "note";
            const PLUGIN: Option<&'static str> = None;
        }
        let ctx = Ctx::test("notes", "1.0.0");
        let id = Id::<Note>::new("n1".into());
        let e = ctx.access().who(&id, Perm::READ).await.unwrap_err();
        assert_eq!(e.code(), "unavailable");
        let e = ctx
            .access()
            .explain(&id, Perm::UPDATE, &Id::new("u1".into()))
            .await
            .unwrap_err();
        assert_eq!(e.code(), "unavailable");
    }
}
