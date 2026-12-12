use serde_json::{Value, json};

use super::*;

/// A full descriptor of an `orders` plugin, consistent.
fn orders() -> Value {
    json!({
      "schema": 1,
      "id": "orders",
      "version": "1.2.0",
      "title": "Orders",
      "description": "Orders of catalog products by customers.",
      "roles": [{ "name": "clerk", "title": "Order clerk", "description": "", "strict": false, "default_for": "member" },
                { "name": "manager", "title": "Manager", "description": "", "strict": true, "default_for": "none" }],
      "scopes": [{ "name": "read", "title": "Read orders", "description": "", "sensitive": false }],
      "capabilities": [{ "name": "push:send", "reason": "Reminds clerks of their unpaid orders." }],
      "permissions": ["members.email"],
      "agents": [{ "name": "sync", "roles": ["clerk"] }],
      "dependencies": [{ "plugin": "customers", "calls": ["GetCustomer"] }],
      "enums": [{ "name": "OrderStatus", "values": ["placed", "paid", "shipped", "cancelled"] }],
      "messages": [
        { "name": "PlaceOrderRequest", "kind": "message", "description": "",
          "fields": [
            { "name": "customer_id", "number": 1, "type": "ref:customers.customer", "repeated": false, "optional": false, "description": "" },
            { "name": "lines", "number": 2, "type": "message:Line", "repeated": true, "optional": false, "description": "" }
          ] },
        { "name": "Line", "kind": "message", "description": "",
          "fields": [{ "name": "sku", "number": 1, "type": "string", "repeated": false, "optional": false, "description": "" },
                     { "name": "quantity", "number": 2, "type": "int32", "repeated": false, "optional": false, "description": "" }] }
      ],
      "entities": [{ "name": "order", "message": "Order", "key": "uuid", "label": "number",
                     "soft_delete": false, "version": true, "append_only": false,
                     "fields": [
                       { "name": "number", "number": 1, "type": "string", "repeated": false, "optional": false, "description": "" },
                       { "name": "status", "number": 2, "type": "enum:OrderStatus", "repeated": false, "optional": false, "description": "" },
                       { "name": "created_by", "number": 3, "type": "ref:platform.user", "repeated": false, "optional": false, "description": "" },
                       { "name": "parent", "number": 4, "type": "ref:orders.order", "repeated": false, "optional": true, "description": "" },
                       { "name": "total", "number": 5, "type": "decimal", "repeated": false, "optional": false, "description": "" },
                       { "name": "id", "number": 6, "type": "ref:orders.order", "repeated": false, "optional": false, "description": "" }
                     ] }],
      "endpoints": [{ "name": "PlaceOrder", "input": "PlaceOrderRequest", "output": "Order", "description": "",
                      "auth": "user", "roles": ["clerk", "manager"], "scopes": ["write"],
                      "idempotency": "optional", "timeout_ms": 30000 },
                    { "name": "ListOrders", "input": "Line", "output": "Order", "description": "",
                      "auth": "user", "roles": [], "scopes": ["read"], "idempotency": "off" }]
    })
}

fn errors(v: &Value) -> Vec<Error> {
    match check(v.to_string().as_bytes()) {
        Ok(_) => vec![],
        Err(e) => e,
    }
}

/// The codes of the errors of `v` after `f` changed it.
fn codes_after(f: impl FnOnce(&mut Value)) -> Vec<(&'static str, String)> {
    let mut v = orders();
    f(&mut v);
    errors(&v).into_iter().map(|e| (e.code, e.path)).collect()
}

