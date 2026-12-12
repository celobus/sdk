//! The descriptor: the conformance plugin (the same declarations as sdk/conformance/hello/rust),
//! endpoint names and the definition errors.

use std::time::Duration;

use celobus_sdk::prelude::*;

pub const CLERK: Role = Role::new("clerk").title("Clerk");
pub const MANAGER: Role = Role::new("manager").title("Manager").strict();

#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    Happy,
    Sad,
}

#[derive(Message, Clone, Debug)]
pub struct HelloRequest {
    pub name: String,
    pub mood: Option<Mood>,
}

#[derive(Message, Clone, Debug)]
pub struct HelloReply {
    pub text: String,
    pub count: i64,
}

#[derive(Entity, Clone, Debug)]
#[entity(
    key = i64,
    version,
    label = title,
    index(owner_id, created_at desc),
    unique_index(owner_id, title)
)]
pub struct Note {
    pub id: Id<Note>,
    #[col(index, searchable)]
    pub title: String,
    #[col(searchable(lang = "english"))]
    pub body: Option<String>,
    pub owner_id: Id<platform::User>,
    pub secret: Option<String>,
}

#[derive(Entity, Clone, Debug)]
#[entity(key = i64, append_only, index(note_id nulls first, created_at desc))]
pub struct Greeting {
    pub id: Id<Greeting>,
    #[col(index)]
    pub name: String,
    #[col(encrypted)]
    pub email: Option<String>,
    #[col(nav = note, inverse = greetings, on_delete = cascade)]
    pub note_id: Option<Id<Note>>,
    #[col(on_delete = keep)]
    pub greeter_id: Option<Id<platform::User>>,
}

#[derive(Message, Clone, Debug)]
pub struct GetNoteRequest {
    pub id: Id<Note>,
}

#[derive(Message, Clone, Debug)]
pub struct SaveNoteRequest {
    pub id: Option<Id<Note>>,
    pub title: String,
    pub body: Option<String>,
    pub owner_id: Id<platform::User>,
}

#[derive(Message, Clone, Debug)]
pub struct DeleteNoteRequest {
    pub id: Id<Note>,
}

#[derive(Message, Clone, Debug)]
pub struct ListNotesRequest {
    pub limit: i32,
}

#[derive(Message, Clone, Debug)]
pub struct ListNotesReply {
    pub titles: Vec<String>,
}

#[derive(Message, Clone, Debug)]
pub struct CountAllNotesRequest {
    pub owner_id: Option<Id<platform::User>>,
}

#[derive(Message, Clone, Debug)]
pub struct NoteCount {
    pub count: i64,
}

#[derive(Message, Clone, Debug)]
pub struct NotesByOwnerRequest {
    pub min_notes: i64,
}

#[derive(Message, Clone, Debug)]
pub struct NotesByOwnerReply {
    pub owners: Vec<NoteTally>,
}

#[derive(Message, Clone, Debug)]
pub struct NoteTally {
    pub owner_id: Id<platform::User>,
    pub notes: i64,
}

async fn notes_by_owner(ctx: Ctx, req: NotesByOwnerRequest) -> Result<NotesByOwnerReply> {
    Ok(NotesByOwnerReply {
        owners: ctx
            .sql("select owner_id, count(*) as notes from hello_note group by owner_id having count(*) >= $1 order by owner_id")
            .bind(req.min_notes)
            .rows()
            .await?,
    })
}

#[derive(Message, Clone, Debug)]
pub struct NoteReadersRequest {
    pub id: Id<Note>,
}

#[derive(Message, Clone, Debug)]
pub struct NoteReadersReply {
    pub names: Vec<String>,
    pub total: i32,
}

async fn note_readers(_: Ctx, _: NoteReadersRequest) -> Result<NoteReadersReply> {
    Err(Error::unavailable("describe only"))
}

async fn list_notes(_: Ctx, _: ListNotesRequest) -> Result<ListNotesReply> {
    Err(Error::unavailable("describe only"))
}

async fn count_all_notes(_: Ctx, _: CountAllNotesRequest) -> Result<NoteCount> {
    Err(Error::unavailable("describe only"))
}

async fn hello(_: Ctx, req: HelloRequest) -> Result<HelloReply> {
    Ok(HelloReply {
        text: req.name,
        count: 1,
    })
}

async fn get_note(ctx: Ctx, req: GetNoteRequest) -> Result<Row<Note>> {
    ctx.db::<Note>().get(&req.id).await
}

async fn save_note(_: Ctx, _: SaveNoteRequest) -> Result<Row<Note>> {
    Err(Error::unavailable("describe only"))
}

async fn delete_note(_: Ctx, _: DeleteNoteRequest) -> Result<Row<Note>> {
    Err(Error::unavailable("describe only"))
}

#[derive(Message, Clone, Debug)]
pub struct CountTextRequest {
    pub count: i64,
}

