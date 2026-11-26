# Release workflow and built-in push credential (delivery 1)

Other users' PCs never push to their phones: their hydrod has no Firebase service account (the installer never ships
one). Ship a restricted credential sealed inside the build, protect the local credential file with DPAPI, and build
the installer and APK in a manually started GitHub Actions workflow. Repo: `Hydro-APP/hydro` (private).

## Specs

S1. User: "tebenos un tema, me reportan que no llegam notificaciones push yo vincule desde la v1 de ahi solo actualice y a mi si me llegan, que puefe ser ?" / "yo compilo las versiones y les paso los apk y exe ... en si cada quien vincula a su pc". A PC installed from a release build pushes agent notifications to its paired phones without anyone running `hydrod push setup`.

S2. User: "como somos un grupo pequeño mejor mwtela en el ejecutable cifrado, dame lpcioens para cifrar o encriptar la contraseña sea en ejecucion o de cualquier forma que sea segura ... porque tamñoco tiene sentido que esta en texto plano en la pc". Decided design:
- At build time, when `HYDRO_FCM_SEALED_DIR` names a directory holding `fcm.sealed` and `fcm.key`, hydrod embeds both. `fcm.key` is 32 random bytes made for that build; `fcm.sealed` is `nonce (12 bytes) || AES-256-GCM ciphertext+tag` of the service-account JSON with AAD `hydro-fcm-v1`. `node scripts/seal-fcm.mjs <service-account.json> <out-dir>` writes them (Node `crypto` only, no npm dependency) after checking the JSON is a `service_account` with `project_id`, `client_email`, `private_key`.
- Without `HYDRO_FCM_SEALED_DIR` the build is exactly as today (no embedded credential). With it set but a file missing or the wrong size, the build fails.
- hydrod decrypts the embedded credential in memory only; it is never written to disk in plain, logged, printed or sent anywhere but Google's token endpoint (as today).