fn has(errs: &[(&'static str, String)], code: &str, path: &str) -> bool {
    errs.iter().any(|(c, p)| *c == code && p == path)
}

macro_rules! expect {
    ($code:literal, $path:literal, $f:expr) => {{
        let errs = codes_after($f);
        assert!(
            has(&errs, $code, $path),
            "expected {} at {}, got {:?}",
            $code,
            $path,
            errs
        );
    }};
}

#[test]
fn the_example_is_valid() {
    let c = check(orders().to_string().as_bytes()).unwrap();
    assert_eq!(c.descriptor.id, "orders");
    assert_eq!(c.descriptor.endpoints[0].idempotency, Idempotency::Optional);
    assert_eq!(c.descriptor.entities[0].key, "uuid");
}

#[test]
fn minimal_descriptor_takes_defaults() {
    let c = check(br#"{"schema":1,"id":"hello","version":"0.1.0"}"#).unwrap();
    assert!(c.descriptor.endpoints.is_empty());
    assert_eq!(
        c.canonical,
        r#"{"id":"hello","schema":1,"version":"0.1.0"}"#
    );
}

#[test]
fn schema_errors() {
    let e = check(b"not json").unwrap_err();
    assert_eq!(e[0].code, "E_SCHEMA");
    let e = check(br#"{"schema":2,"id":"hello","version":"0.1.0"}"#).unwrap_err();
    assert_eq!((e[0].code, e[0].path.as_str()), ("E_SCHEMA", "schema"));
    let e = check(br#"{"id":"hello","version":"0.1.0"}"#).unwrap_err();
    assert_eq!(e[0].code, "E_SCHEMA");
    expect!(
        "E_SCHEMA",
        "endpoints[0].auth",
        |v| v["endpoints"][0]["auth"] = json!("nobody")
    );
    expect!(
        "E_SCHEMA",
        "roles[0].default_for",
        |v| v["roles"][0]["default_for"] = json!("all")
    );
    expect!(
        "E_SCHEMA",
        "messages[0].kind",
        |v| v["messages"][0]["kind"] = json!("table")
    );
    expect!("E_SCHEMA", "endpoints[0].idempotency", |v| v["endpoints"]
        [0]["idempotency"] =
        json!("maybe"));
    // unknown members are refused, so nothing an SDK prints is silently lost
    expect!("E_SCHEMA", "endpoints[0].runtime", |v| v["endpoints"][0]
        ["runtime"] =
        json!("rust"));
    expect!("E_SCHEMA", "runtime", |v| v["runtime"] = json!("rust"));
    expect!(
        "E_SCHEMA",
        "messages[PlaceOrderRequest].fields[customer_id].number",
        |v| v["messages"][0]["fields"][0]["number"] = json!(0)
    );
}

#[test]
fn plugin_id_and_version() {
    expect!("E_PLUGIN_ID", "id", |v| v["id"] = json!("My-Orders"));
    expect!("E_PLUGIN_ID", "id", |v| v["id"] = json!("o"));
    expect!("E_PLUGIN_ID_RESERVED", "id", |v| v["id"] =
        json!("platform"));
    expect!("E_PLUGIN_ID_RESERVED", "id", |v| v["id"] = json!("pgadmin"));
    expect!("E_PLUGIN_VERSION", "version", |v| v["version"] =
        json!("1.2"));
    assert_eq!(
        plugin_id_errors("api", "id")[0].code,
        "E_PLUGIN_ID_RESERVED"
    );
    assert!(plugin_id_errors("crm", "id").is_empty());
}

#[test]
fn roles_and_scopes() {
    expect!(
        "E_ROLE_NAME",
        "roles[Clerk].name",
        |v| v["roles"][0]["name"] = json!("Clerk")
    );
    expect!("E_ROLE_DUP", "roles[clerk]", |v| v["roles"][1]["name"] =
        json!("clerk"));
    expect!("E_SCOPE_NAME", "scopes[deals.read].name", |v| v["scopes"]
        [0]["name"] =
        json!("deals.read"));
    expect!(
        "E_SCOPE_NAME",
        "scopes[use].name",
        |v| v["scopes"][0]["name"] = json!("use")
    );
    expect!("E_SCOPE_DUP", "scopes[read]", |v| v["scopes"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "read" })));
}

#[test]
fn capabilities() {
    expect!(
        "E_CAPABILITY_UNKNOWN",
        "capabilities[http:egress].name",
        |v| v["capabilities"][0]["name"] = json!("http:egress")
    );
    expect!(
        "E_CAPABILITY_REASON",
        "capabilities[push:send].reason",
        |v| v["capabilities"][0]["reason"] = json!(" ")
    );
}

/// `orders` with `agents:call` over `agents` next to its `push:send`.
fn calling(agents: Value) -> Value {
    let mut v = orders();
    v["capabilities"].as_array_mut().unwrap().push(json!({
        "name": "agents:call", "reason": "Hands an order's questions to the agents of the workspace.", "agents": agents
    }));
    v
}

#[test]
fn agents_call_names_other_plugins_agents() {
    for agents in [json!(["*"]), json!(["crm.helper", "billing.clerk"])] {
        let c = check(calling(agents.clone()).to_string().as_bytes()).unwrap();
        let m = to_manifest(&c.descriptor);
        assert_eq!(json!(m.calls_agents), agents);
        assert_eq!(json!(m.to_pb().calls_agents), agents);
        // the manifest the descriptor makes passes the manifest's own rules
        m.validate().unwrap();
    }
    // `*` is sensitive, a list of agents is not; the sensitive names stay so
    let cap = |name: &str, agents: &[&str]| Capability {
        name: name.into(),
        reason: "r".into(),
        on: vec![],
        agents: agents.iter().map(|a| a.to_string()).collect(),
    };
    assert!(capability_sensitive(&cap("agents:call", &["*"])));
    assert!(!capability_sensitive(&cap("agents:call", &["crm.helper"])));
    assert!(capability_sensitive(&cap("sql:write", &[])));
    assert!(capability_sensitive(&cap("authz:bypass", &[])));
    assert!(!capability_sensitive(&cap("push:send", &[])));
    assert_eq!(
        capability_title("agents:call"),
        "starts and messages agents of other plugins"
    );
    // a plugin without it keeps its descriptor and its manifest as they were
    let d = check(orders().to_string().as_bytes()).unwrap().descriptor;
    assert!(
        !serde_json::to_string(&d)
            .unwrap()
            .contains(r#""agents":[]"#)
    );
    assert!(
        !serde_json::to_string(&d.capabilities)
            .unwrap()
            .contains("agents")
    );
    let m = to_manifest(&d);
    assert!(m.calls_agents.is_empty());
    assert!(!serde_json::to_string(&m).unwrap().contains("calls_agents"));
}

#[test]
fn agents_call_refuses_what_it_cannot_name() {
    let bad = |agents: Value, path: &str| {
        let errs: Vec<(&'static str, String)> = errors(&calling(agents.clone()))
            .into_iter()
            .map(|e| (e.code, e.path))
            .collect();
        assert!(
            has(&errs, "E_CAPABILITY_SCOPE", path),
            "{agents}: expected E_CAPABILITY_SCOPE at {path}, got {errs:?}"
        );
    };
    let at0 = "capabilities[agents:call].agents[0]";
    let at1 = "capabilities[agents:call].agents[1]";
    bad(json!(["crm.*"]), at0);
    bad(json!(["crm"]), at0);
    bad(json!(["helper"]), at0);
    bad(json!(["orders.sync"]), at0);
    bad(json!(["crm.helper", "crm.helper"]), at1);
    bad(json!(["*", "crm.helper"]), at0);
    bad(json!(["*", "*"]), at1);
    bad(json!(["Crm.helper"]), at0);
    bad(json!(["platform.helper"]), at0);
    bad(json!(["crm.Helper"]), at0);
    bad(json!(["crm.help-er"]), at0);
    bad(json!(["crm.helper.x"]), at0);
    bad(json!([]), "capabilities[agents:call].agents");
    let many: Vec<String> = (0..33).map(|i| format!("crm.agent{i}")).collect();
    bad(json!(many), "capabilities[agents:call].agents");
    // 32 agents is the most
    check(calling(json!(&many[..32])).to_string().as_bytes()).unwrap();
    // declared once
    expect!("E_CAPABILITY_SCOPE", "capabilities[agents:call]", |v| {
        for a in ["crm.helper", "billing.clerk"] {
            v["capabilities"].as_array_mut().unwrap().push(
                json!({ "name": "agents:call", "reason": "Asks the agents.", "agents": [a] }),
            );
        }
    });
    // only agents:call names agents
    expect!(
        "E_CAPABILITY_SCOPE",
        "capabilities[push:send].agents",
        |v| v["capabilities"][0]["agents"] = json!(["crm.helper"])
    );
    // a reason, as for every capability
    expect!(
        "E_CAPABILITY_REASON",
        "capabilities[agents:call].reason",
        |v| v["capabilities"] = json!([{ "name": "agents:call", "agents": ["*"] }])
    );
}

#[test]
fn notification_kinds() {
    let kinds = json!([
        { "name": "mention", "title": "Mentions", "description": "Someone wrote @you", "digest": true },
        { "name": "thread_reply", "title": "Replies in threads you follow", "tab": "watching" }
    ]);
    let mut v = orders();
    v["notifications"] = kinds.clone();
    let c = check(v.to_string().as_bytes()).unwrap();
    let k = &c.descriptor.notifications;
    assert_eq!((k[0].tab, k[0].digest), (NotificationTab::ForYou, true));
    assert_eq!((k[1].tab, k[1].digest), (NotificationTab::Watching, false));
    assert_eq!(k[1].description, "");
    // the defaults are read back the same, and a plugin without kinds writes none
    assert!(c.canonical.contains(r#""tab":"watching""#));
    assert!(
        !check(orders().to_string().as_bytes())
            .unwrap()
            .canonical
            .contains("notifications")
    );

    let with = |f: fn(&mut Value)| {
        let k = kinds.clone();
        move |v: &mut Value| {
            v["notifications"] = k;
            f(v)
        }
    };
    expect!(
        "E_NOTIFY_CAPABILITY",
        "notifications",
        with(|v| v["capabilities"] = json!([]))
    );
    expect!(
        "E_NOTIFY_KIND_NAME",
        "notifications[Mention].name",
        with(|v| v["notifications"][0]["name"] = json!("Mention"))
    );
    expect!(
        "E_NOTIFY_KIND_NAME",
        "notifications[mention]",
        with(|v| v["notifications"][1]["name"] = json!("mention"))
    );
    expect!(
        "E_NOTIFY_KIND_NAME",
        "notifications[aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa].name",
        with(|v| v["notifications"][0]["name"] = json!("a".repeat(33)))
    );
    expect!(
        "E_NOTIFY_KIND_RESERVED",
        "notifications[approval].name",
        with(|v| v["notifications"][0]["name"] = json!("approval"))
    );
    expect!(
        "E_NOTIFY_KIND_RESERVED",
        "notifications[run_failed].name",
        with(|v| v["notifications"][0]["name"] = json!("run_failed"))
    );
    expect!(
        "E_NOTIFY_KIND_TEXT",
        "notifications[mention].title",
        with(|v| v["notifications"][0]["title"] = json!(" "))
    );
    expect!(
        "E_NOTIFY_KIND_TEXT",
        "notifications[mention].title",
        with(|v| v["notifications"][0]["title"] = json!("x".repeat(41)))
    );
    expect!(
        "E_NOTIFY_KIND_TEXT",
        "notifications[mention].description",
        with(|v| v["notifications"][0]["description"] = json!("x".repeat(121)))
    );
    expect!(
        "E_NOTIFY_KINDS",
        "notifications",
        with(|v| {
            v["notifications"] = (0..21)
                .map(|i| json!({ "name": format!("kind_{i}"), "title": "A kind" }))
                .collect()
        })
    );
    // an unknown tab is a schema error
    let mut v = orders();
    v["notifications"] = json!([{ "name": "mention", "title": "Mentions", "tab": "elsewhere" }]);
    assert!(check(v.to_string().as_bytes()).is_err());
}

#[test]
fn agents() {
    expect!(
        "E_AGENT_NAME",
        "agents[Sync].name",
        |v| v["agents"][0]["name"] = json!("Sync")
    );
    expect!(
        "E_AGENT_ROLE_UNKNOWN",
        "agents[sync].roles[0]",
        |v| v["agents"][0]["roles"][0] = json!("workspace.admin")
    );
    expect!("E_AGENT_ENGINE", "agents[sync].engine", |v| v["agents"]
        [0]["engine"] =
        json!("gpt"));
    expect!("E_AGENT_MODEL", "agents[sync].model", |v| v["agents"][0]
        ["model"] =
        json!("claude opus"));
    expect!(
        "E_AGENT_ICON",
        "agents[sync].icon",
        |v| v["agents"][0]["icon"] = json!("Git Pull Request")
    );
    for seconds in [59, 6 * 3600 + 1] {
        expect!(
            "E_AGENT_TIMEOUT_RANGE",
            "agents[sync].timeout_s",
            |v| v["agents"][0]["timeout_s"] = json!(seconds)
        );
    }
    expect!("E_AGENT_SKILL", "agents[sync].skills[0]", |v| v["agents"]
        [0]["skills"] =
        json!(["Price_Answers"]));
    expect!("E_AGENT_SKILL", "agents[sync].skills[1]", |v| v["agents"]
        [0]["skills"] =
        json!(["money", "money"]));
    // delegates and a2a_callers are gone: callers and call_scopes decide who calls an agent on every path
    for field in ["delegates", "a2a_callers"] {
        let errs = codes_after(|v| v["agents"][0][field] = json!([]));
        assert!(
            errs.iter().any(|(c, _)| *c == "E_SCHEMA"),
            "{field}: {errs:?}"
        );
    }
    // the topic an agent's runs invalidate is one the plugin declares
    expect!(
        "E_AGENT_TOPIC_UNKNOWN",
        "agents[sync].topic",
        |v| v["agents"][0]["topic"] = json!("sync_runs")
    );
}

#[test]
fn connections_are_declared_and_named_by_agents() {
    let mut v = orders();
    v["connections"] = json!([
        { "name": "research", "kind": "llm", "title": "Research model" },
        { "name": "speech", "kind": "stt" },
        { "name": "basemap", "kind": "maps", "title": "Maps" },
    ]);
    v["agents"][0]["connection"] = json!("research");
    v["agents"][0]["ssh_key"] = json!(true);
    let d: Descriptor = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(validate(&d), vec![]);
    // the connections, the agent's connection and its key are in the manifest: whoever installs the plugin sees them
    let m = to_manifest(&d);
    assert_eq!(m.connections.len(), 3);
    assert_eq!(m.connections[2].kind, "maps");
    assert_eq!(
        (m.agents[0].connection.as_str(), m.agents[0].ssh_key),
        ("research", true)
    );
    assert!(m.validate().is_ok());
    // a dependency's connection is named <dependency>.<name>
    v["agents"][0]["connection"] = json!("customers.models");
    let d: Descriptor = serde_json::from_value(v).unwrap();
    assert_eq!(validate(&d), vec![]);

    let with = |f: &dyn Fn(&mut Value)| {
        codes_after(|v| {
            v["connections"] = json!([{ "name": "research", "kind": "llm" }, { "name": "speech", "kind": "stt" },
                       { "name": "basemap", "kind": "maps" }]);
            f(v)
        })
    };
    for (connection, why) in [
        ("ghost", "not a connection"),
        ("speech", "not llm"),
        ("basemap", "maps, not llm"),
        ("crm.models", "no dependency"),
        ("customers.Models", "bad shape"),
    ] {
        let errs = with(&|v| v["agents"][0]["connection"] = json!(connection));
        assert!(
            has(&errs, "E_AGENT_CONNECTION", "agents[sync].connection"),
            "{why}: {errs:?}"
        );
    }
    let errs = with(&|v| v["connections"][0]["name"] = json!("Research"));
    assert!(
        has(&errs, "E_CONNECTION_NAME", "connections[Research].name"),
        "{errs:?}"
    );
    let errs = with(&|v| v["connections"][1]["name"] = json!("research"));
    assert!(
        has(&errs, "E_CONNECTION_DUP", "connections[research]"),
        "{errs:?}"
    );
    let errs = with(&|v| v["connections"][1]["kind"] = json!("tts"));
    assert!(
        has(&errs, "E_CONNECTION_KIND", "connections[speech].kind"),
        "{errs:?}"
    );
    let errs = with(&|v| v["connections"][0]["title"] = json!("x".repeat(81)));
    assert!(
        has(&errs, "E_CONNECTION_TEXT", "connections[research]"),
        "{errs:?}"
    );
}

#[test]
fn agent_modes_and_workspace_operations() {
    let mut v = orders();
    v["agents"][0]["modes"] = json!(["service", "delegated"]);
    v["agents"][0]["scopes"] = json!(["read"]);
    v["workspace_operations"] = json!(["groups_add_member", "invitations_create"]);
    let d: Descriptor = serde_json::from_value(v).unwrap();
    assert_eq!(validate(&d), vec![]);
    // whoever installs the plugin sees both
    let m = to_manifest(&d);
    assert!(m.validate().is_ok());
    assert_eq!(m.agents[0].modes, ["service", "delegated"]);
    assert_eq!(
        m.workspace_operations,
        ["groups_add_member", "invitations_create"]
    );
    expect!(
        "E_AGENT_MODE_UNKNOWN",
        "agents[sync].modes[0]",
        |v| v["agents"][0]["modes"] = json!(["own"])
    );
    expect!(
        "E_AGENT_MODE_UNKNOWN",
        "agents[sync].modes[1]",
        |v| v["agents"][0]["modes"] = json!(["service", "service"])
    );
    expect!(
        "E_WORKSPACE_OPERATION_UNKNOWN",
        "workspace_operations[0]",
        |v| v["workspace_operations"] = json!(["groups_purge"])
    );
    expect!(
        "E_WORKSPACE_OPERATION_UNKNOWN",
        "workspace_operations[1]",
        |v| v["workspace_operations"] = json!(["access_grant", "access_grant"])
    );
    for op in [
        "invitations_create",
        "invitations_revoke",
        "groups_create",
        "groups_rename",
        "groups_delete",
        "groups_add_member",
        "groups_remove_member",
        "access_grant",
        "access_revoke",
    ] {
        assert!(crate::WORKSPACE_OPERATIONS.contains(&op), "{op}");
    }
}

#[test]
fn api_connections_their_oauth_and_who_uses_them() {
    let api = |v: &mut Value| {
        v["connections"] = json!([
            { "name": "research", "kind": "llm" },
            { "name": "github", "kind": "api", "base_url": "https://api.github.com",
              "oauth": { "grant": "device_code", "scopes": ["repo"] }, "roles": ["manager", "workspace.admin"] },
        ]);
        v["agents"][0]["callers"] = json!(["clerk", "workspace.admin"]);
        v["uses_connections"] = json!(["customers.crm"]);
    };
    let mut v = orders();
    api(&mut v);
    let d: Descriptor = serde_json::from_value(v).unwrap();
    assert_eq!(validate(&d), vec![]);
    // what whoever installs the plugin reviews is in the manifest
    let m = to_manifest(&d);
    assert!(m.validate().is_ok());
    assert_eq!(m.agents[0].callers, ["clerk", "workspace.admin"]);
    assert_eq!(m.connections[1].roles, ["manager", "workspace.admin"]);
    assert_eq!(m.uses_connections, ["customers.crm"]);
    assert_eq!(m.connections[1].base_url, "https://api.github.com");
    assert_eq!(
        m.connections[1].oauth.as_ref().unwrap().grant,
        "device_code"
    );

    let with = |f: &dyn Fn(&mut Value)| {
        codes_after(|v| {
            api(v);
            f(v)
        })
    };
    // an api connection names who may use it; the other kinds take no roles
    let errs = with(&|v| v["connections"][1]["roles"] = json!([]));
    assert!(
        has(&errs, "E_CONNECTION_ROLES", "connections[github].roles"),
        "{errs:?}"
    );
    let errs = with(&|v| v["connections"][0]["roles"] = json!(["clerk"]));
    assert!(
        has(&errs, "E_CONNECTION_ROLES", "connections[research].roles"),
        "{errs:?}"
    );
    for (role, why) in [
        ("ghost", "not declared"),
        ("workspace.guest", "not a base role"),
        ("customers.clerk", "another plugin's"),
    ] {
        let errs = with(&|v| v["connections"][1]["roles"] = json!([role]));
        assert!(
            has(&errs, "E_CONNECTION_ROLES", "connections[github].roles[0]"),
            "{why}: {errs:?}"
        );
    }
    let errs = with(&|v| v["connections"][1]["roles"] = json!(["clerk", "clerk"]));
    assert!(
        has(&errs, "E_CONNECTION_ROLES", "connections[github].roles[1]"),
        "{errs:?}"
    );
    // who may start an agent, on every path
    let errs = with(&|v| v["agents"][0]["callers"] = json!(["ghost"]));
    assert!(
        has(&errs, "E_AGENT_CALLERS", "agents[sync].callers[0]"),
        "{errs:?}"
    );
    let errs = with(&|v| v["agents"][0]["callers"] = json!(["manager", "manager"]));
    assert!(
        has(&errs, "E_AGENT_CALLERS", "agents[sync].callers[1]"),
        "{errs:?}"
    );
    let errs = with(&|v| {
        let roles: Vec<Value> = (0..33)
            .map(|i| json!({ "name": format!("r{i}") }))
            .collect();
        v["roles"] = json!(roles);
        v["agents"][0]["roles"] = json!([]);
        v["agents"][0]["callers"] = json!((0..33).map(|i| format!("r{i}")).collect::<Vec<_>>());
        v["connections"][1]["roles"] = json!(["workspace.admin"]);
    });
    assert!(
        has(&errs, "E_AGENT_CALLERS", "agents[sync].callers"),
        "{errs:?}"
    );
    // uses is gone: the agent reaches the plugin's api connections and those of uses_connections
    let errs = with(&|v| v["agents"][0]["uses"] = json!(["github"]));
    assert!(errs.iter().any(|(c, _)| *c == "E_SCHEMA"), "{errs:?}");
    for (uses, why) in [
        ("github", "own: no entry"),
        ("crm.github", "no dependency"),
        ("customers.", "bad shape"),
    ] {
        let errs = with(&|v| v["uses_connections"] = json!([uses]));
        assert!(
            has(&errs, "E_USES_CONNECTION", "uses_connections[0]"),
            "{why}: {errs:?}"
        );
    }
    let errs = with(&|v| v["uses_connections"] = json!(["customers.crm", "customers.crm"]));
    assert!(
        has(&errs, "E_USES_CONNECTION", "uses_connections[1]"),
        "{errs:?}"
    );
    for (base_url, why) in [
        (json!("api.github.com"), "no scheme"),
        (json!("https://api.github.com?x=1"), "a query"),
    ] {
        let errs = with(&|v| v["connections"][1]["base_url"] = base_url.clone());
        assert!(
            has(
                &errs,
                "E_CONNECTION_BASE_URL",
                "connections[github].base_url"
            ),
            "{why}: {errs:?}"
        );
    }
    let errs = with(&|v| v["connections"][0]["base_url"] = json!("https://api.example.com"));
    assert!(
        has(
            &errs,
            "E_CONNECTION_BASE_URL",
            "connections[research].base_url"
        ),
        "{errs:?}"
    );
    let errs = with(&|v| v["connections"][0]["oauth"] = json!({ "grant": "device_code" }));
    assert!(
        has(&errs, "E_CONNECTION_OAUTH", "connections[research].oauth"),
        "{errs:?}"
    );
    for (oauth, why) in [
        (json!({ "grant": "password" }), "grant"),
        (
            json!({ "grant": "device_code", "scopes": ["repo", "repo"] }),
            "scope twice",
        ),
        (
            json!({ "grant": "device_code", "scopes": ["a b"] }),
            "bad scope",
        ),
        (
            json!({ "grant": "device_code", "audience": "a b" }),
            "audience",
        ),
    ] {
        let errs = with(&|v| v["connections"][1]["oauth"] = oauth.clone());
        assert!(
            has(&errs, "E_CONNECTION_OAUTH", "connections[github].oauth"),
            "{why}: {errs:?}"
        );
    }
    // where the provider is, is the workspace's: a declaration never names it
    for field in [
        "issuer",
        "discovery_url",
        "authorization_endpoint",
        "token_endpoint",
    ] {
        let mut v = orders();
        api(&mut v);
        v["connections"][1]["oauth"][field] = json!("https://id.example.com");
        let err = parse(v.to_string().as_bytes()).unwrap_err();
        assert!(err.message.contains(field), "{field}: {err:?}");
    }
}

#[test]
fn an_agent_s_scopes_and_call_scopes_are_in_the_manifest() {
    let scoped = |v: &mut Value| {
        v["scopes"].as_array_mut().unwrap().push(
            json!({ "name": "propose", "title": "Propose", "description": "", "sensitive": false }),
        );
        v["agents"][0]["modes"] = json!(["delegated"]);
        v["agents"][0]["scopes"] = json!(["read", "propose", "customers:read"]);
        v["agents"][0]["call_scopes"] = json!(["propose"]);
    };
    let mut v = orders();
    scoped(&mut v);
    let d: Descriptor = serde_json::from_value(v).unwrap();
    assert_eq!(validate(&d), vec![]);
    // what the agent's runs may use and what its callers carry: whoever installs the plugin reviews both
    let m = to_manifest(&d);
    assert!(m.validate().is_ok());
    assert_eq!(m.agents[0].scopes, ["read", "propose", "customers:read"]);
    assert_eq!(m.agents[0].call_scopes, ["propose"]);
    assert_eq!(
        m.agents[0].resolved_scopes("orders"),
        ["orders:read", "orders:propose", "customers:read"]
    );
    let mut without = d.clone();
    without.agents[0].call_scopes.clear();
    assert_ne!(m.digest(), to_manifest(&without).digest());
    // the descriptor JSON keys
    let json = serde_json::to_value(&d).unwrap();
    assert_eq!(
        json["agents"][0]["scopes"],
        json!(["read", "propose", "customers:read"])
    );
    assert_eq!(json["agents"][0]["call_scopes"], json!(["propose"]));
    let with = |f: &dyn Fn(&mut Value)| {
        codes_after(|v| {
            scoped(v);
            f(v)
        })
    };
    for (scopes, path, why) in [
        (json!(["ghost"]), "agents[sync].scopes[0]", "not declared"),
        (
            json!(["use"]),
            "agents[sync].scopes[0]",
            "reach is implicit",
        ),
        (
            json!(["customers:use"]),
            "agents[sync].scopes[0]",
            "reach is implicit",
        ),
        (
            json!(["crm:read"]),
            "agents[sync].scopes[0]",
            "not a dependency",
        ),
        (json!(["customers:"]), "agents[sync].scopes[0]", "bad shape"),
        (json!(["read", "read"]), "agents[sync].scopes[1]", "twice"),
        (json!([]), "agents[sync].scopes", "delegated without scopes"),
        (
            json!(
                (0..33)
                    .map(|i| format!("customers:s{i}"))
                    .collect::<Vec<_>>()
            ),
            "agents[sync].scopes",
            "more than 32",
        ),
    ] {
        let errs = with(&|v| v["agents"][0]["scopes"] = scopes.clone());
        assert!(has(&errs, "E_AGENT_SCOPES", path), "{why}: {errs:?}");
    }
    // a service agent may leave its scopes out: no narrowing
    let errs = with(&|v| {
        v["agents"][0]["modes"] = json!(["service"]);
        v["agents"][0]["scopes"] = json!([]);
    });
    assert_eq!(errs, vec![]);
    for (call_scopes, path, why) in [
        (
            json!(["ghost"]),
            "agents[sync].call_scopes[0]",
            "not declared",
        ),
        (
            json!(["customers:read"]),
            "agents[sync].call_scopes[0]",
            "not the plugin's own",
        ),
        (
            json!(["propose", "propose"]),
            "agents[sync].call_scopes[1]",
            "twice",
        ),
    ] {
        let errs = with(&|v| v["agents"][0]["call_scopes"] = call_scopes.clone());
        assert!(has(&errs, "E_AGENT_CALL_SCOPES", path), "{why}: {errs:?}");
    }
}

#[test]
fn an_agent_s_dependency_scopes_are_checked_against_the_lock() {
    let mut v = orders();
    v["agents"][0]["scopes"] = json!(["customers:read", "customers:export", "customers:write"]);
    let d: Descriptor = serde_json::from_value(v).unwrap();
    assert_eq!(validate(&d), vec![]);
    let pinned = |scopes: &[&str]| crate::lock::Lock {
        lock: crate::lock::LOCK_FORMAT,
        plugin: "orders".into(),
        dependencies: vec![crate::lock::LockedDependency {
            plugin: "customers".into(),
            name: "customers".into(),
            version: "1.2.0".into(),
            digest: String::new(),
            calls: vec![],
            reads: Default::default(),
            lake_models: vec![],
            olap_entities: vec![],
            scopes: scopes.iter().map(|s| s.to_string()).collect(),
        }],
        ..Default::default()
    };
    // read and write always exist; export only when the pinned contract declares it
    let errs = crate::lock::agent_dependency_scopes(&d, &pinned(&["read", "write"]));
    assert_eq!(
        errs.iter()
            .map(|e| (e.code, e.path.as_str()))
            .collect::<Vec<_>>(),
        [("E_AGENT_SCOPES", "agents[sync].scopes[1]")]
    );
    assert!(
        errs[0]
            .message
            .contains("customers 1.2.0 declares no scope \"export\""),
        "{errs:?}"
    );
    assert_eq!(
        crate::lock::agent_dependency_scopes(&d, &pinned(&["read", "write", "export"])),
        vec![]
    );
    // a lock pinned before it recorded scopes knows only read and write
    assert_eq!(
        crate::lock::agent_dependency_scopes(&d, &pinned(&[])).len(),
        1
    );
    // a dependency the lock does not pin is the dependency checks' to report
    assert_eq!(
        crate::lock::agent_dependency_scopes(&d, &crate::lock::Lock::default()),
        vec![]
    );
}

#[test]
fn many_scopes_warn() {
    let mut v = orders();
    let mut scopes: Vec<Value> = (0..16)
        .map(|i| json!({ "name": format!("s{i}"), "title": "", "description": "", "sensitive": false }))
        .collect();
    // the implicit read and write are not counted
    scopes.push(json!({ "name": "read", "title": "", "description": "", "sensitive": false }));
    v["scopes"] = json!(scopes);
    let d: Descriptor = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(validate(&d), vec![]);
    assert!(crate::scopes_many(&d).is_none());
    v["scopes"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "s16", "title": "", "description": "", "sensitive": false }));
    let d: Descriptor = serde_json::from_value(v).unwrap();
    let w = crate::warnings(&d);
    let many: Vec<_> = w.iter().filter(|e| e.code == "W_SCOPES_MANY").collect();
    assert_eq!(many.len(), 1, "{w:?}");
    assert_eq!(many[0].path, "scopes");
    assert!(many[0].message.contains("declares 17 scopes"), "{w:?}");
}

#[test]
fn an_agent_names_a_topic_of_its_plugin() {
    let mut v = orders();
    v["messages"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "AllRuns", "fields": [] }));
    v["topics"] = json!([{ "name": "sync_runs", "key": "AllRuns" }]);
    v["agents"][0]["topic"] = json!("sync_runs");
    let d: Descriptor = serde_json::from_value(v).unwrap();
    assert_eq!(validate(&d), vec![]);
    assert_eq!(d.agents[0].topic, "sync_runs");
    // the topic is how the agent runs, not what it may do: the manifest does not carry it
    let mut without = d.clone();
    without.agents[0].topic.clear();
    assert_eq!(to_manifest(&d), to_manifest(&without));
    // an agent that names none describes itself as before
    let bare = serde_json::to_value(&without).unwrap();
    assert!(bare["agents"][0].get("topic").is_none());
}

#[test]
fn an_agent_says_how_it_runs_and_the_manifest_stays_as_it_was() {
    let bare = orders();
    let mut v = orders();
    v["agents"][0] = json!({
        "name": "sync", "roles": ["clerk"], "title": "Sync", "description": "Keeps orders in step.",
        "engine": "codex", "model": "gpt-5.5", "session": true, "timeout_s": 900, "skills": ["money"],
    });
    let checked = check(v.to_string().as_bytes()).unwrap();
    let a = &checked.descriptor.agents[0];
    assert_eq!(
        (a.engine.as_str(), a.model.as_str(), a.session, a.timeout_s),
        ("codex", "gpt-5.5", true, Some(900))
    );
    assert_eq!(a.skills, ["money"]);
    // none of it is in the manifest: what the plugin may do is what it was, and so is the digest
    let before = to_manifest(&check(bare.to_string().as_bytes()).unwrap().descriptor);
    let after = to_manifest(&checked.descriptor);
    assert_eq!(before, after);
    assert_eq!(before.digest(), after.digest());
    // an agent that declares none of it is written as before
    let plain: Descriptor = serde_json::from_value(bare).unwrap();
    assert_eq!(
        serde_json::to_value(&plain.agents[0]).unwrap(),
        json!({ "name": "sync", "roles": ["clerk"] })
    );
}

#[test]
fn dependencies() {
    expect!(
        "E_DEP_SELF",
        "dependencies[orders].plugin",
        |v| v["dependencies"][0]["plugin"] = json!("orders")
    );
    expect!("E_DEP_DUP", "dependencies[customers]", |v| {
        v["dependencies"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "plugin": "customers" }))
    });
    expect!("E_PLUGIN_ID", "dependencies[1].plugin", |v| {
        v["dependencies"]
            .as_array_mut()
            .unwrap()
            .push(json!({ "plugin": "Bad Name" }))
    });
    expect!("E_ENDPOINT_NAME", "dependencies[customers].calls[0]", |v| {
        v["dependencies"][0]["calls"][0] = json!("get_customer")
    });
}

#[test]
fn messages_enums_fields() {
    expect!("E_MSG_NAME", "messages[line].name", |v| v["messages"][1]
        ["name"] =
        json!("line"));
    expect!(
        "E_MSG_DUP",
        "messages[PlaceOrderRequest]",
        |v| v["messages"][1]["name"] = json!("PlaceOrderRequest")
    );
    expect!("E_MSG_DUP", "messages[OrderStatus]", |v| v["messages"][1]
        ["name"] =
        json!("OrderStatus"));
    expect!("E_MSG_DUP", "entities[order].message", |v| v["entities"]
        [0]["message"] =
        json!("Line"));
    expect!("E_ENUM_DUP", "enums[OrderStatus]", |v| v["enums"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "OrderStatus" })));
    expect!("E_ENUM_DUP", "enums[OrderStatus].values[1]", |v| v["enums"]
        [0]["values"][1] =
        json!("placed"));
    expect!(
        "E_FIELD_NAME",
        "messages[Line].fields[Sku].name",
        |v| v["messages"][1]["fields"][0]["name"] = json!("Sku")
    );
    expect!(
        "E_FIELD_DUP",
        "messages[Line].fields[sku]",
        |v| v["messages"][1]["fields"][1]["name"] = json!("sku")
    );
    expect!(
        "E_FIELD_DUP",
        "messages[Line].fields[quantity].number",
        |v| v["messages"][1]["fields"][1]["number"] = json!(1)
    );
    expect!(
        "E_FIELD_TYPE",
        "messages[Line].fields[sku].type",
        |v| v["messages"][1]["fields"][0]["type"] = json!("text")
    );
    expect!(
        "E_FIELD_TYPE",
        "messages[Line].fields[sku].type",
        |v| v["messages"][1]["fields"][0]["type"] = json!("message:Nope")
    );
    expect!(
        "E_FIELD_TYPE",
        "messages[Line].fields[sku].type",
        |v| v["messages"][1]["fields"][0]["type"] = json!("enum:Nope")
    );
    expect!(
        "E_FIELD_TYPE",
        "messages[Line].fields[sku].type",
        |v| v["messages"][1]["fields"][0]["type"] = json!("ref:orders.invoice")
    );
    expect!(
        "E_FIELD_TYPE",
        "messages[Line].fields[sku].type",
        |v| v["messages"][1]["fields"][0]["type"] = json!("ref:platform.tenant")
    );
    expect!(
        "E_FIELD_TYPE",
        "messages[Line].fields[sku].type",
        |v| v["messages"][1]["fields"][0]["type"] = json!("ref:billing.invoice")
    );
    expect!("E_FIELD_TYPE", "entities[order].fields[status].type", |v| {
        v["entities"][0]["fields"][1]["type"] = json!("enum:")
    });
}

