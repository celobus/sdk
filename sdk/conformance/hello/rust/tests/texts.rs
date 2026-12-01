//! The texts leg of the SDK conformance: a fake platform runs the plugin `hello` of one SDK as a process (the Rust one
//! by default; `CONFORMANCE_PLUGIN="node sdk/conformance/hello/ts/dist/main.js"` or `"dotnet …/Hello.dll"` for the
//! others), sends it the requests of `../../texts.json`, each with the workspace's language, and checks the text the
//! handler built with `ctx.text`.

use std::process::Stdio;
use std::time::Duration;

use celobus_proto as pb;
use pb::{celld_message, plugin_message};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_stream::StreamExt;
use tokio_stream::wrappers::{ReceiverStream, UnixListenerStream};

type Outbound = mpsc::Sender<Result<pb::CelldMessage, tonic::Status>>;

struct FakePlatform {
    sessions: mpsc::Sender<(tonic::Streaming<pb::PluginMessage>, Outbound)>,
}

#[tonic::async_trait]
impl pb::celld_server::Celld for FakePlatform {
    type SessionStream = ReceiverStream<Result<pb::CelldMessage, tonic::Status>>;

    async fn session(
        &self,
        request: tonic::Request<tonic::Streaming<pb::PluginMessage>>,
    ) -> Result<tonic::Response<Self::SessionStream>, tonic::Status> {
        let (tx, rx) = mpsc::channel(64);
        let _ = self.sessions.send((request.into_inner(), tx)).await;
        Ok(tonic::Response::new(ReceiverStream::new(rx)))
    }
}

fn to_plugin(kind: celld_message::Kind) -> Result<pb::CelldMessage, tonic::Status> {
    Ok(pb::CelldMessage { kind: Some(kind) })
}

#[tokio::test(flavor = "multi_thread")]
async fn the_plugin_builds_its_texts_in_the_workspace_language() {
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let fixture: Value =
        serde_json::from_str(&std::fs::read_to_string(here.join("../texts.json")).unwrap())
            .unwrap();

    let dir = tempfile::tempdir().unwrap();
    let sock = dir.path().join("platform.sock");
    let listener = tokio::net::UnixListener::bind(&sock).unwrap();
    let (sessions_tx, mut sessions) = mpsc::channel(4);
    tokio::spawn(
        tonic::transport::Server::builder()
            .add_service(pb::celld_server::CelldServer::new(FakePlatform {
                sessions: sessions_tx,
            }))
            .serve_with_incoming(UnixListenerStream::new(listener)),
    );

    let command = std::env::var("CONFORMANCE_PLUGIN")
        .unwrap_or_else(|_| env!("CARGO_BIN_EXE_hello").to_string());
    let mut words = command.split_whitespace();
    let mut plugin = tokio::process::Command::new(words.next().unwrap());
    plugin
        .args(words)
        .env("CELOBUS_ADDR", format!("unix:{}", sock.display()))
        .env("CELOBUS_LOG", "warn")
        .stdout(Stdio::null())
        .kill_on_drop(true);
    let proto = here.join("../../../../proto/plugin.proto");
    if proto.exists() {
        plugin.env("CELOBUS_PROTO", proto);
    }
    let mut child = plugin.spawn().expect("the plugin starts");

    let (mut inbound, outbound) = tokio::time::timeout(Duration::from_secs(60), sessions.recv())
        .await
        .expect("the plugin connects within a minute")
        .unwrap();
    let first = inbound.next().await.unwrap().unwrap();
    assert!(
        matches!(first.kind, Some(plugin_message::Kind::Register(_))),
        "the first message is Register"
    );
    outbound
        .send(to_plugin(celld_message::Kind::Registered(pb::Registered {
            instance_id: "i-1".into(),
            ..Default::default()
        })))
        .await
        .unwrap();

    let mut failed = vec![];
    for (i, step) in fixture["steps"].as_array().unwrap().iter().enumerate() {
        let id = 100 + i as u64;
        outbound
            .send(to_plugin(celld_message::Kind::Request(pb::Request {
                id,
                method: "POST".into(),
                path: "/hello.v1.Hello/CountText".into(),
                headers: vec![pb::Header {
                    name: "Content-Type".into(),
                    value: "application/json".into(),
                }],
                body: json!({ "count": step["count"].to_string() })
                    .to_string()
                    .into_bytes()
                    .into(),
                principal: Some(pb::Principal {
                    user_id: "u-42".into(),
                    kind: pb::principal::Kind::Person as i32,
                    display_name: "Sarah Bennett".into(),
                    roles: vec!["workspace.member".into()],
                    scopes: vec!["hello:read".into()],
                    ..Default::default()
                }),
                locale: step["locale"].as_str().unwrap().into(),
                ..Default::default()
            })))
            .await
            .unwrap();
        let answer = loop {
            let msg = tokio::time::timeout(Duration::from_secs(60), inbound.next())
                .await
                .expect("the plugin answers within a minute")
                .expect("the session is open")
                .expect("a message");
            if let Some(plugin_message::Kind::Response(r)) = msg.kind {
                assert_eq!(r.id, id);
                let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
                break json!({ "status": r.status, "body": body });
            }
        };
        let expected = json!({ "status": 200, "body": { "text": step["text"] } });
        if answer != expected {
            failed.push(format!(
                "step {i} (locale {:?}, count {}):\n  expected {expected}\n  got      {answer}",
                step["locale"], step["count"]
            ));
        }
    }
    let _ = child.start_kill();
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