#[derive(Message, Clone, Debug)]
pub struct CountTextReply {
    pub text: String,
}

// a text only a handler builds: in the descriptor's English texts by itself
celobus_sdk::text!(
    NOTES_COUNT = "notes.count",
    "{count, plural, one {# note} other {# notes}}"
);

async fn count_text(ctx: Ctx, req: CountTextRequest) -> Result<CountTextReply> {
    Ok(CountTextReply {
        text: ctx.text(NOTES_COUNT, &[("count", req.count.into())]),
    })
}

fn hello_plugin() -> Plugin {
    Plugin::new("hello", "0.1.0")
        .title("Hello")
        .describe("The SDK conformance plugin.")
        .role(CLERK)
        .role(MANAGER)
        .capability(Capability::PUSH_SEND, "Greets people.")
        .capability(Capability::AUTHZ_BYPASS, "Counts every note.")
        .bypass::<Note>([Perm::READ])
        .depends_on("greeter", ["Greet"])
        .entity::<Note>()
        .access::<Note>(Access::build(|a| {
            let owner = a.relation("owner", Rel::column(Note::owner_id));
            let greeted = a.relation(
                "greeted",
                Rel::rows(Greeting::note_id, Greeting::greeter_id)
                    .when(Greeting::name.ne(String::new())),
            );
            a.read(owner.clone() | greeted | MANAGER);
            a.create(owner.clone());
            a.update(owner.clone());
            a.permit(Perm::new("share"), owner.clone() | MANAGER);
            a.delete(owner | MANAGER);
            a.mask(Note::secret, [MANAGER]);
        }))
        .entity::<Greeting>()
        .access::<Greeting>(Access::build(|a| {
            a.read(Grant::from(CLERK) | MANAGER);
            a.create(Grant::from(CLERK) | MANAGER);
        }))
        .endpoint(
            Endpoint::new(hello)
                .describe("Greets.")
                .roles([CLERK, MANAGER])
                .scopes([Scope::WRITE])
                .timeout(Duration::from_secs(30)),
        )
        .endpoint(
            Endpoint::new(get_note)
                .describe("Reads a note.")
                .read_only(),
        )
        .endpoint(Endpoint::new(save_note).describe("Creates or changes a note."))
        .endpoint(Endpoint::new(delete_note).describe("Deletes a note."))
        .endpoint(
            Endpoint::new(list_notes)
                .describe("Lists the notes the caller may read.")
                .read_only(),
        )
        .endpoint(
            Endpoint::new(count_all_notes)
                .describe("Counts every note, as the system.")
                .roles([MANAGER])
                .read_only(),
        )
        .endpoint(
            Endpoint::new(notes_by_owner)
                .describe("Counts the notes of each owner the caller may read, with SQL.")
                .read_only(),
        )
        .endpoint(
            Endpoint::new(note_readers)
                .describe("Lists who reads a note.")
                .read_only(),
        )
        .endpoint(
            Endpoint::new(count_text)
                .describe("Says a count in the workspace's language.")
                .read_only(),
        )
        .locale(
            "es",
            include_str!("../../../sdk/conformance/hello/rust/locales/es.yaml"),
        )
}

/// A dependency's entity, as `celobus plugin add` generates it.
#[derive(Entity, Clone, Debug)]
#[entity(plugin = "crm", key = uuid)]
pub struct Customer {
    pub id: Id<Customer>,
    pub name: String,
}
impl Exported for Customer {}

#[test]
fn reads_are_described_only_when_declared() {
    let v: serde_json::Value =
        serde_json::from_str(&hello_plugin().describe_json().unwrap()).unwrap();
    assert!(v["dependencies"][0].get("reads").is_none());
    let p = Plugin::new("sales", "1.0.0").reads(
        "crm",
        [Read::new(
            "customer",
            &[("id", "ref:crm.customer"), ("name", "string")],
        )],
    );
    let v: serde_json::Value = serde_json::from_str(&p.describe_json().unwrap()).unwrap();
    assert_eq!(
        v["dependencies"],
        serde_json::json!([{ "plugin": "crm", "calls": [], "reads": [{ "entity": "customer", "fields": [
            { "name": "id", "type": "ref:crm.customer" }, { "name": "name", "type": "string" }] }] }])
    );
    // SQL is sent as text: nothing of it is in the descriptor; the dependency's entity is not this plugin's
    assert!(v.get("statements").is_none());
    assert_eq!(v["entities"], serde_json::json!([]));
}