#[test]
fn entities() {
    expect!("E_ENT_NAME", "entities[Order].name", |v| v["entities"][0]
        ["name"] =
        json!("Order"));
    expect!("E_ENT_DUP", "entities[order]", |v| {
        let mut e = v["entities"][0].clone();
        e["message"] = json!("Order2");
        v["entities"].as_array_mut().unwrap().push(e);
    });
    expect!(
        "E_ENT_NAME_RESERVED",
        "entities[order_with_deleted].name",
        |v| v["entities"][0]["name"] = json!("order_with_deleted")
    );
    expect!(
        "E_ENT_KEY",
        "entities[order].key",
        |v| v["entities"][0]["key"] = json!("serial")
    );
}

#[test]
fn endpoints() {
    expect!(
        "E_ENDPOINT_NAME",
        "endpoints[place_order].name",
        |v| v["endpoints"][0]["name"] = json!("place_order")
    );
    expect!(
        "E_ENDPOINT_DUP",
        "endpoints[PlaceOrder]",
        |v| v["endpoints"][1]["name"] = json!("PlaceOrder")
    );
    expect!("E_ENDPOINT_MESSAGE", "endpoints[PlaceOrder].input", |v| v
        ["endpoints"][0]["input"] =
        json!("Nope"));
    expect!("E_ENDPOINT_MESSAGE", "endpoints[PlaceOrder].output", |v| {
        v["endpoints"][0]["output"] = json!("OrderStatus")
    });
    expect!(
        "E_ENDPOINT_ROLE_UNKNOWN",
        "endpoints[PlaceOrder].roles[1]",
        |v| v["endpoints"][0]["roles"][1] = json!("boss")
    );
    expect!(
        "E_ENDPOINT_SCOPE_UNKNOWN",
        "endpoints[PlaceOrder].scopes[0]",
        |v| v["endpoints"][0]["scopes"][0] = json!("admin")
    );
    expect!(
        "E_ENDPOINT_SCOPE_MANY",
        "endpoints[PlaceOrder].scopes",
        |v| v["endpoints"][0]["scopes"] = json!(["read", "write"])
    );
    expect!(
        "E_ENDPOINT_TIMEOUT_RANGE",
        "endpoints[PlaceOrder].timeout_ms",
        |v| v["endpoints"][0]["timeout_ms"] = json!(0)
    );
    expect!(
        "E_ENDPOINT_TIMEOUT_RANGE",
        "endpoints[PlaceOrder].timeout_ms",
        |v| v["endpoints"][0]["timeout_ms"] = json!(600_001)
    );
    // workspace roles need no declaration
    assert!(codes_after(|v| v["endpoints"][0]["roles"][1] = json!("workspace.admin")).is_empty());
}

