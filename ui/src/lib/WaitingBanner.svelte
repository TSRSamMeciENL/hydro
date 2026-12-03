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
  <span class="msg" title={tip(b.agent, now, b.console.id)}><b>{waitingText(b.agent)}</b> · {b.active ? "espera tu respuesta" : b.console.name?.trim() || b.console.title}</span>
  {#if b.active}
    {#if wide}<button class="btn text sm" onclick={ondiff}>Ver el diff</button>{/if}
    <button class="btn filled sm reply" onclick={onreply}>Responder</button>
  {:else}
    <button class="btn filled sm reply" onclick={() => onpick(b.console.id)}>Abrir</button>
  {/if}
  <button class="icon-btn sm" title="Descartar" aria-label="Descartar" onclick={() => ondismiss(b.console.id)}><Icon name="i-close" size={16} /></button>
</div>

<style>
  /* The tonal violet "Te necesita" shape (hydro-floating S5): a thin --waiting-line edge, a 3 px accent bar at the left,
     the container tone and a pill Responder; no shadow, it is inline. Phone: 52 px. */
  .banner { display: flex; align-items: center; gap: 8px; min-height: 34px; margin: 6px 6px 0; padding: 4px 4px 4px 12px; border: 1px solid var(--waiting-line); border-left: 3px solid var(--waiting); border-radius: var(--r-sm); background: var(--waiting-container); color: var(--on-waiting-container); font: var(--t-meta); flex: none; }
  .banner > :global(.agent-ring svg) { width: 18px; height: 18px; }
  .banner .msg { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .banner .msg b { font-weight: 600; }
  .banner .btn.text { color: var(--waiting); }
  .banner .btn.sm { height: 26px; border-radius: var(--r-xs); }
  .banner .reply { background: var(--waiting); color: var(--on-waiting); font-weight: 600; border-radius: var(--r-full); padding: 0 14px; }
  .banner .icon-btn { width: 26px; height: 26px; color: var(--on-waiting-container); }
  .banner .icon-btn :global(svg) { width: 14px; height: 14px; }
  :global(.phone) .banner { margin: 0; min-height: 52px; padding: 6px 4px 6px 12px; border-radius: 0; border-left-width: 3px; font-size: 13px; }
  :global(.phone) .banner > :global(.agent-ring svg) { width: 24px; height: 24px; }
  :global(.phone) .banner .btn.sm { height: 40px; padding: 0 16px; border-radius: var(--r-full); }
  :global(.phone) .banner .icon-btn { width: 40px; height: 40px; border-radius: var(--r-full); }
  :global(.phone) .banner .icon-btn :global(svg) { width: 18px; height: 18px; }
</style>
