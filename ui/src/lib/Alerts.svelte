<script lang="ts">
  import { clearAlerts, loadAlerts, type Alert } from "./alerts";
  import type { Machine } from "./machines";
  import AgentIcon from "./AgentIcon.svelte";
  import Icon from "./Icon.svelte";

  /** Phone: the agents' recent notifications from every machine, newest first; a tap opens the console. */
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
  const machineName = (id: string) => machines.find((m) => m.id === id)?.name ?? "A forgotten machine";

  function ago(at: number): string {
    const s = (now - at) / 1000;
    if (s < 60) return "just now";
    if (s < 3600) return `${Math.floor(s / 60)}m ago`;
    if (s < 86_400) return `${Math.floor(s / 3600)}h ago`;
    return new Date(at).toLocaleDateString();
  }

  function clear() {
    clearAlerts(localStorage);
    oncleared();
  }
</script>

<div class="alerts">
  <div class="ph label-s">
    <span>ALERTS{list.length ? ` · ${list.length}` : ""}</span>
    {#if list.length}<button class="btn text sm" onclick={clear}>Clear</button>{/if}
  </div>
  {#each list as a (`${a.at}:${a.machine}:${a.console_id}`)}
    <button class="nav-item compact" onclick={() => onopen(a.machine, a.console_id)}>
      <AgentIcon kind={a.kind} label={a.title} size={24} />
      <span class="text"><b>{a.title}</b><span>{a.body}</span><span>{machineName(a.machine)} · {ago(a.at)}</span></span>
      <Icon name="i-chev" size={18} />
    </button>
  {:else}
    <p class="hint"><Icon name="i-bell" size={24} /><span>When an agent waits for you or finishes, it shows up here.</span></p>
  {/each}
</div>

<style>
  .alerts { height: 100%; overflow: auto; padding: 0 16px 24px; box-sizing: border-box; }
  .ph { display: flex; align-items: center; justify-content: space-between; min-height: 36px; color: var(--on-surface-variant); margin: 8px 4px; }
  .nav-item { padding: 8px 12px 8px 16px; border-radius: var(--r-md); }
  .text span { white-space: normal; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .text span:last-child { font-size: 11px; color: var(--outline); }
  .hint { display: flex; flex-direction: column; align-items: center; gap: 12px; margin: 48px 24px; text-align: center; font-size: 13px; line-height: 19px; color: var(--on-surface-variant); }
</style>
