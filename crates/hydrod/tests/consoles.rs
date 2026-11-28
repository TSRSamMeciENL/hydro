mod common;

use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use hydro_proto::{ApiError, Console, ServerMsg};
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;
use uuid::Uuid;

type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

fn print_cmd(text: &str) -> Vec<String> {
    if cfg!(windows) {
        vec!["cmd.exe".into(), "/C".into(), format!("echo {text}")]
    } else {
        vec!["/bin/sh".into(), "-c".into(), format!("echo {text}")]
    }
}

/// A shell input line whose output ("42") differs from the typed text, proving it ran.
fn compute_line() -> &'static str {
    if cfg!(windows) {
        "set /a 6*7\r\n"
    } else {
        "echo $((6*7))\n"
    }
}

async fn create_console(srv: &common::TestServer, space: Uuid, body: serde_json::Value) -> Console {
    let res = srv.post(&format!("/api/spaces/{space}/consoles")).json(&body).send().await.unwrap();
    assert_eq!(res.status(), 201);
    res.json().await.unwrap()
}

async fn connect(srv: &common::TestServer, console: Uuid) -> Ws {
    let url = format!("ws://{}/api/consoles/{console}/ws?token={}", srv.addr, srv.token);
    tokio_tungstenite::connect_async(url).await.expect("ws connects").0
}

/// Reads frames until the collected output contains `needle`; returns the output and any exit frame.
async fn read_until(ws: &mut Ws, needle: &str, want_exit: bool) -> (String, Option<ServerMsg>) {
    let mut out = Vec::new();
    let mut exit = None;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let done = String::from_utf8_lossy(&out).contains(needle) && (!want_exit || exit.is_some());
        if done {
            return (String::from_utf8_lossy(&out).into_owned(), exit);
        }
        let frame = tokio::time::timeout_at(deadline, ws.next())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for {needle:?}; got {:?}", String::from_utf8_lossy(&out)));
        match frame {
            Some(Ok(Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(Message::Text(t))) => match serde_json::from_str(&t).unwrap() {
                ServerMsg::Replayed => {}
                msg => exit = Some(msg),
            },
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}; got {:?}", String::from_utf8_lossy(&out)),
        }
    }
}

#[tokio::test]
async fn create_console_lists_it_under_its_space_with_default_title() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;

    let c = create_console(&srv, space.id, json!({})).await;
    assert_eq!(c.space_id, space.id);
    assert_eq!(c.title, "consola 1");
    let named = create_console(&srv, space.id, json!({ "title": "agent" })).await;
    assert_eq!(named.title, "agent");

    let listed = &srv.spaces().await[0].consoles;
    assert_eq!(listed.iter().map(|c| c.id).collect::<Vec<_>>(), vec![c.id, named.id]);
}

#[tokio::test]
async fn invalid_console_requests_are_rejected_and_nothing_is_created() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;

    let res = srv
        .post(&format!("/api/spaces/{}/consoles", Uuid::new_v4()))
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "espacio no encontrado");

    let res = srv
        .post(&format!("/api/spaces/{}/consoles", space.id))
        .json(&json!({ "command": [] }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 400);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "el comando no puede estar vacío");

    assert!(srv.spaces().await[0].consoles.is_empty());
}

#[tokio::test]
async fn websocket_streams_output_and_accepts_input() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;

    let mut ws = connect(&srv, c.id).await;
    let input = json!({ "type": "input", "data": compute_line() }).to_string();
    ws.send(Message::Text(input.into())).await.unwrap();
    let resize = json!({ "type": "resize", "cols": 100, "rows": 30 }).to_string();
    ws.send(Message::Text(resize.into())).await.unwrap();
    read_until(&mut ws, "42", false).await;
}

#[tokio::test]
async fn reattaching_replays_scrollback_and_reports_exit() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": print_cmd("hydro-marker") })).await;

    // Nobody is attached while the process runs and exits.
    let mut first = connect(&srv, c.id).await;
    let (_, exit) = read_until(&mut first, "hydro-marker", true).await;
    assert_eq!(exit, Some(ServerMsg::Exit { code: Some(0) }));
    drop(first);

    let mut again = connect(&srv, c.id).await;
    let (out, exit) = read_until(&mut again, "hydro-marker", true).await;
    assert!(out.contains("hydro-marker"));
    assert_eq!(exit, Some(ServerMsg::Exit { code: Some(0) }));
    assert!(srv.spaces().await[0].consoles[0].exited);
}

#[tokio::test]
async fn two_clients_see_the_same_output() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;

    let mut a = connect(&srv, c.id).await;
    let mut b = connect(&srv, c.id).await;
    let input = json!({ "type": "input", "data": compute_line() }).to_string();
    a.send(Message::Text(input.into())).await.unwrap();
    read_until(&mut a, "42", false).await;
    read_until(&mut b, "42", false).await;
}

