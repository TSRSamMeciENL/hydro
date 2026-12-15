<script lang="ts">
  import { onMount } from "svelte";
  import { errorMessage } from "./api";
  import Icon from "./Icon.svelte";

  /** A pairing link (`https://<name>.ts.net/?pair=HYD-…`) pairs this browser by itself with the code it carries: it
   *  keeps the device key as its session, like a key typed in, so it appears in the computer's device list and the
   *  owner can revoke it. Loaded only when the address carries such a code. */
  let { code, onsignin }: { code: string; onsignin: (key: string) => void } = $props();
  /** Why it paired nothing and how to get a new link; null while it tries. */
  let error = $state<string | null>(null);

  onMount(async () => {
    let m: typeof import("./pairing");
    try {
      m = await import("./pairing");
    } catch {
      error = "No se pudo cargar la vinculación. Recarga la página.";
      return;
    }
    const normalized = m.normalizeCode(code);
    if (!normalized) {
      error = m.LINK_INVALID;
      return;
    }
    try {
      onsignin(await m.pairFromLink(normalized, location.origin, navigator.userAgent));
    } catch (e) {
      error = errorMessage(e);
    }
  });
</script>

<main class="login">
  <div class="card" role="status" aria-live="polite">
    <h1 class="title-l"><span class="logo"><Icon name="i-hydro" size={18} /></span>Hydro</h1>
    {#if error === null}
      <p>Vinculando este navegador con el ordenador…</p>
    {:else}
      <p>{error}</p>
      <a class="btn tonal" href={location.pathname}>Volver a empezar</a>
    {/if}
  </div>
</main>

<style>
  /* The screen a pairing link shows while it pairs itself: the same card and brand tile as App's sign-in screen. */
  .card { display: grid; gap: 12px; width: min(360px, 100%); padding: 24px; border: var(--hair); border-radius: var(--r-md); background: var(--surface-low); }
  h1 { margin: 0; display: flex; align-items: center; gap: 10px; }
  p { margin: 0; color: var(--on-surface-variant); font: var(--t-body); line-height: 19px; }
  .logo { width: 18px; height: 18px; border-radius: 5px; background: linear-gradient(135deg, var(--primary-container), var(--on-primary)); color: var(--on-primary-container); display: grid; place-items: center; flex: none; }
  .logo :global(svg) { width: 12px; height: 12px; }
</style>
