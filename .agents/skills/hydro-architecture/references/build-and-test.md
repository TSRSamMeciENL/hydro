# Build and test (Windows dev machine)

Shell: Git Bash on Windows (paths with `/`). Run from the repository root unless a `cd` is shown. Toolchain seen on
this machine: Node 24, npm 11, Rust 1.100 MSVC (`x86_64-pc-windows-msvc`) with the four Android targets installed.
Never print environment variables, `firebase/*`, `keystore.properties`, the keystore password, or a state dir `token`.

## UI (`ui/`, npm workspace)

```sh
npm run build -w ui        # = npm run ui:build; vite build → ui/dist (served by hydrod, bundled by both apps)
npm test -w ui             # node --test "tests/**/*.test.ts"
npm run check -w ui        # svelte-check, must report 0 errors / 0 warnings
```

Do not use `npm run ui:dev` for checks: Vite proxies `/api` to `127.0.0.1:7420`, the user's own hydrod
(`ui/vite.config.ts`). Serve `ui/dist` from a throwaway hydrod instead (below).

### First-load JS budget: 145.20 KiB gzip (121.00 in phase 16 L26, raised 20 % in the SamDev merge of upstream v0.1.10; 121.33 used after merging upstream v0.3.3)

First-load JS = the JS files `ui/dist/index.html` references (entry `<script type="module">` + `<link
rel="modulepreload">`), each gzipped at the default level (6), summed. After `npm run build -w ui`:

```sh
node -e 'const fs=require("fs"),z=require("zlib"),p=require("path");const h=fs.readFileSync("ui/dist/index.html","utf8");let t=0;for(const m of h.matchAll(/(?:src|href)="\/?([^"]+\.js)"/g)){const n=z.gzipSync(fs.readFileSync(p.join("ui/dist",m[1]))).length;t+=n;console.log(m[1],n)}console.log("first-load KiB",(t/1024).toFixed(3))'
```

