<script lang="ts">
  import { untrack } from "svelte";
  import { api, type Branches, type Diff, type FileDiff, type Space } from "./api";
  import DiffView from "./DiffView.svelte";

  let { token, space, compact = false }: { token: string; space: Space; compact?: boolean } = $props();

  type Source = "worktree" | "staged" | "refs";
  let source = $state<Source>("worktree");
  let base = $state("");
  let head = $state("");
  let branches = $state<Branches | null>(null);
  let diff = $state<Diff | null>(null);
  let selected = $state<string | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);
  let split = $state(localStorage.getItem("hydro.split") === "1");
  let narrow = $derived(compact);

  let spaceId = $derived(space.id);
  let current = $derived(diff?.files.find((f) => f.path === selected) ?? null);
  let totals = $derived(
    (diff?.files ?? []).reduce((t, f) => ({ add: t.add + f.additions, del: t.del + f.deletions }), { add: 0, del: 0 }),
  );

  /** Only the latest request may update the view; an older one finishing last would show the wrong source. */
  let requestSeq = 0;

  async function load() {
    const mine = ++requestSeq;
    const q = new URLSearchParams({ source });
    if (source === "refs") {
      if (!base || !head) return;
      q.set("base", base);
      q.set("head", head);
    }
    loading = true;
    try {
      const d = await api<Diff>(token, "GET", `/spaces/${spaceId}/git/diff?${q}`);
      if (mine !== requestSeq) return;
      diff = d;
      error = null;
      if (!d.files.some((f) => f.path === selected)) selected = narrow ? null : (d.files[0]?.path ?? null);
    } catch (e) {
      if (mine !== requestSeq) return;
      diff = null;
      error = (e as Error).message;
    } finally {
      if (mine === requestSeq) loading = false;
    }
  }

  async function loadBranches() {
    try {
      branches = await api<Branches>(token, "GET", `/spaces/${spaceId}/git/branches`);
      const all = [...branches.local, ...branches.remote];
      if (!base) base = ["main", "master", "origin/main", "origin/master"].find((b) => all.includes(b)) ?? all[0] ?? "";
      // Comparing a branch with itself shows nothing; prefer the current branch, else the first other one.
      if (!head) head = (branches.current !== base ? branches.current : null) ?? all.find((b) => b !== base) ?? base;
    } catch {
      branches = null;
    }
  }

  $effect(() => {
    void spaceId;
    untrack(() => {
      diff = null;
      selected = null;
      branches = null;
      base = "";
      head = "";
      load();
      loadBranches();
    });
  });

  $effect(() => {
    // Reload when the source or compared refs change.
    void source;
    void base;
    void head;
    untrack(() => load());
  });

  function toggleSplit() {
    split = !split;
    localStorage.setItem("hydro.split", split ? "1" : "0");
  }

  const badge: Record<FileDiff["kind"], string> = {
    added: "A",
    modified: "M",
    deleted: "D",
    renamed: "R",
    copied: "C",
    type_changed: "T",
    untracked: "U",
    conflicted: "!",
  };
</script>

