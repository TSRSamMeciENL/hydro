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
    assert_eq!(body.error, "no autorizado");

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
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "el nombre no puede estar vacío");

    let missing = dir.join("does-not-exist");
    let res = srv
        .post("/api/spaces")
        .json(&json!({ "name": "x", "cwd": missing.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "cwd no es una carpeta");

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
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "espacio no encontrado");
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

#[tokio::test]
async fn query_token_parsing_is_strict() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let c = srv.client();
    let status = |q: String| {
        let c = c.clone();
        let url = srv.url(&format!("/api/spaces{q}"));
        async move { c.get(url).send().await.unwrap().status() }
    };
    assert_eq!(status(format!("?token={}&token=bad", srv.token)).await, 200);
    assert_eq!(status(format!("?x=1&token={}", srv.token)).await, 200);
    assert_eq!(status(format!("?token=bad&token={}", srv.token)).await, 401);
    assert_eq!(status("?token=".into()).await, 401);
    let res = c.get(srv.url("/api/spaces")).header("Authorization", format!("bearer {}", srv.token)).send().await.unwrap();
    assert_eq!(res.status(), 401);
    let res = c.put(srv.url("/api/spaces")).send().await.unwrap();
    assert_eq!(res.status(), 401);
}

#[tokio::test]
async fn unknown_api_paths_are_json_404() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let res = srv.get("/api/nope").send().await.unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "not found");
}

#[tokio::test]
async fn relative_cwd_is_rejected() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    for cwd in [".", ".."] {
        let res = srv.post("/api/spaces").json(&json!({ "name": "x", "cwd": cwd })).send().await.unwrap();
        assert_eq!(res.status(), 400);
        assert_eq!(res.json::<ApiError>().await.unwrap().error, "cwd debe ser una ruta absoluta");
    }
    assert!(srv.spaces().await.is_empty());
}

#[tokio::test]
async fn weak_or_unsafe_token_files_refuse_to_start() {
    for bad in ["x", "my pass#1-but-long-enough-to-pass-length-check"] {
        let (_d, dir) = common::tempdir();
        std::fs::write(dir.join("token"), bad).unwrap();
        let err = hydrod::Daemon::open(common::config(&dir)).await.err().expect("must refuse");
        assert_eq!(
            err.to_string(),
            "el archivo token debe tener al menos 32 caracteres de [A-Za-z0-9_-]"
        );
    }
    let (_d, dir) = common::tempdir();
    let good = "abcdefghijklmnopqrstuvwxyz_-0123456789";
    std::fs::write(dir.join("token"), format!("{good}\n")).unwrap();
    assert_eq!(hydrod::Daemon::open(common::config(&dir)).await.unwrap().token(), good);
}