/// `orders()` with a public typed endpoint `Subscribe` and a public raw endpoint `PaymentHook`, both valid.
fn with_public() -> Value {
    let mut v = orders();
    v["messages"].as_array_mut().unwrap().push(json!(
        { "name": "SubscribeRequest", "kind": "message", "description": "",
          "fields": [{ "name": "email", "number": 1, "type": "string", "repeated": false, "optional": false, "description": "" }] }));
    v["endpoints"].as_array_mut().unwrap().extend([
        json!({ "name": "Subscribe", "input": "SubscribeRequest", "output": "Line", "auth": "public",
                "roles": [], "scopes": [] }),
        json!({ "name": "PaymentHook", "input": "", "output": "", "auth": "public", "raw": true,
                "methods": ["POST", "GET"], "roles": [], "scopes": [], "timeout_ms": 5000 }),
    ]);
    v
}

fn public_codes_after(f: impl FnOnce(&mut Value)) -> Vec<(&'static str, String)> {
    let mut v = with_public();
    f(&mut v);
    errors(&v).into_iter().map(|e| (e.code, e.path)).collect()
}

#[test]
fn public_and_raw_endpoints() {
    assert_eq!(public_codes_after(|_| {}), vec![]);
    // a raw endpoint may leave input and output out altogether, and its methods (POST)
    assert_eq!(
        public_codes_after(|v| {
            let e = v["endpoints"][3].as_object_mut().unwrap();
            e.remove("input");
            e.remove("output");
            e.remove("methods");
        }),
        vec![]
    );
    let e = |code: &'static str, path: &str| vec![(code, path.to_string())];
    assert_eq!(
        public_codes_after(|v| v["endpoints"][2]["roles"] = json!(["clerk"])),
        e("E_ENDPOINT_PUBLIC_ACCESS", "endpoints[Subscribe].roles")
    );
    assert_eq!(
        public_codes_after(|v| v["endpoints"][3]["scopes"] = json!(["write"])),
        e("E_ENDPOINT_PUBLIC_ACCESS", "endpoints[PaymentHook].scopes")
    );
    // a file field, at any depth of the input
    assert_eq!(
        public_codes_after(|v| {
            v["messages"][2]["fields"].as_array_mut().unwrap().push(json!(
                { "name": "cv", "number": 2, "type": "file", "repeated": false, "optional": true, "description": "" }));
        }),
        e("E_ENDPOINT_PUBLIC_FILES", "endpoints[Subscribe].input")
    );
    assert_eq!(
        public_codes_after(|v| {
            v["messages"][1]["fields"].as_array_mut().unwrap().push(json!(
                { "name": "photo", "number": 3, "type": "file", "repeated": false, "optional": true, "description": "" }));
            v["endpoints"][2]["input"] = json!("PlaceOrderRequest");
        }),
        e("E_ENDPOINT_PUBLIC_FILES", "endpoints[Subscribe].input")
    );
    // the same message on an endpoint that is not public is fine
    assert_eq!(
        public_codes_after(|v| {
            v["messages"][2]["fields"].as_array_mut().unwrap().push(json!(
                { "name": "cv", "number": 2, "type": "file", "repeated": false, "optional": true, "description": "" }));
            v["endpoints"][2]["auth"] = json!("user");
        }),
        vec![]
    );
    assert_eq!(
        public_codes_after(|v| v["endpoints"][3]["input"] = json!("SubscribeRequest")),
        e("E_ENDPOINT_RAW_SHAPE", "endpoints[PaymentHook].input")
    );
    assert_eq!(
        public_codes_after(|v| v["endpoints"][3]["output"] = json!("Line")),
        e("E_ENDPOINT_RAW_SHAPE", "endpoints[PaymentHook].output")
    );
    assert_eq!(
        public_codes_after(|v| v["endpoints"][3]["methods"] = json!(["post", "TRACE"])),
        vec![
            (
                "E_ENDPOINT_RAW_SHAPE",
                "endpoints[PaymentHook].methods[0]".to_string()
            ),
            (
                "E_ENDPOINT_RAW_SHAPE",
                "endpoints[PaymentHook].methods[1]".to_string()
            )
        ]
    );
    assert_eq!(
        public_codes_after(|v| v["endpoints"][3]["methods"] = json!(["GET", "GET"])),
        e("E_ENDPOINT_RAW_SHAPE", "endpoints[PaymentHook].methods[1]")
    );
    assert!(has(
        &public_codes_after(|v| v["endpoints"][3]["ui"] = json!(true)),
        "E_ENDPOINT_RAW_SHAPE",
        "endpoints[PaymentHook].ui"
    ));
    assert_eq!(
        public_codes_after(|v| v["endpoints"][2]["methods"] = json!(["GET"])),
        e("E_ENDPOINT_RAW_SHAPE", "endpoints[Subscribe].methods")
    );
    // a typed endpoint still needs its messages
    assert_eq!(
        public_codes_after(|v| v["endpoints"][2]["input"] = json!("")),
        e("E_ENDPOINT_MESSAGE", "endpoints[Subscribe].input")
    );
}

