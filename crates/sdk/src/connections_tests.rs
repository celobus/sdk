//! `ctx.connection(..)` against a fake platform: the call it sends, the answer it reads, the refusals it keeps.

use celobus_proto as pb;
use pb::{syscall, syscall_result};

use crate::db_tests::ctx_with;

#[tokio::test]
async fn a_connection_is_asked_for_with_the_request_and_read_back() {
    let (ctx, seen) = ctx_with(|_| {
        Ok(syscall_result::Result::Connection(pb::ConnectionAuth {
            name: "github".into(),
            base_url: "https://api.github.com".into(),
            headers: [("Authorization".to_string(), "Bearer t-1".to_string())].into(),
            expires_at_ms: 1_800_000_000_000,
        }))
    });
    let gh = ctx.connection("github").await.unwrap();
    assert_eq!(gh.name, "github");
    assert_eq!(gh.base_url, "https://api.github.com");
    assert_eq!(gh.headers["Authorization"], "Bearer t-1");
    assert_eq!(gh.expires_at_ms, 1_800_000_000_000);
    // the values stay out of its debug form
    assert!(!format!("{gh:?}").contains("t-1"));
    let calls = seen.lock().unwrap();
    let [syscall::Call::Connection(c)] = calls.as_slice() else {
        panic!("{calls:?}");
    };
    assert_eq!((c.name.as_str(), c.request_id), ("github", 77));
}

#[tokio::test]
async fn refusals_keep_their_code() {
    for (error, status, code, message) in [
        (
            "unknown_connection: jira.cloud is not a connection you may use",
            404,
            "unknown_connection",
            "jira.cloud is not a connection you may use",
        ),
        (
            "not_set_up: github is not set up",
            409,
            "not_set_up",
            "github is not set up",
        ),
        (
            "needs_sign_in: github needs a sign-in",
            409,
            "needs_sign_in",
            "github needs a sign-in",
        ),
        (
            "missing_role: github needs one of the roles orders.release: the caller holds none",
            403,
            "missing_role",
            "github needs one of the roles orders.release: the caller holds none",
        ),
        (
            "cancelled: the request has ended",
            503,
            "cancelled",
            "the request has ended",
        ),
        (
            "unavailable: try again in a moment",
            503,
            "unavailable",
            "try again in a moment",
        ),
    ] {
        let (ctx, _) = ctx_with(move |_| Err((error.to_string(), None)));
        let e = ctx.connection("github").await.unwrap_err();
        assert_eq!((e.status(), e.code(), e.message()), (status, code, message));
    }
}