#[tokio::test]
async fn delete_console_removes_it() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;

    let res = srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);
    assert!(srv.spaces().await[0].consoles.is_empty());

    let res = srv.delete(&format!("/api/consoles/{}", c.id)).send().await.unwrap();
    assert_eq!(res.status(), 404);
    assert_eq!(res.json::<ApiError>().await.unwrap().error, "consola no encontrada");
    let res = srv.get(&format!("/api/consoles/{}/ws", c.id)).send().await.unwrap();
    assert_eq!(res.status(), 404);
}

#[tokio::test]
async fn deleting_a_space_closes_its_consoles() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let other = srv.create_space("other", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;
    let kept = create_console(&srv, other.id, json!({})).await;

    let mut ws = connect(&srv, c.id).await;
    let res = srv.delete(&format!("/api/spaces/{}", space.id)).send().await.unwrap();
    assert_eq!(res.status(), 204);

    // The killed process reports its exit to attached clients.
    let (_, exit) = read_until(&mut ws, "", true).await;
    assert!(matches!(exit, Some(ServerMsg::Exit { .. })));
    let spaces = srv.spaces().await;
    assert_eq!(spaces.len(), 1);
    assert_eq!(spaces[0].consoles.iter().map(|c| c.id).collect::<Vec<_>>(), vec![kept.id]);
}

#[tokio::test]
async fn websocket_requires_token() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;

    let url = format!("ws://{}/api/consoles/{}/ws", srv.addr, c.id);
    let err = tokio_tungstenite::connect_async(url).await.expect_err("must be rejected");
    match err {
        tokio_tungstenite::tungstenite::Error::Http(res) => assert_eq!(res.status(), 401),
        other => panic!("unexpected error: {other:?}"),
    }
}

/// TUIs ask for mouse input with ESC[?1000h; the ConPTY built into Windows drops it, so taps never reach them.
/// With the vendored ConPTY (`npm run conpty`) the request must arrive at the client.
#[cfg(windows)]
#[tokio::test]
async fn mouse_mode_requests_reach_the_client() {
    let vendored = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/conpty/x64/conpty.dll");
    if !vendored.is_file() {
        // CI sets HYDRO_REQUIRE_CONPTY=1 so a missing vendor dir fails instead of passing silently.
        assert!(std::env::var_os("HYDRO_REQUIRE_CONPTY").is_none(), "vendor/conpty missing; run `npm run conpty`");
        eprintln!("skipping: run `npm run conpty` to test with the sideloaded ConPTY");
        return;
    }
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let script = "[Console]::Write([char]27 + '[?1000h' + [char]27 + '[?1006h'); Write-Output mouse-on; Start-Sleep 2";
    let c = create_console(
        &srv,
        space.id,
        json!({ "command": ["powershell.exe", "-NoProfile", "-Command", script] }),
    )
    .await;
    let mut ws = connect(&srv, c.id).await;
    let (out, _) = read_until(&mut ws, "mouse-on", false).await;
    assert!(out.contains("\x1b[?1000h"), "mouse mode was swallowed: {out:?}");
    assert!(out.contains("\x1b[?1006h"), "SGR mouse mode was swallowed: {out:?}");
}

/// The sideloaded ConPTY asks for device attributes (ESC[c) at startup. Unanswered, a client attaching later answers
/// while replaying the scrollback and the reply reaches the shell as typed text ("[?1;2c" at the prompt).
#[cfg(windows)]
#[tokio::test]
async fn startup_terminal_queries_are_answered_before_any_client_attaches() {
    let vendored = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../vendor/conpty/x64/conpty.dll");
    if !vendored.is_file() {
        assert!(std::env::var_os("HYDRO_REQUIRE_CONPTY").is_none(), "vendor/conpty missing; run `npm run conpty`");
        eprintln!("skipping: run `npm run conpty` to test with the sideloaded ConPTY");
        return;
    }
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({})).await;
    // Nobody attached while the shell starts.
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
    let mut ws = connect(&srv, c.id).await;
    let input = json!({ "type": "input", "data": "echo marker-%CD:~0,1%\r\n" }).to_string();
    ws.send(Message::Text(input.into())).await.unwrap();
    let (out, _) = read_until(&mut ws, "marker-", false).await;
    assert!(!out.contains("\x1b[c"), "the startup query is left for a client to answer: {out:?}");
    assert!(!out.contains("[?1;2c") && !out.contains("[?61"), "a query reply reached the shell: {out:?}");
}

/// Stops a background hydrod even when an assertion fails midway.
#[cfg(windows)]
struct StopOnDrop(std::path::PathBuf, std::path::PathBuf);

#[cfg(windows)]
impl Drop for StopOnDrop {
    fn drop(&mut self) {
        let _ = std::process::Command::new(env!("CARGO_BIN_EXE_hydrod"))
            .args(["stop", "--state-dir", &self.0.to_string_lossy()])
            .env("HYDRO_HOOKS_HOME", &self.1)
            .output();
    }
}

