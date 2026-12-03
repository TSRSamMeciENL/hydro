<script lang="ts">
  // "Claude Code necesita una decisión" over the console (tabs.ts `waitingBanner`): the agent's own question on the 12 px
  // second line, the project and console after the violet headline, and "Descartar" as a ghost button (artboard 01).
  import type { AgentInfo } from "./api";
  import type { Banner } from "./tabs";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    b,
    project,
    wide,
    now,
    tip,
    ondiff,
    onreply,
    onpick,
    ondismiss,
  }: {
    b: Banner;
    /** The space the banner's console belongs to, named after the headline. */
    project: string;
    wide: boolean;
    now: number;
    tip: (a: AgentInfo, now: number, id: string) => string;
    ondiff: () => void;
    onreply: () => void;
    onpick: (id: string) => void;
    ondismiss: (id: string) => void;
  } = $props();

  let consoleName = $derived(b.console.name?.trim() || b.console.title);
  /** The daemon's question when it reached us, else where the answer waits. */
  let detail = $derived(b.agent.activity?.text || (b.active ? "Espera tu respuesta en la consola" : "Abre su consola para responderla"));
  const dismiss = () => ondismiss(b.console.id);
</script>

<div class="banner" role="status">
  <AgentIcon kind={b.agent.kind} label={b.agent.label} size={20} />
  <span class="msg" title={tip(b.agent, now, b.console.id)}>
    <span class="q"><b>{b.agent.label} necesita una decisión</b><span class="rest"> · {project} · {consoleName}</span></span>
    <span class="sub">{detail}</span>
  </span>
  <button class="btn ghost sm" onclick={dismiss}>Descartar</button>
  {#if b.active}
    {#if wide}<button class="btn ghost sm" onclick={ondiff}>Ver el diff</button>{/if}
    <button class="btn warn sm reply" onclick={onreply}>Responder</button>
  {:else}
    <button class="btn warn sm reply" onclick={() => onpick(b.console.id)}>Abrir</button>
  {/if}
</div>

<style>
  /* The tonal violet "Te necesita" strip (hydro-floating S5, artboard 01 `.banner`): full width, the container's
     gradient, a --waiting-line at the bottom, a 3 px accent bar inset at the left, the agent's name in violet at 13 px,
     the project and console after it in the normal colour, a 12 px second line and a round Responder; no shadow, it is
     inline. Phone: 52 px. */
  .banner { display: flex; align-items: center; gap: 12px; padding: 10px 14px; border-bottom: 1px solid var(--waiting-line); box-shadow: inset 3px 0 0 var(--waiting); background: linear-gradient(90deg, rgba(201, 182, 255, 0.12), rgba(201, 182, 255, 0.03)); color: var(--on-surface); font: var(--t-body); flex: none; }
  .banner > :global(.agent-ring svg) { width: 18px; height: 18px; }
  .banner .msg { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .banner .q { display: flex; align-items: baseline; min-width: 0; font: 13px/18px var(--font); overflow: hidden; white-space: nowrap; }
  .banner .q b { flex: none; font-weight: 600; color: var(--waiting); }
  .banner .q .rest { min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--on-surface); }
  .banner .sub { font: 12px/16px var(--font); color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .banner .btn.ghost { color: var(--on-waiting-container); padding: 0 8px; }
  .banner .btn.sm { height: 26px; }
  .banner .reply { border-radius: var(--r-full); padding: 0 14px; }
  :global(.phone) .banner { min-height: 52px; padding: 6px 4px 6px 12px; font-size: 13px; }
  :global(.phone) .banner > :global(.agent-ring svg) { width: 24px; height: 24px; }
  :global(.phone) .banner .btn.sm { height: 40px; padding: 0 16px; }
</style>
