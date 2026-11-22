<script lang="ts">
  import { untrack } from "svelte";
  import { api, errorMessage, type Branches, type Diff, type FileDiff, type Space } from "./api";
  import DiffView from "./DiffView.svelte";
  import Icon from "./Icon.svelte";
  import { gitMark } from "./explorer";
  import { fileIcon } from "./fileIcons";
  import { splitPath } from "./review";

  let { token, space, compact = false }: { token: string; space: Space; compact?: boolean } = $props();

  type Source = "worktree" | "staged" | "refs";
  let source = $state<Source>("worktree");
  let base = $state("");
  let head = $state("");
  let branches = $state<Branches | null>(null);
  let diff = $state<Diff | null>(null);
  let selected = $state<string | null>(null);
  let error = $state<string | null>(null);
  let branchError = $state<string | null>(null);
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
      error = errorMessage(e);
    } finally {
      if (mine === requestSeq) loading = false;
    }
  }

  async function loadBranches() {
    try {
      branches = await api<Branches>(token, "GET", `/spaces/${spaceId}/git/branches`);
      branchError = null;
      const all = [...branches.local, ...branches.remote];
      if (!base) base = ["main", "master", "origin/main", "origin/master"].find((b) => all.includes(b)) ?? all[0] ?? "";
      // Comparing a branch with itself shows nothing; prefer the current branch, else the first other one.
      if (!head) head = (branches.current !== base ? branches.current : null) ?? all.find((b) => b !== base) ?? base;
    } catch (e) {
      branches = null;
      branchError = errorMessage(e);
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

  const sources: [Source, string][] = [
    ["worktree", "Working tree"],
    ["staged", "Staged"],
    ["refs", "Compare"],
  ];
</script>

{#snippet fileRow(f: FileDiff)}
  {@const mark = gitMark(f.kind)}
  {@const p = splitPath(f.path)}
  <button class="row" class:active={f.path === selected} onclick={() => (selected = f.path)} title={f.old_path ? `${f.old_path} → ${f.path}` : f.path}>
    <Icon name={fileIcon(f.path)} size={18} />
    <span class="path"><span class="dir">{p.dir}</span>{p.name}</span>
    <span class="st {mark.tone}">{mark.letter}</span>
    <span class="plus">+{f.additions}</span><span class="minus">−{f.deletions}</span>
  </button>
{/snippet}

<div class="changes" class:viewing={selected !== null}>
  <div class="list">
    <div class="toolbar">
      <div class="segmented" role="group" aria-label="Changes to show">
        {#each sources as [s, label]}
          <button class:on={source === s} aria-pressed={source === s} onclick={() => (source = s)}>
            {#if source === s}<Icon name="i-check" size={16} />{/if}{label}
          </button>
        {/each}
      </div>
      <span class="grow"></span>
      <button class="icon-btn sm" onclick={load} disabled={loading} title="Refresh" aria-label="Refresh">{loading ? "…" : "↻"}</button>
    </div>
    {#if source === "refs"}
      <div class="refs">
        <Icon name="i-branch" size={16} />
        <select bind:value={base} aria-label="Base branch">
          {#each [...(branches?.local ?? []), ...(branches?.remote ?? [])] as b}<option value={b}>{b}</option>{/each}
        </select>
        <span>…</span>
        <select bind:value={head} aria-label="Head branch">
          {#each [...(branches?.local ?? []), ...(branches?.remote ?? [])] as b}<option value={b}>{b}</option>{/each}
        </select>
      </div>
      {#if branchError}<div class="alert">Cannot list branches: {branchError}</div>{/if}
    {/if}
    {#if error}
      <div class="alert">{error}</div>
    {:else if diff}
      <div class="summary on-variant">
        {diff.files.length} file{diff.files.length === 1 ? "" : "s"}
        <span class="plus">+{totals.add}</span> <span class="minus">−{totals.del}</span>
      </div>
      {#if diff.truncated}<div class="note">Diff too large: showing the first part only.</div>{/if}
      <div class="files list-card">
        {#each diff.files as f (f.path)}
          {@render fileRow(f)}
        {:else}
          <div class="empty">No changes.</div>
        {/each}
      </div>
    {/if}
  </div>
  <div class="view">
    {#if current}
      <header class="diffhead">
        <button class="icon-btn sm back" onclick={() => (selected = null)} aria-label="Back to changed files"><Icon name="i-back" size={18} /></button>
        <Icon name={fileIcon(current.path)} size={18} />
        <span class="path label-l" title={current.path}>{current.old_path ? `${current.old_path} → ` : ""}{current.path}</span>
        <span class="plus">+{current.additions}</span><span class="minus">−{current.deletions}</span>
        {#if !narrow}
          <div class="segmented" role="group" aria-label="Diff layout">
            <button class:on={!split} aria-pressed={!split} onclick={() => split && toggleSplit()}>Unified</button>
            <button class:on={split} aria-pressed={split} onclick={() => !split && toggleSplit()} title="Side by side" aria-label="Side by side"><Icon name="i-split" size={16} /></button>
          </div>
        {/if}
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
  .changes { display: grid; grid-template-columns: minmax(240px, 340px) minmax(0, 1fr); height: 100%; min-height: 0; }
  .list { display: flex; flex-direction: column; border-right: 1px solid var(--outline-variant); min-width: 0; min-height: 0; }
  .toolbar { display: flex; align-items: center; gap: 8px; padding: 10px 12px 6px; }
  .toolbar .segmented { min-width: 0; overflow-x: auto; }
  .segmented button { display: inline-flex; align-items: center; gap: 6px; white-space: nowrap; }
  .grow { flex: 1; }
  .refs { display: flex; align-items: center; gap: 6px; padding: 4px 12px; color: var(--on-surface-variant); }
  .refs select { flex: 1; }
  .summary { padding: 4px 16px 8px; font-size: 12px; }
  .files { overflow: auto; flex: 0 1 auto; margin: 0 8px 8px; padding: 4px 0; min-height: 0; }
  .row { display: flex; align-items: center; gap: 10px; width: 100%; height: 36px; background: transparent; border-radius: 0; padding: 0 12px; font-size: 13px; text-align: left; }
  .row.active { background: rgba(158, 202, 255, 0.12); }
  .row .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dir { color: var(--on-surface-variant); }
  .empty { color: var(--on-surface-variant); padding: 12px; }
  .view { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .diffhead { display: flex; align-items: center; gap: 10px; padding: 10px 12px 8px 16px; min-width: 0; }
  .diffhead .path { flex: 1; min-width: 0; font-family: var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .back { display: none; margin-left: -8px; }
  .body { flex: 1; min-height: 0; margin: 0 8px 8px; border-radius: var(--r-md); background: var(--surface-lowest); overflow: hidden; }
  @container (max-width: 760px) {
    .changes { grid-template-columns: minmax(0, 1fr); }
    .list { border-right: 0; }
    .row { height: 44px; }
    .view { display: none; }
    .viewing .list { display: none; }
    .viewing .view { display: flex; }
    .back { display: inline-grid; }
  }
</style>
