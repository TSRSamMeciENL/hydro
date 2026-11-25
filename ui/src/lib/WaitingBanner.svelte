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
  <span class="msg" title={tip(b.agent, now, b.console.id)}><b>{waitingText(b.agent)}</b> · {b.active ? "it is waiting for your reply" : b.console.title}</span>
  {#if b.active}
    {#if wide}<button class="btn text sm" onclick={ondiff}>Show diff</button>{/if}
    <button class="btn filled sm reply" onclick={onreply}>Reply</button>
  {:else}
    <button class="btn filled sm reply" onclick={() => onpick(b.console.id)}>Open</button>
  {/if}
  <button class="icon-btn sm" title="Dismiss" aria-label="Dismiss" onclick={() => ondismiss(b.console.id)}><Icon name="i-close" size={16} /></button>
</div>

<style>
  .banner { display: flex; align-items: center; gap: 12px; margin: 12px 16px 0; padding: 8px 8px 8px 16px; border-radius: var(--r-md); background: var(--waiting-container); color: var(--on-waiting-container); flex: none; }
  .banner .msg { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .banner .btn.text { color: var(--waiting); }
  .banner .reply { background: var(--waiting); color: #2a1800; }
  .banner .icon-btn { color: var(--on-waiting-container); }
  :global(.phone) .banner { margin: 8px 8px 0; }
</style>
