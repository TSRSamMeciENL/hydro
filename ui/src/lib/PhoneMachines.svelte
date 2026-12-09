<script lang="ts">
  // The phone's Machines screen (hydro-floating S1, artboard design/hydro-floating/08 screen 1): the violet
  // "Needs you" card first, then a floating card per machine with its state in words, then "Link a machine".
  // Loaded right after the phone shell paints; its top bar and bottom navigation stay in App.svelte.
  import type { Space } from "./api";
  import { machineAgents, machineState, machineStatus, type AgentRef, type Machine, type MachineState } from "./machines";
  import { machineDetail } from "./devices";
  import { waitingAcross } from "./agents";
  import NeedsYouCard from "./NeedsYouCard.svelte";
  import Icon from "./Icon.svelte";
  import InstallHint from "./InstallHint.svelte";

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
  <InstallHint />
  <NeedsYouCard items={waiting} {now} {onmore} onopen={(w: { machine: Machine | null; ref: AgentRef }) => onopen(w.machine!.id, w.ref.console.id)} />
  <div class="sec"><span>Equipos</span><span class="n">{machines.length}</span></div>
  {#each machines as m (m.id)}
    {@const probe = m.current ? null : probes[m.id]}
    {@const st = m.current ? (reachable ? "online" : "offline") : (probe?.state ?? "checking")}
    {@const look = machineState(st)}
    {@const status = st === "online" ? machineStatus(m.current ? spaces : (probe?.spaces ?? [])) : null}
    <button class="card mach" class:off={st !== "online"} onclick={() => onpick(m.id)}>
      <span class="os"><Icon name="i-monitor" size={20} /></span>
      <span class="tx">
        <b>{m.name}</b>
        <span>{machineDetail(m)}{status ? ` · ${status.text}` : ""}</span>
      </span>
      <span class="state" class:online={st === "online"} class:bad={st === "revoked"}><span class="dot {look.dot}" class:off={look.dot === "off"}></span>{look.text}</span>
    </button>
  {/each}
  <button class="link" onclick={onlink}><Icon name="i-add" size={16} />{machines.length ? "Vincular un equipo" : "Vincula tu primer equipo"}</button>
</div>

<style>
  .pscroll { flex: 1; overflow: auto; padding: 4px 12px 24px; display: flex; flex-direction: column; gap: 8px; }
  /* Section label (artboard 08 `.sec`): uppercase, dim, the count in the mono stack at the right. */
  .sec { display: flex; align-items: center; justify-content: space-between; height: 28px; padding: 0 4px; font-size: 10.5px; font-weight: 600; letter-spacing: 0.06em; text-transform: uppercase; color: var(--outline); }
  .sec .n { font-family: var(--mono); letter-spacing: 0; }
  /* A floating card (artboard 08 `.pcard`): the panel surface, a hairline edge and the card radius. */
  .card { display: flex; align-items: center; gap: 12px; padding: 12px; border-radius: var(--r-md); border: 1px solid var(--panel-line); background: var(--panel-bg); text-align: left; }
  .mach { width: 100%; }
  .mach .os { width: 32px; height: 32px; flex: none; display: grid; place-items: center; border-radius: var(--r-sm); background: var(--surface-high); color: var(--on-surface-variant); }
  .mach .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .mach .tx b { font-size: 14px; line-height: 19px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mach .tx > span { font-size: 12.5px; line-height: 17px; color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mach.off .tx b { color: var(--on-surface-variant); }
  .mach .state { display: inline-flex; align-items: center; gap: 5px; flex: none; font-size: 12px; color: var(--on-surface-variant); }
  .mach .state.online { color: var(--done); }
  .mach .state.bad { color: var(--error); }
  .dot.off { background: var(--outline); }
  /* The link button: a 40 px card-wide target, as the artboard draws it. */
  .link { width: 100%; min-height: 40px; margin-top: 8px; display: flex; align-items: center; justify-content: center; gap: 8px; border-radius: var(--r-sm); border: 1px solid var(--panel-line); background: var(--panel-bg); color: var(--on-surface); font-size: 13px; }
</style>