/// Consoles rebuild their environment from the registry, where TEMP is usually `%USERPROFILE%\AppData\Local\Temp`,
/// expanded with hydrod's own environment. A hydrod started without USERPROFILE (a stripped launcher) gave every
/// console a literal `%USERPROFILE%` TEMP, and tools wrote their caches into a folder of that name in the project.
#[cfg(windows)]
#[tokio::test]
async fn consoles_get_expanded_profile_paths_when_hydrod_starts_without_userprofile() {
    let (_d, dir) = common::tempdir();
    let (state, home) = (dir.join("state"), dir.join("home"));
    std::fs::create_dir_all(&home).unwrap();
    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port().to_string();
    let _guard = StopOnDrop(state.clone(), home.clone());
    let o = std::process::Command::new(env!("CARGO_BIN_EXE_hydrod"))
        .args(["start", "--port", &port, "--state-dir", &state.to_string_lossy()])
        .env("HYDRO_HOOKS_HOME", &home)
        .env_remove("USERPROFILE")
        .env_remove("HOMEDRIVE")
        .env_remove("HOMEPATH")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(0), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    let token = std::fs::read_to_string(state.join("token")).unwrap().trim().to_string();
    let api = |path: &str| format!("http://127.0.0.1:{port}{path}");
    let client = reqwest::Client::new();
    let res = client
        .post(api("/api/spaces"))
        .bearer_auth(&token)
        .json(&json!({ "name": "s", "cwd": dir.to_string_lossy() }))
        .send()
        .await
        .unwrap();
    assert_eq!(res.status(), 201);
    let space: hydro_proto::Space = res.json().await.unwrap();
    let script = "Write-Output ('TEMP=' + $env:TEMP); Write-Output ('TMP=' + $env:TMP); \
                  Write-Output ('USERPROFILE=' + $env:USERPROFILE); Write-Output 'env-done'";
    let body = json!({ "command": ["powershell.exe", "-NoProfile", "-Command", script], "cols": 500 });
    let res = client.post(api(&format!("/api/spaces/{}/consoles", space.id))).bearer_auth(&token).json(&body).send().await.unwrap();
    assert_eq!(res.status(), 201);
    let c: Console = res.json().await.unwrap();
    let url = format!("ws://127.0.0.1:{port}/api/consoles/{}/ws?token={token}", c.id);
    let mut ws = tokio_tungstenite::connect_async(url).await.expect("ws connects").0;
    let (out, _) = read_until(&mut ws, "env-done", false).await;
    let value = |name: &str| {
        // The first line follows ConPTY's startup escapes.
        let key = format!("{name}=");
        let line = out.lines().find_map(|l| l.find(&key).map(|i| l[i + key.len()..].trim().to_string()));
        line.unwrap_or_else(|| panic!("{name} not printed: {out:?}"))
    };
    for name in ["TEMP", "TMP", "USERPROFILE"] {
        let v = value(name);
        assert!(!v.is_empty() && !v.contains('%'), "{name} is {v:?}");
    }
    let temp = std::path::PathBuf::from(value("TEMP"));
    assert!(temp.is_absolute() && temp.is_dir(), "TEMP is {temp:?}");
}

/// After the scrollback, the daemon says the replay is over, so clients can ignore replies their terminal generates
/// while re-reading old output (a replayed query must not answer into the shell again).
#[tokio::test]
async fn attaching_sends_scrollback_then_a_replayed_marker() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": print_cmd("replay-me") })).await;
    let mut first = connect(&srv, c.id).await;
    read_until(&mut first, "replay-me", true).await;
    drop(first);

    let mut ws = connect(&srv, c.id).await;
    let mut seen = Vec::new();
    while let Some(Ok(frame)) = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.unwrap() {
        match frame {
            Message::Binary(b) => seen.push(if String::from_utf8_lossy(&b).contains("replay-me") { "scrollback" } else { "output" }),
            Message::Text(t) => match serde_json::from_str::<ServerMsg>(&t).unwrap() {
                ServerMsg::Replayed => seen.push("replayed"),
                ServerMsg::Exit { .. } => {
                    seen.push("exit");
                    break;
                }
            },
            _ => {}
        }
    }
    assert_eq!(&seen[..2], ["scrollback", "replayed"], "{seen:?}");
}

/// A shell that stays open to report its terminal size on request.
fn size_shell() -> Vec<String> {
    if cfg!(windows) {
        vec!["powershell.exe".into(), "-NoProfile".into(), "-NoLogo".into()]
    } else {
        vec!["/bin/sh".into()]
    }
}

async fn send(ws: &mut Ws, msg: serde_json::Value) {
    ws.send(Message::Text(msg.to_string().into())).await.unwrap();
}

async fn resize(ws: &mut Ws, cols: u16, rows: u16) {
    send(ws, json!({ "type": "resize", "cols": cols, "rows": rows })).await;
}

