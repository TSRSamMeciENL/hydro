<script lang="ts">
  // "Notificaciones en este navegador" (odd/tasks/browser-phone.md T4, S1, S3 D): the switch that subscribes the phone's
  // browser to the same notices hydrod pushes to the app. Its own lazy chunk (Settings loads it), because a phone that
  // never opens Ajustes never needs it. Every state says what is going on and, when it cannot be switched on, why: the
  // APIs and the https origin, the iPhone's home-screen rule, the owner token, a denied permission. Inside either Tauri
  // app it renders nothing (they have native notifications).
  import { onMount } from "svelte";
  import Icon from "./Icon.svelte";
  import { api, errorMessage } from "./api";
  import { tauriInvoke } from "./events";
  import { isStandalone, platformOf } from "./pwa";
  import { browserFrom, disable, enable, loadSaved, resync, serverFrom, testCopy, webPushCopy, webPushState, type Browser, type Env, type Server } from "./webPush";

  let { token, owner }: { token: string; owner: boolean } = $props();

  /** Whether the daemon knows a subscription for this page (what this page last sent it): what "on" means. The
   * browser's own subscription is not enough — hydrod may have refused it. */
  let subscribed = $state(loadSaved(localStorage) !== null);

  /** The permission the browser reports. It is not a reactive fact — answering the prompt or changing the site's
   * settings changes it without the page changing — so it is kept here and read again after a tap and on mount. */
  let permission = $state<string>(typeof Notification === "undefined" ? "default" : Notification.permission);

  /** The page's own facts; `pwa.ts` owns what "a phone" and "installed" mean. */
  function facts(): Env {
    const notification = typeof Notification === "undefined" ? null : Notification;
    const sw = typeof navigator !== "undefined" ? navigator.serviceWorker : undefined;
    return {
      app: tauriInvoke(window) !== null,
      secure: window.isSecureContext === true,
      serviceWorker: !!sw,
      pushManager: typeof window.PushManager === "function",
      notification: !!notification,
      permission,
      ios: platformOf(navigator.userAgent, navigator.maxTouchPoints) === "ios",
      standalone: isStandalone(window),
      owner,
      subscribed,
    };
  }

  /** What the browser reports right now, to be kept in `permission` after it may have changed. */
  function permissionNow(): string {
    return typeof Notification === "undefined" ? "default" : Notification.permission;
  }

  // The state is worked out from the page's own facts on every change of them, never kept from mount: App.svelte only
  // learns that this token is the owner's after `GET /devices` answers, and by then the switch must be gone.
  const status = $derived(webPushState(facts()));
  let busy = $state(false);
  let problem = $state<string | null>(null);
  /** What the last test notification came to, in Spanish: the push service's own answer, so a refusal is visible
   * without a log (odd/tasks/browser-phone.md L15, bug 3). */
  let testResult = $state<string | null>(null);
  const copy = $derived(webPushCopy(status));

  /** The browser and the daemon as this page sees them; `null` in a state that cannot subscribe. */
  function sides(): { browser: Browser; server: Server } | null {
    const notification = typeof Notification === "undefined" ? null : Notification;
    if (!notification || !navigator.serviceWorker) return null;
    return { browser: browserFrom(navigator.serviceWorker, notification), server: serverFrom(token, api) };
  }

  onMount(() => {
    // The browser may have answered the prompt (or lost the permission) since this page was opened.
    permission = permissionNow();
    // Only the two live states have a subscription to reconcile: one the browser made or dropped by itself, or a VAPID
    // key hydrod rotated under it. A page that cannot subscribe reconciles nothing.
    if (status !== "on" && status !== "off") return;
    const both = sides();
    if (!both) return;
    resync(both.browser, both.server, localStorage)
      .then(() => {
        subscribed = loadSaved(localStorage) !== null;
      })
      .catch(() => {
        // A daemon that does not answer now leaves the switch as it was; turning it on tries again.
      });
  });

  /** The switch: the permission is asked on this tap, which is the only moment a browser may ask it. */
  async function toggle() {
    const both = sides();
    if (busy || !both) return;
    busy = true;
    problem = null;
    try {
      if (copy.on) await disable(both.browser, both.server, localStorage);
      else await enable(both.browser, both.server, localStorage);
      // The state follows from what is stored and from the permission the browser now reports (`facts()`), which is
      // what `enable` and `disable` just changed.
      subscribed = loadSaved(localStorage) !== null;
    } catch (e) {
      // Whatever the daemon refused is not stored, so the switch goes back to what it knows.
      problem = errorMessage(e);
      subscribed = loadSaved(localStorage) !== null;
    } finally {
      // The tap may have answered the prompt: the permission is read again, so the row says "Permiso denegado"
      // instead of staying "Desactivadas" until Ajustes is reopened.
      permission = permissionNow();
      busy = false;
    }
  }
  /** "Enviar una prueba": asks the daemon to push a test notification to this device's browsers and shows what each
   * push service answered. The daemon limits it to a few a minute. */
  async function sendTest() {
    const both = sides();
    if (busy || !both) return;
    busy = true;
    problem = null;
    testResult = null;
    try {
      testResult = testCopy(await both.server.test());
    } catch (e) {
      problem = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

{#if status !== "app"}
  <div class="sec">Notificaciones</div>
  <div class="pgroup">
    <div class="prow">
      <Icon name="i-bell" size={18} />
      <span class="pl" class:off={status === "denied" || status === "unsupported" || status === "install"}>
        <b>{copy.title}</b>
        <span class="hint">{copy.hint}</span>
        {#if problem}<span class="err" role="alert">{problem}</span>{/if}
        {#if copy.on}
          <button class="test" disabled={busy} onclick={sendTest}>Enviar una prueba</button>
          {#if testResult}<span class="answer" role="status">{testResult}</span>{/if}
        {/if}
      </span>
      {#if copy.toggle}
        <button
          class="switch"
          role="switch"
          aria-checked={copy.on}
          aria-label="Recibir en este navegador los avisos de los agentes"
          disabled={busy || !token}
          onclick={toggle}
        ></button>
      {/if}
    </div>
  </div>
{/if}

<style>
  /* Ajustes' phone card, copied to the token rules (a child's elements never take the parent's scoped styles): a
     label-caps section title over a grouped card whose rows are 48 px high, the icon left and the switch right. */
  .sec { display: flex; align-items: center; height: 28px; margin-top: 10px; padding: 0 4px; font-size: 10.5px; font-weight: 600; letter-spacing: 0.06em; text-transform: uppercase; color: var(--outline); }
  .pgroup { margin-top: 4px; background: var(--surface-container); border-radius: var(--r-md); overflow: hidden; }
  .prow { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 14px; }
  .prow > :global(svg) { flex: none; color: var(--on-surface-variant); }
  .pl { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; font: var(--t-body); }
  .pl b { font-weight: 500; }
  .pl .hint { font: 12px/16px var(--font); color: var(--outline); }
  /* Why it cannot be switched on (or, on an iPhone in a tab, what to install first) reads as a warning. */
  .pl.off .hint { color: var(--waiting); }
  .pl .err { color: var(--error); }
  /* The diagnostic: a small outlined button under the hint, and the push service's own answer under it. */
  .pl .test { align-self: flex-start; margin-top: 6px; padding: 4px 10px; border: 1px solid var(--outline); border-radius: var(--r-sm); background: none; color: var(--on-surface); font: 12px/16px var(--font); cursor: pointer; }
  .pl .test:disabled { opacity: 0.5; cursor: default; }
  .pl .answer { font: 12px/16px var(--font); color: var(--on-surface-variant); }
</style>