#[test]
fn public_endpoints_need_no_scope_in_the_manifest() {
    let c = check(with_public().to_string().as_bytes()).unwrap();
    let d = &c.descriptor;
    assert_eq!(d.endpoints[3].http_methods(), vec!["POST", "GET"]);
    assert_eq!(d.endpoints[2].http_methods(), vec!["POST"]);
    assert!(d.endpoints[3].raw && d.endpoints[3].is_public());
    let m = to_manifest(d);
    m.validate().unwrap();
    let req = |method: &str| m.requires.iter().find(|r| r.method == method).unwrap();
    assert_eq!(req("/orders.v1.Orders/Subscribe").scope, "");
    assert_eq!(req("/orders.v1.Orders/PaymentHook").scope, "");
    assert_eq!(req("/orders.v1.Orders/PlaceOrder").scope, "write");
    // a raw endpoint is no rpc of the contract's proto
    let proto = to_proto(d, None);
    assert!(
        proto.contains("rpc Subscribe(SubscribeRequest) returns (Line);"),
        "{proto}"
    );
    assert!(!proto.contains("PaymentHook"), "{proto}");
}

#[test]
fn all_errors_are_collected() {
    let errs = codes_after(|v| {
        v["id"] = json!("core");
        v["version"] = json!("x");
        v["endpoints"][0]["roles"][0] = json!("ghost");
        v["capabilities"][0]["reason"] = json!("");
    });
    let codes: Vec<&str> = errs.iter().map(|e| e.0).collect();
    assert_eq!(
        codes,
        // the refs to its own entity name the old id: E_FIELD_TYPE as well, and the id is not its own any more
        vec![
            "E_PLUGIN_ID_RESERVED",
            "E_PLUGIN_VERSION",
            "E_CAPABILITY_REASON",
            "E_FIELD_TYPE",
            "E_FIELD_TYPE",
            "E_PK_TYPE",
            "E_ENDPOINT_ROLE_UNKNOWN"
        ]
    );
}

#[test]
fn display_has_code_path_and_help() {
    let e = Error::new(
        "E_ENDPOINT_ROLE_UNKNOWN",
        "endpoints[PlaceOrder].roles[1]",
        "role \"boss\" is not declared",
    )
    .help("declare it");
    assert_eq!(
        e.to_string(),
        "error[E_ENDPOINT_ROLE_UNKNOWN] at endpoints[PlaceOrder].roles[1]: role \"boss\" is not declared\n  help: declare it"
    );
}

#[test]
fn canonical_json_sorts_keys_and_keeps_arrays() {
    let v = json!({ "b": [3, 1, { "z": 1, "a": "x\"y" }], "a": null, "é": 1.5, "A": true });
    assert_eq!(
        canonical_json(&v),
        r#"{"A":true,"a":null,"b":[3,1,{"a":"x\"y","z":1}],"é":1.5}"#
    );
    // the same document in another key order and spacing
    let other =
        r#"{ "A": true, "é": 1.5, "b": [3, 1, {"z": 1, "a": "x\"y"}], "a": null }"#.as_bytes();
    assert_eq!(canonicalize(other).unwrap(), canonical_json(&v));
    let c = check(orders().to_string().as_bytes()).unwrap();
    assert_eq!(
        c.canonical,
        canonical_json(&serde_json::from_str(&c.canonical).unwrap())
    );
}

#[test]
fn manifest_from_descriptor() {
    let c = check(orders().to_string().as_bytes()).unwrap();
    let m = to_manifest(&c.descriptor);
    m.validate().unwrap();
    // read is declared, write is added with the default title
    let scopes: Vec<(&str, &str)> = m
        .scopes
        .iter()
        .map(|s| (s.name.as_str(), s.title.as_str()))
        .collect();
    assert_eq!(
        scopes,
        vec![("write", "Change Orders"), ("read", "Read orders")]
    );
    assert_eq!(m.roles[0].default_for.as_deref(), Some("member"));
    assert_eq!(m.depends, vec!["customers"]);
    assert_eq!(m.calls, vec!["/customers.v1.Customers/GetCustomer"]);
    assert_eq!(m.permissions, vec!["members.email"]);
    assert_eq!(m.agents[0].roles, vec!["clerk"]);
    assert_eq!(m.requires[0].method, "/orders.v1.Orders/PlaceOrder");
    assert_eq!(m.requires[0].scope, "write");
    assert_eq!(m.requires[0].any_role, vec!["clerk", "manager"]);
    assert_eq!(m.requires[1].scope, "read");
    assert!(m.requires[1].any_role.is_empty());
}

#[test]
fn manifest_defaults() {
    let d = parse(
        br#"{"schema":1,"id":"hello","version":"0.1.0",
        "messages":[{"name":"HelloRequest"},{"name":"HelloReply"}],
        "endpoints":[{"name":"Hello","input":"HelloRequest","output":"HelloReply"}]}"#,
    )
    .unwrap();
    assert!(validate(&d).is_empty());
    let m = to_manifest(&d);
    let names: Vec<&str> = m.scopes.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["read", "write"]);
    assert_eq!(m.scopes[0].title, "Read hello");
    assert_eq!(m.requires[0].method, "/hello.v1.Hello/Hello");
    assert_eq!(m.requires[0].scope, "write");
    m.validate().unwrap();
}

#[test]
fn field_types_parse() {
    assert_eq!(
        FieldType::parse("decimal"),
        Some(FieldType::Scalar("decimal"))
    );
    assert_eq!(
        FieldType::parse("message:Line"),
        Some(FieldType::Message("Line".into()))
    );
    assert_eq!(
        FieldType::parse("ref:platform.user"),
        Some(FieldType::Ref {
            plugin: "platform".into(),
            entity: "user".into()
        })
    );
    assert_eq!(FieldType::parse("ref:platform"), None);
    assert_eq!(FieldType::parse("message:"), None);
    assert_eq!(FieldType::parse("float"), None);
}

/// The descriptor the three SDKs print for `sdk/conformance/hello` (an entity whose message is listed in `messages`
/// too) is a valid one.
#[test]
fn the_conformance_hello_validates() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../sdk/conformance/hello/descriptor.json"
    );
    let d = parse(&std::fs::read(path).expect("the fixture")).expect("parses");
    assert_eq!(validate(&d), vec![]);
}

/// The descriptor the three SDKs print for `sdk/conformance/notify` (notification kinds, the capability `push:send`,
/// `ui` endpoints an ask's buttons call, the screen and overlay its links open) is a valid one.
#[test]
fn the_conformance_notify_validates() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../sdk/conformance/notify/descriptor.json"
    );
    let d = parse(&std::fs::read(path).expect("the fixture")).expect("parses");
    assert_eq!(validate(&d), vec![]);
    let kinds: Vec<_> = d
        .notifications
        .iter()
        .map(|k| (k.name.as_str(), k.tab.as_str(), k.digest))
        .collect();
    assert_eq!(
        kinds,
        [
            ("mention", "for_you", true),
            ("thread_reply", "watching", false)
        ]
    );
}

/// The storage members of an entity: per-field `unique` and `index`, entity `indexes`; all optional, so a
/// descriptor without them reads as before.
#[test]
fn entity_storage_members() {
    let mut v = orders();
    v["entities"][0]["fields"][0]["unique"] = json!(true);
    v["entities"][0]["fields"][2]["index"] = json!(true);
    v["entities"][0]["indexes"] = json!([
        { "columns": [{ "name": "created_by" }, { "name": "created_at", "desc": true }, { "name": "id" }] },
        { "columns": [{ "name": "status" }, { "name": "number" }], "unique": true },
        { "columns": [{ "name": "number", "nulls_first": true }, { "name": "status", "desc": true, "nulls_first": false }] }
    ]);
    assert_eq!(errors(&v), vec![]);
    let d = parse(v.to_string().as_bytes()).unwrap();
    let e = &d.entities[0];
    assert!(e.fields[0].unique && !e.fields[0].index);
    assert!(e.fields[2].index);
    assert_eq!(e.indexes.len(), 3);
    assert!(e.indexes[0].columns[1].desc && e.indexes[1].unique);
    assert!(!e.indexes[0].columns[1].nulls_first);
    let ix = &e.indexes[2].columns;
    assert!(ix[0].nulls_first && !ix[0].desc && ix[1].desc && !ix[1].nulls_first);
    // the default place of the nulls is not written back
    let back = serde_json::to_value(&d).unwrap();
    assert_eq!(
        back["entities"][0]["indexes"][2]["columns"],
        json!([{ "name": "number", "nulls_first": true }, { "name": "status", "desc": true }])
    );
    // absent members are not written back
    let back = serde_json::to_value(parse(orders().to_string().as_bytes()).unwrap()).unwrap();
    assert!(back["entities"][0].get("indexes").is_none());
    assert!(back["entities"][0]["fields"][0].get("unique").is_none());
    assert!(back["entities"][0]["fields"][0].get("index").is_none());
}