#[test]
fn notification_kinds_are_described_only_when_declared() {
    use celobus_sdk::notify::Kind;
    const MENTION: Kind = Kind::new("mention")
        .title("Mentions")
        .describe("Someone wrote @you")
        .digest();
    const REPLY: Kind = Kind::new("thread_reply")
        .title("Replies in threads you follow")
        .watching();
    let v: serde_json::Value =
        serde_json::from_str(&hello_plugin().describe_json().unwrap()).unwrap();
    assert!(v.get("notifications").is_none());
    let p = Plugin::new("chat", "1.0.0")
        .capability(
            Capability::PUSH_SEND,
            "Tells people when they are mentioned.",
        )
        .notification(MENTION)
        .notification(REPLY);
    let d = p.describe_json().unwrap();
    let v: serde_json::Value = serde_json::from_str(&d).unwrap();
    assert_eq!(
        v["notifications"],
        serde_json::json!([
            { "name": "mention", "title": "Mentions", "description": "Someone wrote @you", "tab": "for_you", "digest": true },
            { "name": "thread_reply", "title": "Replies in threads you follow", "description": "", "tab": "watching", "digest": false }
        ])
    );
    // what the SDK prints, the platform reads
    let parsed = celobus_descriptor::parse(d.as_bytes()).unwrap();
    assert!(celobus_descriptor::validate(&parsed).is_empty());
    // kinds need push:send; a name is snake_case, once
    let errors = Plugin::new("chat", "1.0.0")
        .notification(MENTION)
        .notification(MENTION)
        .notification(Kind::new("Bad").title("Bad"))
        .check();
    let codes: Vec<&str> = errors.iter().map(|e| e.code).collect();
    assert_eq!(
        codes,
        [
            "E_NOTIFY_CAPABILITY",
            "E_NOTIFY_KIND_NAME",
            "E_NOTIFY_KIND_NAME"
        ]
    );
}

#[test]
fn conformance_descriptor() {
    let fixture = include_str!("../../../sdk/conformance/hello/descriptor.json");
    assert_eq!(hello_plugin().describe_json().unwrap(), fixture);
}

#[test]
fn endpoint_names_come_from_the_request() {
    assert_eq!(Endpoint::new(hello).name(), Some("Hello"));
    assert_eq!(Endpoint::new(get_note).name(), Some("GetNote"));

    #[derive(Message, Clone, Debug)]
    pub struct Greeting {
        pub text: String,
    }
    async fn bad(_: Ctx, req: Greeting) -> Result<Greeting> {
        Ok(req)
    }
    let endpoint = Endpoint::new(bad);
    assert_eq!(endpoint.name(), None);
    let errors = Plugin::new("hello", "0.1.0").endpoint(endpoint).check();
    assert_eq!(errors.len(), 1);
    assert_eq!(
        errors[0].to_string(),
        "error[E_ENDPOINT_NAME] at endpoints[0]: the request type `Greeting` must be named <Endpoint>Request"
    );
}

#[test]
fn definition_errors_are_collected() {
    let errors = Plugin::new("platform", "1.0")
        .role(Role::new("clerk"))
        .role(Role::new("clerk"))
        .role(Role::new("Bad"))
        .capability(Capability::new("net:all"), "")
        .depends_on("platform", ["X"])
        .endpoint(
            Endpoint::new(hello)
                .roles([MANAGER, Role::WORKSPACE_ADMIN])
                .scopes([Scope::new("export")])
                .timeout(Duration::from_secs(601)),
        )
        .endpoint(Endpoint::new(hello))
        .check();
    let codes: Vec<&str> = errors.iter().map(|e| e.code).collect();
    assert_eq!(
        codes,
        vec![
            "E_PLUGIN_ID_RESERVED",
            "E_PLUGIN_VERSION",
            "E_ROLE_DUP",
            "E_ROLE_NAME",
            "E_CAPABILITY_UNKNOWN",
            "E_CAPABILITY_REASON",
            "E_DEP_SELF",
            "E_ENDPOINT_ROLE_UNKNOWN",
            "E_ENDPOINT_SCOPE_UNKNOWN",
            "E_ENDPOINT_TIMEOUT_RANGE",
            "E_ENDPOINT_DUP",
        ]
    );
}

#[test]
fn two_types_with_one_name_are_refused() {
    mod a {
        use celobus_sdk::prelude::*;
        #[derive(Message, Clone, Debug)]
        pub struct Item {
            pub x: i32,
        }
    }
    mod b {
        use celobus_sdk::prelude::*;
        #[derive(Message, Clone, Debug)]
        pub struct Item {
            pub y: String,
        }
    }
    let errors = Plugin::new("hello", "0.1.0")
        .message::<a::Item>()
        .message::<b::Item>()
        .check();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].code, "E_MSG_DUP");
}

#[test]
fn defaults_and_nested_types() {
    /// A tree of tags.
    ///
    /// Not part of the description.
    #[derive(Message, Clone, Debug)]
    pub struct TagTree {
        /// The tag.
        pub tag: String,
        pub children: Vec<TagTree>,
        pub files: Vec<Vec<u8>>,
        pub group_id: Option<Id<platform::Group>>,
    }
    let d = Plugin::new("tags", "1.0.0")
        .message::<TagTree>()
        .descriptor()
        .unwrap();
    assert_eq!(d.title, "Tags");
    let m = &d.messages[0];
    assert_eq!(m.description, "A tree of tags.");
    let types: Vec<(&str, &str, bool, bool)> = m
        .fields
        .iter()
        .map(|f| (f.name.as_str(), f.ty.as_str(), f.repeated, f.optional))
        .collect();
    assert_eq!(
        types,
        vec![
            ("tag", "string", false, false),
            ("children", "message:TagTree", true, false),
            ("files", "bytes", true, false),
            ("group_id", "ref:platform.group", false, true),
        ]
    );
    assert_eq!(m.fields[0].description, "The tag.");
}

