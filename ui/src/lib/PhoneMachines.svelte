<script lang="ts">
  // The phone's Machines screen (artboard 03): a card per machine with its state and agents, then "Link a machine".
  // Loaded right after the phone shell paints; its top bar and bottom navigation stay in App.svelte.
  import type { Space } from "./api";
  import { machineAgents, machineDetail, machineIcon, machineState, machineStatus, type Machine, type MachineState } from "./machines";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    machines,
    probes,
    spaces,
    reachable,
    onpick,
    onlink,
  }: {
    machines: Machine[];
    probes: Record<string, { state: MachineState; spaces: Space[] | null }>;
    spaces: Space[];
    reachable: boolean;
    onpick: (id: string) => void;
    onlink: () => void;
  } = $props();
</script>

<div class="pscroll">
  <div class="ph label-s">MACHINES</div>
  {#each machines as m (m.id)}
    {@const probe = m.current ? null : probes[m.id]}
    {@const st = m.current ? (reachable ? "online" : "offline") : (probe?.state ?? "checking")}
    {@const look = machineState(st)}
    {@const mine = m.current ? spaces : (probe?.spaces ?? [])}
    {@const status = st === "online" ? machineStatus(mine) : null}
    {@const crew = machineAgents(mine)}
    <button class="mach" class:off={st !== "online"} onclick={() => onpick(m.id)}>
      <span class="hd">
        <span class="os"><Icon name={machineIcon(m)} /></span>
        <span class="tx"><b>{m.name}</b><span>{machineDetail(m)}</span></span>
        <span class="state" class:online={st === "online"} class:bad={st === "revoked"}><span class="dot {look.dot}"></span>{look.text}</span>
      </span>
      {#if status}
        <span class="ft">
          <span class="stack">{#each crew.slice(0, 6) as a (a.console.id)}<AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} />{/each}</span>
          <span class="grow act">{crew[0]?.agent.activity?.text ?? ""}</span>
          <span class="chip status {status.tone}"><span class="dot {status.tone}"></span>{status.text}</span>
        </span>
      {/if}
    </button>
  {/each}
  <button class="btn tonal linkbtn" onclick={onlink}><Icon name="i-add" size={18} />{machines.length ? "Link a machine" : "Link your first machine"}</button>
</div>

<style>
  .pscroll { flex: 1; overflow: auto; padding: 0 16px 96px; }
  .ph { color: var(--on-surface-variant); margin: 14px 4px 8px; }
  .stack { display: flex; gap: 6px; }
  .grow { flex: 1; }
  .dot.off { background: var(--outline); }
  .linkbtn { width: 100%; margin-top: 4px; }
  .mach { width: 100%; display: flex; flex-direction: column; gap: 10px; margin-bottom: 10px; padding: 14px; border-radius: var(--r-lg); background: var(--surface-high); text-align: left; }
  .mach.off { background: var(--surface-low); opacity: 0.72; }
  .mach .hd, .mach .ft { display: flex; align-items: center; gap: 12px; width: 100%; }
  .mach .act { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--on-surface-variant); }
  .mach .ft { gap: 8px; }
  .mach .os { width: 40px; height: 40px; border-radius: 12px; background: var(--surface-highest); display: grid; place-items: center; color: var(--on-surface); flex: none; }
  .mach .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .mach .tx b { font-weight: 600; }
  .mach .tx span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mach .state { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--on-surface-variant); flex: none; }
  .mach .state.online { color: var(--done); }
  .mach .state.bad { color: var(--error); }
</style>
