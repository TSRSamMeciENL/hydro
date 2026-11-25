<script lang="ts">
  // A machine's projects on the phone (artboard 03): who waits for you, then a row per project with its branch and
  // lead agent, and the "Project" button. Loaded on demand; its top bar and bottom navigation stay in App.svelte.
  import type { Space } from "./api";
  import type { AgentRef } from "./machines";
  import { leadAgent, projectDetail } from "./mobile";
  import { waitingText } from "./agentState";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    spaces,
    branches,
    agents,
    onpick,
    onreply,
    oncreate,
  }: {
    spaces: Space[];
    branches: Record<string, string | null>;
    agents: AgentRef[];
    onpick: (spaceId: string) => void;
    onreply: (a: AgentRef) => void;
    oncreate: () => void;
  } = $props();

  let waitingAgent = $derived(agents.find((a) => a.agent.state === "waiting"));
</script>

<div class="pscroll">
  {#if waitingAgent}
    <div class="mini">
      <AgentIcon kind={waitingAgent.agent.kind} label={waitingAgent.agent.label} size={24} />
      <span class="tx"><b>{waitingText(waitingAgent.agent)}</b><span>{waitingAgent.space.name} · {waitingAgent.console.title}</span></span>
      <button class="btn filled sm reply" onclick={() => onreply(waitingAgent)}>Reply</button>
    </div>
  {/if}
  <div class="ph label-s">PROJECTS · {spaces.length}</div>
  {#each spaces as s (s.id)}
    {@const lead = leadAgent(s)}
    {@const branch = branches[s.id] ?? null}
    <button class="proj" onclick={() => onpick(s.id)} title={s.cwd}>
      <Icon name={branch ? "f-git" : "f-folder"} size={24} />
      <span class="tx"><b>{s.name}</b><span>{lead?.activity?.text || projectDetail(branch, s.consoles.length)}</span></span>
      {#if lead}<AgentIcon kind={lead.kind} label={lead.label} state={lead.state} />{/if}
      <Icon name="i-chev" size={18} />
    </button>
  {:else}
    <p class="hint">No projects yet. Open a project folder to start.</p>
  {/each}
</div>
<button class="fab" onclick={oncreate}><Icon name="i-add" />Project</button>

<style>
  .pscroll { flex: 1; overflow: auto; padding: 0 16px 96px; }
  .ph { color: var(--on-surface-variant); margin: 14px 4px 8px; }
  .hint { margin: 8px 4px; font-size: 12px; color: var(--on-surface-variant); line-height: 1.4; }
  .proj .tx, .mini .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .proj .tx span, .mini .tx span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .proj { width: 100%; display: flex; align-items: center; gap: 12px; min-height: 64px; padding: 8px 4px; border-radius: 0; border-bottom: 1px solid var(--outline-variant); background: transparent; text-align: left; }
  .proj .tx b { font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mini { display: flex; align-items: center; gap: 10px; padding: 10px 12px; margin: 4px 0 6px; border-radius: var(--r-md); background: linear-gradient(rgba(255, 185, 81, 0.1), rgba(255, 185, 81, 0.1)), var(--surface-high); border: 1px solid rgba(255, 185, 81, 0.35); }
  .mini .tx { font-size: 13px; line-height: 18px; }
  .mini .reply { background: var(--waiting); color: #2a1800; }
  .fab { position: absolute; right: 16px; bottom: 16px; height: 56px; padding: 0 20px; border-radius: 16px; background: var(--primary-container); color: var(--on-primary-container); display: flex; align-items: center; gap: 10px; font-weight: 500; box-shadow: 0 4px 10px rgba(0, 0, 0, 0.35); }
</style>
