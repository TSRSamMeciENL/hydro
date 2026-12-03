//! Each space remembers the consoles the user had open, and `POST /api/spaces/{id}/consoles/restore` recreates them,
//! through the public HTTP API: what a restart keeps, and what a project opening after it gets back.

mod common;

use std::path::Path;
use std::time::Duration;

use hydro_proto::{ApiError, AuditEvent, Console};
use serde_json::json;
use uuid::Uuid;

async fn create_console(srv: &common::TestServer, space: Uuid, body: serde_json::Value) -> Console {
    let res = srv.post(&format!("/api/spaces/{space}/consoles")).json(&body).send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

/// A console kind that is not a shell: it writes `marker.txt` in the folder it runs in and exits. A restored console
/// running it again proves the same program came back in the space's folder.
fn writes_marker() -> Vec<String> {
    if cfg!(windows) {
        vec!["cmd.exe".into(), "/C".into(), "echo hi>marker.txt".into()]
    } else {
        vec!["/bin/sh".into(), "-c".into(), "echo hi > marker.txt".into()]
    }
}

async fn restore(srv: &common::TestServer, space: Uuid) -> reqwest::Response {
    srv.post(&format!("/api/spaces/{space}/consoles/restore")).send().await.unwrap()
}

async fn restore_ok(srv: &common::TestServer, space: Uuid) -> Vec<Console> {
    let res = restore(srv, space).await;
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

/// A `state.json` written by hand, as an older daemon left it: what a restore finds when the list is already there.
fn write_state(dir: &Path, state: serde_json::Value) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("state.json"), serde_json::to_vec(&state).unwrap()).unwrap();
}

/// The space's saved consoles as `state.json` holds them now: only the file can show what a restore left in the list.
fn saved_consoles(state_dir: &Path, space: Uuid) -> serde_json::Value {
    let bytes = std::fs::read(state_dir.join("state.json")).unwrap();
    let file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let space = file["spaces"].as_array().unwrap().iter().find(|s| s["id"] == json!(space)).expect("the space is saved");
    space.get("consoles").cloned().unwrap_or(json!([]))
}

/// The space as `GET /api/spaces` lists it.
async fn space_of(srv: &common::TestServer, space: Uuid) -> hydro_proto::Space {
    srv.spaces().await.into_iter().find(|s| s.id == space).expect("the space is listed")
}

/// The console as `GET /api/spaces` lists it.
async fn listed(srv: &common::TestServer, space_id: Uuid, console: Uuid) -> Console {
    space_of(srv, space_id).await.consoles.into_iter().find(|c| c.id == console).expect("the console is listed")
}

async fn renamed(srv: &common::TestServer, console: Uuid, name: &str) -> Console {
    let res = srv.patch(&format!("/api/consoles/{console}")).json(&json!({ "name": name })).send().await.unwrap();
    assert_eq!(res.status(), 200);
    res.json().await.unwrap()
}

