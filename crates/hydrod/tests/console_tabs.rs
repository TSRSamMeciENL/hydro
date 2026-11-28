//! Console tabs: the user's name for a console (`PATCH /api/consoles/{id}`) and their order
//! (`PUT /api/spaces/{id}/consoles/order`), through the public HTTP API.

mod common;

use std::time::Duration;

use hydro_proto::{ApiError, AuditEvent, Console};
use serde_json::{json, Value};
use uuid::Uuid;

async fn create_console(srv: &common::TestServer, space: Uuid, body: Value) -> Console {
    let res = srv.post(&format!("/api/spaces/{space}/consoles")).json(&body).send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

/// The space as `GET /api/spaces` lists it, read by the owner.
async fn space_json(srv: &common::TestServer, space: Uuid) -> Value {
    let spaces: Vec<Value> = srv.get("/api/spaces").send().await.unwrap().json().await.unwrap();
    spaces.into_iter().find(|s| s["id"] == space.to_string()).expect("the space is listed")
}

/// One console's JSON as `GET /api/spaces` lists it.
async fn console_json(srv: &common::TestServer, space: Uuid, console: Uuid) -> Value {
    space_json(srv, space)
        .await
        .get("consoles")
        .and_then(Value::as_array)
        .expect("consoles is a list")
        .iter()
        .find(|c| c["id"] == console.to_string())
        .cloned()
        .expect("the console is listed")
}

/// The ids of the space's consoles, in the order the daemon lists them.
fn listed_ids(space: &Value) -> Vec<Uuid> {
    let list = space.get("consoles").and_then(Value::as_array).expect("consoles is a list");
    list.iter().map(|c| c["id"].as_str().unwrap().parse().unwrap()).collect()
}

async fn listed(srv: &common::TestServer, space: Uuid) -> Vec<Uuid> {
    listed_ids(&space_json(srv, space).await)
}

async fn rename(srv: &common::TestServer, console: Uuid, body: Value) -> reqwest::Response {
    srv.patch(&format!("/api/consoles/{console}")).json(&body).send().await.unwrap()
}

async fn order(srv: &common::TestServer, space: Uuid, ids: &[Uuid]) -> reqwest::Response {
    let order: Vec<String> = ids.iter().map(Uuid::to_string).collect();
    srv.client()
        .put(srv.url(&format!("/api/spaces/{space}/consoles/order")))
        .bearer_auth(&srv.token)
        .json(&json!({ "order": order }))
        .send()
        .await
        .unwrap()
}

async fn body(res: reqwest::Response) -> Value {
    res.json().await.unwrap()
}

async fn error(res: reqwest::Response, status: u16, text: &str) {
    assert_eq!(res.status(), status);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, text);
}

#[tokio::test]
async fn a_name_is_set_trimmed_and_cleared_back_to_the_title() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;

    // A new console has the automatic title and no name, and the wire omits it (older clients keep parsing).
    let fresh = console_json(&srv, space.id, c.id).await;
    assert_eq!(fresh["title"], "consola 1");
    assert!(fresh.get("name").is_none(), "an unnamed console omits name: {fresh}");

    let res = rename(&srv, c.id, json!({ "name": "  build  " })).await;
    assert_eq!(res.status(), 200);
    let renamed = body(res).await;
    assert_eq!(renamed["name"], "build");
    assert_eq!(renamed["title"], "consola 1", "the automatic title stays");
    assert_eq!(renamed["id"], c.id.to_string());
    assert_eq!(renamed["space_id"], space.id.to_string());

    // The name is shared: every client reads it from `GET /api/spaces`, next to an unchanged title.
    let listed = console_json(&srv, space.id, c.id).await;
    assert_eq!(listed["name"], "build");
    assert_eq!(listed["title"], "consola 1");

    // `null` clears it.
    let res = rename(&srv, c.id, json!({ "name": null })).await;
    assert_eq!(res.status(), 200);
    let cleared = body(res).await;
    assert!(cleared.get("name").is_none(), "a cleared name is omitted: {cleared}");
    assert!(console_json(&srv, space.id, c.id).await.get("name").is_none());

    // So does a name empty after trimming.
    assert_eq!(rename(&srv, c.id, json!({ "name": "again" })).await.status(), 200);
    let res = rename(&srv, c.id, json!({ "name": "   " })).await;
    assert_eq!(res.status(), 200);
    assert!(body(res).await.get("name").is_none());
}

