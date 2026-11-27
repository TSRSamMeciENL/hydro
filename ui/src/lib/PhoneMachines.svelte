<script lang="ts">
  // The phone's Machines screen (artboard design/hydro-compact/03 screen 1): who needs you on any machine first, then a
  // row per machine with its state and agents, then "Link a machine".
  // Loaded right after the phone shell paints; its top bar and bottom navigation stay in App.svelte.
  import type { Space } from "./api";
  import { machineAgents, machineDetail, machineIcon, machineState, machineStatus, type AgentRef, type Machine, type MachineState } from "./machines";
  import { waitingAcross } from "./agents";
  import NeedsYouCard from "./NeedsYouCard.svelte";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    machines,
    probes,
    spaces,
    reachable,
    now,
    onpick,
    onlink,
    onopen,
    onmore,
  }: {
    machines: Machine[];
    probes: Record<string, { state: MachineState; spaces: Space[] | null }>;
    spaces: Space[];
    reachable: boolean;
    onpick: (id: string) => void;
    onlink: () => void;
    now: number;
    /** Opens a console on its machine (App's `reveal`). */
    onopen: (machine: string, consoleId: string) => void;
    onmore: () => void;
  } = $props();

  let waiting = $derived(waitingAcross(machines, spaces, probes, machineAgents));
</script>

<div class="pscroll">
  <NeedsYouCard items={waiting} {now} {onmore} onopen={(w: { machine: Machine | null; ref: AgentRef }) => onopen(w.machine!.id, w.ref.console.id)} />
  <div class="ph label-s"><span>EQUIPOS</span><span class="n">{machines.length}</span></div>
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
  <button class="btn tonal linkbtn" onclick={onlink}><Icon name="i-add" size={18} />{machines.length ? "Vincular un equipo" : "Vincula tu primer equipo"}</button>
</div>

<style>
  .pscroll { flex: 1; overflow: auto; padding: 0 0 96px; }
  /* Section label: monospace caps, --outline (5.84:1 on --surface). */
  .ph { display: flex; align-items: center; justify-content: space-between; height: 32px; margin: 0; padding: 0 16px; font: 600 11px/14px var(--mono); letter-spacing: 0.08em; color: var(--outline); }
  .ph .n { font-weight: 500; letter-spacing: 0; }
  .stack { display: flex; gap: 4px; }
  .stack :global(svg) { width: 18px; height: 18px; }
  .grow { flex: 1; }
  .dot.off { background: var(--outline); }
  .linkbtn { width: calc(100% - 32px); margin: 16px 16px 0; }
  /* A machine row (artboard 03): no card, a 1 px divider; offline shows in its colour and words, not by fading. */
  .mach { width: 100%; display: flex; flex-direction: column; gap: 8px; padding: 10px 12px 10px 16px; border-radius: 0; border-bottom: 1px solid var(--surface-container); background: transparent; text-align: left; }
  .mach.off .tx b { color: var(--on-surface-variant); }
  .mach .hd, .mach .ft { display: flex; align-items: center; gap: 12px; width: 100%; }
  .mach .act { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--outline); }
  .mach .ft { gap: 8px; width: auto; margin-left: 44px; }
  .mach .os { width: 32px; height: 32px; border-radius: var(--r-sm); background: var(--surface-high); display: grid; place-items: center; color: var(--on-surface-variant); flex: none; }
  .mach .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .mach .tx b { font-size: 14px; line-height: 19px; font-weight: 600; }
  .mach .tx span { font: 11.5px/16px var(--mono); color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mach .state { display: inline-flex; align-items: center; gap: 5px; font-size: 12px; color: var(--on-surface-variant); flex: none; }
  .mach .state.online { color: var(--done); }
  .mach .state.bad { color: var(--error); }
</style>