async fn reordered(srv: &common::TestServer, space: Uuid, ids: &[Uuid]) {
    let order: Vec<String> = ids.iter().map(Uuid::to_string).collect();
    let res = srv
        .client()
        .put(srv.url(&format!("/api/spaces/{space}/consoles/order")))
        .bearer_auth(&srv.token)
        .json(&json!({ "order": order }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
}

/// Waits until the space lists the console as exited, or fails after 15 s.
async fn wait_exited(srv: &common::TestServer, space: Uuid, console: Uuid) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !listed(srv, space, console).await.exited {
        assert!(tokio::time::Instant::now() < deadline, "the console never exited");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Waits until the file exists, or fails after 15 s.
async fn wait_file(path: &Path) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    while !path.exists() {
        assert!(tokio::time::Instant::now() < deadline, "{} was never written", path.display());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

fn names(consoles: &[Console]) -> Vec<Option<&str>> {
    consoles.iter().map(|c| c.name.as_deref()).collect()
}

#[tokio::test]
async fn saved_consoles_survive_a_restart_and_restore_recreates_them_in_order() {
    let (_d, dir) = common::tempdir();
    let marker = dir.join("marker.txt");
    let srv = common::start(&dir).await;
    let space = srv.create_space("proj", &dir).await;

    let shell = create_console(&srv, space.id, json!({ "title": "libre" })).await;
    let writer = create_console(&srv, space.id, json!({ "command": writes_marker() })).await;
    let vite = create_console(&srv, space.id, json!({})).await;
    renamed(&srv, shell.id, "pi").await;
    renamed(&srv, vite.id, "vite").await;

    // The writer's process exited on its own: it is still a console the user has open until they close it.
    wait_exited(&srv, space.id, writer.id).await;
    wait_file(&marker).await;
    std::fs::remove_file(&marker).unwrap();

    // A restart: consoles live in memory, so a new daemon lists none, and its `state.json` is what the space kept.
    drop(srv);
    let srv = common::start(&dir).await;
    assert!(space_of(&srv, space.id).await.consoles.is_empty(), "consoles are not live after a restart");

    let restored = restore_ok(&srv, space.id).await;
    assert_eq!(restored.len(), 3);
    assert_eq!(names(&restored), vec![Some("pi"), None, Some("vite")]);
    assert!(
        restored.iter().all(|c| ![shell.id, writer.id, vite.id].contains(&c.id)),
        "a restore starts fresh console processes"
    );
    assert_eq!(restored.iter().map(|c| c.space_id).collect::<Vec<_>>(), vec![space.id; 3]);
    // The daemon lists what it answered, in the same order.
    assert_eq!(space_of(&srv, space.id).await.consoles, restored);

    // Each one is the kind it was created as: the writer's program runs again there, the shells stay alive.
    wait_file(&marker).await;
    wait_exited(&srv, space.id, restored[1].id).await;
    assert!(!listed(&srv, space.id, restored[0].id).await.exited, "a default-shell console was not given a command");
    assert!(!listed(&srv, space.id, restored[2].id).await.exited);
    assert!(restored[1].pid.is_some(), "a restored console is a real process");
}

#[tokio::test]
async fn a_closed_console_is_not_restored() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let kept = create_console(&srv, space.id, json!({})).await;
    let closed = create_console(&srv, space.id, json!({})).await;
    renamed(&srv, kept.id, "kept").await;

    let res = srv.delete(&format!("/api/consoles/{}", closed.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);

    drop(srv);
    let srv = common::start(&dir).await;
    let restored = restore_ok(&srv, space.id).await;
    assert_eq!(restored.len(), 1);
    assert_eq!(names(&restored), vec![Some("kept")]);
}

#[tokio::test]
async fn renames_and_the_users_order_are_what_a_restore_recreates() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let first = create_console(&srv, space.id, json!({ "command": writes_marker() })).await;
    let second = create_console(&srv, space.id, json!({})).await;
    let third = create_console(&srv, space.id, json!({})).await;
    renamed(&srv, first.id, "uno").await;
    renamed(&srv, second.id, "dos").await;
    renamed(&srv, third.id, "tres").await;
    wait_exited(&srv, space.id, first.id).await;

    // A name cleared back to the automatic title leaves no name to restore.
    let res = srv.patch(&format!("/api/consoles/{}", second.id)).json(&json!({ "name": null })).send().await.unwrap();
    assert_eq!(res.status(), 200);
    reordered(&srv, space.id, &[third.id, first.id, second.id]).await;

    drop(srv);
    let srv = common::start(&dir).await;
    let restored = restore_ok(&srv, space.id).await;
    assert_eq!(names(&restored), vec![Some("tres"), Some("uno"), None], "the user's order and names, as they were left");
    // The kinds keep their place in that order: the writer is second.
    wait_exited(&srv, space.id, restored[1].id).await;
    assert!(!listed(&srv, space.id, restored[0].id).await.exited);
    assert!(!listed(&srv, space.id, restored[2].id).await.exited);
}

#[tokio::test]
async fn restoring_a_space_that_already_has_consoles_creates_nothing() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let first = create_console(&srv, space.id, json!({})).await;
    let second = create_console(&srv, space.id, json!({})).await;

    let answered = restore_ok(&srv, space.id).await;
    assert_eq!(answered.iter().map(|c| c.id).collect::<Vec<_>>(), vec![first.id, second.id], "the live consoles, unchanged");
    assert_eq!(space_of(&srv, space.id).await.consoles.len(), 2);

    // Even with a saved list waiting, a space that already has consoles is answered as it is: two clients opening the
    // same project at once never double it.
    drop(srv);
    let srv = common::start(&dir).await;
    let restored = restore_ok(&srv, space.id).await;
    assert_eq!(restored.len(), 2);
    let again = restore_ok(&srv, space.id).await;
    assert_eq!(again.iter().map(|c| c.id).collect::<Vec<_>>(), restored.iter().map(|c| c.id).collect::<Vec<_>>());
    assert_eq!(space_of(&srv, space.id).await.consoles.len(), 2);
}

#[tokio::test]
async fn a_state_file_from_before_the_saved_consoles_still_loads_and_restores_nothing() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    std::fs::create_dir_all(&state).unwrap();
    let old = json!({ "spaces": [{ "id": Uuid::new_v4(), "name": "old", "cwd": dir.to_string_lossy() }] });
    std::fs::write(state.join("state.json"), serde_json::to_vec(&old).unwrap()).unwrap();

    let srv = common::start(&state).await;
    let spaces = srv.spaces().await;
    assert_eq!(spaces.len(), 1, "a state file with no saved consoles keeps its spaces");
    assert!(spaces[0].consoles.is_empty());
    assert!(restore_ok(&srv, spaces[0].id).await.is_empty(), "nothing was saved: nothing to restore");

    let created = create_console(&srv, spaces[0].id, json!({})).await;
    assert_eq!(space_of(&srv, spaces[0].id).await.consoles, vec![created]);
    drop(srv);
    let srv = common::start(&state).await;
    assert_eq!(restore_ok(&srv, spaces[0].id).await.len(), 1, "the daemon started saving the list from then on");
}

#[tokio::test]
async fn restore_on_an_unknown_space_is_a_404_and_the_route_needs_a_key() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let unknown = Uuid::new_v4();

    let res = restore(&srv, unknown).await;
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "espacio no encontrado");

    let res = srv.client().post(srv.url(&format!("/api/spaces/{unknown}/consoles/restore"))).send().await.unwrap();
    assert_eq!(res.status(), 401);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "no autorizado");

    // A paired device opens the project too, so its key is enough, like every other console route.
    let (_device, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();
    let space = srv.create_space("s", &dir).await;
    create_console(&srv, space.id, json!({})).await;
    let res = srv
        .client()
        .post(srv.url(&format!("/api/spaces/{}/consoles/restore", space.id)))
        .bearer_auth(&key)
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Vec<Console>>().await.unwrap().len(), 1);
}

