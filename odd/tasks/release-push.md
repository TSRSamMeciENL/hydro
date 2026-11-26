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

- T1 (S1–S4) hydrod: sealed built-in credential, DPAPI file, status. Route: worker A. Commit: —
- T2 (S5, S6) release workflow and version script. Route: worker B. Commit: —
- T3 skills/docs, independent verify (Risk items 2, 5), first workflow run by the user. Route: parent + gentle-ai-verify. Commit: —

## Log

L1. User: "Ok dame propuesta para lo siguiente, vamos a aprovechar el github actions quieri hacer lo del release para que al hacer push a la rama principal y lo de firebase quizas se puedan usar los secret o algo similar dame una propuesta la mejor"
L2. User: "1. El repo es privado, si quieren recibir actualizaciones deben ser aprobados en github 2. mejor cuando pida explicitamente correr ese flujo 3. Actualizaciones opcional, a que me refiero que notifique que hay y el usuario decide si aceptar o no." Updates (request access in the app, approve on GitHub) are delivery 2, not this document.
L3. GitHub set up by the user and checked with `gh api`: org `Hydro-APP`, repo private, base permission none, no private forks, workflow token read-only, Actions budget $0 with stop. Secrets: `ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `GOOGLE_SERVICES_JSON_B64`, `FCM_SERVICE_ACCOUNT_B64` (restricted `hydro-push` account, role `roles/firebasecloudmessaging.admin`, project `hydro-ad7e1`).
L4. User: "Si autorizo lo de la dependencia de windows sys, y ya esta lo del tope de 0".
