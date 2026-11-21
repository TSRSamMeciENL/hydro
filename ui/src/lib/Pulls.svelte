<script lang="ts">
  import { untrack } from "svelte";
  import { api, type PullList, type Space } from "./api";
  import PrView from "./PrView.svelte";
  import Icon from "./Icon.svelte";

  let { token, space, compact = false }: { token: string; space: Space; compact?: boolean } = $props();

  let prState = $state<"open" | "closed" | "all">("open");
  let list = $state<PullList | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);
  let opened = $state<number | null>(null);
  let spaceId = $derived(space.id);
  let seq = 0;

  async function load() {
    const mine = ++seq;
    loading = true;
    try {
      const l = await api<PullList>(token, "GET", `/spaces/${spaceId}/github/prs?state=${prState}`);
      if (mine !== seq) return;
      list = l;
      error = null;
    } catch (e) {
      if (mine !== seq) return;
      list = null;
      error = (e as Error).message;
    } finally {
      if (mine === seq) loading = false;
    }
  }

  $effect(() => {
    void spaceId;
    untrack(() => {
      opened = null;
      list = null;
    });
  });

  $effect(() => {
    void spaceId;
    void prState;
    untrack(() => load());
  });

  function ago(iso: string): string {
    const s = (Date.now() - Date.parse(iso)) / 1000;
    if (!Number.isFinite(s)) return "";
    if (s < 3600) return `${Math.max(1, Math.round(s / 60))}m`;
    if (s < 86400) return `${Math.round(s / 3600)}h`;
    return `${Math.round(s / 86400)}d`;
  }

  const states: [typeof prState, string][] = [
    ["open", "Open"],
    ["closed", "Closed"],
    ["all", "All"],
  ];
</script>

{#if opened !== null}
  <PrView {token} {space} {compact} number={opened} onback={() => (opened = null)} />
{:else}
  <div class="pulls">
    <div class="toolbar">
      <div class="segmented" role="group" aria-label="Pull request state">
        {#each states as [s, label]}
          <button class:on={prState === s} aria-pressed={prState === s} onclick={() => (prState = s)}>{label}</button>
        {/each}
      </div>
      <span class="grow"></span>
      {#if list?.repo}<span class="chip repo" title={list.repo}><Icon name="i-pr" size={16} /><span>{list.repo}</span></span>{/if}
      <button class="icon-btn sm" onclick={load} disabled={loading} title="Refresh" aria-label="Refresh">{loading ? "…" : "↻"}</button>
    </div>
    {#if error}
      <div class="alert">{error}</div>
    {:else if list}
      <div class="list list-card">
        {#each list.prs as pr (pr.number)}
          <button class="pr" onclick={() => (opened = pr.number)}>
            <span class="state {pr.draft ? 'draft' : pr.state}"><Icon name="i-pr" size={16} />{pr.draft ? "draft" : pr.state}</span>
            <span class="main">
              <span class="title">{pr.title}</span>
              <span class="meta"><span class="num">#{pr.number}</span> · {pr.author} · <span class="mono">{pr.head} → {pr.base}</span> · {ago(pr.updated_at)}</span>
            </span>
            <Icon name="i-chev" size={18} />
          </button>
        {:else}
          <div class="empty">No {prState === "all" ? "" : prState} pull requests.</div>
        {/each}
      </div>
    {:else}
      <div class="empty">Loading…</div>
    {/if}
  </div>
{/if}

<style>
  .pulls { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .toolbar { display: flex; align-items: center; gap: 8px; padding: 10px 12px; min-width: 0; }
  .grow { flex: 1; }
  .repo { min-width: 0; overflow: hidden; font-family: var(--mono); }
  .repo span { overflow: hidden; text-overflow: ellipsis; }
  .list { overflow: auto; margin: 0 8px 8px; flex: 0 1 auto; min-height: 0; }
  .pr { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 56px; text-align: left; background: transparent; border-radius: 0; padding: 8px 12px 8px 16px; color: var(--on-surface-variant); }
  .pr + .pr { border-top: 1px solid var(--outline-variant); }
  .main { display: flex; flex-direction: column; gap: 2px; min-width: 0; flex: 1; }
  .title { font-weight: 500; color: var(--on-surface); overflow-wrap: anywhere; }
  .meta { font-size: 12px; overflow-wrap: anywhere; }
  .num { color: var(--primary); font-family: var(--mono); }
  .mono { font-family: var(--mono); }
  .state { display: inline-flex; align-items: center; gap: 4px; height: 24px; padding: 0 8px 0 6px; border-radius: var(--r-full); font-size: 11px; font-weight: 500; flex-shrink: 0; }
  .state.open { background: var(--done-container); color: var(--done); }
  .state.merged { background: rgba(199, 146, 234, 0.16); color: #c792ea; }
  .state.closed { background: #3a1d26; color: var(--error); }
  .state.draft { background: var(--surface-highest); color: var(--on-surface-variant); }
  .empty { color: var(--on-surface-variant); padding: 16px; }
</style>
