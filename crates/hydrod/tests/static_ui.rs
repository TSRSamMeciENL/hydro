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

fn cache_control(res: &reqwest::Response) -> Option<&str> {
    res.headers().get("cache-control").and_then(|v| v.to_str().ok())
}

/// The entry document keeps naming the chunks of the build that wrote it, so a cached copy asks for chunks a newer
/// daemon no longer serves: that is the "Failed to fetch dynamically imported module" of v0.2.7. A chunk's name carries
/// its content's hash, so it never changes under that name and the client may keep it.
#[tokio::test]
async fn the_ui_index_is_never_cached_and_its_hashed_assets_are_immutable() {
    let (_d, dir) = common::tempdir();
    let ui = dir.join("ui");
    std::fs::create_dir_all(ui.join("assets")).unwrap();
    std::fs::write(ui.join("index.html"), "<!doctype html><title>hydro</title>").unwrap();
    std::fs::write(ui.join("assets/Files-Dgbr_wi3.js"), "export default 1").unwrap();
    std::fs::write(ui.join("favicon.svg"), "<svg/>").unwrap();

    let mut config = common::config(&dir.join("state"));
    config.ui_dir = Some(ui);
    let srv = common::start_with(config).await;
    let c = srv.client();

    // The document, served directly and as the SPA fallback for a deep link.
    for path in ["/", "/index.html", "/spaces/some-id"] {
        let res = c.get(srv.url(path)).send().await.unwrap();
        assert_eq!(res.status(), 200, "{path}");
        assert_eq!(cache_control(&res), Some("no-cache"), "{path}");
    }

    let asset = c.get(srv.url("/assets/Files-Dgbr_wi3.js")).send().await.unwrap();
    assert_eq!(asset.status(), 200);
    assert_eq!(cache_control(&asset), Some("public, max-age=31536000, immutable"));

    // Neither hashed nor the document: untouched.
    let favicon = c.get(srv.url("/favicon.svg")).send().await.unwrap();
    assert_eq!(favicon.status(), 200);
    assert_eq!(cache_control(&favicon), None);

    // API answers never carry the UI's caching.
    let health = c.get(srv.url("/api/health")).send().await.unwrap();
    assert_eq!(health.status(), 200);
    assert_eq!(cache_control(&health), None);
    assert_eq!(c.get(srv.url("/api/spaces")).send().await.unwrap().status(), 401);
}

/// The service worker and the manifest live at fixed names, so a browser may keep a copy for as long as nothing says
/// otherwise: an old worker would keep running after a daemon update (odd/tasks/browser-phone.md T4). A phone must
/// always read the one this build shipped.
#[tokio::test]
async fn the_service_worker_and_the_manifest_are_never_cached() {
    let (_d, dir) = common::tempdir();
    let ui = dir.join("ui");
    std::fs::create_dir_all(&ui).unwrap();
    std::fs::write(ui.join("index.html"), "<!doctype html><title>hydro</title>").unwrap();
    std::fs::write(ui.join("sw.js"), "self.addEventListener('install', () => self.skipWaiting());").unwrap();
    std::fs::write(ui.join("manifest.webmanifest"), "{\"name\":\"Hydro\"}").unwrap();

    let mut config = common::config(&dir.join("state"));
    config.ui_dir = Some(ui);
    let srv = common::start_with(config).await;
    let c = srv.client();

    for path in ["/sw.js", "/manifest.webmanifest"] {
        let res = c.get(srv.url(path)).send().await.unwrap();
        assert_eq!(res.status(), 200, "{path}");
        assert_eq!(cache_control(&res), Some("no-cache"), "{path}");
    }
}

#[tokio::test]
async fn without_ui_dir_unknown_paths_are_404() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    assert_eq!(srv.client().get(srv.url("/")).send().await.unwrap().status(), 404);
}
