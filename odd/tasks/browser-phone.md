# Browser phone: HTTPS, link pairing, PWA and Web Push

An iPhone (no App Store app) uses Hydro from the browser over Tailscale. The owner checks and turns on HTTPS
(`tailscale serve`) from "Vincular un teléfono o PC", sends a link the phone opens to pair itself, installs Hydro as a
PWA and receives notifications through Web Push.

## Specs

S1. User: "hay telefonos de apple y no voy a hacer de momento el proceso para subir la app a la tienda, que pros y contras hay que se pierde de usar de esta forma?" then "Falra hacer que se puedan ver las notificacioens en navegador, que deberia hacer para permitir eso? o es algo del navegador?" then, on levels 1 and 2: Web Push only (level 2) was recommended and accepted in the scope below.
S2. User (on the "Vincular un teléfono o PC" dialog): "aqui en vincular tocaria que mande un link con token para el login. Primero valida que este el HTTPS si no lo esta debe indicar o dar boton para habilitar esto, luego si esta eso dar el link para abrir en el movil se vincule solo y ya desde el movil hacer pwa"
S3. User decisions:
- Link: "Código de un solo uso (recomendado)" — the option read "Vence en 5 min, se canjea por una clave de dispositivo revocable". Never the owner token.
- Tailscale: "Sí, con botón Habilitar y Apagar" — the option read "Solo cuando el dueño toca el botón; también permite apagarlo". hydrod may run `tailscale serve --bg --https=443 http://127.0.0.1:<port>` and `tailscale serve --https=443 off` on the owner's click only (changes hydro-daemon hard rule 12).
- Scope: "A. Estado HTTPS + botón", "B. Link/QR que vincula solo", "C. PWA", "D. Web Push".
S4. Required with link pairing (parent, L2): behind `tailscale serve` every request reaches hydrod from 127.0.0.1, so pairing lockout and audit lose the phone's address; hydrod must identify requests proxied by tailscale serve and use Tailscale's identity for lockout/audit, without letting another local process forge it.

## Tasks

T1 (S2, S3 A+B, S4) daemon + UI: HTTPS status in the pairing dialog (serve on/off, Serve not enabled on the tailnet with Tailscale's own link, Tailscale missing/stopped), owner-only enable/disable endpoints running `tailscale serve`, a one-time link + QR `https://<name>.ts.net/...` carrying the pairing code that pairs the browser by itself (device key, revocable), proxied-request identity for lockout/audit. Route: worker in `hydro-wt/serve` (wt/serve). Risk: items 2 (auth, pairing, Tailscale config) and 3 (pairing contract). Commit: pending.
T2 (S2 C) UI: PWA — manifest, icons from the existing brand, a minimal service worker that never caches `index.html`, the API or assets beyond what the stale-chunk fix allows, and an install guide on iPhone ("Compartir → Agregar a pantalla de inicio"). Route: worker in `hydro-wt/pwa` (wt/pwa). Commit: pending.
T3 (S1, S3 D) daemon: Web Push sender — VAPID P-256 key in the state dir (owner-only file), per-device browser subscriptions (subscribe/unsubscribe endpoints, dropped when the device is revoked or the push service answers 404/410), RFC 8291 aes128gcm + VAPID (RFC 8292) with `ring` (already a dependency), sent on the same notifications and priorities as FCM with the same privacy (title + state only). Route: worker in `hydro-wt/webpush` (wt/webpush). Risk: item 2 (crypto, keys). Commit: pending.
T4 (S1, S3 D) UI: subscribe from the PWA (permission on a user gesture), the service worker shows the push and opens the console on tap, a "Notificaciones en este navegador" switch in Ajustes. After T2 and T3. Commit: pending.
T5 Integrate, independent verify (T1, T3, T4), release on the user's word; the user tests on the iPhone.

## Log

L1. User request and answers: S1-S3.
L2. Facts at start (master 4b880aa..c748704): hydrod already serves the UI to a browser (phone layout below 760 px; `initToken` reads `?token=`); FCM push is native Android only; the UI never calls the Notification API. `tailscale serve --bg --https=443 http://127.0.0.1:7420` was run by hand on the user's PC after the user enabled Serve on the tailnet: https://desktop-lr7io7a.tailcbf793.ts.net answers 200 with a valid certificate. Behind serve, `auth::client_ip` is 127.0.0.1 for every request (lockout and audit by IP, `auth.rs:56-100`). `ring 0.17` is a direct hydrod dependency (P-256 ECDSA/ECDH, HKDF, AES-GCM). The pairing dialog today shows `http://<name>.ts.net:7420` (`ui/src/lib/pairingNetwork.ts` `tailscaleUrl`) and a 5-minute single-use `HYD-XXXX-XXXX` code. iOS shows Web Push only in a home-screen PWA (iOS 16.4+); notification action buttons on iOS web push are not assumed.
L3. T2 (worker mxgb7er4): manifest, brand PNG icons, `sw.js` with no fetch handler and an empty push/click extension point, install hint on the phone Machines screen, no-op in the Tauri apps; commit `0651ee6`; UI 853/853, first-load 120.540; browser check at 390 px: manifest detected, SW active, no installability errors.
L4. T3 (worker mxgb7il6): `webpush.rs` VAPID P-256 (ring), subscriptions per paired device (owner token 403), allowlist of Apple/FCM/Mozilla/Windows push services, RFC 8291 aes128gcm (Appendix A vector exact), Urgency high waiting/error, normal finished/cancelled; commit `ea7a04f`; 8 unit + 7 integration tests.
L5. T1 (worker mxgb7brq): HTTPS status + owner-only `POST|DELETE /api/network/https` running exactly the two serve commands; link `https://<name>/?pair=HYD-…` pairs the browser; `Tailscale-User-Login` trusted only from loopback while serve publishes this daemon (cache 30 s), per-account lockout plus a shared 50-guess proxied budget; Android `hydro://` QR kept one tap away. Commits `27d95e7`, `ffa5a0b`; first-load 120.916. Finding: no Windows-testable proof a loopback request is tailscaled's own.
L6. T1 independent verify (gentle-ai-verify mxgcs09c on ffa5a0b): S2, S3 A/B, S4 met, no blockers; owner token never locked; shared-budget lock exactly 5 min; malformed headers fall back to 127.0.0.1; hook path ignores the header. Advisories kept open: 30 s cache after serve is turned off outside Hydro; a local process can rotate logins for 60 guesses/5 min (not a regression); `ui/src/lib/pairLink.ts` is used only by its test (App duplicates the logic) — fix at integration; serve status read even with Tailscale stopped; Android pairing over HTTPS breaks if HTTPS is turned off later; real tailscaled header stripping unverified.