#[test]
fn an_agent_says_how_it_runs_and_what_it_leaves_out_is_left_out() {
    let d = Plugin::new("shop", "1.0.0")
        .role(CLERK)
        .agent(Agent::new("sync").roles([CLERK]))
        .agent(
            Agent::new("assistant")
                .title("Assistant")
                .describe("Answers questions about prices.")
                .engine(AgentEngine::Pi)
                .model("claude-opus-5-5")
                .session()
                .timeout(Duration::from_secs(900))
                .skills(["money"]),
        )
        .descriptor()
        .unwrap();
    let json: serde_json::Value = serde_json::from_str(&d.to_canonical_json()).unwrap();
    assert_eq!(
        json["agents"],
        serde_json::json!([
            { "name": "sync", "roles": ["clerk"] },
            { "name": "assistant", "roles": [], "title": "Assistant",
              "description": "Answers questions about prices.", "engine": "pi", "model": "claude-opus-5-5",
              "session": true, "timeout_s": 900, "skills": ["money"] },
        ])
    );
}

#[derive(Message, Clone, Debug)]
pub struct AllAssistantRuns {}

pub const ASSISTANT_RUNS: celobus_sdk::ui::Topic<AllAssistantRuns> =
    celobus_sdk::ui::Topic::new("assistant_runs");

#[test]
fn an_agent_names_the_topic_its_runs_invalidate() {
    let d = Plugin::new("shop", "1.0.0")
        .role(CLERK)
        .topic(ASSISTANT_RUNS.roles([CLERK]))
        .agent(Agent::new("assistant").roles([CLERK]).topic(ASSISTANT_RUNS))
        .descriptor()
        .unwrap();
    let json: serde_json::Value = serde_json::from_str(&d.to_canonical_json()).unwrap();
    assert_eq!(
        json["agents"],
        serde_json::json!([{ "name": "assistant", "roles": ["clerk"], "topic": "assistant_runs" }])
    );
    assert_eq!(json["topics"][0]["name"], "assistant_runs");
}

#[test]
fn api_connections_their_oauth_and_who_uses_them_are_described() {
    const RELEASER: Role = Role::new("releaser");
    let d = Plugin::new("release", "1.0.0")
        .role(RELEASER)
        .depends_on("jira", Vec::<String>::new())
        .connection(Connection::llm("model"))
        .connection(
            Connection::api("github")
                .title("GitHub")
                .base_url("https://api.github.com")
                .oauth(OAuth::device_code().scopes(["repo", "read:org"]))
                .roles([RELEASER, Role::WORKSPACE_ADMIN]),
        )
        .connection(
            Connection::api("internal")
                .oauth(OAuth::client_credentials().audience("api"))
                .roles([Role::WORKSPACE_MEMBER]),
        )
        .connection(
            Connection::api("entra")
                .oauth(OAuth::authorization_code())
                .roles([RELEASER]),
        )
        .connection(Connection::api("status").roles([Role::WORKSPACE_MEMBER]))
        .uses_connection("jira.cloud")
        .agent(
            Agent::new("release")
                .roles([RELEASER])
                .connection("model")
                .callers([RELEASER, Role::WORKSPACE_ADMIN])
                .call_scopes([Scope::READ]),
        )
        .descriptor()
        .unwrap();
    let canonical = d.to_canonical_json();
    let json: serde_json::Value = serde_json::from_str(&canonical).unwrap();
    assert_eq!(
        json["connections"],
        serde_json::json!([
            { "name": "model", "kind": "llm" },
            { "name": "github", "kind": "api", "title": "GitHub", "base_url": "https://api.github.com",
              "oauth": { "grant": "device_code", "scopes": ["repo", "read:org"] },
              "roles": ["releaser", "workspace.admin"] },
            { "name": "internal", "kind": "api",
              "oauth": { "grant": "client_credentials", "audience": "api" }, "roles": ["workspace.member"] },
            { "name": "entra", "kind": "api", "oauth": { "grant": "authorization_code" }, "roles": ["releaser"] },
            { "name": "status", "kind": "api", "roles": ["workspace.member"] },
        ])
    );
    assert_eq!(json["uses_connections"], serde_json::json!(["jira.cloud"]));
    assert_eq!(
        json["agents"],
        serde_json::json!([{ "name": "release", "roles": ["releaser"], "connection": "model",
                             "callers": ["releaser", "workspace.admin"], "call_scopes": ["read"] }])
    );
    // the package's own check takes it, and the manifest carries it
    let checked = celobus_descriptor::check(canonical.as_bytes()).unwrap();
    let m = celobus_descriptor::to_manifest(&checked.descriptor);
    assert_eq!(m.uses_connections, ["jira.cloud"]);
    assert_eq!(m.agents[0].callers, ["releaser", "workspace.admin"]);
    assert_eq!(m.agents[0].call_scopes, ["read"]);
    assert_eq!(m.connections[1].roles, ["releaser", "workspace.admin"]);
    assert_eq!(
        m.connections[1].oauth.as_ref().unwrap().scopes,
        ["repo", "read:org"]
    );
    assert_eq!(m.connections[2].oauth.as_ref().unwrap().audience, "api");
    assert_eq!(
        m.connections[3].oauth.as_ref().unwrap().grant,
        "authorization_code"
    );
    // an api connection without roles is refused by the check
    let no_roles = Plugin::new("release", "1.0.0")
        .connection(Connection::api("status"))
        .descriptor()
        .unwrap()
        .to_canonical_json();
    let err = celobus_descriptor::check(no_roles.as_bytes()).unwrap_err();
    assert!(
        err.iter().any(|e| e.code == "E_CONNECTION_ROLES"),
        "{err:?}"
    );
    // a plugin without them describes as before
    let bare = Plugin::new("release", "1.0.0")
        .connection(Connection::llm("model"))
        .agent(Agent::new("release").connection("model"))
        .descriptor()
        .unwrap()
        .to_canonical_json();
    assert!(
        !bare.contains("callers")
            && !bare.contains("oauth")
            && !bare.contains("base_url")
            && !bare.contains("\"roles\":[\"")
    );
}