#[test]
fn entity_rules() {
    expect!("E_ENT_LABEL", "entities[order].label", |v| v["entities"]
        [0]["label"] =
        json!("nope"));
    expect!("E_ENT_APPEND_ONLY_VERSION", "entities[order]", |v| {
        v["entities"][0]["append_only"] = json!(true)
    });
    expect!("E_ENT_SOFT_DELETE_APPEND_ONLY", "entities[order]", |v| {
        v["entities"][0]["version"] = json!(false);
        v["entities"][0]["append_only"] = json!(true);
        v["entities"][0]["soft_delete"] = json!(true);
    });
    expect!("E_PK_MISSING", "entities[order]", |v| {
        v["entities"][0]["fields"].as_array_mut().unwrap().remove(5);
    });
    expect!("E_PK_TYPE", "entities[order].fields[id].type", |v| {
        v["entities"][0]["fields"][5]["type"] = json!("int64")
    });
    expect!("E_PK_TYPE", "entities[order].fields[id].type", |v| {
        v["entities"][0]["fields"][5]["optional"] = json!(true)
    });
    expect!(
        "E_COL_RESERVED",
        "entities[order].fields[created_at].name",
        |v| {
            let f = json!({ "name": "created_at", "number": 9, "type": "timestamp", "repeated": false, "optional": false, "description": "" });
            v["entities"][0]["fields"].as_array_mut().unwrap().push(f);
        }
    );
    expect!("E_COL_MODIFIER", "messages[Line].fields[sku]", |v| {
        v["messages"][1]["fields"][0]["unique"] = json!(true)
    });
    expect!("E_UNIQUE_TYPE", "entities[order].fields[total]", |v| {
        v["entities"][0]["fields"][4]["type"] = json!("json");
        v["entities"][0]["fields"][4]["unique"] = json!(true);
    });
    expect!(
        "E_IDX_COLUMN",
        "entities[order].indexes[0].columns[0]",
        |v| { v["entities"][0]["indexes"] = json!([{ "columns": [{ "name": "nope" }] }]) }
    );
    // deleted_at exists only on a soft-delete entity
    expect!(
        "E_IDX_COLUMN",
        "entities[order].indexes[0].columns[0]",
        |v| { v["entities"][0]["indexes"] = json!([{ "columns": [{ "name": "deleted_at" }] }]) }
    );
    expect!("E_IDX_COLUMN", "entities[order].indexes[0]", |v| {
        v["entities"][0]["indexes"] = json!([{ "columns": [] }])
    });
    expect!(
        "E_IDX_COLUMN",
        "entities[order].indexes[0].columns[1]",
        |v| {
            v["entities"][0]["indexes"] =
                json!([{ "columns": [{ "name": "status" }, { "name": "status" }] }])
        }
    );
    // the name `<plugin>_<entity>` must stay within 50 characters
    let long = "a".repeat(44);
    let errs = codes_after(|v| {
        v["entities"][0]["name"] = json!(long);
        v["entities"][0]["fields"][3]["type"] = json!(format!("ref:orders.{long}"));
        v["entities"][0]["fields"][5]["type"] = json!(format!("ref:orders.{long}"));
    });
    assert_eq!(
        errs,
        vec![("E_ENT_NAME_LENGTH", format!("entities[{long}].name"))]
    );
    // system columns may be named
    let errs = codes_after(|v| {
        v["entities"][0]["indexes"] =
            json!([{ "columns": [{ "name": "version" }, { "name": "updated_at" }] }])
    });
    assert_eq!(errs, vec![]);
}

/// An entity's message listed in `messages` too (as the SDKs print it) is the same message, not a duplicate; a
/// different message of that name is.
#[test]
fn an_entity_message_listed_in_messages() {
    let mut v = orders();
    let fields = v["entities"][0]["fields"].clone();
    v["messages"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "name": "Order", "kind": "message", "description": "", "fields": fields }));
    assert_eq!(errors(&v), vec![]);
    v["messages"][2]["fields"].as_array_mut().unwrap().pop();
    assert!(has(
        &errors(&v)
            .into_iter()
            .map(|e| (e.code, e.path))
            .collect::<Vec<_>>(),
        "E_MSG_DUP",
        "entities[order].message"
    ));
}

/// `orders` with an optional encrypted field `note` on `order`, then changed by `f`.
fn encrypted_after(f: impl FnOnce(&mut Value)) -> Vec<(&'static str, String)> {
    codes_after(|v| {
        v["entities"][0]["fields"].as_array_mut().unwrap().push(json!(
            { "name": "note", "number": 7, "type": "string", "optional": true, "encrypted": true }
        ));
        f(v)
    })
}

