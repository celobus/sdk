//! Delegated mode and workspace calls: the declaration (modes, scopes, call scopes), the run's mode and people, the
//! caller of a delegated call, and
//! `ctx.workspace()` against a fake platform.

use celobus_proto as pb;
use pb::{syscall, syscall_result};
use serde_json::{Value, json};

use crate::prelude::*;
use crate::session::tests::{ctx_with_a_cell, wire_run};

#[derive(Message, Clone, Debug)]
pub struct PingRequest {}
#[derive(Message, Clone, Debug)]
pub struct PingReply {}

async fn ping(_: Ctx, _: PingRequest) -> Result<PingReply> {
    Ok(PingReply {})
}

const CLERK: Role = Role::new("clerk");
const EXTERNAL: Role = Role::new("external");
const MANAGER: Role = Role::new("manager");
const PROPOSE: Scope = Scope::new("propose");

fn plugin() -> Plugin {
    Plugin::new("shop", "1.0.0")
        .role(CLERK)
        .scope(PROPOSE)
        .depends_on("crm", ["GetLead"])
        .agent(
            Agent::new("helper")
                .roles([CLERK])
                .callers([CLERK])
                .modes([AgentMode::Service, AgentMode::Delegated])
                .scopes([Scope::READ, PROPOSE])
                .dependency_scopes("crm", ["read"])
                .call_scopes([PROPOSE]),
        )
        .agent(Agent::new("packer"))
        .workspace_operation("groups_add_member")
        .workspace_operation("invitations_create")
        .endpoint(Endpoint::new(ping))
}

#[test]
fn modes_scopes_and_workspace_operations_are_declared() {
    let d = plugin().descriptor().unwrap();
    let v: Value = serde_json::from_str(&d.to_canonical_json()).unwrap();
    assert_eq!(v["agents"][0]["modes"], json!(["service", "delegated"]));
    // in declaration order, a dependency's as <dependency>:<scope>
    assert_eq!(
        v["agents"][0]["scopes"],
        json!(["read", "propose", "crm:read"])
    );
    assert_eq!(v["agents"][0]["call_scopes"], json!(["propose"]));
    // none declared: not written (service only, no narrowing, no scope asked of callers)
    for key in ["modes", "scopes", "call_scopes"] {
        assert!(v["agents"][1].get(key).is_none(), "{key}");
    }
    assert_eq!(
        v["workspace_operations"],
        json!(["groups_add_member", "invitations_create"])
    );
    assert!(
        Plugin::new("shop", "1.0.0")
            .descriptor()
            .map(|d| d.to_canonical_json())
            .unwrap()
            .find("workspace_operations")
            .is_none()
    );
}

#[test]
fn a_mode_twice_or_an_unknown_operation_is_a_definition_error() {
    let errors = Plugin::new("shop", "1.0.0")
        .role(CLERK)
        .agent(
            Agent::new("helper")
                .callers([CLERK])
                .modes([AgentMode::Delegated, AgentMode::Delegated])
                .scopes([Scope::READ]),
        )
        .workspace_operation("groups_add_member")
        .workspace_operation("groups_add_member")
        .workspace_operation("drop_everything")
        .descriptor()
        .unwrap_err();
    let codes: Vec<(&str, &str)> = errors.0.iter().map(|e| (e.code, e.path.as_str())).collect();
    assert!(
        codes.contains(&("E_AGENT_MODE_UNKNOWN", "agents[helper].modes[1]")),
        "{errors}"
    );
    assert!(
        codes.contains(&("E_WORKSPACE_OPERATION_UNKNOWN", "workspace_operations[1]")),
        "{errors}"
    );
    assert!(
        codes.contains(&("E_WORKSPACE_OPERATION_UNKNOWN", "workspace_operations[2]")),
        "{errors}"
    );
}

