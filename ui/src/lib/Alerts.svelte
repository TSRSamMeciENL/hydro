<script lang="ts">
  import { clearAlerts, loadAlerts, type Alert } from "./alerts";
  import type { Machine } from "./machines";
  import AgentIcon from "./AgentIcon.svelte";
  import Icon from "./Icon.svelte";

  /** Phone (artboard design/hydro-compact/03 screen 8): the agents' recent notifications from every machine, newest
   * first, with the daemon's own title (an alert stores no state, so no state chip); a tap opens the console. */
  let {
    alerts,
    machines,
    now,
    onopen,
    oncleared,
  }: {
    /** What arrived this session; null until the first one, then the saved list is read here. */
    alerts: Alert[] | null;
    machines: Machine[];
    now: number;
    onopen: (machine: string, consoleId: string) => void;
    oncleared: () => void;
  } = $props();

  let list = $derived(alerts ?? loadAlerts(localStorage));
  const machineName = (id: string) => machines.find((m) => m.id === id)?.name ?? "Un equipo olvidado";

  function ago(at: number): string {
    const s = (now - at) / 1000;
    if (s < 60) return "ahora mismo";
    if (s < 3600) return `hace ${Math.floor(s / 60)} min`;
    if (s < 86_400) return `hace ${Math.floor(s / 3600)} h`;
    return new Date(at).toLocaleDateString();
  }

  function clear() {
    clearAlerts(localStorage);
    oncleared();
  }
</script>

<div class="alerts">
  <div class="ph label-s">
    <span>ALERTAS{list.length ? ` · ${list.length}` : ""}</span>
    {#if list.length}<button class="btn text sm" onclick={clear}>Borrar</button>{/if}
  </div>
  {#each list as a (`${a.at}:${a.machine}:${a.console_id}`)}
    <button class="nav-item compact" onclick={() => onopen(a.machine, a.console_id)}>
      <AgentIcon kind={a.kind} label={a.title} size={24} />
      <span class="text"><b>{a.title}</b>{#if a.body}<span>{a.body}</span>{/if}<span class="where">{machineName(a.machine)} · {ago(a.at)}</span></span>
      <Icon name="i-chev" size={18} />
    </button>
  {:else}
    <p class="hint"><Icon name="i-bell" size={24} /><span>Cuando un agente te espera o termina, aparece aquí.</span></p>
  {/each}
  {#if list.length}<p class="note">Las alertas viven solo en este teléfono. Al tocar una se abre esa consola en su equipo.</p>{/if}
</div>

<style>
  .alerts { height: 100%; overflow: auto; padding: 0 0 24px; box-sizing: border-box; }
  /* Section label: monospace caps, --outline (5.84:1 on --surface), Clear at its right. */
  .ph { display: flex; align-items: center; justify-content: space-between; min-height: 40px; margin: 0; padding: 0 4px 0 16px; font: var(--t-label); letter-spacing: 0.08em; color: var(--outline); }
  .ph .btn { font-family: var(--font); letter-spacing: 0; }
  /* A full-width row over a 1 px divider (artboard 03). */
  .nav-item { align-items: flex-start; min-height: var(--p-row); gap: 12px; padding: 10px 12px 10px 16px; border-radius: 0; border-bottom: 1px solid var(--surface-container); }
  .nav-item > :global(svg:last-child) { width: 16px; height: 16px; margin-top: 4px; color: var(--outline); }
  .text b { font: var(--t-body); font-weight: 600; }
  .text span { font: var(--t-meta); color: var(--on-surface-variant); white-space: normal; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .text .where { font: 11px/16px var(--mono); color: var(--outline); }
  .nav-item:hover .text .where { color: var(--on-surface-variant); }
  .note { margin: 16px 16px 0; padding: 0; font: var(--t-meta); color: var(--outline); }
  .hint { display: flex; flex-direction: column; align-items: center; gap: 12px; margin: 48px 24px; text-align: center; font-size: 13px; line-height: 19px; color: var(--on-surface-variant); }
</style>
