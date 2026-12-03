<script lang="ts">
  // "Claude Code needs you" over the console (tabs.ts `waitingBanner`): Reply when it is the console on screen, else
  // Open. Loaded on mount, so it is ready by the time an agent waits.
  import type { AgentInfo } from "./api";
  import type { Banner } from "./tabs";
  import { waitingText } from "./agentState";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  let {
    b,
    wide,
    now,
    tip,
    ondiff,
    onreply,
    onpick,
    ondismiss,
  }: {
    b: Banner;
    wide: boolean;
    now: number;
    tip: (a: AgentInfo, now: number, id: string) => string;
    ondiff: () => void;
    onreply: () => void;
    onpick: (id: string) => void;
    ondismiss: (id: string) => void;
  } = $props();
</script>

<div class="banner" role="status">
  <AgentIcon kind={b.agent.kind} label={b.agent.label} size={24} />
  <span class="msg" title={tip(b.agent, now, b.console.id)}><b>{waitingText(b.agent)} necesita una decisión</b><span>{b.active ? "Espera tu respuesta en la consola" : b.console.name?.trim() || b.console.title}</span></span>
  {#if b.active}
    {#if wide}<button class="btn ghost sm" onclick={ondiff}>Ver el diff</button>{/if}
    <button class="btn warn sm reply" onclick={onreply}>Responder</button>
  {:else}
    <button class="btn warn sm reply" onclick={() => onpick(b.console.id)}>Abrir</button>
  {/if}
  <button class="icon-btn sm" title="Descartar" aria-label="Descartar" onclick={() => ondismiss(b.console.id)}><Icon name="i-close" size={16} /></button>
</div>

<style>
  /* The tonal violet "Te necesita" strip (hydro-floating S5, artboard 01 `.banner`): full width, the container's
     gradient, a --waiting-line at the bottom, a 3 px accent bar inset at the left, the agent's name in violet at 13 px,
     a 12 px second line and a round Responder; no shadow, it is inline. Phone: 52 px. */
  .banner { display: flex; align-items: center; gap: 12px; padding: 10px 14px; border-bottom: 1px solid var(--waiting-line); box-shadow: inset 3px 0 0 var(--waiting); background: linear-gradient(90deg, rgba(201, 182, 255, 0.12), rgba(201, 182, 255, 0.03)); color: var(--on-surface); font: var(--t-body); flex: none; }
  .banner > :global(.agent-ring svg) { width: 18px; height: 18px; }
  .banner .msg { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .banner .msg b { font: 600 13px/18px var(--font); color: var(--waiting); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .banner .msg > span { font: 12px/16px var(--font); color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .banner .btn.ghost { color: var(--on-waiting-container); padding: 0 8px; }
  .banner .btn.sm { height: 26px; }
  .banner .reply { border-radius: var(--r-full); padding: 0 14px; }
  .banner .icon-btn { width: 26px; height: 26px; color: var(--outline); }
  .banner .icon-btn :global(svg) { width: 14px; height: 14px; }
  :global(.phone) .banner { min-height: 52px; padding: 6px 4px 6px 12px; font-size: 13px; }
  :global(.phone) .banner > :global(.agent-ring svg) { width: 24px; height: 24px; }
  :global(.phone) .banner .btn.sm { height: 40px; padding: 0 16px; }
  :global(.phone) .banner .icon-btn { width: 40px; height: 40px; border-radius: var(--r-full); }
  :global(.phone) .banner .icon-btn :global(svg) { width: 18px; height: 18px; }
</style>
