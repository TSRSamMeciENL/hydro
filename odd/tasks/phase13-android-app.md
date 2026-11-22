# Phase 13 — Android app with Firebase push

A Tauri Android app (APK) that carries Hydro's UI, links several machines by scanning their pairing QR with the
camera, talks to each paired hydrod over Tailscale with its own device key, and receives Firebase (FCM) push
notifications when an agent needs the user or finishes — even with the app closed. hydrod sends the pushes.
Branch `feat/phase13-android-app`, merged into `master` at the end.

## Specs

- S1. Push: "Aviso con texto (recomendado)" — FCM notifications carry a short title and body (e.g. "Pi terminó en
  perseo_hoteles" / the agent's short text), the same events as the desktop notifications (main agent waiting or
  finished, once per task), and arrive with the app closed and without Tailscale on the phone.
- S2. App: "App propia multi-máquina (recomendado)" — the UI ships inside the APK and connects to every linked
  machine over Tailscale with its own key; the home is Machines → Projects → Project (phase 8); linking scans the
  desktop's QR with the native camera; a machine being off does not break the others.
- S3. Signing: "La genero yo (recomendado)" — the parent creates the release keystore with keytool outside the repo
  (user profile), tells the user where it is and to back it up; the password is asked from the user; nothing secret
  goes into git.
- S4. Earlier requirements still apply: "debe ser eficiente, push para mobile, y notificaciones de windows reales que
  diga que hace el agente"; Alerts replaces Processes in the phone bottom nav once notifications exist (phase 8 L10);
  never notify on background subagents or commands.

## Tasks

(after the exploration)

## Log

- L1 (user): "Perfecto ya funciona, ahora si continua con el resto" — phase 12 confirmed working by the user; start
  the APK + Firebase phase.
- L2 (user answers): push "Aviso con texto (recomendado)"; app "App propia multi-máquina (recomendado)"; signing
  "La genero yo (recomendado)".
- L3 (environment): Android SDK %LOCALAPPDATA%\Android\Sdk (platform 37, build-tools 36.0.0, NDK 30.0.16248370),
  JDK 17 (JAVA_HOME), Rust Android targets installed, ANDROID_HOME/NDK_HOME set for the user. No Firebase project yet.
