<script lang="ts">
  import type { Machine } from "./machines";
  import { machineDetail } from "./devices";
  import type { Space } from "./api";
  import Sheet from "./Sheet.svelte";
  import Icon from "./Icon.svelte";

  /** Phone: a machine's menu (hydro-floating S1: a hairline sheet of 48 px rows) and its Processes, which left the
   * bottom navigation for Alerts. */
  let {
    machine: m,
    token,
    spaces,
    live,
    onclose,
    onsettings,
    ondisconnect,
    onlink,
    onforget,
    onopen,
    onchange,
  }: {
    machine: Machine;
    /** That machine's token or key. */
    token: string;
    spaces: Space[];
    live: boolean;
    onclose: () => void;
    onsettings: () => void;
    ondisconnect: () => void;
    onlink: () => void;
    onforget: () => void;
    onopen: (spaceId: string, consoleId: string) => void;
    onchange: () => void;
  } = $props();
  const loadProcesses = () => import("./Processes.svelte");
  let processes = $state(false);
</script>

{#if processes}
  <!-- Processes has its own heading; the sheet says whose they are. -->
  <Sheet title={m.name} dialog icon="i-cpu" {onclose}>
    {#await loadProcesses() then view}
      <view.default {token} {onopen} {onchange} {spaces} {live} />
    {/await}
  </Sheet>
{:else}
  <Sheet title={m.name} icon="i-monitor" {onclose}>
    <p class="sheet-sub">{machineDetail(m)}{m.version ? ` · Hydro ${m.version}` : ""}</p>
    <button class="opt" onclick={() => (processes = true)}><Icon name="i-cpu" /><span class="tx"><b>Procesos</b><span>Sus consolas, CPU y memoria</span></span></button>
    {#if m.current}
      <button class="opt" onclick={onsettings}><Icon name="i-tune" /><span class="tx"><b>Ajustes</b><span>Conexión en este teléfono</span></span></button>
      <button class="opt danger" onclick={ondisconnect}><Icon name="i-close" /><span class="tx"><b>Desconectar</b><span>Olvida el token de este equipo</span></span></button>
    {:else}
      <button class="opt" onclick={onlink}><Icon name="i-phone" /><span class="tx"><b>Vincular de nuevo</b><span>Con un código nuevo de {m.name}</span></span></button>
      <button class="opt danger" onclick={onforget}><Icon name="i-close" /><span class="tx"><b>Olvidar este equipo</b><span>Borra su clave de este teléfono</span></span></button>
    {/if}
  </Sheet>
{/if}

<style>
  .sheet-sub { margin: 0; padding: 2px 20px 8px; font: 11.5px/16px var(--mono); color: var(--on-surface-variant); overflow-wrap: anywhere; }
  /* Options are 48 px rows split by hairlines (artboard 08 `.prow`, the floating sheet of artboard 07). */
  .opt { width: 100%; display: flex; align-items: center; gap: 14px; min-height: 48px; padding: 6px 20px; border-radius: 0; background: transparent; border-top: 1px solid var(--panel-line); text-align: left; }
  .opt .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .opt .tx b { font-size: 14px; line-height: 19px; font-weight: 500; }
  .opt .tx span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .opt > :global(svg) { flex: none; color: var(--on-surface-variant); }
  .opt.danger, .opt.danger > :global(svg) { color: var(--error); }
</style>