#[test]
fn an_encrypted_field_is_only_a_value() {
    assert_eq!(encrypted_after(|_| {}), vec![]);
    let field = |v: &mut Value, name: &str, k: &str, x: Value| {
        let fields = v["entities"][0]["fields"].as_array_mut().unwrap();
        let f = fields.iter_mut().find(|f| f["name"] == name).unwrap();
        f[k] = x;
    };
    let has_code = |errs: &[(&'static str, String)], code: &str, path: &str| {
        assert!(
            has(errs, code, path),
            "expected {code} at {path}, got {errs:?}"
        );
    };
    let e = encrypted_after(|v| field(v, "id", "encrypted", json!(true)));
    has_code(&e, "E_ENCRYPTED_KEY", "entities[order].fields[id]");
    let e = encrypted_after(|v| field(v, "number", "encrypted", json!(true)));
    has_code(&e, "E_ENCRYPTED_LABEL", "entities[order].fields[number]");
    let e = encrypted_after(|v| field(v, "created_by", "encrypted", json!(true)));
    has_code(&e, "E_ENCRYPTED_REF", "entities[order].fields[created_by]");
    let e = encrypted_after(|v| field(v, "note", "unique", json!(true)));
    has_code(&e, "E_ENCRYPTED_INDEX", "entities[order].fields[note]");
    let e = encrypted_after(|v| field(v, "note", "index", json!(true)));
    has_code(&e, "E_ENCRYPTED_INDEX", "entities[order].fields[note]");
    // a searchable column keeps its text in its search indexes
    let e = encrypted_after(|v| field(v, "note", "searchable", json!("english")));
    has_code(&e, "E_ENCRYPTED_INDEX", "entities[order].fields[note]");
    let e = encrypted_after(|v| {
        v["entities"][0]["indexes"] =
            json!([{ "columns": [{ "name": "total" }, { "name": "note" }] }]);
    });
    has_code(
        &e,
        "E_ENCRYPTED_INDEX",
        "entities[order].indexes[0].columns[1]",
    );
    // a message's field is no column: encrypted is a column modifier
    let e = encrypted_after(|v| v["messages"][1]["fields"][0]["encrypted"] = json!(true));
    has_code(&e, "E_COL_MODIFIER", "messages[Line].fields[sku]");
    // the rules never read an encrypted column
    let e = encrypted_after(|v| {
        v["entities"][0]["access"] = json!({
            "relations": [{ "name": "author", "kind": "column", "field": "note" }],
            "read": { "when": { "grant": "authenticated", "filter": [{ "field": "note", "op": "is_null", "value": null }] } },
            "update": { "role": "clerk" },
            "guards": [{ "fields": ["note"], "rules": [{ "value": null, "grant": { "role": "manager" } }] }],
            "masks": [{ "field": "note", "roles": ["manager"] }]
        });
    });
    has_code(
        &e,
        "E_ENCRYPTED_REF",
        "entities[order].access.relations[0].field",
    );
    has_code(&e, "E_ENCRYPTED_WHEN", "entities[order].access.read");
    has_code(
        &e,
        "E_ENCRYPTED_GUARD",
        "entities[order].access.guards[0].fields[0]",
    );
    // a mask by role is fine
    assert!(
        !e.iter()
            .any(|(c, p)| p.contains("masks") && c.starts_with("E_ENCRYPTED")),
        "{e:?}"
    );
    // printed only when set, and read back
    let d = parse(orders().to_string().as_bytes()).unwrap();
    assert!(!serde_json::to_string(&d).unwrap().contains("encrypted"));
}

#[test]
fn an_agent_asking_for_admin_reaches_the_manifest_and_its_digest() {
    let mut v = orders();
    let plain = to_manifest(&serde_json::from_value::<Descriptor>(v.clone()).unwrap());
    v["agents"][0]["admin"] = json!(true);
    let d: Descriptor = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(validate(&d), vec![]);
    let m = to_manifest(&d);
    assert!(m.agents[0].admin && m.to_pb().agents[0].admin);
    assert_ne!(m.digest(), plain.digest());
    // the descriptor writes it back as declared, and leaves it out when not
    assert_eq!(
        serde_json::to_value(&d).unwrap()["agents"][0]["admin"],
        json!(true)
    );
    v["agents"][0]["admin"] = json!(false);
    let d: Descriptor = serde_json::from_value(v.clone()).unwrap();
    assert!(
        serde_json::to_value(&d).unwrap()["agents"][0]
            .get("admin")
            .is_none()
    );
    assert_eq!(to_manifest(&d).digest(), plain.digest());
    // a base role is admin or nothing
    v["agents"][0]["admin"] = json!("owner");
    assert!(serde_json::from_value::<Descriptor>(v).is_err());
}

/// `searchable`: a single string column of an entity, in a known language, at most eight per entity; written only
/// when declared.
#[test]
fn searchable_columns() {
    let mut v = orders();
    v["entities"][0]["fields"][0]["searchable"] = json!("simple");
    assert_eq!(errors(&v), vec![]);
    let d = parse(v.to_string().as_bytes()).unwrap();
    assert_eq!(d.entities[0].fields[0].searchable, "simple");
    let back = serde_json::to_value(parse(orders().to_string().as_bytes()).unwrap()).unwrap();
    assert!(back["entities"][0]["fields"][0].get("searchable").is_none());

    expect!("E_SEARCH_TYPE", "entities[order].fields[total]", |v| {
        v["entities"][0]["fields"][4]["searchable"] = json!("simple")
    });
    expect!("E_SEARCH_TYPE", "entities[order].fields[number]", |v| {
        v["entities"][0]["fields"][0]["repeated"] = json!(true);
        v["entities"][0]["fields"][0]["searchable"] = json!("english");
    });
    expect!(
        "E_SEARCH_LANGUAGE",
        "entities[order].fields[number].searchable",
        |v| { v["entities"][0]["fields"][0]["searchable"] = json!("klingon") }
    );
    expect!("E_COL_MODIFIER", "messages[Line].fields[sku]", |v| {
        v["messages"][1]["fields"][0]["searchable"] = json!("simple")
    });
    // nine searchable columns: the ninth is refused
    let errs = codes_after(|v| {
        let fields = v["entities"][0]["fields"].as_array_mut().unwrap();
        for i in 0..9 {
            fields.push(json!({ "name": format!("text_{i}"), "number": 10 + i, "type": "string",
                                "repeated": false, "optional": true, "description": "", "searchable": "english" }));
        }
    });
    assert_eq!(
        errs,
        vec![("E_SEARCH_LIMIT", "entities[order].fields[text_8]".into())]
    );
}

/// The fixture's dependency `customers`, its entity `customer` read (what a ref of an entity to it needs).
fn reads_customer(v: &mut Value) {
    v["dependencies"][0]["reads"] = json!([{ "entity": "customer", "fields": [
        { "name": "id", "type": "ref:customers.customer" }, { "name": "name", "type": "string" }] }]);
}

/// Navigations: a ref's forward nav (declared, or its name without `_id`) and an inverse nav onto an entity of the
/// plugin; names are snake_case and unique on their entity.
#[test]
fn navigations() {
    let line = |v: &mut Value, order_id: Value| {
        reads_customer(v);
        v["entities"].as_array_mut().unwrap().push(json!({
            "name": "line", "message": "Line2", "key": "i64",
            "fields": [
                { "name": "id", "number": 1, "type": "ref:orders.line", "repeated": false, "optional": false, "description": "" },
                order_id,
                { "name": "customer_id", "number": 3, "type": "ref:customers.customer", "repeated": false, "optional": true, "description": "" }
            ] }));
    };
    let order_id = |extra: Value| {
        let mut f = json!({ "name": "order_id", "number": 2, "type": "ref:orders.order", "repeated": false, "optional": false, "description": "" });
        for (k, x) in extra.as_object().unwrap() {
            f[k] = x.clone();
        }
        f
    };
    let mut v = orders();
    line(
        &mut v,
        order_id(json!({ "nav": "order", "inverse": "lines" })),
    );
    assert_eq!(errors(&v), vec![]);
    let d = parse(v.to_string().as_bytes()).unwrap();
    let mut navs = navs(&d, "order");
    navs.sort_by(|a, b| a.0.cmp(&b.0));
    let names: Vec<&str> = navs.iter().map(|(n, _)| n.as_str()).collect();
    assert_eq!(names, ["created_by", "lines", "parent"]);
    assert_eq!(
        navs[1].1,
        Nav::Inverse {
            entity: "line".into(),
            column: "order_id".into()
        }
    );
    let line_navs = super::navs(&d, "line");
    let names: Vec<&str> = line_navs.iter().map(|(n, _)| n.as_str()).collect();
    // a forward nav by its name and by its ref column's
    assert_eq!(names, ["order_id", "order", "customer_id", "customer"]);
    assert_eq!(
        line_navs[3].1,
        Nav::Forward {
            column: "customer_id".into(),
            plugin: "customers".into(),
            entity: "customer".into()
        }
    );

    let with = |f: Value| {
        let mut v = orders();
        line(&mut v, f);
        errors(&v)
            .into_iter()
            .map(|e| (e.code, e.path))
            .collect::<Vec<_>>()
    };
    let at = "entities[line].fields[order_id]";
    assert!(has(
        &with(order_id(json!({ "nav": "Order" }))),
        "E_REF_NAME",
        &format!("{at}.nav")
    ));
    // a nav named like another field
    assert!(has(
        &with(order_id(json!({ "nav": "customer_id" }))),
        "E_REF_NAV_DUP",
        &format!("{at}.nav")
    ));
    // two refs with the same (default) nav
    assert!(has(
        &with(order_id(json!({ "nav": "customer" }))),
        "E_REF_NAV_DUP",
        "entities[line].fields[customer_id].nav"
    ));
    // an inverse named like a field of the target, or like its forward nav
    assert!(has(
        &with(order_id(json!({ "inverse": "total" }))),
        "E_REF_INVERSE_DUP",
        &format!("{at}.inverse")
    ));
    assert!(has(
        &with(order_id(json!({ "inverse": "parent" }))),
        "E_REF_INVERSE_DUP",
        &format!("{at}.inverse")
    ));
    // an inverse onto another plugin's entity
    let mut v = orders();
    line(&mut v, order_id(json!({})));
    v["entities"][1]["fields"][2]["inverse"] = json!("lines");
    assert!(has(
        &errors(&v)
            .into_iter()
            .map(|e| (e.code, e.path))
            .collect::<Vec<_>>(),
        "E_REF_INVERSE_TARGET",
        "entities[line].fields[customer_id].inverse"
    ));
    // two inverses of one name onto the same entity
    let mut v = orders();
    line(&mut v, order_id(json!({ "inverse": "lines" })));
    v["entities"][0]["fields"][3]["inverse"] = json!("lines");
    let errs: Vec<_> = errors(&v).into_iter().map(|e| (e.code, e.path)).collect();
    assert!(
        has(&errs, "E_REF_INVERSE_DUP", &format!("{at}.inverse")),
        "{errs:?}"
    );
    // nav on a field that is not a ref
    expect!("E_REF_NAME", "entities[order].fields[total].nav", |v| {
        v["entities"][0]["fields"][4]["nav"] = json!("money")
    });
}

/// `on_delete`: within the plugin and to a dependency's entity `restrict` (default), `cascade`, `set_null` (an
/// optional ref), `no_action` (to a dependency never `keep`, but a published version's still reads); to the directory
/// `keep` (default) or `set_null`; no `set_null` in an append-only entity.
#[test]
fn on_delete_of_refs() {
    let line = |v: &mut Value, append_only: bool, order_id: Value, customer_id: Value| {
        reads_customer(v);
        let mut order = json!({ "name": "order_id", "number": 2, "type": "ref:orders.order", "repeated": false, "optional": true, "description": "" });
        let mut customer = json!({ "name": "customer_id", "number": 3, "type": "ref:customers.customer", "repeated": false, "optional": true, "description": "" });
        for (f, extra) in [(&mut order, order_id), (&mut customer, customer_id)] {
            for (k, x) in extra.as_object().unwrap() {
                f[k] = x.clone();
            }
        }
        v["entities"].as_array_mut().unwrap().push(json!({
            "name": "line", "message": "Line2", "key": "i64", "append_only": append_only,
            "fields": [
                { "name": "id", "number": 1, "type": "ref:orders.line", "repeated": false, "optional": false, "description": "" },
                order,
                customer,
                { "name": "team_id", "number": 4, "type": "ref:platform.group", "repeated": false, "optional": true, "description": "", "on_delete": "set_null" }
            ] }));
    };
    let with = |append_only: bool, o: Value, c: Value| {
        let mut v = orders();
        line(&mut v, append_only, o, c);
        errors(&v)
            .into_iter()
            .map(|e| (e.code, e.path))
            .collect::<Vec<_>>()
    };
    for value in ["restrict", "cascade", "set_null", "no_action"] {
        assert_eq!(
            with(false, json!({ "on_delete": value }), json!({})),
            vec![],
            "{value}"
        );
    }
    let order_at = "entities[line].fields[order_id].on_delete";
    let customer_at = "entities[line].fields[customer_id].on_delete";
    assert_eq!(
        with(false, json!({ "on_delete": "keep" }), json!({})),
        vec![("E_REF_ON_DELETE", order_at.into())]
    );
    assert_eq!(
        with(false, json!({ "on_delete": "erase" }), json!({})),
        vec![("E_REF_ON_DELETE", order_at.into())]
    );
    // set_null needs an optional ref
    assert_eq!(
        with(
            false,
            json!({ "on_delete": "set_null", "optional": false }),
            json!({})
        ),
        vec![("E_REF_ON_DELETE", order_at.into())]
    );
    // a dependency's entity: the choices within the plugin, set_null on an optional ref only; never keep
    for value in ["restrict", "cascade", "set_null", "no_action"] {
        assert_eq!(
            with(false, json!({}), json!({ "on_delete": value })),
            vec![],
            "{value}"
        );
    }
    assert_eq!(
        with(
            false,
            json!({}),
            json!({ "on_delete": "set_null", "optional": false })
        ),
        vec![("E_REF_ON_DELETE", customer_at.into())]
    );
    for value in ["keep", "erase"] {
        assert_eq!(
            with(false, json!({}), json!({ "on_delete": value })),
            vec![("E_REF_CROSS_ON_DELETE", customer_at.into())],
            "{value}"
        );
    }
    // an append-only entity's ref to a dependency goes with its target, or holds it
    assert_eq!(
        with(true, json!({}), json!({ "on_delete": "cascade" })),
        vec![(
            "E_ENT_APPEND_ONLY_CASCADE",
            "entities[line].fields[team_id].on_delete".into()
        )]
    );
    // the directory: keep or set_null
    let mut v = orders();
    line(&mut v, false, json!({}), json!({}));
    v["entities"][1]["fields"][3]["on_delete"] = json!("cascade");
    assert_eq!(
        errors(&v)
            .into_iter()
            .map(|e| (e.code, e.path))
            .collect::<Vec<_>>(),
        vec![(
            "E_REF_CROSS_ON_DELETE",
            "entities[line].fields[team_id].on_delete".into()
        )]
    );
    // a published version's keep still reads (as restrict), and its ref needs no declared read
    let mut v = orders();
    line(&mut v, false, json!({}), json!({ "on_delete": "keep" }));
    v["dependencies"][0]
        .as_object_mut()
        .unwrap()
        .remove("reads");
    let d = parse(v.to_string().as_bytes()).unwrap();
    let codes: Vec<_> = crate::validate(&d).into_iter().map(|e| e.code).collect();
    assert_eq!(codes, vec!["E_REF_CROSS_ON_DELETE", "E_REF_CROSS_TARGET"]);
    assert_eq!(crate::validate_published(&d), vec![]);
    assert!(crate::check_published(v.to_string().as_bytes()).is_ok());
    assert!(crate::check(v.to_string().as_bytes()).is_err());
    assert_eq!(
        d.entities[1].fields[2]
            .on_delete_or_default("orders")
            .as_deref(),
        Some("restrict")
    );
    // an append-only entity's rows never change: no set_null (the directory's included), cascade is how they go
    assert_eq!(
        with(true, json!({ "on_delete": "set_null" }), json!({})),
        vec![
            ("E_ENT_APPEND_ONLY_CASCADE", order_at.into()),
            (
                "E_ENT_APPEND_ONLY_CASCADE",
                "entities[line].fields[team_id].on_delete".into()
            )
        ]
    );
    let errs = with(true, json!({ "on_delete": "cascade" }), json!({}));
    assert_eq!(
        errs,
        vec![(
            "E_ENT_APPEND_ONLY_CASCADE",
            "entities[line].fields[team_id].on_delete".into()
        )]
    );
    // not a ref; a message's field
    expect!(
        "E_REF_ON_DELETE",
        "entities[order].fields[total].on_delete",
        |v| { v["entities"][0]["fields"][4]["on_delete"] = json!("cascade") }
    );
    expect!("E_COL_MODIFIER", "messages[Line].fields[sku]", |v| {
        v["messages"][1]["fields"][0]["on_delete"] = json!("cascade")
    });
    // the default, and the descriptor keeps only what was declared
    let mut v = orders();
    line(&mut v, false, json!({}), json!({}));
    let d = parse(v.to_string().as_bytes()).unwrap();
    let fields = &d.entities.last().unwrap().fields;
    assert_eq!(
        fields[1].on_delete_or_default("orders").as_deref(),
        Some("restrict")
    );
    assert_eq!(
        fields[2].on_delete_or_default("orders").as_deref(),
        Some("restrict")
    );
    assert_eq!(
        fields[3].on_delete_or_default("orders").as_deref(),
        Some("set_null")
    );
    let mut directory = fields[3].clone();
    directory.on_delete.clear();
    assert_eq!(
        directory.on_delete_or_default("orders").as_deref(),
        Some("keep")
    );
    assert_eq!(fields[0].on_delete_or_default("orders"), None);
    let back = serde_json::to_value(&d).unwrap();
    assert!(back["entities"][1]["fields"][1].get("on_delete").is_none());
}

/// `E_REF_CROSS_TARGET`: an entity's single ref to a dependency's entity names one the plugin reads; a repeated ref,
/// a message's ref and a ref to the directory need no read.
#[test]
fn cross_ref_targets_are_read() {
    let with = |reads: Value, ty: &str, repeated: bool| {
        let mut v = orders();
        v["dependencies"][0]["reads"] = reads;
        v["entities"][0]["fields"].as_array_mut().unwrap().push(json!({
            "name": "customer_id", "number": 7, "type": ty, "repeated": repeated, "optional": true, "description": "" }));
        errors(&v)
            .into_iter()
            .map(|e| (e.code, e.path))
            .collect::<Vec<_>>()
    };
    let read = |entity: &str| json!([{ "entity": entity, "fields": [{ "name": "id", "type": format!("ref:customers.{entity}") }] }]);
    let at = "entities[order].fields[customer_id]";
    assert_eq!(
        with(read("customer"), "ref:customers.customer", false),
        vec![]
    );
    assert_eq!(
        with(json!([]), "ref:customers.customer", false),
        vec![("E_REF_CROSS_TARGET", at.into())]
    );
    assert_eq!(
        with(read("account"), "ref:customers.customer", false),
        vec![("E_REF_CROSS_TARGET", at.into())]
    );
    assert_eq!(with(json!([]), "ref:customers.customer", true), vec![]);
    // a plugin that is no dependency is a wrong type, not this
    assert_eq!(
        with(json!([]), "ref:billing.invoice", false),
        vec![("E_FIELD_TYPE", format!("{at}.type"))]
    );
}

/// The example with two jobs: a scheduled one and one only enqueued.
fn with_jobs() -> Value {
    let mut v = orders();
    v["messages"].as_array_mut().unwrap().extend([
        json!({ "name": "RemindUnpaid", "kind": "job",
                "fields": [{ "name": "older_than_days", "number": 1, "type": "int32" }] }),
        json!({ "name": "PostReport", "kind": "job",
                "fields": [{ "name": "day", "number": 1, "type": "date" },
                           { "name": "line", "number": 2, "type": "message:Line" }] }),
    ]);
    v["jobs"] = json!([
        { "name": "remind_unpaid", "payload": "RemindUnpaid", "description": "job.remind_unpaid.description",
          "cron": "0 9 * * 1-5", "as_system": true,
          "retry": { "retries": 3, "delay_ms": 60000, "backoff": "exponential" },
          "timeout_ms": 120000, "concurrency": 1 },
        { "name": "post_report", "payload": "PostReport", "roles": ["clerk", "workspace.admin"] }
    ]);
    v
}

fn job_codes_after(f: impl FnOnce(&mut Value)) -> Vec<(&'static str, String)> {
    let mut v = with_jobs();
    f(&mut v);
    errors(&v).into_iter().map(|e| (e.code, e.path)).collect()
}

macro_rules! expect_job {
    ($code:literal, $path:literal, $f:expr) => {{
        let errs = job_codes_after($f);
        assert!(
            has(&errs, $code, $path),
            "expected {} at {}, got {:?}",
            $code,
            $path,
            errs
        );
    }};
}

#[test]
fn jobs_are_valid_and_take_defaults() {
    let v = with_jobs();
    assert_eq!(errors(&v), vec![]);
    let d = parse(v.to_string().as_bytes()).unwrap();
    let remind = &d.jobs[0];
    assert!(remind.as_system);
    assert_eq!(remind.schedule().unwrap().unwrap().as_str(), "0 9 * * 1-5");
    let report = &d.jobs[1];
    assert!(report.schedule().is_none());
    assert_eq!(
        report.retry_or_default(),
        JobRetry {
            retries: 3,
            delay_ms: 30_000,
            backoff: Backoff::Exponential
        }
    );
    assert_eq!(report.timeout_ms_or_default(), 300_000);
    assert_eq!(report.concurrency_or_default(), 1);
    // a partial retry takes the defaults of the rest
    let r: JobRetry = serde_json::from_value(json!({ "backoff": "fixed" })).unwrap();
    assert_eq!((r.retries, r.delay_ms), (3, 30_000));
    // only what was declared is written back, and no jobs: no member
    let back = serde_json::to_value(&d).unwrap();
    assert!(remind.roles.is_empty());
    assert_eq!(report.roles, ["clerk", "workspace.admin"]);
    assert_eq!(
        back["jobs"][1],
        json!({ "name": "post_report", "payload": "PostReport", "roles": ["clerk", "workspace.admin"] })
    );
    assert!(back["jobs"][0].get("roles").is_none());
    let plain = parse(orders().to_string().as_bytes()).unwrap();
    assert!(serde_json::to_value(&plain).unwrap().get("jobs").is_none());
    // jobs are not in the manifest
    assert_eq!(to_manifest(&d), to_manifest(&plain));
}

#[test]
fn job_errors() {
    expect_job!("E_JOB_NAME", "jobs[RemindUnpaid].name", |v| {
        v["jobs"][0]["name"] = json!("RemindUnpaid")
    });
    expect_job!(
        "E_JOB_NAME",
        "jobs[aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa].name",
        |v| { v["jobs"][0]["name"] = json!("a".repeat(33)) }
    );
    expect_job!("E_JOB_DUP", "jobs[remind_unpaid]", |v| {
        v["jobs"][1]["name"] = json!("remind_unpaid")
    });
    expect_job!("E_JOB_PAYLOAD", "jobs[post_report].payload", |v| {
        v["jobs"][1]["payload"] = json!("Missing")
    });
    expect_job!("E_JOB_PAYLOAD_DUP", "jobs[post_report].payload", |v| {
        v["jobs"][1]["payload"] = json!("RemindUnpaid")
    });
    expect_job!("E_JOB_CRON", "jobs[remind_unpaid].cron", |v| {
        v["jobs"][0]["cron"] = json!("0 9 * *")
    });
    expect_job!("E_JOB_CRON", "jobs[remind_unpaid].cron", |v| {
        v["jobs"][0]["cron"] = json!("0 25 * * *")
    });
    // a required date the schedule cannot fill: directly, and in a required message
    expect_job!("E_JOB_SCHEDULE_PAYLOAD", "jobs[post_report].payload", |v| {
        v["jobs"][1]["cron"] = json!("0 0 * * *")
    });
    expect_job!(
        "E_JOB_SCHEDULE_PAYLOAD",
        "jobs[remind_unpaid].payload",
        |v| {
            v["messages"][2]["fields"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "name": "line", "number": 2, "type": "message:Line" }));
            v["messages"][1]["fields"][0]["type"] = json!("timestamp");
        }
    );
    assert!(
        job_codes_after(|v| {
            v["jobs"][1]["cron"] = json!("0 0 * * *");
            v["messages"][3]["fields"][0]["optional"] = json!(true);
        })
        .is_empty()
    );
    expect_job!("E_JOB_RETRY", "jobs[remind_unpaid].retry.retries", |v| {
        v["jobs"][0]["retry"]["retries"] = json!(21)
    });
    expect_job!("E_JOB_RETRY", "jobs[remind_unpaid].retry.delay_ms", |v| {
        v["jobs"][0]["retry"]["delay_ms"] = json!(3_600_001)
    });
    expect_job!("E_JOB_TIMEOUT", "jobs[remind_unpaid].timeout_ms", |v| {
        v["jobs"][0]["timeout_ms"] = json!(999)
    });
    expect_job!("E_JOB_TIMEOUT", "jobs[remind_unpaid].timeout_ms", |v| {
        v["jobs"][0]["timeout_ms"] = json!(3_600_001)
    });
    expect_job!(
        "E_JOB_CONCURRENCY",
        "jobs[remind_unpaid].concurrency",
        |v| { v["jobs"][0]["concurrency"] = json!(0) }
    );
    expect_job!(
        "E_JOB_CONCURRENCY",
        "jobs[remind_unpaid].concurrency",
        |v| { v["jobs"][0]["concurrency"] = json!(65) }
    );
    // who may enqueue: roles of the plugin or base roles, each once
    expect_job!("E_JOB_ROLES", "jobs[post_report].roles[0]", |v| {
        v["jobs"][1]["roles"] = json!(["ghost"])
    });
    expect_job!("E_JOB_ROLES", "jobs[post_report].roles[0]", |v| {
        v["jobs"][1]["roles"] = json!(["workspace.guest"])
    });
    expect_job!("E_JOB_ROLES", "jobs[post_report].roles[1]", |v| {
        v["jobs"][1]["roles"] = json!(["clerk", "clerk"])
    });
    // an unknown backoff is a schema error
    expect_job!("E_SCHEMA", "jobs[0].retry.backoff", |v| {
        v["jobs"][0]["retry"]["backoff"] = json!("linear")
    });
}