#[tokio::test]
async fn deleting_a_space_drops_what_it_saved() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let gone = srv.create_space("gone", &dir).await;
    let kept = srv.create_space("kept", &dir).await;
    create_console(&srv, gone.id, json!({})).await;
    create_console(&srv, gone.id, json!({})).await;
    create_console(&srv, kept.id, json!({})).await;

    let res = srv.delete(&format!("/api/spaces/{}", gone.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);

    drop(srv);
    let srv = common::start(&dir).await;
    assert_eq!(srv.spaces().await.len(), 1, "the deleted space and its consoles are gone from the state file");
    assert_eq!(restore(&srv, gone.id).await.status(), 404);
    assert_eq!(restore_ok(&srv, kept.id).await.len(), 1, "the rest of the file is untouched");
}

/// Two clients opening the same project at once never double its consoles: the emptiness check and the whole creation
/// loop are one restore at a time.
#[tokio::test]
async fn concurrent_restores_never_double_the_consoles() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    for _ in 0..3 {
        create_console(&srv, space.id, json!({})).await;
    }

    drop(srv);
    let srv = common::start(&dir).await;
    assert!(space_of(&srv, space.id).await.consoles.is_empty());

    let (a, b) = tokio::join!(restore(&srv, space.id), restore(&srv, space.id));
    assert_eq!(a.status(), 200, "the first client opening the project gets its consoles");
    assert_eq!(b.status(), 200, "and so does the second");
    assert_eq!(space_of(&srv, space.id).await.consoles.len(), 3, "the saved three, never doubled");

    // And the list the daemon kept is the saved one, so the next open after a restart is still three.
    drop(srv);
    let srv = common::start(&dir).await;
    assert_eq!(restore_ok(&srv, space.id).await.len(), 3);
    assert_eq!(space_of(&srv, space.id).await.consoles.len(), 3);
}

/// A saved console whose kind can no longer start is skipped, not fatal: the rest come back, the saved list keeps all
/// of them in order for the next open, and the answer is what did start.
#[tokio::test]
async fn a_restore_that_cannot_start_one_console_keeps_the_saved_list() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    let proj = Uuid::new_v4();
    let only_broken = Uuid::new_v4();
    write_state(
        &state,
        json!({ "spaces": [
            { "id": proj, "name": "proj", "cwd": dir.to_string_lossy(), "consoles": [
                { "name": "a" },
                { "name": "b", "command": ["no-such-program-hydro-probe.exe"] },
                { "name": "c" },
            ]},
            { "id": only_broken, "name": "roto", "cwd": dir.to_string_lossy(), "consoles": [
                { "command": ["no-such-program-hydro-probe.exe"] },
            ]},
        ], "show_ignored": true }),
    );

    let srv = common::start(&state).await;
    let started = restore_ok(&srv, proj).await;
    assert_eq!(names(&started), vec![Some("a"), Some("c")], "the console that cannot start is skipped, the rest come back");
    assert_eq!(space_of(&srv, proj).await.consoles, started, "the daemon lists what it answered");
    assert!(started.iter().all(|c| !c.exited), "the shells it started are running");

    // Nothing was started there, so that space answers the failure itself instead of an empty list.
    let res = restore(&srv, only_broken).await;
    assert_eq!(res.status(), 400, "a space whose every saved console failed says so");
    assert!(
        res.json::<ApiError>().await.unwrap().error.starts_with("no se pudo iniciar la consola"),
        "with the reason the console could not start"
    );

    // Only the file can show the failed entry is still there, in its place: the next open tries it again.
    assert_eq!(
        saved_consoles(&state, proj),
        json!([
            { "name": "a" },
            { "name": "b", "command": ["no-such-program-hydro-probe.exe"] },
            { "name": "c" },
        ]),
        "a start failure never shrinks or reorders the saved list"
    );
    let bytes = std::fs::read(state.join("state.json")).unwrap();
    let file: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(file["show_ignored"], json!(true), "and keeps the preference");
    assert_eq!(file["spaces"].as_array().unwrap().len(), 2, "and every space");

    drop(srv);
    let srv = common::start(&state).await;
    let again = restore_ok(&srv, proj).await;
    assert_eq!(names(&again), vec![Some("a"), Some("c")], "the next open restores the same three, skipping the one that fails");
    assert_eq!(space_of(&srv, proj).await.consoles.len(), 2);
}

