<script lang="ts">
  // The start notice (odd/tasks/updates.md S6, S7): a newer Hydro release on the PC, or a newer phone app. Lazy, and
  // loaded only once GET /api/updates says there is something to tell; a newer release tells again.
  import { errorMessage } from "./api";
  import { phoneDownload } from "./updates";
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
    notesUrl?: string | null;
    /** The release asset's direct download URL for the APK (S7, T4); null when the release has none. */
    apkUrl?: string | null;
    /** The Android app: the notice is about this phone app, downloaded in the browser from its release asset. */
    phone?: boolean;
    /** Starts the download on the PC; absent on the phone. */
    oninstall?: (() => Promise<void>) | null;
    /** "Not now": hides this version's notice. */
    ondismiss?: () => void;
    onclose: () => void;
  } = $props();

  let busy = $state(false);
  let failure = $state<string | null>(null);
  /** The phone's primary action is the APK itself; without that asset its notes page; the PC's is always the notes. */
  let download = $derived(phone ? phoneDownload({ apk_url: apkUrl ?? undefined, notes_url: notesUrl ?? undefined }) : notesUrl ? { label: "Release notes", url: notesUrl } : null);

  async function install() {
    if (!oninstall) return;
    busy = true;
    failure = null;
    try {
      await oninstall();
      onclose();
    } catch (e) {
      failure = errorMessage(e);
    } finally {
      busy = false;
    }
  }
</script>

<div class="notice" class:phone role="status">
  <span class="tx">
    <b>{phone ? `A new phone app (v${version}) is available` : `Hydro ${version} is available`}</b>
    <span>{phone ? "The download opens in your browser and asks GitHub to sign you in (the repository is private)." : "Install it when you are ready; Hydro keeps working as it is."}</span>
  </span>
  <div class="acts">
    {#if download}
      <!-- The phone's primary action: the APK asset itself (S7, T4). -->
      <a class="btn {phone ? "filled" : "text"} sm" href={download.url} target="_blank" rel="noopener noreferrer">{#if !phone}<Icon name="i-link" size={16} />{/if}{download.label}</a>
    {/if}
    {#if phone}
      <button class="btn tonal sm" onclick={onclose}>Not now</button>
    {:else}
      <button class="btn text sm" onclick={ondismiss}>Not now</button>
      <button class="btn filled sm" disabled={busy} onclick={install}>{busy ? "Starting…" : "Install"}</button>
    {/if}
  </div>
  {#if failure}<span class="failure" role="alert">{failure}</span>{/if}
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
    padding: 12px 14px;
    background: var(--surface-container);
    border: var(--hair);
    border-radius: var(--r-sm);
    box-shadow: var(--pop-shadow);
  }
  /* The phone's bottom navigation is 56 px tall, plus the inset of a gesture bar. */
  .notice.phone { left: 12px; right: 12px; bottom: calc(var(--p-nav) + 12px + env(safe-area-inset-bottom)); width: auto; }
  .tx { display: flex; flex-direction: column; gap: 2px; }
  .tx b { font-weight: 500; }
  .tx span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); }
  .acts { display: flex; align-items: center; justify-content: flex-end; gap: 4px; flex-wrap: wrap; }
  .failure { font-size: 12px; line-height: 16px; color: var(--error); overflow-wrap: anywhere; }
</style>