S3. User: "Si autorizo lo de la dependencia de windows sys". The credential file in the state dir is protected with DPAPI (CurrentUser scope, `CryptProtectData` / `CryptUnprotectData` through `windows-sys`):
- `hydrod push setup <file>` validates as today and saves `<state>/fcm-service-account.dpapi`; it never writes `fcm-service-account.json`.
- A legacy plain `<state>/fcm-service-account.json` (the user's PC today) is migrated the first time it is read: write the `.dpapi` file, read it back and compare, then delete the plain file. If any step fails, keep the plain file and keep working from it.
- Other platforms (non-Windows builds) keep the plain file behaviour.

S4. Which credential is used: a local one (`.dpapi`, else legacy plain) wins over the embedded one. `hydrod push status` prints `push: configured (Firebase project <id>)` for a local credential and `push: built in (Firebase project <id>)` for the embedded one, `push: not configured (run \`hydrod push setup <service-account.json>\`)` when there is neither; never the key, the email or tokens. Invalid local file: as today (`push: invalid <path>: <why>`).

S5. User: "mejor cuando pida explicitamente correr ese flujo" and "El repo es privado". `.github/workflows/release.yml` runs only on `workflow_dispatch` (input `version`, optional; default `0.1.<run_number>`):
- `test` (windows-latest): `npm ci`, `npm test -w ui`, `npm run check -w ui`, first-load JS ≤ 121.00 KiB gzip, `cargo test --workspace --no-fail-fast` without `HYDRO_HOOKS_HOME`; the two known load-sensitive tests and the `wsl_hooks` hung-install/hung-list tests may be skipped by name, nothing else.
- `desktop` (windows-latest, needs test): set the version, seal `FCM_SERVICE_ACCOUNT_B64` into a runner temp dir, build hydrod release with `HYDRO_FCM_SEALED_DIR`, copy it as the desktop sidecar, `tauri build` → NSIS installer.
- `android` (ubuntu-latest, needs test): set the version, rebuild `google-services.json` from `GOOGLE_SERVICES_JSON_B64` and the keystore + `keystore.properties` from `ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` in the runner temp dir (`HYDRO_KEYSTORE_PROPERTIES`), `tauri android build --apk --target aarch64`.
- `release` (needs desktop, android): GitHub release `v<version>` with `Hydro_<version>_x64-setup.exe`, `hydro-<version>.apk` and a `SHA256SUMS.txt`. Only this job gets `contents: write`; every other job `contents: read`.
- Secrets never echoed; decoded files only under `$RUNNER_TEMP` and removed at the end of the job; artifacts kept 1 day.

S6. Versions: `node scripts/release-version.mjs <x.y.z>` sets the same version in `apps/desktop/src-tauri/tauri.conf.json`, `apps/mobile/src-tauri/tauri.conf.json`, `apps/desktop/src-tauri/Cargo.toml`, `apps/mobile/src-tauri/Cargo.toml` and the workspace `Cargo.toml`; refuses anything that is not `x.y.z` with numbers. Only used in CI (not committed back).

## Tasks

- T1 (S1–S4) hydrod: sealed built-in credential, DPAPI file, status. Route: worker A. Commit: `a1ef57f`
- T2 (S5, S6) release workflow and version script. Route: worker B. Commit: `08bb209`
- T3 skills/docs, independent verify (Risk items 2, 5), first workflow run by the user. Route: parent + gentle-ai-verify. Commit: docs commit after `08bb209`; first run pending (needs `master`)

## Log

L1. User: "Ok dame propuesta para lo siguiente, vamos a aprovechar el github actions quieri hacer lo del release para que al hacer push a la rama principal y lo de firebase quizas se puedan usar los secret o algo similar dame una propuesta la mejor"
L2. User: "1. El repo es privado, si quieren recibir actualizaciones deben ser aprobados en github 2. mejor cuando pida explicitamente correr ese flujo 3. Actualizaciones opcional, a que me refiero que notifique que hay y el usuario decide si aceptar o no." Updates (request access in the app, approve on GitHub) are delivery 2, not this document.
L3. GitHub set up by the user and checked with `gh api`: org `Hydro-APP`, repo private, base permission none, no private forks, workflow token read-only, Actions budget $0 with stop. Secrets: `ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `GOOGLE_SERVICES_JSON_B64`, `FCM_SERVICE_ACCOUNT_B64` (restricted `hydro-push` account, role `roles/firebasecloudmessaging.admin`, project `hydro-ad7e1`).
L4. User: "Si autorizo lo de la dependencia de windows sys, y ya esta lo del tope de 0".
L5. T1 (worker A): `scripts/seal-fcm.mjs` 5/5; `cargo test -p hydrod --test push` 16/16 (DPAPI setup, legacy migration, built-in credential, local wins); lib 86/86; builds with and without `HYDRO_FCM_SEALED_DIR`; a 31-byte key and missing files fail the build. Two tests adapted: setup now saves `.dpapi`; the invalid-credential status test writes `.dpapi` and checks the `push: invalid <path>:` prefix. `push setup` on Windows also deletes a legacy plain file after the `.dpapi` write. Exit code of `push status` when not configured stays 0 (as before). T2 (worker B): `scripts/release-version.mjs` 6/6; YAML parses; 29/29 run blocks parse; workflow not run (it must be on `master`); actionlint not installed; JDK 17 and newest preinstalled NDK are assumptions. Full suite on the branch: `cargo test --workspace --no-fail-fast` 430 passed, 0 failed; node scripts 11/11. The commit command was blocked by the safety guard ("sensitive path: Secrets"); asked the user how to commit.
L6. Independent verify (`gentle-ai-verify` mwxn8344, scratch copy with the uncommitted tree): S1–S6 met, no blockers; push 16/16, lib 86/86, scripts 11/11; release build with a fake sealed dir says `built in`; fake account strings absent from the binaries; migration kept the plain file byte-identical when the write was blocked. Workflow not run. Advisories fixed by a follow-up worker (mwxo3z13): desktop rust-cache `save-if: false` (the build output holds the sealed key); a step that fails unless `push status` says `push: built in (`; `gh release create --target "$GITHUB_SHA"`; `keystore.properties` written with Properties escaping from env; version check refusing run number ≥ 1000 without an explicit version (Android versionCode); a leftover plain file equal to the `.dpapi` content is removed, a different one kept. Two regression tests from the verifier passed on first run (behaviour existed); the leftover test was RED then GREEN. push 20/20, lib 86/86. Advisories left: decrypted bytes not zeroed; `use_sealed_for_tests` is public hidden dead code in release builds; JDK 17 / newest NDK unverified until the first run.
L7. User: "Te autorizo que lo hagas vos" (commit after the guard blocked it). Committed with messages that describe the change without naming repository secrets. Slice boundary: T1 `a1ef57f` (~950 lines incl. tests), T2 `08bb209` (~570), docs last; past the ~400-line slice because each unit carries its tests.
L8. First release run 45845008652 (at the user's request "Dale haz la release para bajar de github y probar"): the test job failed, 428 passed, 2 failed (`consoles.rs` `a_new_attach_restores_the_tui_modes_trimmed_off_the_scrollback`, `degenerate_sizes_are_ignored`); desktop, android and release skipped, nothing published. Cause: the test job never fetched the sideloaded ConPTY, so the console tests ran on the runner's built-in one (locally `vendor/conpty/x64` exists and the suite is 430/0). Fix: `npm run conpty` before `cargo test`.
