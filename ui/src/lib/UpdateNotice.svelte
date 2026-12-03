<script lang="ts">
  // The start notice (odd/tasks/updates.md S6, S7, odd/tasks/hydro-floating.md S12): a newer Hydro release on the PC, or
  // a newer phone app. Lazy, and loaded only once GET /api/updates says there is something to tell; a newer release
  // tells again.
  import { untrack } from "svelte";
  import { api, errorMessage, initToken } from "./api";
  import { appVersion, installText, phoneDownload, POLL_MS, shouldPoll, type UpdateStatus } from "./updates";
  import Icon from "./Icon.svelte";

  let {
    version,
    notesUrl = null,
    apkUrl = null,
    phone = false,
    oninstall = null,
    ondismiss,
    onclose,
  }: {
    /** The newest release's version, without the tag's leading v. */
    version: string;
    /** The release page on GitHub. */
    notesUrl?: string | null;
    /** The release asset's APK URL the daemon reads; the phone never opens it, it opens the release page (S12). */
    apkUrl?: string | null;
    /** The Android app: the notice is about this phone app, downloaded from its release page by the GitHub app. */
    phone?: boolean;
    /** Starts the download on the PC; absent on the phone. */
    oninstall?: (() => Promise<void>) | null;
    /** "Not now": hides this version's notice. */
    ondismiss?: () => void;
    onclose: () => void;
  } = $props();

  let busy = $state(false);
  let failure = $state<string | null>(null);
  /** The PC's status once an install started here: it is where the daemon's `install.state` is read from (S4, S6). */
  let status = $state<UpdateStatus | null>(null);
  /** An install was accepted, so the notice follows it until the state settles. */
  let following = $state(false);
  let install = $derived(phone ? null : installText(status?.install));
  /**
   * The phone's one primary action is the release page on GitHub (S12); the PC's is its notes page. The APK `apkUrl`
   * travels with the status but is never opened: Hydro offers no in-app download.
   */
  let download = $derived(
    phone ? phoneDownload({ apk_url: apkUrl ?? undefined, notes_url: notesUrl ?? undefined }) : notesUrl ? { label: "Notas de la versión", url: notesUrl } : null,
  );
  /** The version this phone app runs (its capability grants Tauri's app module), read once; null in a browser. */
  let own = $state<string | null>(null);

  $effect(() => {
    if (!phone) return;
    untrack(() => appVersion(window).then((v) => (own = v), () => {}));
  });

  /** `GET /api/updates` with the PC's own key (the page stored it as it started): a failed read keeps what is shown. */
  async function refresh() {
    const token = initToken();
    if (!token) return;
    try {
      status = await api<UpdateStatus>(token, "GET", "/updates");
    } catch {}
  }

  // While the daemon downloads, checks or starts the installer, ask again every 3 s; any settled state stops (S6).
  $effect(() => {
    if (!following || !shouldPoll(status)) return;
    const timer = setTimeout(() => untrack(() => refresh()), POLL_MS);
    return () => clearTimeout(timer);
  });

  async function startInstall() {
    if (!oninstall) return;
    busy = true;
    failure = null;
    try {
      await oninstall();
      // 202: the download and the check run on the daemon, so the notice stays and reports them until they end.
      following = true;
      await refresh();
    } catch (e) {
      failure = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="notice" class:phone role="status">
  {#if phone}
    <!-- The phone's update card (hydro-floating S12): what is new, the version it runs, the notes and one way in. -->
    <span class="tx">
      <b>Hydro {version} disponible</b>
      <span>tienes {own ?? "—"}</span>
    </span>
    {#if notesUrl}
      <a class="notes" href={notesUrl} target="_blank" rel="noopener noreferrer">Notas de la versión<Icon name="i-chev" size={16} /></a>
    {/if}
    {#if download}
      <a class="btn filled sm wide" href={download.url} target="_blank" rel="noopener noreferrer">{download.label}</a>
      <span class="hint">Se abre en la app de GitHub; si no está, en el navegador.</span>
    {/if}
    <div class="acts">
      <button class="btn text sm" onclick={onclose}>Ahora no</button>
      <button class="icon-btn sm" aria-label="Descartar" title="Descartar" onclick={onclose}><Icon name="i-close" size={16} /></button>
    </div>
  {:else}
    <span class="tx">
      <b>Hydro {version} ya está disponible</b>
      <span>Instálala cuando quieras; Hydro sigue funcionando tal como está.</span>
    </span>
    <div class="acts">
      {#if download}
        <a class="btn text sm" href={download.url} target="_blank" rel="noopener noreferrer"><Icon name="i-link" size={16} />{download.label}</a>
      {/if}
      <button class="btn text sm" onclick={ondismiss}>Ahora no</button>
      <button class="btn filled sm" disabled={busy || (install !== null && !install.failed)} onclick={startInstall}>{busy ? "Iniciando…" : "Instalar"}</button>
      <button class="icon-btn sm" aria-label="Descartar" title="Descartar" onclick={onclose}><Icon name="i-close" size={16} /></button>
    </div>
    {#if install}
      <span class="prog" class:failed={install.failed} role="status"><b>{install.title}</b><span>{install.detail}</span></span>
    {/if}
    {#if failure}<span class="failure" role="alert">{failure}</span>{/if}
  {/if}
</div>

<style>
  .notice {
    position: fixed;
    right: 16px;
    bottom: 16px;
    z-index: 22;
    display: flex;
    flex-direction: column;
    gap: 8px;
    width: min(340px, calc(100vw - 32px));
    padding: 10px 8px 10px 16px;
    background: var(--surface-highest);
    border-radius: var(--r-sm);
    box-shadow: var(--shadow-pop);
  }
  /* The phone's card: the bottom navigation is 56 px tall, plus the inset of a gesture bar. */
  .notice.phone {
    left: 12px;
    right: 12px;
    bottom: calc(var(--p-nav) + 12px + env(safe-area-inset-bottom));
    width: auto;
    gap: 10px;
    padding: 14px;
    background: var(--surface-high);
    border: 1px solid var(--outline-variant);
    border-radius: var(--r-lg);
  }
  .tx { display: flex; flex-direction: column; gap: 2px; }
  .tx b { font: var(--t-body); font-weight: 600; }
  .tx span { font: var(--t-meta); color: var(--on-surface-variant); }
  .notice.phone .tx b { font-size: 15px; line-height: 20px; }
  .acts { display: flex; align-items: center; justify-content: flex-end; gap: 4px; flex-wrap: wrap; }
  /* The notes row and the one primary button of the phone card, full width like the mockup's. */
  .notes {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 36px;
    padding: 0 10px;
    color: var(--on-surface-variant);
    text-decoration: none;
    border-bottom: var(--hair);
  }
  .notes:hover { color: var(--on-surface); }
  .btn.wide { justify-content: center; height: 40px; }
  .hint { font: var(--t-meta); color: var(--outline); text-align: center; }
  .failure { font: var(--t-meta); color: var(--error); overflow-wrap: anywhere; }
  .prog { display: flex; flex-direction: column; gap: 2px; font: var(--t-meta); color: var(--on-surface-variant); }
  .prog b { font-weight: 500; color: var(--on-surface); }
  .prog.failed b, .prog.failed span { color: var(--error); }
</style>
