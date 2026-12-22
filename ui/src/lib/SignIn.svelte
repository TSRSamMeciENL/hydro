<script lang="ts">
  import Icon from "./Icon.svelte";
  import type { PairedEntry } from "./machines";

  /** No token yet: paste the one hydrod printed, or link this browser with a pairing code; loaded only then. */
  let { onsignin }: { onsignin: (token: string) => void } = $props();
  const loadLink = () => import("./LinkMachine.svelte");
  let tokenInput = $state("");
  let linking = $state(false);

  function login(ev: SubmitEvent) {
    ev.preventDefault();
    onsignin(tokenInput.trim());
  }
</script>

{#if linking}
  <div class="link">
    {#await loadLink() then view}
      <!-- The machine serving the UI gives this browser its key, which becomes its token. -->
      <view.default url={location.origin} subtitle="Vincula este navegador a {location.host}" onlinked={(e: PairedEntry) => onsignin(e.key)} oncancel={() => (linking = false)} />
    {/await}
  </div>
{:else}
  <main class="login">
    <form onsubmit={login}>
      <h1 class="title-l"><span class="logo"><Icon name="i-hydro" size={18} /></span>Hydro</h1>
      <p>Abre la URL que imprime <code>hydrod</code>, o pega su token.</p>
      <input type="password" placeholder="token" bind:value={tokenInput} autocomplete="off" />
      <button class="btn filled" type="submit" disabled={!tokenInput.trim()}>Conectar</button>
      <button class="btn text" type="button" onclick={() => (linking = true)}>Vincular con un código</button>
    </form>
  </main>
{/if}

<style>
  .link { display: flex; flex-direction: column; height: calc(100dvh - var(--bar, 0px)); overflow: hidden; background: var(--surface); }
  /* The logo tile follows the accent (odd/tasks/accent-color.md S6): its two dark tones are the primary's own. */
  .logo { width: 32px; height: 32px; border-radius: 10px; background: linear-gradient(135deg, var(--primary-container), var(--on-primary)); color: var(--on-primary-container); display: grid; place-items: center; flex: none; }
</style>
