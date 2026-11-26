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
  <span class="msg" title={tip(b.agent, now, b.console.id)}><b>{waitingText(b.agent)}</b> · {b.active ? "it is waiting for your reply" : b.console.name?.trim() || b.console.title}</span>
  {#if b.active}
    {#if wide}<button class="btn text sm" onclick={ondiff}>Show diff</button>{/if}
    <button class="btn filled sm reply" onclick={onreply}>Reply</button>
  {:else}
    <button class="btn filled sm reply" onclick={() => onpick(b.console.id)}>Open</button>
  {/if}
  <button class="icon-btn sm" title="Dismiss" aria-label="Dismiss" onclick={() => ondismiss(b.console.id)}><Icon name="i-close" size={16} /></button>
</div>

<style>
  /* A 30 px amber row over the console (artboard 01); on the phone a full-width bar with touch-sized buttons. */
  .banner { display: flex; align-items: center; gap: 8px; min-height: 30px; margin: 6px 6px 0; padding: 3px 4px 3px 10px; border-radius: var(--r-xs); background: var(--waiting-container); color: var(--on-waiting-container); font-size: 12px; line-height: 17px; flex: none; }
  .banner > :global(.agent-ring svg) { width: 16px; height: 16px; }
  .banner .msg { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .banner .msg b { font-weight: 600; }
  .banner .btn.text { color: var(--waiting); }
  .banner .btn.sm { height: 22px; border-radius: var(--r-xs); }
  .banner .reply { background: var(--waiting); color: var(--on-waiting); font-weight: 600; }
  .banner .icon-btn { width: 22px; height: 22px; color: var(--on-waiting-container); }
  .banner .icon-btn :global(svg) { width: 14px; height: 14px; }
  :global(.phone) .banner { margin: 0; min-height: 52px; padding: 6px 4px 6px 12px; border-radius: 0; font-size: 12.5px; }
  :global(.phone) .banner > :global(.agent-ring svg) { width: 24px; height: 24px; }
  :global(.phone) .banner .btn.sm { height: 40px; padding: 0 16px; border-radius: var(--r-full); }
  :global(.phone) .banner .icon-btn { width: 40px; height: 40px; border-radius: var(--r-full); }
  :global(.phone) .banner .icon-btn :global(svg) { width: 18px; height: 18px; }
</style>