#[test]
fn agent_scopes_are_checked_with_the_declaration() {
    let errors = Plugin::new("shop", "1.0.0")
        .role(CLERK)
        .scope(PROPOSE)
        .agent(
            Agent::new("helper")
                .callers([CLERK])
                .modes([AgentMode::Delegated])
                .scopes([Scope::READ, Scope::new("ghost"), Scope::READ])
                .dependency_scopes("crm", ["read"])
                .call_scopes([PROPOSE, PROPOSE]),
        )
        // delegated without scopes
        .agent(
            Agent::new("scout")
                .callers([CLERK])
                .modes([AgentMode::Delegated]),
        )
        .descriptor()
        .unwrap_err();
    let codes: Vec<(&str, &str)> = errors.0.iter().map(|e| (e.code, e.path.as_str())).collect();
    for want in [
        ("E_AGENT_SCOPES", "agents[helper].scopes[1]"),
        ("E_AGENT_SCOPES", "agents[helper].scopes[2]"),
        ("E_AGENT_SCOPES", "agents[helper].scopes[3]"),
        ("E_AGENT_CALL_SCOPES", "agents[helper].call_scopes[1]"),
        ("E_AGENT_SCOPES", "agents[scout].scopes"),
    ] {
        assert!(codes.contains(&want), "{want:?}: {errors}");
    }
    // an agent with scopes only is checked too
    let errors = Plugin::new("shop", "1.0.0")
        .agent(Agent::new("packer").scopes([Scope::new("ghost")]))
        .descriptor()
        .unwrap_err();
    assert_eq!(errors.0[0].code, "E_AGENT_SCOPES", "{errors}");
}

#[tokio::test]
async fn delegated_runs_name_their_speaker() {
    let (ctx, seen) = ctx_with_a_cell(|call| {
        use syscall_result::Result as R;
        let delegated_run = |id: &str| pb::AgentRun {
            mode: pb::AgentMode::Delegated as i32,
            speaker: Some(pb::AgentRunActor {
                user_id: "u-1".into(),
                display_name: "Sarah Bennett".into(),
            }),
            turn: 2,
            chain: vec!["crm.scout".into(), "shop.helper".into()],
            ..wire_run(id, "running")
        };
        Ok(match call {
            syscall::Call::AgentRun(_) => R::AgentRun(delegated_run("run-1")),
            syscall::Call::AgentGet(g) => R::AgentRun(wire_run(&g.run_id, "running")),
            syscall::Call::AgentSend(_) => R::AgentInput(pb::AgentRunInput { seq: 7 }),
            _ => return Err("store: unexpected".into()),
        })
    });
    let options = RunOptions::default().mode(AgentMode::Delegated);
    let run = ctx
        .agents()
        .run_with("helper", "Who owes us?", options)
        .await
        .unwrap();
    assert_eq!(run.mode, AgentMode::Delegated);
    let speaker = run.speaker.unwrap();
    assert_eq!(
        (
            speaker.user_id.to_string(),
            speaker.display_name.as_str(),
            run.turn
        ),
        ("u-1".to_string(), "Sarah Bennett", 2)
    );
    assert_eq!(run.chain, ["crm.scout", "shop.helper"]);
    // a run that names no mode: service, and no speaker
    let service = ctx.agents().get("run-2").await.unwrap();
    assert_eq!((service.mode, service.speaker), (AgentMode::Service, None));
    // a start without a mode leaves it to the agent's declaration
    ctx.agents().run("helper", "x").await.unwrap();
    // from a job: the person who wrote the message is named
    let mark = Id::new("u-2".to_string());
    let seq = ctx
        .agents()
        .send("run-1", "and Mark?")
        .on_behalf_of(&mark)
        .await
        .unwrap();
    assert_eq!(seq, 7);
    ctx.agents().send("run-1", "thanks").await.unwrap();

    let seen = seen.lock().unwrap();
    let syscall::Call::AgentRun(start) = &seen[0] else {
        panic!("{:?}", seen[0])
    };
    assert_eq!(start.mode, pb::AgentMode::Delegated as i32);
    assert_eq!(start.request_id, 77);
    let syscall::Call::AgentRun(start) = &seen[2] else {
        panic!("{:?}", seen[2])
    };
    assert_eq!(start.mode, pb::AgentMode::Unspecified as i32);
    let syscall::Call::AgentSend(send) = &seen[3] else {
        panic!("{:?}", seen[3])
    };
    assert_eq!(
        (
            send.run_id.as_str(),
            send.on_behalf_of.as_str(),
            send.request_id
        ),
        ("run-1", "u-2", 77)
    );
    let syscall::Call::AgentSend(send) = &seen[4] else {
        panic!("{:?}", seen[4])
    };
    assert_eq!(send.on_behalf_of, "");
}