/// A resize that says whether the user is on that device (`in_use`), as the web UI sends it.
async fn resize_in_use(ws: &mut Ws, cols: u16, rows: u16, in_use: bool) {
    send(ws, json!({ "type": "resize", "cols": cols, "rows": rows, "in_use": in_use })).await;
}

async fn type_enter(ws: &mut Ws) {
    send(ws, json!({ "type": "input", "data": "\r" })).await;
}

/// Lets the daemon handle what one socket sent before another socket's messages, which it reads independently.
async fn settle() {
    tokio::time::sleep(Duration::from_millis(500)).await;
}

/// The size the program in the console sees, asked through `ws`; `n` tells this answer from earlier ones. Asked by a
/// client that never sent a size, the question does not change it. The typed line never contains `wh<n>:`.
async fn pty_size(ws: &mut Ws, n: u32) -> (u16, u16) {
    let line = if cfg!(windows) {
        format!("Write-Output ('w' + 'h{n}:' + [Console]::WindowWidth + 'x' + [Console]::WindowHeight + ':end')\r")
    } else {
        format!("set -- $(stty size); echo \"w\"\"h{n}:${{2}}x${{1}}:end\"\n")
    };
    send(ws, json!({ "type": "input", "data": line })).await;
    let marker = format!("wh{n}:");
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let text = String::from_utf8_lossy(&out).into_owned();
        if let Some(at) = text.find(&marker).map(|i| i + marker.len()) {
            if let Some(end) = text[at..].find(":end") {
                let (cols, rows) = text[at..at + end].split_once('x').unwrap_or_else(|| panic!("bad size in {text:?}"));
                return (cols.trim().parse().unwrap(), rows.trim().parse().unwrap());
            }
        }
        let frame = tokio::time::timeout_at(deadline, ws.next())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for the size; got {text:?}"));
        match frame {
            Some(Ok(Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}; got {text:?}"),
        }
    }
}

/// The phone in use (it typed last) keeps its size while the desktop, only watching, refits and sends its own.
#[tokio::test]
async fn a_watching_clients_resize_does_not_take_over_the_console_size() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": size_shell() })).await;
    let mut observer = connect(&srv, c.id).await;
    let mut desktop = connect(&srv, c.id).await;
    resize(&mut desktop, 160, 45).await;
    settle().await;
    let mut phone = connect(&srv, c.id).await;
    resize(&mut phone, 40, 20).await;
    type_enter(&mut phone).await;
    settle().await;
    // The desktop refits, without typing.
    resize(&mut desktop, 160, 45).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 1).await, (40, 20));
}

/// Typing makes a client the one in use: its last size is applied before what it typed.
#[tokio::test]
async fn input_from_another_client_applies_its_size() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": size_shell() })).await;
    let mut observer = connect(&srv, c.id).await;
    let mut desktop = connect(&srv, c.id).await;
    resize(&mut desktop, 160, 45).await;
    settle().await;
    let mut phone = connect(&srv, c.id).await;
    resize(&mut phone, 40, 20).await;
    type_enter(&mut phone).await;
    settle().await;
    // The phone, still in use, resizes (its keyboard closes).
    resize(&mut phone, 50, 25).await;
    settle().await;
    type_enter(&mut desktop).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 1).await, (160, 45));
}

/// Opening the console on a device (attaching or reconnecting) makes it the one in use: its first size is applied.
#[tokio::test]
async fn opening_the_console_on_another_device_applies_its_size() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": size_shell() })).await;
    let mut observer = connect(&srv, c.id).await;
    let mut phone = connect(&srv, c.id).await;
    resize(&mut phone, 40, 20).await;
    type_enter(&mut phone).await;
    settle().await;
    let mut desktop = connect(&srv, c.id).await;
    resize(&mut desktop, 160, 45).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 1).await, (160, 45), "the desktop opened it");
    phone.close(None).await.unwrap();
    drop(phone);
    let mut phone = connect(&srv, c.id).await;
    resize(&mut phone, 40, 20).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 2).await, (40, 20), "the phone reconnected");
    resize(&mut desktop, 150, 40).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 3).await, (40, 20), "a refit without typing");
}

/// The phone opens a new console and starts a program while the desktop, which nobody is using, opens the same
/// console on its own a few seconds later (its earlier console was gone): the phone keeps its size (T10).
#[tokio::test]
async fn a_device_that_opens_the_console_while_not_in_use_does_not_take_its_size() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": size_shell() })).await;
    let mut observer = connect(&srv, c.id).await;
    let mut phone = connect(&srv, c.id).await;
    resize_in_use(&mut phone, 40, 20, true).await;
    type_enter(&mut phone).await;
    settle().await;
    let mut desktop = connect(&srv, c.id).await;
    resize_in_use(&mut desktop, 160, 45, false).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 1).await, (40, 20), "the desktop opened it unused");
    // The phone's socket drops and reconnects while the user looks at it.
    phone.close(None).await.unwrap();
    drop(phone);
    settle().await;
    let mut phone = connect(&srv, c.id).await;
    resize_in_use(&mut phone, 40, 20, true).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 2).await, (40, 20), "the phone reconnected in use");
    // The user turns to the desktop: it is in use from its first refit, before typing.
    resize_in_use(&mut desktop, 150, 40, true).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 3).await, (150, 40), "the desktop in use");
}

