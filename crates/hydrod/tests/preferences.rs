//! The daemon-wide preferences (`GET`/`PUT /api/preferences`): `show_ignored`, who may change them, what a bad body
//! does, and that the files tree keeps its own `?all=1` switch.

mod common;

use std::path::Path;

use hydro_proto::{ApiError, AuditEvent, Preferences, Space, TreeEntry};
use serde_json::json;

const BAD_BODY: &str = "el cuerpo debe ser {\"show_ignored\": true|false}";

async fn error(res: reqwest::Response) -> (u16, String) {
    let status = res.status().as_u16();
    (status, res.json::<ApiError>().await.unwrap().error)
}

async fn get_preferences(srv: &common::TestServer) -> Preferences {
    let res = srv.get("/api/preferences").send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

async fn put_preferences(srv: &common::TestServer, body: serde_json::Value) -> reqwest::Response {
    srv.client().put(srv.url("/api/preferences")).bearer_auth(&srv.token).json(&body).send().await.unwrap()
}

/// A space over a small project with a `.gitignore` hiding `target/` and `*.log`.
async fn project(dir: &Path) -> (common::TestServer, Space) {
    let root = dir.join("proj");
    std::fs::create_dir_all(root.join("target")).unwrap();
    std::fs::create_dir_all(root.join(".git")).unwrap();
    std::fs::write(root.join(".gitignore"), "target/\n*.log\n").unwrap();
    std::fs::write(root.join("app.log"), "noise").unwrap();
    std::fs::write(root.join("README.md"), "# proj\n").unwrap();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("proj", &root).await;
    (srv, space)
}

fn names(entries: &[TreeEntry]) -> Vec<&str> {
    entries.iter().map(|e| e.name.as_str()).collect()
}

#[tokio::test]
async fn preferences_start_hidden_and_a_put_round_trips_into_the_next_daemon() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;

    assert_eq!(get_preferences(&srv).await, Preferences { show_ignored: false }, "ignored files are hidden by default");

    let res = put_preferences(&srv, json!({ "show_ignored": true })).await;
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Preferences>().await.unwrap(), Preferences { show_ignored: true });
    assert_eq!(get_preferences(&srv).await, Preferences { show_ignored: true });

    // The preference lives in the state dir: a restart of the same daemon keeps it.
    let restarted = common::start(&dir.join("state")).await;
    assert_eq!(get_preferences(&restarted).await, Preferences { show_ignored: true });
}

#[tokio::test]
async fn a_paired_phone_changes_the_preferences_too() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let (_device, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();

    let res = srv.client().put(srv.url("/api/preferences")).bearer_auth(&key).json(&json!({ "show_ignored": true })).send().await.unwrap();
    assert_eq!(res.status(), 200, "a device key is enough: the preference is the user's, not the owner's");
    assert_eq!(res.json::<Preferences>().await.unwrap(), Preferences { show_ignored: true });

    let res = srv.client().get(srv.url("/api/preferences")).bearer_auth(&key).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Preferences>().await.unwrap(), Preferences { show_ignored: true });
}

#[tokio::test]
async fn preferences_need_a_key() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let res = srv.client().get(srv.url("/api/preferences")).send().await.unwrap();
    assert_eq!(error(res).await, (401, "no autorizado".into()));
}

#[tokio::test]
async fn an_invalid_body_is_rejected_and_leaves_the_stored_value_alone() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    assert_eq!(put_preferences(&srv, json!({ "show_ignored": true })).await.status(), 200);

    for body in [json!({}), json!({ "show_ignored": "yes" }), json!({ "show_ignored": 1 }), json!([true])] {
        let res = put_preferences(&srv, body.clone()).await;
        assert_eq!(error(res).await, (400, BAD_BODY.into()), "body {body}");
        assert_eq!(get_preferences(&srv).await, Preferences { show_ignored: true }, "rejected body {body} changed nothing");
    }

    let res = srv.client().put(srv.url("/api/preferences")).bearer_auth(&srv.token).body("not json").send().await.unwrap();
    assert_eq!(error(res).await, (400, BAD_BODY.into()));
    assert_eq!(get_preferences(&srv).await, Preferences { show_ignored: true });
}

#[tokio::test]
async fn changing_the_preferences_is_audited_with_the_value_only() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let (_device, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    srv.client().put(srv.url("/api/preferences")).bearer_auth(&key).json(&json!({ "show_ignored": true })).send().await.unwrap();

    let res = srv.get("/api/audit").send().await.unwrap();
    assert_eq!(res.status(), 200);
    let events: Vec<AuditEvent> = res.json().await.unwrap();
    let event = events.iter().find(|e| e.kind == "preferences.updated").expect("preferences.updated is audited");
    assert_eq!(event.detail, json!({ "show_ignored": true }));
    assert_ne!(format!("{:?}", event.detail), key, "the audit log never holds a key");
}

#[tokio::test]
async fn a_state_file_from_before_the_preference_still_opens_and_keeps_its_spaces() {
    let (_d, dir) = common::tempdir();
    let root = dir.join("proj");
    std::fs::create_dir_all(&root).unwrap();
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let old = json!({ "spaces": [{ "id": uuid::Uuid::new_v4(), "name": "old", "cwd": root.to_string_lossy() }] });
    std::fs::write(state.join("state.json"), serde_json::to_vec(&old).unwrap()).unwrap();

    let srv = common::start(&state).await;
    assert_eq!(get_preferences(&srv).await, Preferences { show_ignored: false }, "a state file with no preference hides ignored files");
    assert_eq!(srv.spaces().await.len(), 1);

    assert_eq!(put_preferences(&srv, json!({ "show_ignored": true })).await.status(), 200);
    assert_eq!(srv.spaces().await.len(), 1, "storing a preference keeps the spaces");
    assert_eq!(common::start(&state).await.spaces().await.len(), 1);
}

async fn tree_names(srv: &common::TestServer, space: &Space, query: &str) -> Vec<String> {
    let path = format!("/api/spaces/{}/tree{query}", space.id);
    let res = srv.get(&path).send().await.unwrap();
    assert_eq!(res.status(), 200, "{path}");
    let entries: Vec<TreeEntry> = res.json().await.unwrap();
    names(&entries).into_iter().map(str::to_string).collect()
}

#[tokio::test]
async fn the_tree_keeps_its_own_switch_whatever_the_preference_says() {
    let (_d, dir) = common::tempdir();
    let (srv, space) = project(&dir).await;
    let hidden = vec![".gitignore".to_string(), "README.md".to_string()];
    let all = vec!["target".to_string(), ".gitignore".to_string(), "app.log".to_string(), "README.md".to_string()];

    assert_eq!(tree_names(&srv, &space, "").await, hidden, "ignored entries stay out of the plain listing");
    assert_eq!(tree_names(&srv, &space, "?all=1").await, all);

    assert_eq!(put_preferences(&srv, json!({ "show_ignored": true })).await.status(), 200);
    // The preference is the client's default; the daemon's listing still answers exactly what the query asks for.
    assert_eq!(tree_names(&srv, &space, "").await, hidden);
    assert_eq!(tree_names(&srv, &space, "?all=1").await, all);
}