#[tokio::test]
async fn delegated_mode_refusals_keep_the_platforms_code() {
    let (ctx, _) = ctx_with_a_cell(|call| {
        Err(match call {
            syscall::Call::AgentRun(r) if r.agent == "packer" => {
                "mode_not_declared: the agent shop.packer does not declare delegated mode"
            }
            syscall::Call::AgentRun(r) if r.agent == "scout" => {
                "mode_not_supported: crm.scout acts in service mode only"
            }
            syscall::Call::AgentRun(r) if r.agent == "nobody" => {
                "speaker_required: no person to act for"
            }
            syscall::Call::AgentRun(r) if r.agent == "setup" => {
                "missing_scope: shop.setup takes calls with the scope shop:setup, which this call does not carry"
            }
            syscall::Call::AgentRun(_) => {
                "speaker_not_allowed: u-9 holds none of the agent's callers"
            }
            syscall::Call::AgentSend(s) if s.run_id == "busy" => "run_busy: 50 inputs wait",
            syscall::Call::AgentSend(s) if s.run_id == "left" => {
                "speaker_left: u-2 left the workspace"
            }
            syscall::Call::AgentSend(s) if s.run_id == "old" => "turn_ended: turn 3 has ended",
            syscall::Call::AgentSend(_) => "mode_mismatch: the runs serve different people",
            _ => "store: unexpected",
        }
        .to_string())
    });
    let agents = ctx.agents();
    let code = |e: Error| (e.status(), e.code().to_string());
    let delegated = || RunOptions::default().mode(AgentMode::Delegated);
    let cases = [
        ("packer", (400, "mode_not_declared")),
        ("scout", (409, "mode_not_supported")),
        ("nobody", (400, "speaker_required")),
        ("setup", (403, "missing_scope")),
        ("helper", (403, "speaker_not_allowed")),
    ];
    for (agent, (status, c)) in cases {
        assert_eq!(
            code(agents.run_with(agent, "x", delegated()).await.unwrap_err()),
            (status, c.into()),
            "{agent}"
        );
    }
    let cases = [
        ("busy", (429, "run_busy")),
        ("left", (403, "speaker_left")),
        ("old", (409, "turn_ended")),
        ("run-1", (409, "mode_mismatch")),
    ];
    for (run, (status, c)) in cases {
        assert_eq!(
            code(agents.send(run, "hi").await.unwrap_err()),
            (status, c.into()),
            "{run}"
        );
    }
}

#[test]
fn run_changes_carry_the_mode() {
    let change =
        RunChange::from_json(&json!({"run_id": "r", "status": "running", "mode": "delegated"}))
            .unwrap();
    assert_eq!(change.mode, AgentMode::Delegated);
    let change = RunChange::from_json(&json!({"run_id": "r", "status": "running"})).unwrap();
    assert_eq!(change.mode, AgentMode::Service);
    // a platform of an earlier release names no group: the run is its own
    assert_eq!(
        (
            change.group.as_str(),
            change.parent.clone(),
            change.chain.len()
        ),
        ("r", None, 0)
    );
}