<div class="changes" class:viewing={selected !== null}>
  <div class="list">
    <div class="toolbar">
      <select bind:value={source} aria-label="Changes to show">
        <option value="worktree">Working tree</option>
        <option value="staged">Staged</option>
        <option value="refs">Compare branches</option>
      </select>
      <button class="ghost" onclick={load} disabled={loading} title="Refresh">{loading ? "…" : "↻"}</button>
    </div>
    {#if source === "refs"}
      <div class="refs">
        <select bind:value={base} aria-label="Base branch">
          {#each [...(branches?.local ?? []), ...(branches?.remote ?? [])] as b}<option value={b}>{b}</option>{/each}
        </select>
        <span>…</span>
        <select bind:value={head} aria-label="Head branch">
          {#each [...(branches?.local ?? []), ...(branches?.remote ?? [])] as b}<option value={b}>{b}</option>{/each}
        </select>
      </div>
    {/if}
    {#if error}
      <div class="error">{error}</div>
    {:else if diff}
      <div class="summary">
        {diff.files.length} file{diff.files.length === 1 ? "" : "s"}
        <span class="plus">+{totals.add}</span> <span class="minus">−{totals.del}</span>
      </div>
      {#if diff.truncated}<div class="warn">Diff too large: showing the first part only.</div>{/if}
      <div class="files">
        {#each diff.files as f (f.path)}
          <button class="row" class:active={f.path === selected} onclick={() => (selected = f.path)} title={f.old_path ? `${f.old_path} → ${f.path}` : f.path}>
            <span class="badge {f.kind}">{badge[f.kind]}</span>
            <span class="path">{f.path}</span>
            <span class="plus">+{f.additions}</span><span class="minus">−{f.deletions}</span>
          </button>
        {:else}
          <div class="empty">No changes.</div>
        {/each}
      </div>
    {/if}
  </div>
  <div class="view">
    {#if current}
      <header>
        <button class="ghost back" onclick={() => (selected = null)} aria-label="Back to changed files">‹</button>
        <span class="path" title={current.path}>{current.old_path ? `${current.old_path} → ` : ""}{current.path}</span>
        <span class="plus">+{current.additions}</span><span class="minus">−{current.deletions}</span>
        {#if !narrow}<button class="ghost" class:on={split} onclick={toggleSplit} title="Side by side">split</button>{/if}
      </header>
      <div class="body">
        <DiffView file={current} split={split && !narrow} />
      </div>
    {:else}
      <div class="placeholder">Select a file to review its changes.</div>
    {/if}
  </div>
</div>

<style>
  .changes { display: grid; grid-template-columns: minmax(240px, 320px) 1fr; height: 100%; min-height: 0; }
  .list { display: flex; flex-direction: column; border-right: 1px solid var(--line); min-height: 0; }
  .toolbar, .refs { display: flex; align-items: center; gap: 6px; padding: 6px 8px; border-bottom: 1px solid var(--line); }
  .refs span { color: var(--muted); }
  select { flex: 1; min-width: 0; font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 5px 6px; }
  .summary { padding: 6px 10px; font-size: 12px; color: var(--muted); border-bottom: 1px solid var(--line); }
  .warn { padding: 6px 10px; font-size: 12px; color: #e3b341; }
  .error { background: #3a1d26; color: var(--danger); padding: 8px 10px; font-size: 13px; }
  .files { overflow: auto; flex: 1; }
  .row { display: flex; align-items: center; gap: 6px; width: 100%; background: transparent; border-radius: 0; padding: 6px 10px; font-size: 13px; text-align: left; }
  .row:hover { background: var(--line); }
  .row.active { background: #1f2533; }
  .row .path { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; }
  .badge { font-family: var(--mono); font-size: 11px; width: 16px; text-align: center; border-radius: 3px; flex-shrink: 0; }
  .badge.added, .badge.untracked { color: #3fb950; }
  .badge.deleted { color: #f85149; }
  .badge.modified, .badge.type_changed { color: #e3b341; }
  .badge.renamed, .badge.copied { color: var(--accent); }
  .badge.conflicted { color: #ff7b72; font-weight: 700; }
  .plus { color: #3fb950; font-size: 12px; font-family: var(--mono); }
  .minus { color: #f85149; font-size: 12px; font-family: var(--mono); margin-left: 4px; }
  .empty, .placeholder { color: var(--muted); padding: 16px; }
  .placeholder { display: grid; place-items: center; height: 100%; }
  .view { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  header { display: flex; align-items: center; gap: 8px; padding: 6px 10px; border-bottom: 1px solid var(--line); min-width: 0; }
  header .path { flex: 1; min-width: 0; font-family: var(--mono); font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .back { display: none; font-size: 20px; line-height: 1; }
  .on { color: var(--accent); }
  .body { flex: 1; min-height: 0; }
  @container (max-width: 700px) {
    .changes { grid-template-columns: 1fr; }
    .list { border-right: 0; }
    .row { padding: 10px; }
    .view { display: none; }
    .viewing .list { display: none; }
    .viewing .view { display: flex; }
    .back { display: inline-block; }
  }
</style>