/// A program that prints its terminal size whenever the terminal is resized, as a full-screen program repaints for its
/// new grid: `size <cols>x<rows>`. It announces `ready` once it is watching. On Unix a shell polls `stty size`; on
/// Windows (ConPTY) PowerShell listens for the console's own resize events. Polling `[Console]` on Windows instead
/// would be gated by the cursor-position query ConPTY sends when it repaints for a new size, which only an attached
/// terminal can answer, so that answer could never come before the replay this test is about.
fn size_on_resize_shell() -> Vec<String> {
    if cfg!(windows) {
        let script = "Add-Type -TypeDefinition 'using System;using System.Runtime.InteropServices;\
                      public class R{[DllImport(\"kernel32.dll\")]public static extern IntPtr GetStdHandle(int n);\
                      [DllImport(\"kernel32.dll\")]public static extern bool ReadConsoleInputW(IntPtr h,byte[] b,uint len,out uint read);}';\
                      $h=[R]::GetStdHandle(-10); [Console]::WriteLine('ready'); $b=New-Object byte[] 20; while($true){\
                      $n=0; [void][R]::ReadConsoleInputW($h,$b,1,[ref]$n);\
                      if($b[0] -eq 4){ $w=[BitConverter]::ToUInt16($b,4); $hh=[BitConverter]::ToUInt16($b,6);\
                      [Console]::WriteLine('size ' + $w + 'x' + $hh) } }";
        vec!["powershell.exe".into(), "-NoProfile".into(), "-NoLogo".into(), "-Command".into(), script.into()]
    } else {
        let poll = "echo ready; last=; while :; do now=$(stty size); if ! test \"$now\" = \"$last\"; then set -- $now; \
                    echo \"size ${2}x${1}\"; last=$now; fi; sleep 0.01; done";
        vec!["/bin/sh".into(), "-c".into(), poll.into()]
    }
}

/// The size a client sends as it attaches reaches the console before its replay, so the scrollback it paints is the one
/// the program drew for the grid it shows, not the frame of the size another client (or the spawn) left (S2). The same
/// guarantee on Windows through ConPTY (S3).
#[tokio::test]
async fn a_clients_first_size_reaches_the_console_before_its_replay() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    // The production grace (100 ms) is the only margin over PowerShell through ConPTY answering a resize under load,
    // which made this test flaky (3/17). A generous grace keeps the ordering it proves -- the client's size reaches the
    // console before its replay -- without depending on how fast a loaded machine runs the program.
    srv.daemon.set_repaint_grace(Duration::from_secs(15));
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": size_on_resize_shell(), "cols": 80, "rows": 24 })).await;
    // The program is watching its terminal size before anyone attaches.
    let mut watcher = connect(&srv, c.id).await;
    read_until(&mut watcher, "ready", false).await;
    // What the web UI and the desktop app send as their socket opens.
    let mut ws = connect(&srv, c.id).await;
    resize_in_use(&mut ws, 160, 45, true).await;
    let mut replay = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let frame = tokio::time::timeout_at(deadline, ws.next())
            .await
            .unwrap_or_else(|_| panic!("timed out waiting for the replay; got {:?}", String::from_utf8_lossy(&replay)))
            .expect("socket open")
            .expect("frame");
        match frame {
            Message::Binary(b) => replay.extend_from_slice(&b),
            Message::Text(t) => {
                assert_eq!(serde_json::from_str::<ServerMsg>(&t).unwrap(), ServerMsg::Replayed);
                break;
            }
            other => panic!("unexpected frame {other:?}"),
        }
    }
    let replay = String::from_utf8_lossy(&replay).into_owned();
    assert!(replay.contains("size 160x45"), "the console answered the client's size before its replay; replay was {replay:?}");
}

/// [`size_on_resize_shell`] that first repaints more than the 512 KiB scrollback keeps, so its start is trimmed off.
/// The repaints are VT sequences, which ConPTY passes through as written (plain lines it would coalesce).
fn filled_size_on_resize_shell() -> Vec<String> {
    let mut cmd = size_on_resize_shell();
    let script = cmd.last_mut().unwrap();
    let fill = if cfg!(windows) {
        "$e=[char]27; $sb=New-Object Text.StringBuilder; for($f=0; $sb.Length -lt 786432; $f++){\
         [void]$sb.Append($e+'[H'+$e+'[2Krepaint '+$f+' '+('#'*($f%50))+[char]13+[char]10) };\
         [Console]::Out.Write($sb.ToString()); "
    } else {
        "i=0; while [ $i -lt 16000 ]; do printf '\\033[H\\033[2Krepaint %s ##################################\\r\\n' $i; \
         i=$((i+1)); done; "
    };
    script.insert_str(0, fill);
    cmd
}