It gave 120.372 KiB in phase 13 L35, 120.397 KiB after phase 16 slice A (phase 16 L8-L9), 120.401 KiB after slice C
(phase 16 L26), 120.896 KiB after phase 17, **118.679 KiB after phase 18 T4e** (L18; L7, L10, L13, L15-L17
between 117.8 and 118.5) and **120.389 KiB on `feat/agent-state-precision`** (the branch's error state, helpers panel and
approvals took it to 121.034, 0.034 over; the fix moved only code no first screen needs: `consoleTabs.ts`'s names and
order load with the strip that draws them (`loadConsoleTabs` in `App.svelte`), the phone's open-files model moved to
`openFiles.ts` and the preferences API to `prefs.ts`, both imported only by lazy screens). Phase 18 T1 freed 3.17 KiB by
moving the desktop drawer body (`Drawer.svelte`), the review panel's tabs (`ReviewPanel.svelte`), the phone's Machines,
Projects and Project screens (`PhoneMachines`, `PhoneProjects`, `PhoneProject.svelte`) and the waiting banner
(`WaitingBanner.svelte`) into lazy chunks: 120.896 → 117.833 KiB. After the SamDev merge of upstream v0.1.10: 121.07 KiB of a budget raised 20 %
to 145.20. Browser-phone T2 added the PWA registration
(`ui/src/lib/pwa.ts`, its own chunk loaded by `main.ts` after mounting: +0.046 KiB on the entry) and measured
120.540 KiB on its branch; T1 measured 120.916 KiB on its own, where the pairing-link handling in `App.svelte` (four
lines and one small screen) is first-load while the pairing module and its link helpers are a lazy chunk. Integrated
(browser-phone T5, T1-T4 merged) the entry is **120.733 KiB**; the fix after the v0.2.9 Android report measured **120.744**
at the start and **120.791** after it (the entry's `beforeinstallprompt` listener in `main.ts`, +0.047 KiB), on upstream's 121.00 budget. SamDev's budget is 145.20 (raised 20 %); merging
upstream v0.3.3 into SamDev measured **121.333 KiB**. Over budget → move
code to a lazy `import()` whose only consumers are lazy screens (a module split earns nothing when rollup had already
placed that code in the lazy chunk, and a module shared by several lazy chunks adds its own chunk plus its
`__vite__mapDeps` entry, so measure it); raising the budget is the parent's call.

A lazy piece of the first screen keeps its frame (width, background, header) in `App.svelte` so nothing jumps while
it loads, and a piece that shows only after a tap or an event is fetched on mount (`App.svelte` `onMount`). A
first-screen `{#await}` **must** end in `{:catch}`: an offline chunk or a stale `index.html` (hydrod now serves it with
`cache-control: no-cache`, and the entry reloads once on Vite's `vite:preloadError`, `ui/src/lib/preloadReload.ts`)
otherwise left the drawer or a phone screen blank;
`ui/tests/lazyChunks.test.ts` walks every such block in `App.svelte` and `PhoneProject.svelte` and fails without it
(phase 18 L8, blocker B1; the catch renders `chunkFail(e)`, an alert with a Reload button). To see what the entry
holds, build once with `npx vite build --sourcemap --outDir <temp dir>` (from `ui/`) and sum each source's share of
`index-*.js` from its `.map`; the svelte runtime (`disclose-version-*.js`, ~16.8 KiB) and xterm (~80.7 KiB) are the
other two first-load files.

## Daemon (Cargo workspace)

```sh
cargo test --workspace --no-fail-fast       # all daemon + proto tests; keep going after a failure to see them all
cargo test -p hydrod --test hooks          # one integration file (tests/<name>.rs)
cargo test -p hydrod --test processes closing_a_console_kills_children_whose_parent_already_exited
cargo clippy --workspace --all-targets
node --test crates/hydrod/assets/pi-hooks.test.mjs   # Pi/gentle-shell extension; the directory form fails on Node 24
```

- `target/debug/hydrod.exe` locked by a running dev hydrod (the link step cannot replace it) → use an **absolute**
  target dir outside the repo, e.g. `CARGO_TARGET_DIR=C:/hydro-target cargo test --workspace` (L5 of agent-skills.md).
- ConPTY: `npm run conpty` (network download, once) fills `vendor/conpty/x64`; without it console mouse tests pass
  silently unless `HYDRO_REQUIRE_CONPTY=1` (`crates/hydrod/tests/consoles.rs:220-221`).
- Tests never reach Google or the real Tailscale (`tests/common/mod.rs` `NoGoogle`, `NoTailscale`) and use a fake gh.

### Known flaky / load-sensitive tests

| Test | Symptom | What to do |
|---|---|---|
| `tests/processes.rs:166` `closing_a_console_kills_children_whose_parent_already_exited` | fails under load (15 s wait, `processes.rs:30-37`); failed 2/3 on the base too (phase 9 L10) | rerun alone; report as known, not as your regression |
| `tests/hooks.rs:840` `the_hook_command_posts_stdin_to_the_consoles_daemon` | 300 KB stdin hook under full-suite load (phase 12 L7, L11) | harness race fixed in phase 12 L12; if it fails, rerun alone (~3 s) |

Never claim a full-suite pass while another failure exists; name each failing test exactly. Run the workspace with
`--no-fail-fast` (phase 18 T8): cargo stops at the first failing binary by default, which hides the rest of the suite.

## Release hydrod

```sh
npm run conpty                        # once, if vendor/conpty/x64 is missing
npm run build -w ui
cargo build --release -p hydrod       # target/release/hydrod.exe; build.rs copies conpty.dll + OpenConsole.exe beside it
```

## Desktop installer (`apps/desktop`, NSIS)

Needs the release hydrod and `ui/dist` first (`tauri.conf.json` has no `beforeBuildCommand`; it bundles
`../../../ui/dist/` and the vendored ConPTY as resources).

```sh
npm run build -w ui && cargo build --release -p hydrod
cd apps/desktop
npm run sidecar            # target/release/hydrod.exe → src-tauri/binaries/hydrod-x86_64-pc-windows-msvc.exe
npx tauri build            # → src-tauri/target/release/bundle/nsis/Hydro_0.1.0_x64-setup.exe
cargo test --manifest-path src-tauri/Cargo.toml     # desktop crate unit tests + tests/capabilities.rs
```

Do not install or launch the installed app yourself unless the parent asks; it attaches to the user's hydrod
(`%APPDATA%\hydro`, port 7420). Env for a scratch app run: `HYDRO_STATE_DIR`, `HYDRO_PORT`, `HYDRO_NO_AUTOSTART=1`
(`apps/desktop/src-tauri/src/lib.rs:5-6`).

## Android APK (`apps/mobile`)

Prerequisites (set for the user, phase 13 L3; check presence, never print values): `JAVA_HOME` → JDK 17,
`ANDROID_HOME` → `%LOCALAPPDATA%\Android\Sdk`, `NDK_HOME` → an NDK under `<sdk>\ndk\`, Rust target
`aarch64-linux-android`.

```sh
npm run build -w ui                                   # frontendDist is ../../../ui/dist
cd apps/mobile
npm run firebase -- ../../firebase/google-services.json   # validates package ec.perseo.hydro, copies into gen/android/app
npx tauri android build --apk --target aarch64 --debug    # → src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk
npx tauri android build --apk --target aarch64            # release → .../apk/universal/release/app-universal-release.apk
cargo test --manifest-path src-tauri/Cargo.toml           # tests/capabilities.rs (3 tests per phase 13 L7)
```

- Release signing reads `keystore.properties` (`storeFile`, `password`, `keyAlias`) from `HYDRO_KEYSTORE_PROPERTIES`
  or `%USERPROFILE%\.hydro-signing\keystore.properties`; release fails in `checkReleaseInputs` without it or without
  `google-services.json` (`src-tauri/gen/android/app/build.gradle.kts:18-31`, `:123`). Never open or print them.
- Debug builds work without Firebase (push registration fails at runtime).
- hydrod's push side: `hydrod push setup <service-account.json> --state-dir <dir>`; `hydrod push status` never prints
  secrets (`crates/hydrod/src/main.rs:555-583`). Do not run `push setup` against the user's state dir unasked.
- Built-in push credential (release builds): `node scripts/seal-fcm.mjs <service-account.json> <dir>` writes `fcm.key`
  and `fcm.sealed` (AES-256-GCM, AAD `hydro-fcm-v1`); building hydrod with `HYDRO_FCM_SEALED_DIR=<dir>` embeds them
  (`crates/hydrod/build.rs`). Without the variable nothing is embedded. Local builds never need it.

### Release workflow (GitHub Actions)

- `.github/workflows/release.yml`, repo `Hydro-APP/hydro` (private). Runs only when started by hand: Actions → Release →
  Run workflow, or `gh workflow run release.yml [-f version=x.y.z]` (default `0.1.<run number>`).
- Jobs: `test` (Windows; ui tests, check, first-load budget, ConPTY, `cargo test` skipping the four load-sensitive /
  hung-stop tests by name), `desktop` (Windows; NSIS with the sealed credential) and `android` (Ubuntu; signed APK) run
  in parallel; `release` waits for all three (`v<version>` with the installer, the APK and `SHA256SUMS.txt`; the only
  job with `contents: write`). About 29 min sequential before the cache and parallel jobs.
- Caches: `desktop` caches the dependencies of the root workspace and of `apps/desktop/src-tauri`; its step "Drop
  hydrod from the build cache" deletes every `*hydrod*` output, `bundle` and `nsis` before rust-cache saves and fails
  the job if any is left (hydrod there holds the sealed credential). `android` caches `apps/mobile/src-tauri`.
- Repository secrets (names only, values never in logs): `ANDROID_KEYSTORE_B64`, `ANDROID_KEYSTORE_PASSWORD`,
  `ANDROID_KEY_ALIAS`, `GOOGLE_SERVICES_JSON_B64`, `FCM_SERVICE_ACCOUNT_B64` (restricted `hydro-push` account, role
  `roles/firebasecloudmessaging.admin`). Decoded only under `$RUNNER_TEMP`, removed with `if: always()`.
- `node scripts/release-version.mjs <x.y.z>` sets the version in both `tauri.conf.json`, both app `Cargo.toml` and the
  workspace `Cargo.toml`; CI only, never committed.
- A workflow started by hand must be on `master` to run.

### In-app updates: the GitHub App, the access repo and approvals

The user signs in to GitHub from Hydro with the `hydro-updates` App's device flow (no `gh` on the user's PC,
`odd/tasks/updates.md` S2). The App belongs to the `Hydro-APP` org; its client id `Iv23liHcgcRG4LbC0Goe` is public and
lives in the code (`updates::CLIENT_ID`, `crates/hydrod/src/updates.rs:33`). Its permissions are administration write,
contents read, issues write and metadata read, and it is installed on the org with a repository selection (an App
token is needed to read or change that selection).

- `Hydro-APP/hydro` stays private: only accounts the org invited can read its releases.
- `Hydro-APP/access` is **public**: it holds the access requests (one issue per user) and the approval workflow
  `.github/workflows/approve.yml`. The label `aprobado` is the approval.
- The workflow runs on `issues: labeled` and nothing else. When the label is `aprobado` it mints an installation token
  of the App with `actions/create-github-app-token@v3` (the public client id plus the repository secret
  `APP_PRIVATE_KEY`; v3 takes the client id, so `APP_ID` is kept but unused), scope repo `hydro`, adds the issue's
  author to `Hydro-APP/hydro` with permission `pull`, comments that the invitation was sent with the link
  `https://github.com/Hydro-APP/hydro/invitations`, and closes the issue. The author login is validated
  (`^[A-Za-z0-9-]{1,39}$`) and passed through the environment, never interpolated into a script.
- **How an owner approves**: GitHub → `Hydro-APP/access` → the request issue → add the label `aprobado`. Hydro then
  reports `access: "invited"` with the invitation link; after the user accepts it, `GET /repos/Hydro-APP/hydro`
  answers 200 and the status becomes `granted` (releases appear). Rejecting is closing the issue without the label:
  the status goes back to `none`.
- `APP_PRIVATE_KEY` is a repository secret of `Hydro-APP/access`: never print, copy or commit it, and do not run the
  workflow to "try it".

## Icons

```sh
cd apps/desktop && npm run icons     # sources: apps/desktop/icons-src (brand mark 14)
cd apps/mobile && npm run icons      # same script, also Android adaptive + legacy mipmaps
```

The PWA icons in `ui/public/icons` are rendered by the same rasterizer (`tauri icon`, the CLI in `apps/desktop`, no
script of their own): `icon-192.png` and `icon-512.png` from `apps/desktop/icons-src/hydro.svg` as it is, and
`icon-maskable-512.png` and `apple-touch-icon.png` (180) from that SVG with the tile's `rx="112"` removed, so the square
is full-bleed and it is the launcher's or iOS's own mask that rounds it. Render into a temp dir and copy the
`<size>x<size>.png` files under those names; `ui/tests/pwaAssets.test.ts` fails if a name in the manifest is missing or
a PNG's size disagrees with `sizes`.

`ui/public/icons/badge-96.png` is the Android notification badge, not a manifest icon: the brand mark alone, filled
`#fff`, on a transparent 96×96 canvas (RGBA). Re-render it from `apps/desktop/icons-src/android-foreground.svg` with its
path's `fill` set to white through any SVG rasterizer if the mark changes; `pwaAssets.test.ts` decodes it and fails
unless every pixel is white or fully transparent, with the mark inside the middle of the canvas.

### The PWA files hydrod serves (browser-phone T2)

`ui/public/manifest.webmanifest`, `ui/public/sw.js` and `ui/public/icons/` reach `ui/dist` as they are (Vite copies
`public/`), so no build step but `npm run build -w ui` and `ls ui/dist/{manifest.webmanifest,sw.js,icons}`. hydrod
serves them from `ui_dir` through `ServeDir` (`crates/hydrod/src/api.rs`, outside the auth layer): the manifest
arrives as `application/manifest+json` (mime_guess 2.0.5) and `sw.js` as `text/javascript`. Both names are fixed, so
`cache_ui` answers them with `Cache-Control: no-cache` (with `/assets/` immutable and the document `no-cache`) and a new
build's worker is picked up on the next update check (`crates/hydrod/tests/static_ui.rs`
`the_service_worker_and_the_manifest_are_never_cached`). `ui/tests/pwa.test.ts`, `ui/tests/webPush.test.ts` and
`ui/tests/pwaAssets.test.ts` pin the decisions, the subscription logic and the files.

## Throwaway hydrod (never the user's)

The user's daemon is `127.0.0.1:7420` with state in `%APPDATA%\hydro`. A scratch daemon needs all three: its own
`--state-dir`, a free loopback `--port`, and `HYDRO_HOOKS_HOME` (hydrod installs agent hooks into the home it sees on
every start, `crates/hydrod/src/main.rs:331-337`, `hooks/install.rs:57-60`; without the override it rewrites the user's
`~/.claude`, `~/.codex`, `~/.gentle-shell` to point at your binary).

```sh
SCRATCH=$(node -e 'const fs=require("fs"),os=require("os"),p=require("path");console.log(fs.mkdtempSync(p.join(os.tmpdir(),"hydro-")))')
PORT=$(node -e 'const s=require("net").createServer().listen(0,"127.0.0.1",()=>{console.log(s.address().port);s.close()})')
HYDRO_HOOKS_HOME="$SCRATCH/home" target/debug/hydrod --state-dir "$SCRATCH/state" --port "$PORT" --ui-dir ui/dist \
  > "$SCRATCH/hydrod.log" 2>&1 &
# API calls: read the scratch token into the header without echoing it
curl -s -H "Authorization: Bearer $(cat "$SCRATCH/state/token")" "http://127.0.0.1:$PORT/api/spaces"
target/debug/hydrod stop --state-dir "$SCRATCH/state"   # closes its consoles and exits
```

- Build first with `cargo build -p hydrod` (or use the release binary). `hydrod` refuses to start when the state
  dir already has a running daemon (`main.rs:303-305`).
- The log contains `open: http://…/?token=<token>` (`main.rs:342`): never paste it into reports.
- A scratch state dir has no paired devices, so hydrod never runs `tailscale up` (`lib.rs:833-843`).
- `RUST_LOG=hydrod=debug` adds per-console size decisions (phase 13 L35).
- Report the scratch dir path to the parent for removal; do not delete it yourself.

## Browser checks: ego lite

Use ego lite (ego-browser), never headless Edge (phase 9 L3). Open
`http://127.0.0.1:<scratch port>/?token=<scratch token>` (the UI moves the token to localStorage and strips it from the
URL, `ui/src/lib/api.ts:243-252`). Desktop layout ≥ 761 px, phone ≤ 760 px (phase 8 L10); phone checks at 390×844
with touch. Add `&client=desktop` to emulate the desktop app (no in-app toasts, title bar needs Tauri IPC). An
unfocused ego lite window paints about once a second; do not read that as a rendering bug (phase 9 L9). After
`npm run build -w ui`, then a plain reload: hydrod serves `index.html` with `cache-control: no-cache` and the hashed
`/assets/` chunks as `immutable`, so a reload picks up the new build (phase 18 L7, fixed by `fix/stale-ui-chunks`); a
page still holding the old `index.html` reloads itself once when its lazy chunk fails.