#[test]
fn a_delegated_caller_is_not_a_person() {
    let actor = |user_id: &str, title: &str, agent: &str| pb::PrincipalActor {
        user_id: user_id.into(),
        display_name: title.into(),
        agent: agent.into(),
    };
    let p = pb::Principal {
        user_id: "u-1".into(),
        kind: pb::principal::Kind::Delegated as i32,
        display_name: "Sarah Bennett".into(),
        // all of the person's roles
        roles: vec!["shop.clerk".into(), "shop.external".into()],
        scopes: vec!["shop:read".into()],
        agent_run: "run-1".into(),
        actors: vec![
            actor("a-0", "Scout", "crm.scout"),
            actor("a-1", "Order helper", "shop.helper"),
        ],
        ..Default::default()
    };
    let c = Caller::from_principal(Some(p), "shop");
    assert_eq!(c.kind(), CallerKind::Delegated);
    assert!(!c.is_person());
    assert_eq!(c.user().unwrap().to_string(), "u-1");
    assert!(c.has(&CLERK) && c.has(&EXTERNAL) && !c.has(&MANAGER));
    // the run's scopes only
    assert!(c.has_scope(&Scope::READ) && !c.has_scope(&PROPOSE));
    // in delegation order, the agent making the call last
    let agents: Vec<(String, &str)> = c
        .actors()
        .iter()
        .map(|a| (a.user_id.to_string(), a.agent.as_str()))
        .collect();
    assert_eq!(
        agents,
        [
            ("a-0".to_string(), "crm.scout"),
            ("a-1".to_string(), "shop.helper")
        ]
    );
    assert_eq!(c.agent_run(), Some("run-1"));

    let person = Caller::from_principal(
        Some(pb::Principal {
            user_id: "u-1".into(),
            kind: pb::principal::Kind::Person as i32,
            roles: vec!["shop.clerk".into()],
            ..Default::default()
        }),
        "shop",
    );
    assert!(person.is_person() && person.actors().is_empty());
    assert!(person.has(&CLERK) && !person.has(&EXTERNAL));

    // a test caller reads its roles and scopes by their full names
    let (clerk, external) = (Role::new("shop.clerk"), Role::new("shop.external"));
    let test = Caller::test_user("u-1")
        .with_roles(["shop.clerk", "shop.external"])
        .via_agents(["crm.scout", "shop.helper"])
        .with_scopes(["shop:read"]);
    assert_eq!(test.kind(), CallerKind::Delegated);
    assert!(!test.is_person());
    assert!(test.has(&clerk) && test.has(&external));
    assert!(
        test.has_scope(&Scope::new("shop:read")) && !test.has_scope(&Scope::new("shop:propose"))
    );
    let names: Vec<&str> = test.actors().iter().map(|a| a.agent.as_str()).collect();
    assert_eq!(names, ["crm.scout", "shop.helper"]);
    assert!(!Caller::default().is_person());
}