/// Everything the socket brings for `wait`, as text.
async fn read_for(ws: &mut Ws, wait: Duration) -> String {
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + wait;
    while let Ok(Some(Ok(frame))) = tokio::time::timeout_at(deadline, ws.next()).await {
        if let Message::Binary(b) = frame {
            out.extend_from_slice(&b);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The replay a client gets after sending `cols`x`rows` in use as it attaches, as text.
async fn replay_at(srv: &common::TestServer, console: Uuid, cols: u16, rows: u16) -> String {
    let mut ws = connect(srv, console).await;
    resize_in_use(&mut ws, cols, rows, true).await;
    let mut replay = Vec::new();
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(20), ws.next()).await.expect("replayed marker");
        match frame {
            Some(Ok(Message::Binary(b))) => replay.extend_from_slice(&b),
            Some(Ok(Message::Text(t))) if matches!(serde_json::from_str(&t).unwrap(), ServerMsg::Replayed) => break,
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}"),
        }
    }
    String::from_utf8_lossy(&replay).into_owned()
}

/// A TUI repaints only what changed, so once its last full frame is trimmed off the scrollback, a replay is a mosaic of
/// redraws on a blank screen; switching back to a busy Pi console showed line fragments until a resize (console-repaint
/// S1). An attach at the size the console already has makes the program repaint -- one row less, then back -- and its
/// answer goes out with the replay; the console ends at its own size.
#[tokio::test]
async fn attaching_at_the_same_size_repaints_a_console_whose_scrollback_was_trimmed() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    srv.daemon.set_repaint_grace(Duration::from_secs(15));
    let space = srv.create_space("s", &dir).await;
    let command = filled_size_on_resize_shell();
    let c = create_console(&srv, space.id, json!({ "command": command, "cols": 80, "rows": 24 })).await;
    let mut watcher = connect(&srv, c.id).await;
    let (seen, _) = read_until(&mut watcher, "ready", false).await;
    let seen = seen + &read_for(&mut watcher, Duration::from_secs(1)).await;
    let before = seen.matches("size ").count();

    // The replay goes out once the program answered; the rest of its repaint follows it.
    let replay = replay_at(&srv, c.id, 80, 24).await;
    assert!(
        replay.matches("size ").count() > before,
        "the program repainted before the replay went out; replay ends {:?}",
        &replay[replay.len().saturating_sub(300)..]
    );
    // The program saw the console come back to its own size last.
    let live = read_for(&mut watcher, Duration::from_secs(1)).await;
    let last = live.lines().rev().find(|l| l.starts_with("size ")).map(str::trim);
    assert_eq!(last, Some("size 80x24"), "the console ends at its size; live output {live:?}");
}

/// A console that never lost output keeps its whole frame: an attach at its own size changes nothing, as before.
#[tokio::test]
async fn attaching_at_the_same_size_leaves_an_untrimmed_console_alone() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    srv.daemon.set_repaint_grace(Duration::from_secs(15));
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": size_on_resize_shell(), "cols": 80, "rows": 24 })).await;
    let mut watcher = connect(&srv, c.id).await;
    read_until(&mut watcher, "ready", false).await;
    read_for(&mut watcher, Duration::from_secs(1)).await;

    let started = std::time::Instant::now();
    replay_at(&srv, c.id, 80, 24).await;
    assert!(started.elapsed() < Duration::from_secs(5), "the replay waited {:?}", started.elapsed());
    let live = read_for(&mut watcher, Duration::from_secs(1)).await;
    assert!(!live.contains("size "), "no size reached the program: {live:?}");
}

/// A client that never sends a size (an older client, a phone) still gets its replay after a short grace, and asking
/// for no size keeps the console's own.
#[tokio::test]
async fn a_client_that_sends_no_size_still_gets_its_replay() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": size_shell() })).await;
    let mut ws = connect(&srv, c.id).await;
    let started = std::time::Instant::now();
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .expect("the replay comes to a client that sends no size")
            .expect("socket open")
            .expect("frame");
        match frame {
            Message::Binary(_) => {}
            Message::Text(t) => {
                assert_eq!(serde_json::from_str::<ServerMsg>(&t).unwrap(), ServerMsg::Replayed);
                break;
            }
            other => panic!("unexpected frame {other:?}"),
        }
    }
    assert!(started.elapsed() < Duration::from_secs(1), "the replay waited {:?}", started.elapsed());
    assert_eq!(pty_size(&mut ws, 1).await, (80, 24), "a client that sent no size left the console's own");
}