#[tokio::test]
async fn a_name_holds_at_most_64_characters() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;

    let longest = "a".repeat(64);
    let res = rename(&srv, c.id, json!({ "name": longest })).await;
    assert_eq!(res.status(), 200);
    assert_eq!(body(res).await["name"], longest.as_str());

    // Counted in characters, not bytes: 64 accented ones fit, 65 do not.
    let fits = "é".repeat(64);
    assert_eq!(rename(&srv, c.id, json!({ "name": fits })).await.status(), 200);
    assert_eq!(console_json(&srv, space.id, c.id).await["name"], fits.as_str());

    let res = rename(&srv, c.id, json!({ "name": "é".repeat(65) })).await;
    error(res, 400, "el nombre de la consola tiene como máximo 64 caracteres").await;

    let res = rename(&srv, c.id, json!({ "name": "a".repeat(65) })).await;
    error(res, 400, "el nombre de la consola tiene como máximo 64 caracteres").await;
    // The refused name changed nothing.
    assert_eq!(console_json(&srv, space.id, c.id).await["name"], fits.as_str());
}

#[tokio::test]
async fn control_characters_are_refused_and_change_nothing() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;
    assert_eq!(rename(&srv, c.id, json!({ "name": "kept" })).await.status(), 200);

    for bad in ["a\tb", "a\nb", "a\rb", "a\u{0}b", "a\u{7f}b", "\u{1b}[31mred"] {
        let res = rename(&srv, c.id, json!({ "name": bad })).await;
        error(res, 400, "el nombre de la consola no puede tener caracteres de control").await;
        assert_eq!(console_json(&srv, space.id, c.id).await["name"], "kept", "{bad:?} changed the name");
    }
}

#[tokio::test]
async fn renaming_an_unknown_console_is_404() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let res = rename(&srv, Uuid::new_v4(), json!({ "name": "ghost" })).await;
    error(res, 404, "consola no encontrada").await;
}

#[tokio::test]
async fn an_exited_console_can_be_renamed() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let command = if cfg!(windows) {
        json!(["cmd.exe", "/C", "echo done"])
    } else {
        json!(["/bin/sh", "-c", "echo done"])
    };
    let c = create_console(&srv, space.id, json!({ "command": command })).await;

    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        if console_json(&srv, space.id, c.id).await["exited"] == true {
            break;
        }
        assert!(tokio::time::Instant::now() < deadline, "the console exits");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let res = rename(&srv, c.id, json!({ "name": "done" })).await;
    assert_eq!(res.status(), 200);
    assert_eq!(body(res).await["name"], "done");
}

#[tokio::test]
async fn a_device_key_renames_and_reorders() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let first = create_console(&srv, space.id, json!({})).await;
    let second = create_console(&srv, space.id, json!({})).await;
    let (_, key) = srv.daemon.register_device("Pixel", "android").await.unwrap();

    let res = srv
        .client()
        .patch(srv.url(&format!("/api/consoles/{}", first.id)))
        .bearer_auth(&key)
        .json(&json!({ "name": "from the phone" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(body(res).await["name"], "from the phone");

    let order: Vec<String> = [second.id, first.id].iter().map(Uuid::to_string).collect();
    let res = srv
        .client()
        .put(srv.url(&format!("/api/spaces/{}/consoles/order", space.id)))
        .bearer_auth(&key)
        .json(&json!({ "order": order }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(listed(&srv, space.id).await, vec![second.id, first.id]);
}

#[tokio::test]
async fn the_order_is_applied_and_spaces_list_it() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let a = create_console(&srv, space.id, json!({})).await;
    let b = create_console(&srv, space.id, json!({})).await;
    let c = create_console(&srv, space.id, json!({})).await;
    assert_eq!(listed(&srv, space.id).await, vec![a.id, b.id, c.id]);

    let res = order(&srv, space.id, &[c.id, a.id, b.id]).await;
    assert_eq!(res.status(), 200);
    let space_json = body(res).await;
    assert_eq!(space_json["id"], space.id.to_string());
    assert_eq!(listed_ids(&space_json), vec![c.id, a.id, b.id]);

    // Every client reads the same order from `GET /api/spaces`.
    assert_eq!(listed(&srv, space.id).await, vec![c.id, a.id, b.id]);
}

#[tokio::test]
async fn an_order_that_is_not_a_permutation_is_refused_and_changes_nothing() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let other = srv.create_space("other", &dir).await;
    let a = create_console(&srv, space.id, json!({})).await;
    let b = create_console(&srv, space.id, json!({})).await;
    let foreign = create_console(&srv, other.id, json!({})).await;
    let before = listed(&srv, space.id).await;
    assert_eq!(before, vec![a.id, b.id]);

    let cases: [(&str, Vec<Uuid>); 4] = [
        ("missing one", vec![b.id]),
        ("a duplicate", vec![a.id, a.id]),
        ("a console of another space", vec![a.id, foreign.id]),
        ("an unknown id", vec![a.id, Uuid::new_v4()]),
    ];
    for (what, ids) in cases {
        let res = order(&srv, space.id, &ids).await;
        assert_eq!(res.status(), 400, "{what}");
        assert_eq!(
            body(res).await["error"],
            "el orden debe listar cada consola del espacio una vez",
            "{what}"
        );
        assert_eq!(listed(&srv, space.id).await, before, "{what} changed the order");
    }

    // The other space keeps its own console.
    assert_eq!(listed(&srv, other.id).await, vec![foreign.id]);
}

#[tokio::test]
async fn reordering_an_unknown_space_is_404() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let res = order(&srv, Uuid::new_v4(), &[]).await;
    error(res, 404, "espacio no encontrado").await;
}

#[tokio::test]
async fn a_new_console_goes_to_the_end_and_delete_keeps_the_order() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let a = create_console(&srv, space.id, json!({})).await;
    let b = create_console(&srv, space.id, json!({})).await;
    let c = create_console(&srv, space.id, json!({})).await;
    assert_eq!(order(&srv, space.id, &[c.id, a.id, b.id]).await.status(), 200);

    let d = create_console(&srv, space.id, json!({})).await;
    assert_eq!(listed(&srv, space.id).await, vec![c.id, a.id, b.id, d.id], "a new console goes last");

    assert_eq!(srv.delete(&format!("/api/consoles/{}", a.id)).send().await.unwrap().status(), 204);
    assert_eq!(listed(&srv, space.id).await, vec![c.id, b.id, d.id], "deleting keeps the others' order");
}

