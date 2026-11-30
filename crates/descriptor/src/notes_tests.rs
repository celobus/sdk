use serde_json::json;

use crate::notes::notes;
use crate::parse;

#[test]
fn check_notes_an_agent_nobody_may_start_and_a_job_only_its_plugin_enqueues() {
    let d = parse(
        json!({
            "schema": 1, "id": "crm", "version": "0.1.0",
            "agents": [
                { "name": "assistant", "roles": [], "callers": ["workspace.member"] },
                { "name": "worker", "roles": [] }
            ],
            "jobs": [
                { "name": "sync", "payload": "Sync" },
                { "name": "nightly", "payload": "Nightly", "cron": "0 3 * * *" },
                { "name": "export", "payload": "Export", "roles": ["workspace.member"] },
                { "name": "cleanup", "payload": "Cleanup", "as_system": true }
            ]
        })
        .to_string()
        .as_bytes(),
    )
    .unwrap();
    let n = notes(&d);
    let paths: Vec<&str> = n.iter().map(|(p, _)| p.as_str()).collect();
    // an agent with callers, a scheduled job and a job with roles need no note
    assert_eq!(
        paths,
        [
            "agents[worker].callers",
            "jobs[sync].roles",
            "jobs[cleanup].roles"
        ]
    );
    assert_eq!(
        n[0].1,
        "nobody may start the agent worker or write to it: name its callers"
    );
    assert!(
        n[1].1.starts_with(
            "only the plugin's own code with no caller (a schedule, a job run as the system) may enqueue the job sync; "
        ),
        "{n:?}"
    );
    assert!(n[1].1.ends_with("name its roles to allow them"), "{n:?}");
}

#[test]
fn a_plugin_without_agents_or_jobs_has_no_such_notes() {
    let d = parse(br#"{"schema":1,"id":"hello","version":"0.1.0"}"#).unwrap();
    assert!(notes(&d).is_empty());
}
