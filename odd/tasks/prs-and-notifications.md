# Merge PRs #1 and #2, notifications that open their console

Merge Jhusep95's PR #2 (console bottom rows cut off on attach) and PR #1 (outside apps focus a console / know which
one is viewed), fix #1's stale "viewed" bug, add a Windows test for #2, and make Windows toasts and Android pushes
open their console, with a "View console" button. PR #3 (themes + web font) is rejected and closed.

## Specs

S1. User: "mergea el 2 y el 1 esta bien dejemoslo pero haz que eso de norificaciones que lleven a la comsola funcione con las notis de windows y las de android tambien y oara el 2 haz el test para windows tambien el de estilos rechaza".

S2. User choices (ask): "Hoy tocar el aviso no abre la consola" (it does not work today: reproduce and fix on Windows and Android; on Windows open the console of the toast that was clicked, not the last one) and "Botón \"Ver consola\" en el aviso" (a button in the Windows toast and the Android notification that opens that console directly).

S3. PR #2 Windows test: the ordering guarantee (a client's first size reaches the console before its replay) is pinned by a test that runs on Windows (ConPTY), not only `#[cfg(unix)]`.

S4. PR #1 stale "viewed" fix (independent review): `App.svelte` reports the viewed console only to the machine on screen (`senders[session]`); switching from machine A to B leaves A's entry stale, so outside apps skip real alerts for it. Fix: when the shown machine changes (or the page hides), every other machine gets `null`; logic in `ui/src/lib/viewed.ts`, tested.

S5. Windows toast (desktop app): clicking a toast opens the console that toast was about (several toasts on screen or in the Action Center each open their own console, also when the click relaunches the app); the toast has a "View console" button doing the same. No new dependency unless unavoidable (then ask).

S6. Android notification: tapping it opens its console on its machine, from a cold start, from the background and in the foreground; it has a "View console" action doing the same. Find why it does not work today before changing anything. No new dependency unless unavoidable (then ask).

## Tasks

- T0 merge #2 and #1 into `integrate/prs-1-2`, resolve conflicts (api.rs routes, App.svelte imports). Route: parent. Commit: `cdd940f`
- T1 (S3, S4) Windows ordering test for #2; stale viewed fix for #1. Route: worker. Commit: —
- T2 (S2, S5) Windows toasts open their own console + View console button. Route: worker. Commit: —
- T3 (S2, S6) Android notification tap + View console action. Route: worker. Commit: —
- T4 full suite, independent verify, merge to master (closes #1 and #2), release. Route: parent. Commit: —

## Log

L1. User: "mergea el 2 y el 1 esta bien dejemoslo pero haz que eso de norificaciones que lleven a la comsola funcione con las notis de windows y las de android tambien y oara el 2 haz el test para windows tambien el de estilos rechaza".
L2. Reviews (gentle-ai-verify): #2 merge (clean, tests pass, main ordering test `#[cfg(unix)]`); #1 merge after changes (same auth as other routes, stale viewed bug, 2 trivial conflicts, no rate limit on focus); #3 changes needed (web font against AGENTS.md rule 6, first-load 120.74/121, contains #2). PR #3 closed with a comment.
L3. Code today: desktop `on_action` opens the LAST toast's console (`LastToast`, a toast click carries no data; Action Center relaunch goes to the single-instance handler); Android push carries `data.console_id/device_id` and `native.ts clickTarget` opens it on `notificationClicked`. The user reports tapping does not open the console.
L4. User choices: tapping does not open the console today; add a "View console" button.
L5. Commits: T2 Windows toasts `009a54b` (each on-screen toast opens its own console, View console button; Action Center relaunch opened only the last toast's console: the plugin gives toasts no `launch` argument); T3 Android `a802a12` (the app reads the tap intent itself over a `hydroPushClick` bridge; View console only on in-app notifications, because FCM draws background notifications without actions); T1 `fee5818` (PR #2's ordering test runs on Windows, fails 3/3 on 400c1a6, passes 22/22 x3; `viewedMessages` sends null to every machine not on screen). ui 472/472, first-load 120.340 KiB.
L6. User decisions (ask): Windows "Que cada uno abra la suya" (each toast from the Action Center opens its own console; approves `windows` as a direct dependency of the desktop app); Android "No, alcanza con tocar el aviso" (no data-only push).
L7. T2b (worker mwycth1y) `53098f0`: toasts are WinRT XML shown through `windows` 0.62 (approved), `launch` and the View console button are `hydro://console/<uuid>` protocol activations; the installed app registers HKCU\Software\Classes\hydro (only when missing or pointing elsewhere), the NSIS uninstaller deletes it (`windows/installer-hooks.nsh`); `plan::console_from_url` accepts only `hydro://console/<uuid>`; `tauri-plugin-notification` removed. RED 7 → GREEN desktop 23 + 2; debug build only (release and NSIS not built); a real toast click not verified.
L8. Full suite on the branch (four known tests skipped): cargo 494/0, desktop 23+2, desktop release build links, mobile capabilities 3, ui 472, check 0/0, scripts 25. Independent verify (mwydb9kz): S1, S2, S4, S5, S6 met in code; S3 unmet: PR #2's Windows ordering test fails 3/17 (its only margin is the production REPAINT_GRACE 100 ms through ConPTY + PowerShell). Protocol parsing, HKCU write, NSIS hook, XML escaping, removed plugin, Android bridge all held. Advisories taken: `installed()` is true for a dev build in a custom target dir (registers the protocol); control characters make LoadXml fail and the toast is dropped silently; Android re-offers the launch intent when the activity is recreated, and the exported activity accepts console extras from other apps. Not taken: a web page can launch the app through `hydro://console/<uuid>` (the browser asks; only that console's view comes forward).
L9. Fix `397cad1` (worker mwyebmre): test-only repaint grace (production 100 ms) for PR #2's Windows test; `installed()` stricter; `xml_text` drops non-XML chars; Android offers the launch tap only on a fresh start and reads console extras only with a notification marker. Re-verify (mwyfb2hx): S3, S5, S6 met; consoles 22/22 x11 (6 under load), and the test fails with grace 0 or the hold removed; desktop 27+2, lib 91, ui 472, Kotlin compiles. Advisory fixed by the parent: `installed()` treated an install path as a build when any folder was named `target`/`*-target`/`*_target` (a user named `target`); now only the exe's own folder decides (`debug`/`release` = build). RED: `a_user_profile_named_like_a_build_dir_is_still_the_installed_app` failed; GREEN: desktop 29 + 2.
L10. Verify of `1977239` (mwyg34f5): S5 met; every dev build runs from debug/release (any CARGO_TARGET_DIR, triples), every NSIS install dir is installed; a user-chosen install folder named debug/release counts as a build (fails safe: toasts as PowerShell, no protocol). Added its separators/prefixes/triples test and skipped protocol registration when current_exe fails (it would register `"" "%1"`). Desktop 30 + 2.
L11. Merged `2ca175d` to master and pushed: GitHub shows #1 and #2 MERGED, #3 CLOSED; local refs/pr/* removed. Release v0.1.6 (run 45937329083): success in ~11 min; target `2ca175d`; `Hydro_0.1.6_x64-setup.exe` (7,389,702 bytes), `hydro-0.1.6.apk` (9,788,819 bytes), `SHA256SUMS.txt`; no token or key in the log. Not tested by the user: real toast clicks (on screen, button, Action Center, app closed), the protocol registration and the NSIS uninstall, Android taps in the three states.