#[tokio::test]
async fn workspace_operations_are_done_as_the_caller() {
    let (ctx, seen) = ctx_with_a_cell(|call| {
        let syscall::Call::WorkspaceCall(w) = call else {
            return Err("store: unexpected".into());
        };
        let (status, body) = match w.operation.as_str() {
            "invitations_create" => (
                201,
                json!({
                    "invited": [{"id": "i-1", "email": "sarah@example.com", "role": "member",
                                 "expires_at": "2026-12-29T10:00:00Z"}],
                    "skipped": [{"email": "mark@example.com", "reason": "member"}]
                }),
            ),
            "groups_create" => (
                201,
                json!({"id": "g-1", "name": "Night shift", "members": []}),
            ),
            "groups_add_member" => (
                403,
                json!({"code": "forbidden", "message": "needs the permission groups.write"}),
            ),
            "groups_rename" => (
                409,
                json!({"code": "taken", "message": "the name is taken"}),
            ),
            _ => (200, json!({"ok": true})),
        };
        Ok(syscall_result::Result::WorkspaceCall(
            pb::WorkspaceCallResult {
                status,
                body_json: body.to_string(),
            },
        ))
    });
    let ws = ctx.workspace();
    let group: Id<platform::Group> = Id::new("g-1".to_string());
    let user: Id<platform::User> = Id::new("u-2".to_string());

    let sent = ws
        .invitations()
        .create(
            ["sarah@example.com", "mark@example.com"],
            Role::WORKSPACE_MEMBER,
            [CLERK, Role::new("crm.manager")],
            [group.clone()],
        )
        .await
        .unwrap();
    assert_eq!(sent.invited[0].id, "i-1");
    assert_eq!(sent.invited[0].expires_at, "2026-12-29T10:00:00Z");
    assert_eq!(
        (
            sent.skipped[0].email.as_str(),
            sent.skipped[0].reason.as_str()
        ),
        ("mark@example.com", "member")
    );
    let made = ws.groups().create("Night shift").await.unwrap();
    assert_eq!(
        (made.id, made.name.as_str()),
        (group.clone(), "Night shift")
    );
    let e = ws.groups().add_member(&group, &user).await.unwrap_err();
    assert_eq!(
        (e.status(), e.code(), e.message()),
        (403, "forbidden", "needs the permission groups.write")
    );
    let e = ws.groups().rename(&group, "Day shift").await.unwrap_err();
    assert_eq!((e.status(), e.code()), (409, "taken"));
    ws.groups().remove_member(&group, &user).await.unwrap();
    ws.groups().delete(&group).await.unwrap();
    ws.invitations().revoke("i-1").await.unwrap();
    ws.access().grant(&user, CLERK).await.unwrap();
    ws.access().revoke(&user, CLERK).await.unwrap();
    let reply = ws.call("groups_list", json!({})).await.unwrap();
    assert_eq!((reply.status, reply.body["ok"].clone()), (200, json!(true)));
    assert_eq!(
        ws.call("groups_list", json!([])).await.unwrap_err().code(),
        "invalid"
    );

    let seen = seen.lock().unwrap();
    let calls: Vec<(String, Value)> = seen
        .iter()
        .map(|c| {
            let syscall::Call::WorkspaceCall(w) = c else {
                panic!("{c:?}")
            };
            assert_eq!((w.request_id, w.idempotency_key.as_str()), (77, ""));
            (
                w.operation.clone(),
                serde_json::from_str(&w.input_json).unwrap(),
            )
        })
        .collect();
    let expected = [
        (
            "invitations_create",
            json!({"emails": ["sarah@example.com", "mark@example.com"], "role": "member",
                   "grants": ["echo.clerk", "crm.manager"], "groups": ["g-1"]}),
        ),
        ("groups_create", json!({"name": "Night shift"})),
        ("groups_add_member", json!({"group": "g-1", "user": "u-2"})),
        (
            "groups_rename",
            json!({"group": "g-1", "name": "Day shift"}),
        ),
        (
            "groups_remove_member",
            json!({"group": "g-1", "user": "u-2"}),
        ),
        ("groups_delete", json!({"group": "g-1"})),
        ("invitations_revoke", json!({"invitation": "i-1"})),
        (
            "access_grant",
            json!({"role": "echo.clerk", "subject": {"kind": "member", "id": "u-2"}}),
        ),
        (
            "access_revoke",
            json!({"role": "echo.clerk", "subject": {"kind": "member", "id": "u-2"}}),
        ),
        ("groups_list", json!({})),
    ];
    assert_eq!(calls.len(), expected.len());
    for ((op, input), (want_op, want)) in calls.iter().zip(expected) {
        assert_eq!((op.as_str(), input), (want_op, &want));
    }
}

#[tokio::test]
async fn workspace_refusals_without_a_caller() {
    let (ctx, _) = ctx_with_a_cell(|_| {
        Err("forbidden: a workspace operation is done as the caller of a request".into())
    });
    let e = ctx
        .workspace()
        .groups()
        .create("Night shift")
        .await
        .unwrap_err();
    assert_eq!((e.status(), e.code()), (403, "forbidden"));
    let (ctx, seen) = ctx_with_a_cell(|_| Err("unavailable: no answer in time".into()));
    let e = ctx
        .workspace()
        .call_with_key("groups_list", json!({}), "onboard-u-2")
        .await
        .unwrap_err();
    assert_eq!((e.status(), e.code()), (503, "unavailable"));
    let first = seen.lock().unwrap()[0].clone();
    let syscall::Call::WorkspaceCall(w) = first else {
        panic!()
    };
    assert_eq!(w.idempotency_key, "onboard-u-2");
    // the system context is the plugin's own, never its caller's: refused before anything is sent
    let (ctx, seen) = ctx_with_a_cell(|_| Err("store: unexpected".into()));
    let e = ctx
        .as_system("nightly cleanup")
        .workspace()
        .groups()
        .delete(&Id::new("g-1".to_string()))
        .await
        .unwrap_err();
    assert_eq!((e.status(), e.code()), (403, "forbidden"));
    assert!(seen.lock().unwrap().is_empty());
}