#[tokio::test]
async fn a_second_client_sees_the_rename_and_the_order_on_its_next_refresh() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let a = create_console(&srv, space.id, json!({})).await;
    let b = create_console(&srv, space.id, json!({})).await;

    // Console creation is not streamed on `/api/events`: other clients see it on their next `GET /api/spaces`
    // (refresh). Names and order take the same path. Here a second client (its own connection) refreshes.
    let phone = reqwest::Client::new();
    let read = |client: reqwest::Client| {
        let url = srv.url("/api/spaces");
        let key = srv.token.clone();
        async move {
            let spaces: Vec<Value> = client.get(url).bearer_auth(key).send().await.unwrap().json().await.unwrap();
            spaces.into_iter().find(|s| s["id"] == space.id.to_string()).unwrap()
        }
    };
    let before = read(phone.clone()).await;
    assert_eq!(listed_ids(&before), vec![a.id, b.id]);
    assert!(before["consoles"][0].get("name").is_none());

    assert_eq!(rename(&srv, b.id, json!({ "name": "tests" })).await.status(), 200);
    assert_eq!(order(&srv, space.id, &[b.id, a.id]).await.status(), 200);

    let after = read(phone).await;
    assert_eq!(listed_ids(&after), vec![b.id, a.id]);
    assert_eq!(after["consoles"][0]["name"], "tests");
}

#[tokio::test]
async fn renames_and_reorders_are_audited() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let a = create_console(&srv, space.id, json!({})).await;
    let b = create_console(&srv, space.id, json!({})).await;

    assert_eq!(rename(&srv, a.id, json!({ "name": "build" })).await.status(), 200);
    assert_eq!(rename(&srv, a.id, json!({ "name": "build log" })).await.status(), 200);
    assert_eq!(rename(&srv, a.id, json!({ "name": null })).await.status(), 200);
    assert_eq!(order(&srv, space.id, &[b.id, a.id]).await.status(), 200);

    async fn events(srv: &common::TestServer, kind: &str) -> Vec<AuditEvent> {
        let res = srv.get(&format!("/api/audit?kind={kind}")).send().await.unwrap();
        assert_eq!(res.status(), 200);
        res.json().await.unwrap()
    }

    // Newest first, following the space and device rename pattern: `from`/`to` and no key or token.
    let renamed = events(&srv, "console.renamed").await;
    let details: Vec<Value> = renamed.iter().map(|e| e.detail.clone()).collect();
    assert_eq!(
        details,
        vec![
            json!({ "console_id": a.id, "space_id": space.id, "from": "build log", "to": null }),
            json!({ "console_id": a.id, "space_id": space.id, "from": "build", "to": "build log" }),
            json!({ "console_id": a.id, "space_id": space.id, "from": null, "to": "build" }),
        ]
    );

    let reordered = events(&srv, "console.reordered").await;
    assert_eq!(reordered.len(), 1);
    assert_eq!(reordered[0].detail, json!({ "space_id": space.id }));
}