#[test]
fn role_lists_of_connections_and_agents_are_checked_when_described() {
    const GHOST: Role = Role::new("ghost");
    let errors = Plugin::new("release", "1.0.0")
        .connection(Connection::api("github").roles([GHOST]))
        .agent(Agent::new("release").callers([Role::WORKSPACE_ADMIN, Role::WORKSPACE_ADMIN, GHOST]))
        .descriptor()
        .unwrap_err()
        .0;
    let got: Vec<(&str, &str)> = errors
        .iter()
        .map(|e| (e.code, e.message.as_str()))
        .collect();
    assert_eq!(got.len(), 3, "{got:?}");
    assert!(got.iter().any(|(c, m)| *c == "E_CONNECTION_ROLES"
        && m.starts_with("role \"ghost\" is not declared by this plugin")));
    assert!(got.iter().any(|(c, m)| *c == "E_AGENT_CALLERS"
        && m.starts_with("role \"workspace.admin\" is listed twice")));
    assert!(got.iter().any(|(c, m)| *c == "E_AGENT_CALLERS"
        && m.starts_with("role \"ghost\" is not declared by this plugin")));
    // whether an api connection names roles at all is left to `celobus plugin check`
    let unnamed = Plugin::new("release", "1.0.0")
        .connection(Connection::api("status"))
        .connection(Connection::api("github").roles([Role::WORKSPACE_MEMBER]))
        .agent(Agent::new("release").callers([Role::WORKSPACE_MEMBER]));
    assert!(unnamed.descriptor().is_ok());
}

#[derive(Entity, Clone, Debug)]
#[entity(soft_delete)]
pub struct Sku {
    pub id: Id<Sku>,
    #[col(unique)]
    pub code: String,
    #[col(index)]
    pub shelf: Option<String>,
    #[col(encrypted)]
    pub supplier_note: Option<String>,
}

/// Column modifiers (unique, index, encrypted) are the entity's: printed on its fields, not on its message's copy; a soft-delete entity has a
/// handle of `deleted_at`, and every entity of its timestamps.
#[test]
fn column_modifiers_are_printed_on_the_entity() {
    let d: serde_json::Value = serde_json::from_str(
        &Plugin::new("shop", "0.1.0")
            .entity::<Sku>()
            .describe_json()
            .unwrap(),
    )
    .unwrap();
    let fields = &d["entities"][0]["fields"];
    assert_eq!(fields[1]["unique"], true);
    assert!(fields[1].get("index").is_none());
    assert_eq!(fields[2]["index"], true);
    assert!(fields[2].get("encrypted").is_none());
    assert_eq!(fields[3]["encrypted"], true);
    assert!(d["messages"][0]["fields"][1].get("unique").is_none());
    assert!(d["messages"][0]["fields"][3].get("encrypted").is_none());
    assert!(d["entities"][0].get("indexes").is_none());
    assert_eq!(Sku::deleted_at.name(), "deleted_at");
    assert_eq!(Sku::created_at.name(), "created_at");
    let errors =
        celobus_descriptor::validate(&celobus_descriptor::parse(d.to_string().as_bytes()).unwrap());
    assert_eq!(errors, vec![]);
}

