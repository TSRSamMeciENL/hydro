<script lang="ts">
  import { clearAlerts, loadAlerts, type Alert } from "./alerts";
  import type { Machine } from "./machines";
  import AgentIcon from "./AgentIcon.svelte";
  import Icon from "./Icon.svelte";

  /** Phone (hydro-floating S1, artboard design/hydro-floating/08 screen 6): the agents' recent notifications from every
   * machine, newest first, as floating cards with the daemon's own title (an alert stores no state, so no state chip)
   * and how long ago it arrived; a tap opens the console. */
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
  <div class="sec">
    <span class="ttl">Alertas{list.length ? ` · ${list.length}` : ""}</span>
    {#if list.length}<button class="btn ghost sm" onclick={clear}>Borrar</button>{/if}
  </div>
  {#each list as a (`${a.at}:${a.machine}:${a.console_id}`)}
    <button class="card" onclick={() => onopen(a.machine, a.console_id)}>
      <AgentIcon kind={a.kind} label={a.title} size={24} />
      <span class="tx">
        <b>{a.title}</b>
        {#if a.body}<span class="body">{a.body}</span>{/if}
        <span class="where">{machineName(a.machine)}</span>
      </span>
      <span class="ago">{ago(a.at)}</span>
    </button>
  {:else}
    <p class="hint"><Icon name="i-bell" size={24} /><span>Cuando un agente te espera o termina, el aviso aparece aquí y en el teléfono.</span></p>
  {/each}
  {#if list.length}<p class="foot">Las alertas viven solo en este teléfono. Al tocar una se abre esa consola en su equipo.</p>{/if}
</div>

<style>
  .alerts { height: 100%; overflow: auto; padding: 4px 12px 24px; box-sizing: border-box; display: flex; flex-direction: column; gap: 8px; }
  /* Section label (artboard 08 `.sec`): uppercase, dim, Clear at its right. */
  .sec { display: flex; align-items: center; justify-content: space-between; gap: 6px; min-height: 28px; padding: 0 4px; font-size: 10.5px; font-weight: 600; letter-spacing: 0.06em; text-transform: uppercase; color: var(--outline); }
  .sec .ttl { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sec .btn { flex: none; font-family: var(--font); letter-spacing: 0; text-transform: none; }
  /* A floating card (artboard 08 `.pcard wt`): the agent's icon, the title, its detail and the time at the right. */
  .card { width: 100%; display: flex; align-items: flex-start; gap: 12px; padding: 12px; border-radius: var(--r-md); border: 1px solid var(--panel-line); background: var(--panel-bg); text-align: left; }
  .card .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .tx b { font-size: 14px; line-height: 19px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .body { margin-top: 2px; font-size: 12px; line-height: 17px; color: var(--on-surface-variant); display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .where { margin-top: 2px; font: 11px/16px var(--mono); color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ago { flex: none; font: 11.5px/16px var(--mono); color: var(--outline); white-space: nowrap; }
  .foot { margin: 8px 4px 0; font-size: 12px; line-height: 17px; color: var(--outline); }
  .hint { display: flex; flex-direction: column; align-items: center; gap: 12px; margin: 48px 24px; text-align: center; font-size: 13px; line-height: 19px; color: var(--on-surface-variant); }
</style>
