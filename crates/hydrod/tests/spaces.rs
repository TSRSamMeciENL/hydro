mod common;

use hydro_proto::{ApiError, Space};
use serde_json::json;

#[tokio::test]
async fn requests_without_or_with_wrong_token_are_rejected_without_side_effects() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let c = srv.client();

    let res = c.get(srv.url("/api/spaces")).send().await.unwrap();
    assert_eq!(res.status(), 401);
    let body: ApiError = res.json().await.unwrap();
    assert_eq!(body.error, "unauthorized");

    let res = c
        .post(srv.url("/api/spaces"))
        .bearer_auth("wrong-token")
        .json(&json!({ "name": "x", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 401);

    assert!(srv.spaces().await.is_empty(), "rejected request must not create a space");
}

#[tokio::test]
async fn token_is_accepted_as_query_parameter() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let res = srv
        .client()
        .get(srv.url(&format!("/api/spaces?token={}", srv.token)))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
}

#[tokio::test]
async fn health_needs_no_token() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let res = srv.client().get(srv.url("/api/health")).send().await.unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.text().await.unwrap(), "ok");
}

#[tokio::test]
async fn create_and_list_spaces() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    let created = srv.create_space("hydro", &dir).await;
    assert_eq!(created.name, "hydro");
    assert_eq!(created.cwd, dir.to_string_lossy());
    assert!(created.consoles.is_empty());

    assert_eq!(srv.spaces().await, vec![created]);
}

#[tokio::test]
async fn invalid_space_input_is_rejected_and_nothing_is_stored() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;

    let res = srv
        .post("/api/spaces")
        .json(&json!({ "name": "   ", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "name must not be empty");

    let missing = dir.join("does-not-exist");
    let res = srv
        .post("/api/spaces")
        .json(&json!({ "name": "x", "cwd": missing.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "cwd is not a directory");

    assert!(srv.spaces().await.is_empty());
}

#[tokio::test]
async fn rename_space() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let s = srv.create_space("old", &dir).await;

    let res = srv
        .patch(&format!("/api/spaces/{}", s.id))
        .json(&json!({ "name": "new" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 200);
    assert_eq!(res.json::<Space>().await.unwrap().name, "new");
    assert_eq!(srv.spaces().await[0].name, "new");

    let res = srv
        .patch(&format!("/api/spaces/{}", uuid::Uuid::new_v4()))
        .json(&json!({ "name": "new" }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "space not found");
}

#[tokio::test]
async fn delete_space() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let s = srv.create_space("gone", &dir).await;

    let res = srv.delete(&format!("/api/spaces/{}", s.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(srv.spaces().await.is_empty());

    let res = srv.delete(&format!("/api/spaces/{}", s.id)).send().await.unwrap();
    assert_eq!(res.status(), 404);
}

#[tokio::test]
async fn spaces_and_token_persist_across_restarts() {
    let (_d, dir) = common::tempdir();
    let (token, created) = {
        let srv = common::start(&dir).await;
        (srv.token.clone(), srv.create_space("persisted", &dir).await)
    };

    let srv = common::start(&dir).await;
    assert_eq!(srv.token, token);
    assert_eq!(srv.spaces().await, vec![created]);
}