#[derive(Entity, Clone, Debug)]
pub struct Report {
    pub id: Id<Report>,
    pub title: String,
    #[field(max_size = "1 GiB", accept = ["image/*", "application/pdf"])]
    pub scans: Vec<File>,
    pub cover: Option<File>,
    pub signed: File,
}

#[derive(Message, Clone, Debug)]
pub struct ImportCsvRequest {
    #[field(accept = ["text/csv"], max_size = 1048576)]
    pub file: File,
}

#[derive(Message, Clone, Debug)]
pub struct Imported {
    pub rows: i64,
}

async fn import_csv(_: Ctx, _: ImportCsvRequest) -> Result<Imported> {
    Ok(Imported { rows: 0 })
}

#[test]
fn file_fields_and_their_options_are_printed() {
    let json = Plugin::new("reports", "0.1.0")
        .entity::<Report>()
        .endpoint(Endpoint::new(import_csv))
        .describe_json()
        .unwrap();
    let d: serde_json::Value = serde_json::from_str(&json).unwrap();
    let fields = &d["entities"][0]["fields"];
    assert_eq!(
        fields[2],
        serde_json::json!({ "name": "scans", "number": 3, "type": "file", "repeated": true, "optional": false,
                            "description": "", "max_size": 1u64 << 30, "accept": ["image/*", "application/pdf"] })
    );
    assert_eq!(
        (&fields[3]["type"], &fields[3]["optional"]),
        (&serde_json::json!("file"), &serde_json::json!(true))
    );
    assert!(fields[3].get("max_size").is_none() && fields[3].get("accept").is_none());
    assert_eq!(
        (
            &fields[4]["type"],
            &fields[4]["optional"],
            &fields[4]["repeated"]
        ),
        (
            &serde_json::json!("file"),
            &serde_json::json!(false),
            &serde_json::json!(false)
        )
    );
    // the entity's message keeps the options too
    let report = d["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "Report")
        .unwrap();
    assert_eq!(report["fields"][2]["max_size"], 1u64 << 30);
    let import = d["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|m| m["name"] == "ImportCsvRequest")
        .unwrap();
    assert_eq!(
        import["fields"][0]["accept"],
        serde_json::json!(["text/csv"])
    );
    assert_eq!(import["fields"][0]["max_size"], 1_048_576);
    let errors = celobus_descriptor::validate(&celobus_descriptor::parse(json.as_bytes()).unwrap());
    assert_eq!(errors, vec![]);
}

#[test]
fn a_file_value_reads_and_writes_its_json() {
    let f = File {
        id: "0193".into(),
        name: "ads.csv".into(),
        content_type: "text/csv".into(),
        size: 2_100_000,
    };
    let json = serde_json::json!({ "id": "0193", "name": "ads.csv", "type": "text/csv", "size": "2100000" });
    assert_eq!(serde_json::to_value(&f).unwrap(), json);
    let req = ImportCsvRequest { file: f.clone() };
    assert_eq!(req.to_json(), serde_json::json!({ "file": json }));
    // a size as a number reads the same
    let back = ImportCsvRequest::from_json(
        &serde_json::json!({ "file": { "id": "0193", "name": "ads.csv", "type": "text/csv", "size": 2_100_000 } }),
        "",
    )
    .unwrap();
    assert_eq!(back.file, f);
    let serde_back: File =
        serde_json::from_value(serde_json::json!({ "id": "0193", "size": 7 })).unwrap();
    assert_eq!(serde_back.size, 7);
    assert_eq!(serde_json::from_value::<File>(json).unwrap(), f);
    // a file without an id is refused
    assert!(
        ImportCsvRequest::from_json(&serde_json::json!({ "file": { "name": "x" } }), "").is_err()
    );
    // and a missing single file is required
    assert!(ImportCsvRequest::from_json(&serde_json::json!({}), "").is_err());
}

#[derive(Message, Clone, Debug)]
pub struct SubscribeRequest {
    pub email: String,
    pub consent: bool,
}

#[derive(Message, Clone, Debug)]
pub struct Subscribed {
    pub ok: bool,
}

async fn subscribe(_: Ctx, _: SubscribeRequest) -> Result<Subscribed> {
    Ok(Subscribed { ok: true })
}

async fn payment_hook(_: Ctx, _: HttpRequest) -> Result<HttpResponse> {
    Ok(HttpResponse::ok())
}

#[derive(Message, Clone, Debug)]
pub struct Attachment {
    pub file: File,
}

#[derive(Message, Clone, Debug)]
pub struct ApplyRequest {
    pub name: String,
    pub attachments: Vec<Attachment>,
}

async fn apply(_: Ctx, _: ApplyRequest) -> Result<Subscribed> {
    Ok(Subscribed { ok: true })
}

#[test]
fn public_and_raw_endpoints_are_described() {
    let d = Plugin::new("shop", "1.0.0")
        .endpoint(
            Endpoint::new(subscribe)
                .auth(Auth::Public)
                .describe("Signs up for the newsletter."),
        )
        .raw(
            Raw::new("PaymentHook", payment_hook)
                .auth(Auth::Public)
                .methods([Method::Post, Method::Get, Method::Post])
                .describe("Takes the payment provider's events.")
                .timeout(Duration::from_secs(5)),
        )
        .raw(Raw::new("Callback", payment_hook).methods([Method::Post]))
        .raw(
            Raw::new("Export", payment_hook)
                .roles([Role::WORKSPACE_ADMIN])
                .methods([Method::Get]),
        )
        .describe_json()
        .unwrap();
    let d: serde_json::Value = serde_json::from_str(&d).unwrap();
    assert_eq!(d["contract"], 2);
    assert_eq!(
        d["endpoints"],
        serde_json::json!([
            { "name": "Subscribe", "input": "SubscribeRequest", "output": "Subscribed",
              "description": "Signs up for the newsletter.", "auth": "public", "roles": [], "scopes": [],
              "idempotency": "off", "timeout_ms": 30000 },
            { "name": "PaymentHook", "input": "", "output": "", "description": "Takes the payment provider's events.",
              "auth": "public", "roles": [], "scopes": [], "idempotency": "off", "timeout_ms": 5000, "raw": true,
              "methods": ["POST", "GET"] },
            { "name": "Callback", "input": "", "output": "", "description": "", "auth": "user", "roles": [],
              "scopes": ["write"], "idempotency": "off", "timeout_ms": 30000, "raw": true },
            { "name": "Export", "input": "", "output": "", "description": "", "auth": "user",
              "roles": ["workspace.admin"], "scopes": ["write"], "idempotency": "off", "timeout_ms": 30000,
              "raw": true, "methods": ["GET"] },
        ])
    );
    // the descriptor the platform reads takes it as written
    let parsed: celobus_descriptor::Descriptor = serde_json::from_value(d).unwrap();
    assert_eq!(parsed.contract, 2);
    assert!(parsed.endpoints[1].raw);
    assert_eq!(parsed.endpoints[1].methods, ["POST", "GET"]);
    assert!(parsed.endpoints[2].methods.is_empty());
    // a read-only public endpoint names no scope either
    let d = Plugin::new("shop", "1.0.0")
        .endpoint(Endpoint::new(subscribe).auth(Auth::Public).read_only())
        .descriptor()
        .unwrap();
    assert!(d.endpoints[0].scopes.is_empty());
}

#[test]
fn public_and_raw_endpoints_are_checked() {
    let errors = Plugin::new("shop", "1.0.0")
        .role(CLERK)
        .endpoint(
            Endpoint::new(subscribe)
                .auth(Auth::Public)
                .roles([CLERK])
                .scopes([Scope::READ]),
        )
        .endpoint(Endpoint::new(apply).auth(Auth::Public))
        .raw(
            Raw::new("PaymentHook", payment_hook)
                .auth(Auth::Public)
                .roles([CLERK]),
        )
        .raw(Raw::new("Nothing", payment_hook).methods([]))
        .raw(Raw::new("Subscribe", payment_hook))
        .raw(Raw::new("payment_hook", payment_hook))
        .raw(Raw::new("Slow", payment_hook).timeout(Duration::from_secs(601)))
        .check();
    let got: Vec<(&str, &str)> = errors.iter().map(|e| (e.code, e.path.as_str())).collect();
    assert_eq!(
        got,
        [
            ("E_ENDPOINT_PUBLIC_ACCESS", "endpoints[0].roles"),
            ("E_ENDPOINT_PUBLIC_ACCESS", "endpoints[0].scopes"),
            ("E_ENDPOINT_PUBLIC_FILES", "endpoints[1].input"),
            ("E_ENDPOINT_PUBLIC_ACCESS", "raw[0].roles"),
            ("E_ENDPOINT_RAW_SHAPE", "raw[1].methods"),
            ("E_ENDPOINT_DUP", "raw[2]"),
            ("E_ENDPOINT_NAME", "raw[3]"),
            ("E_ENDPOINT_TIMEOUT_RANGE", "raw[4].timeout"),
        ]
    );
    // files from signed-in callers stay allowed
    assert!(
        Plugin::new("shop", "1.0.0")
            .endpoint(Endpoint::new(apply))
            .check()
            .is_empty()
    );
}

/// `agents:call` and the agents of other plugins it names (`.calls_agents(..)`): written on the capability, checked
/// by the package's own rules.
#[test]
fn agents_call_names_the_agents_of_other_plugins() {
    let capabilities = |p: Plugin| -> serde_json::Value {
        let d = p.describe_json().unwrap();
        // what the SDK prints, the platform reads
        let parsed = celobus_descriptor::parse(d.as_bytes()).unwrap();
        assert!(celobus_descriptor::validate(&parsed).is_empty());
        serde_json::from_str::<serde_json::Value>(&d).unwrap()["capabilities"].clone()
    };
    let every = Plugin::new("shop", "1.0.0")
        .capability(
            Capability::AGENTS_CALL,
            "Offers every agent the person may call.",
        )
        .calls_agents(["*"]);
    assert_eq!(
        capabilities(every),
        serde_json::json!([
            { "name": "agents:call", "reason": "Offers every agent the person may call.", "agents": ["*"] }
        ])
    );
    // several calls add up; another capability names no agents
    let narrow = Plugin::new("shop", "1.0.0")
        .capability(Capability::PUSH_SEND, "Tells clerks of new orders.")
        .capability(
            Capability::AGENTS_CALL,
            "Hands questions to the CRM's helper and billing's clerk.",
        )
        .calls_agents(["crm.helper"])
        .calls_agents(vec!["billing.clerk".to_string()]);
    assert_eq!(
        capabilities(narrow),
        serde_json::json!([
            { "name": "push:send", "reason": "Tells clerks of new orders." },
            {
                "name": "agents:call",
                "reason": "Hands questions to the CRM's helper and billing's clerk.",
                "agents": ["crm.helper", "billing.clerk"]
            }
        ])
    );
    // a plugin without it writes no agents
    let hello = capabilities(hello_plugin());
    assert_eq!(hello.as_array().unwrap().len(), 2);
    assert!(
        hello
            .as_array()
            .unwrap()
            .iter()
            .all(|c| c.get("agents").is_none())
    );

    let errors = |agents: &[&str]| -> Vec<(&'static str, String)> {
        Plugin::new("shop", "1.0.0")
            .capability(Capability::AGENTS_CALL, "Asks other plugins' agents.")
            .calls_agents(agents.iter().copied())
            .check()
            .into_iter()
            .map(|e| (e.code, e.path))
            .collect()
    };
    let at = |j: usize| format!("capabilities[agents:call].agents[{j}]");
    for (agents, path) in [
        (&["crm.*"][..], at(0)),
        (&["crm"], at(0)),
        (&["helper"], at(0)),
        (&["shop.helper"], at(0)),
        (&["platform.helper"], at(0)),
        (&["crm.Helper"], at(0)),
        (&["crm.helper.x"], at(0)),
        (&["crm.helper", "crm.helper"], at(1)),
        (&["*", "crm.helper"], at(0)),
        (&[], "capabilities[agents:call].agents".to_string()),
    ] {
        assert_eq!(
            errors(agents),
            [("E_CAPABILITY_SCOPE", path.clone())],
            "{agents:?}"
        );
    }
    // `*` twice: it stands alone, and it is listed twice
    assert_eq!(
        errors(&["*", "*"]),
        [("E_CAPABILITY_SCOPE", at(0)), ("E_CAPABILITY_SCOPE", at(1))]
    );
    let many: Vec<String> = (0..33).map(|i| format!("crm.agent{i}")).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    assert_eq!(
        errors(&many),
        [(
            "E_CAPABILITY_SCOPE",
            "capabilities[agents:call].agents".to_string()
        )]
    );
    assert!(errors(&many[..32]).is_empty());
    // the messages say what is wrong and how to name the agents
    let e = Plugin::new("shop", "1.0.0")
        .capability(Capability::AGENTS_CALL, "Asks other plugins' agents.")
        .calls_agents(["shop.helper"])
        .check();
    assert!(
        e[0].message.starts_with(
            r#""shop.helper" is an agent of this plugin: its own agents need no entry"#
        ),
        "{}",
        e[0].message
    );
    // declared once
    let e = Plugin::new("shop", "1.0.0")
        .capability(Capability::AGENTS_CALL, "Asks the CRM.")
        .capability(Capability::AGENTS_CALL, "Asks billing.")
        .calls_agents(["crm.helper"])
        .check();
    assert_eq!(
        e.iter()
            .map(|e| (e.code, e.path.as_str()))
            .collect::<Vec<_>>(),
        [("E_CAPABILITY_SCOPE", "capabilities[agents:call]")]
    );
    // agents need the capability; the capability, a reason
    let e = Plugin::new("shop", "1.0.0")
        .calls_agents(["crm.helper"])
        .check();
    assert_eq!(
        e.iter()
            .map(|e| (e.code, e.path.as_str(), e.message.as_str()))
            .collect::<Vec<_>>(),
        [(
            "E_CAPABILITY_SCOPE",
            "capabilities",
            "the agents of .calls_agents(..) need the capability agents:call"
        )]
    );
    let e = Plugin::new("shop", "1.0.0")
        .capability(Capability::AGENTS_CALL, " ")
        .calls_agents(["*"])
        .check();
    assert_eq!(
        e.iter().map(|e| e.code).collect::<Vec<_>>(),
        ["E_CAPABILITY_REASON"]
    );
}