/// A hidden or collapsed terminal (a minimized window, a layer with no size) sends sizes such as 2x1: they are never
/// kept, applied, nor make a client the one in use.
#[tokio::test]
async fn degenerate_sizes_are_ignored() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": size_shell() })).await;
    let mut observer = connect(&srv, c.id).await;
    let mut phone = connect(&srv, c.id).await;
    resize(&mut phone, 40, 20).await;
    type_enter(&mut phone).await;
    settle().await;
    let mut desktop = connect(&srv, c.id).await;
    resize(&mut desktop, 2, 1).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 1).await, (40, 20), "a collapsed desktop opening it");
    for (cols, rows) in [(0, 0), (9, 20), (40, 2)] {
        resize_in_use(&mut phone, cols, rows, true).await;
    }
    settle().await;
    assert_eq!(pty_size(&mut observer, 2).await, (40, 20), "the client in use collapsing");
    resize(&mut phone, 10, 3).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 3).await, (10, 3), "the smallest usable size");
}

/// When the client in use leaves, the most recent remaining one's size is applied.
#[tokio::test]
async fn closing_the_client_in_use_applies_the_most_recent_remaining_size() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": size_shell() })).await;
    let mut observer = connect(&srv, c.id).await;
    let mut phone = connect(&srv, c.id).await;
    resize(&mut phone, 40, 20).await;
    type_enter(&mut phone).await;
    settle().await;
    let mut desktop = connect(&srv, c.id).await;
    resize(&mut desktop, 160, 45).await;
    type_enter(&mut desktop).await;
    settle().await;
    resize(&mut phone, 50, 25).await;
    settle().await;
    resize(&mut desktop, 120, 40).await;
    settle().await;
    desktop.close(None).await.unwrap();
    drop(desktop);
    settle().await;
    assert_eq!(pty_size(&mut observer, 1).await, (50, 25));
}

/// One client in use, or several before anyone typed: the last size sent is the console's, as always.
#[tokio::test]
async fn the_last_resize_wins_while_one_client_is_in_use() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir).await;
    let space = srv.create_space("s", &dir).await;
    let c = create_console(&srv, space.id, json!({ "command": size_shell() })).await;
    let mut observer = connect(&srv, c.id).await;
    let mut only = connect(&srv, c.id).await;
    resize(&mut only, 40, 20).await;
    settle().await;
    let mut other = connect(&srv, c.id).await;
    resize(&mut other, 70, 22).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 1).await, (70, 22), "nobody typed yet: the last resize");
    drop(other);
    settle().await;
    type_enter(&mut only).await;
    resize(&mut only, 100, 30).await;
    settle().await;
    assert_eq!(pty_size(&mut observer, 2).await, (100, 30));
    resize(&mut only, 90, 28).await;
    settle().await;
    assert_eq!(pty_size(&mut only, 3).await, (90, 28), "the client in use asking keeps its own size");
}

/// A full-screen TUI controlled by the lines typed into it: `on` sets the alternate screen, mouse tracking, SGR mouse
/// and bracketed paste (as gentle-shell does once at start), `off` turns mouse tracking off, `ris` resets the terminal,
/// `fill` repaints more than the 512 KiB scrollback, and `cut` turns mouse tracking off in a sequence that the
/// scrollback's trim cuts in two (ConPTY passes the output through as written). Each command ends with a
/// `done-<command>-<n>` line.
const FAKE_TUI_JS: &str = r##"
const E = "\x1b[";
const SETS = { on: E + "?1049h" + E + "?1000h" + E + "?1006h" + E + "?2004h", off: E + "?1000l", ris: "\x1bc", fill: "", cut: "" };
let n = 0;
process.stdin.setEncoding("utf8");
let buf = "";
process.stdin.on("data", (d) => {
  buf += d;
  let i;
  while ((i = buf.search(/[\r\n]/)) >= 0) {
    const cmd = buf.slice(0, i).trim();
    buf = buf.slice(i + 1);
    if (!(cmd in SETS)) continue;
    n += 1;
    let out = SETS[cmd];
    if (cmd === "fill") {
      for (let f = 0; out.length < 768 * 1024; f++) {
        out += E + "H" + E + "2K" + "repaint " + n + " frame " + f + " " + "#".repeat(f % 50) + "\r\n";
      }
    }
    const done = "done-" + cmd + "-" + n + "\r\n";
    if (cmd === "cut") {
      // The last 512 KiB start 4 bytes into the sequence.
      let filler = "cut-filler";
      while (filler.length < 512 * 1024 - 4 - done.length) filler += filler.length % 100 ? "." : "\r\n";
      out = E + "?1000l" + filler.slice(0, 512 * 1024 - 4 - done.length);
    }
    process.stdout.write(out + done);
  }
});
process.stdout.write("tui-ready\r\n");
setInterval(() => {}, 1000);
"##;