/// A `state.json` from before the saved consoles loads as it is, and the console events that start writing the list
/// keep its preference and its other spaces.
#[tokio::test]
async fn an_old_state_file_keeps_show_ignored_and_every_space_after_a_console_event() {
    let (_d, dir) = common::tempdir();
    let state = dir.join("state");
    let uno = Uuid::new_v4();
    let dos = Uuid::new_v4();
    write_state(
        &state,
        json!({ "spaces": [
            { "id": uno, "name": "uno", "cwd": dir.to_string_lossy() },
            { "id": dos, "name": "dos", "cwd": dir.to_string_lossy() },
        ], "show_ignored": true }),
    );

    let srv = common::start(&state).await;
    let created = create_console(&srv, uno, json!({})).await;
    renamed(&srv, created.id, "pi").await;

    let prefs: hydro_proto::Preferences = srv.get("/api/preferences").send().await.unwrap().json().await.unwrap();
    assert!(prefs.show_ignored, "a console event keeps the preference the file had");
    assert_eq!(srv.spaces().await.len(), 2, "and every space the file had");

    drop(srv);
    let srv = common::start(&state).await;
    let prefs: hydro_proto::Preferences = srv.get("/api/preferences").send().await.unwrap().json().await.unwrap();
    assert!(prefs.show_ignored, "also after a restart");
    let mut spaces = srv.spaces().await;
    spaces.sort_by_key(|s| s.name.clone());
    assert_eq!(spaces.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["dos", "uno"]);
    assert_eq!(names(&restore_ok(&srv, uno).await), vec![Some("pi")], "the console it opened was saved");
    assert!(restore_ok(&srv, dos).await.is_empty(), "the space with no console still has none");
}

/// Console events on two spaces at once each save their own space's list: neither write loses the other's.
#[tokio::test]
async fn concurrent_console_events_on_different_spaces_keep_every_spaces_list() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let uno = srv.create_space("uno", &dir).await;
    let dos = srv.create_space("dos", &dir).await;
    let pi = create_console(&srv, uno.id, json!({})).await;
    let vite = create_console(&srv, dos.id, json!({})).await;

    let (one, two) = tokio::join!(
        srv.patch(&format!("/api/consoles/{}", pi.id)).json(&json!({ "name": "uno-pi" })).send(),
        srv.patch(&format!("/api/consoles/{}", vite.id)).json(&json!({ "name": "dos-vite" })).send(),
    );
    assert_eq!(one.unwrap().status(), 200);
    assert_eq!(two.unwrap().status(), 200);

    drop(srv);
    let srv = common::start(&dir).await;
    assert_eq!(names(&restore_ok(&srv, uno.id).await), vec![Some("uno-pi")]);
    assert_eq!(names(&restore_ok(&srv, dos.id).await), vec![Some("dos-vite")]);
}

#[tokio::test]
async fn creating_and_deleting_consoles_answers_what_it_always_did() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;

    let named = create_console(&srv, space.id, json!({ "title": "agent" })).await;
    assert_eq!(named.title, "agent");
    assert_eq!(named.name, None);
    assert!(!named.exited);
    assert_eq!(named.space_id, space.id);

    let other = create_console(&srv, space.id, json!({})).await;
    assert_eq!(other.title, "consola 2");
    let res = srv.delete(&format!("/api/consoles/{}", other.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert_eq!(space_of(&srv, space.id).await.consoles, vec![named.clone()]);

    let events: Vec<AuditEvent> = srv.get("/api/audit").send().await.unwrap().json().await.unwrap();
    assert!(events.iter().any(|e| e.kind == "console.created"), "creating a console is still audited");
    assert!(events.iter().any(|e| e.kind == "console.closed"), "closing a console is still audited");
}