/// `orders` with file fields: `attachments` (a list, with options) on `order` and `receipt` on `PlaceOrderRequest`,
/// then changed by `f`.
fn files_after(f: impl FnOnce(&mut Value)) -> Vec<(&'static str, String)> {
    codes_after(|v| {
        v["entities"][0]["fields"]
            .as_array_mut()
            .unwrap()
            .push(json!(
                { "name": "attachments", "number": 7, "type": "file", "repeated": true,
                  "max_size": 1_073_741_824u64, "accept": ["image/*", "application/pdf"] }
            ));
        v["messages"][0]["fields"].as_array_mut().unwrap().push(json!(
            { "name": "receipt", "number": 3, "type": "file", "optional": true, "accept": ["text/csv"] }
        ));
        f(v)
    })
}

#[test]
fn file_fields_and_their_options() {
    assert_eq!(files_after(|_| {}), vec![]);
    let field = |v: &mut Value, k: &str, x: Value| v["entities"][0]["fields"][6][k] = x;
    let expect = |errs: Vec<(&'static str, String)>, code: &str, path: &str| {
        assert!(
            has(&errs, code, path),
            "expected {code} at {path}, got {errs:?}"
        );
    };
    // options on a field that holds no files
    expect(
        files_after(|v| v["entities"][0]["fields"][4]["max_size"] = json!(10)),
        "E_FILE_OPTION",
        "entities[order].fields[total]",
    );
    expect(
        files_after(|v| v["messages"][1]["fields"][0]["accept"] = json!(["text/csv"])),
        "E_FILE_OPTION",
        "messages[Line].fields[sku]",
    );
    // limits and patterns
    for bad in [json!(0), json!(super::MAX_FILE_SIZE + 1)] {
        expect(
            files_after(|v| field(v, "max_size", bad)),
            "E_FILE_OPTION",
            "entities[order].fields[attachments].max_size",
        );
    }
    for bad in ["csv", "Text/CSV", "image/", "*/png", ".csv"] {
        expect(
            files_after(|v| field(v, "accept", json!([bad]))),
            "E_FILE_OPTION",
            "entities[order].fields[attachments].accept[0]",
        );
    }
    expect(
        files_after(|v| field(v, "accept", json!(["text/csv", "text/csv"]))),
        "E_FILE_OPTION",
        "entities[order].fields[attachments].accept[1]",
    );
    // a file column is never encrypted, directly or inside a message column
    expect(
        files_after(|v| field(v, "encrypted", json!(true))),
        "E_FILE_ENCRYPTED",
        "entities[order].fields[attachments]",
    );
    expect(
        files_after(|v| {
            v["messages"]
                .as_array_mut()
                .unwrap()
                .push(json!({ "name": "Scan", "fields": [
                { "name": "file", "number": 1, "type": "file" }] }));
            v["entities"][0]["fields"].as_array_mut().unwrap().push(json!(
                { "name": "scan", "number": 8, "type": "message:Scan", "optional": true, "encrypted": true }
            ));
        }),
        "E_FILE_ENCRYPTED",
        "entities[order].fields[scan]",
    );
    // a file column is no key of an index
    expect(
        files_after(|v| {
            field(v, "repeated", json!(false));
            field(v, "unique", json!(true));
        }),
        "E_UNIQUE_TYPE",
        "entities[order].fields[attachments]",
    );
}

#[test]
fn a_file_field_round_trips_and_has_no_default() {
    let mut v = orders();
    v["entities"][0]["fields"].as_array_mut().unwrap().push(json!(
        { "name": "photo", "number": 7, "type": "file", "repeated": false, "optional": false, "description": "",
          "max_size": 5_000_000u64, "accept": ["image/png"] }
    ));
    let d = parse(v.to_string().as_bytes()).unwrap();
    let f = d.entities[0]
        .fields
        .iter()
        .find(|f| f.name == "photo")
        .unwrap();
    assert!(f.is_file());
    assert_eq!(f.max_size, Some(5_000_000));
    assert_eq!(f.accept, vec!["image/png".to_string()]);
    // written back as declared; a field without options writes neither
    let back = serde_json::to_value(f).unwrap();
    assert_eq!(back["max_size"], json!(5_000_000u64));
    assert!(
        serde_json::to_value(&d.entities[0].fields[0])
            .unwrap()
            .get("accept")
            .is_none()
    );
    // a scheduled job's payload cannot leave a single file empty
    assert_eq!(
        validate::required_without_default(&d, "Order"),
        Some("Order.photo".to_string())
    );
}

#[test]
fn sizes_and_types() {
    assert_eq!(parse_size("1048576"), Some(1 << 20));
    assert_eq!(parse_size("1 GiB"), Some(1 << 30));
    assert_eq!(parse_size("1gib"), Some(1 << 30));
    assert_eq!(parse_size("500MB"), Some(500_000_000));
    assert_eq!(parse_size("1.5 KiB"), Some(1536));
    assert_eq!(parse_size(" 2 TiB "), Some(2 << 40));
    for bad in [
        "",
        "GiB",
        "1 GB B",
        "-1",
        "1.2.3 MB",
        "1 PiB",
        ".5 MB",
        "99999999999 TiB",
    ] {
        assert_eq!(parse_size(bad), None, "{bad}");
    }
    let accept = vec!["image/*".to_string(), "text/csv".to_string()];
    assert!(accepts(&accept, "image/png"));
    assert!(accepts(&accept, "text/csv; charset=utf-8"));
    assert!(!accepts(&accept, "application/pdf"));
    assert!(accepts(&[], "application/pdf"));
}