/// Whether private mode `mode` ends up set after `bytes` (DECSET `CSI ? Pn h` / DECRST `CSI ? Pn l`; RIS clears all).
fn mode_set(bytes: &[u8], mode: u16) -> bool {
    let mut set = false;
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == 0x1b && bytes[i + 1] == b'c' {
            set = false;
        } else if bytes[i] == 0x1b && bytes[i + 1] == b'[' && bytes.get(i + 2) == Some(&b'?') {
            let start = i + 3;
            let end = (start..bytes.len()).find(|&j| !(bytes[j].is_ascii_digit() || bytes[j] == b';')).unwrap_or(bytes.len());
            let params = String::from_utf8_lossy(&bytes[start..end]);
            match bytes.get(end) {
                Some(b'h') if params.split(';').any(|p| p == mode.to_string()) => set = true,
                Some(b'l') if params.split(';').any(|p| p == mode.to_string()) => set = false,
                _ => {}
            }
        }
        i += 1;
    }
    set
}

/// Attaches a new client and returns what it is sent before the `replayed` marker.
async fn replay(srv: &common::TestServer, console: Uuid) -> Vec<u8> {
    let mut ws = connect(srv, console).await;
    let mut out = Vec::new();
    loop {
        let frame = tokio::time::timeout(Duration::from_secs(15), ws.next()).await.expect("replayed marker");
        match frame {
            Some(Ok(Message::Binary(b))) => out.extend_from_slice(&b),
            Some(Ok(Message::Text(t))) if matches!(serde_json::from_str(&t).unwrap(), ServerMsg::Replayed) => return out,
            Some(Ok(_)) => {}
            other => panic!("socket ended early: {other:?}"),
        }
    }
}

/// gentle-shell sets its modes once at start; after more than 512 KiB of repaints they were trimmed off the
/// scrollback, so a console switch or an app reopen replayed into a normal-buffer terminal without mouse tracking:
/// taps became selection clicks and swipes no longer reached the TUI (phase 14 L4). A new attach gets the modes that
/// were trimmed off before the scrollback, and later mode changes, kept or trimmed, still win.
#[tokio::test]
async fn a_new_attach_restores_the_tui_modes_trimmed_off_the_scrollback() {
    let (_d, dir) = common::tempdir();
    let srv = common::start(&dir.join("state")).await;
    let space = srv.create_space("s", &dir).await;
    let script = dir.join("tui.js");
    std::fs::write(&script, FAKE_TUI_JS).unwrap();
    let c = create_console(&srv, space.id, json!({ "command": ["node", script.to_string_lossy()] })).await;
    let mut tui = connect(&srv, c.id).await;
    read_until(&mut tui, "tui-ready", false).await;
    let mut n = 0;
    let mut run = async |tui: &mut Ws, cmd: &str| {
        n += 1;
        send(tui, json!({ "type": "input", "data": format!("{cmd}\r") })).await;
        read_until(tui, &format!("done-{cmd}-{n}"), false).await;
    };
    let modes = [1049, 1000, 1006, 2004];
    let state = |bytes: &[u8]| modes.map(|m| mode_set(bytes, m));

    run(&mut tui, "on").await;
    run(&mut tui, "fill").await;
    let out = replay(&srv, c.id).await;
    let text = String::from_utf8_lossy(&out);
    assert!(!text.contains("tui-ready"), "the start must be trimmed off: {} bytes", out.len());
    assert!(text.starts_with("\x1b[?1049h"), "the alternate screen comes first: {:?}", &text[..text.len().min(80)]);
    let first_repaint = text.find("repaint").expect("repaints replayed");
    assert_eq!(state(&out[..first_repaint]), [true; 4], "the modes before the scrollback: {:?}", &text[..first_repaint]);
    assert_eq!(state(&out), [true; 4]);

    // Turned off within the kept scrollback, then beyond it.
    run(&mut tui, "off").await;
    assert_eq!(state(&replay(&srv, c.id).await), [true, false, true, true], "?1000l kept in the scrollback");
    run(&mut tui, "fill").await;
    let out = replay(&srv, c.id).await;
    assert_eq!(state(&out), [true, false, true, true], "?1000l trimmed off");
    assert!(!String::from_utf8_lossy(&out).contains("\x1b[?1000h"), "a mode turned off is not restored");

    // Turned off by a sequence the trim cuts in two.
    run(&mut tui, "on").await;
    run(&mut tui, "fill").await;
    assert_eq!(state(&replay(&srv, c.id).await), [true; 4]);
    run(&mut tui, "cut").await;
    let out = replay(&srv, c.id).await;
    let text = String::from_utf8_lossy(&out);
    let kept = text.find("cut-filler").expect("the filler is kept");
    // ConPTY asks for focus events itself when it starts.
    let restored = text[..kept].replace("\x1b[?1004h", "");
    assert_eq!(restored, "\x1b[?1049h\x1b[?1006h\x1b[?2004h", "the cut ?1000l is followed and trimmed whole");

    // A reset clears them all, even once trimmed off.
    run(&mut tui, "ris").await;
    run(&mut tui, "fill").await;
    let out = replay(&srv, c.id).await;
    assert_eq!(state(&out), [false; 4], "after RIS: {:?}", &String::from_utf8_lossy(&out)[..80]);
}
