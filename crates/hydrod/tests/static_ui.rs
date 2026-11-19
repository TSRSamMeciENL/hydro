mod common;

#[tokio::test]
async fn serves_the_ui_with_spa_fallback_and_keeps_api_protected() {
    let (_d, dir) = common::tempdir();
    let ui = dir.join("ui");
    std::fs::create_dir_all(ui.join("assets")).unwrap();
    std::fs::write(ui.join("index.html"), "<!doctype html><title>hydro</title>").unwrap();
    std::fs::write(ui.join("assets/app.js"), "console.log(1)").unwrap();

    let mut config = common::config(&dir.join("state"));
    config.ui_dir = Some(ui);
    let srv = common::start_with(config).await;
    let c = srv.client();

    let index = c.get(srv.url("/")).send().await.unwrap();
    assert_eq!(index.status(), 200);
    assert!(index.text().await.unwrap().contains("<title>hydro</title>"));

    let asset = c.get(srv.url("/assets/app.js")).send().await.unwrap();
    assert_eq!(asset.text().await.unwrap(), "console.log(1)");

    let deep = c.get(srv.url("/spaces/some-id")).send().await.unwrap();
    assert_eq!(deep.status(), 200);
    assert!(deep.text().await.unwrap().contains("<title>hydro</title>"));

    assert_eq!(c.get(srv.url("/api/spaces")).send().await.unwrap().status(), 401);

    std::fs::write(dir.join("secret.txt"), "top-secret").unwrap();
    for path in ["/..%5csecret.txt", "/%2e%2e/secret.txt", "/..%2fsecret.txt"] {
        let body = c.get(srv.url(path)).send().await.unwrap().text().await.unwrap();
        assert!(!body.contains("top-secret"), "{path} leaked a file outside ui_dir");
    }
}

#[tokio::test]
async fn without_ui_dir_unknown_paths_are_404() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    assert_eq!(srv.client().get(srv.url("/")).send().await.unwrap().status(), 404);
}
