<script lang="ts">
  import { untrack } from "svelte";
  import { api, type PullList, type Space } from "./api";
  import PrView from "./PrView.svelte";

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
</script>

{#if opened !== null}
  <PrView {token} {space} {compact} number={opened} onback={() => (opened = null)} />
{:else}
  <div class="pulls">
    <div class="toolbar">
      <span class="repo">{list?.repo ?? ""}</span>
      <select bind:value={prState} aria-label="Pull request state">
        <option value="open">Open</option>
        <option value="closed">Closed</option>
        <option value="all">All</option>
      </select>
      <button class="ghost" onclick={load} disabled={loading} title="Refresh">{loading ? "…" : "↻"}</button>
    </div>
    {#if error}
      <div class="error">{error}</div>
    {:else if list}
      <div class="list">
        {#each list.prs as pr (pr.number)}
          <button class="pr" onclick={() => (opened = pr.number)}>
            <span class="state {pr.draft ? 'draft' : pr.state}">{pr.draft ? "draft" : pr.state}</span>
            <span class="main">
              <span class="title">{pr.title}</span>
              <span class="meta">#{pr.number} · {pr.author} · {pr.head} → {pr.base} · {ago(pr.updated_at)}</span>
            </span>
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
  .toolbar { display: flex; align-items: center; gap: 8px; padding: 6px 10px; border-bottom: 1px solid var(--line); }
  .repo { flex: 1; font-family: var(--mono); font-size: 13px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  select { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 5px 6px; }
  .list { overflow: auto; flex: 1; }
  .pr { display: flex; align-items: flex-start; gap: 10px; width: 100%; text-align: left; background: transparent; border-radius: 0; padding: 10px 12px; border-bottom: 1px solid var(--line); }
  .pr:hover { background: var(--panel); }
  .main { display: flex; flex-direction: column; gap: 3px; min-width: 0; }
  .title { font-weight: 500; overflow-wrap: anywhere; }
  .meta { font-size: 12px; color: var(--muted); overflow-wrap: anywhere; }
  .state { font-size: 11px; border-radius: 10px; padding: 1px 8px; flex-shrink: 0; margin-top: 2px; }
  .state.open { background: #1f3d2a; color: #3fb950; }
  .state.merged { background: #2d2350; color: #a371f7; }
  .state.closed { background: #3d1f24; color: #f85149; }
  .state.draft { background: var(--line); color: var(--muted); }
  .error { background: #3a1d26; color: var(--danger); padding: 10px 12px; }
  .empty { color: var(--muted); padding: 16px; }
</style>
