<script lang="ts">
  import { untrack } from "svelte";
  import { ago, api, type Branches, type CommitDetail, type CommitInfo, type CommitLog, type FileDiff, type Space } from "./api";
  import DiffView from "./DiffView.svelte";

  let { token, space, compact }: { token: string; space: Space; compact: boolean } = $props();

  const PAGE = 50;
  let commits = $state<CommitInfo[]>([]);
  let hasMore = $state(false);
  let branches = $state<Branches | null>(null);
  let onlyBranch = $state(false);
  let base = $state("");
  let error = $state<string | null>(null);
  let loading = $state(false);
  let selected = $state<string | null>(null);
  let detail = $state<CommitDetail | null>(null);
  let file = $state<string | null>(null);
  let spaceId = $derived(space.id);
  let seq = 0;

  let bases = $derived(
    [...(branches?.local ?? []), ...(branches?.remote ?? [])].filter((b) => b !== branches?.current),
  );
  let current = $derived<FileDiff | null>(detail?.diff.files.find((f) => f.path === file) ?? null);

  async function load(append: boolean) {
    const mine = ++seq;
    loading = true;
    const q = new URLSearchParams({ limit: String(PAGE), skip: String(append ? commits.length : 0) });
    if (onlyBranch && base) q.set("base", base);
    try {
      const l = await api<CommitLog>(token, "GET", `/spaces/${spaceId}/git/log?${q}`);
      if (mine !== seq) return;
      commits = append ? [...commits, ...l.commits] : l.commits;
      hasMore = l.has_more;
      error = null;
    } catch (e) {
      if (mine === seq) error = (e as Error).message;
    } finally {
      if (mine === seq) loading = false;
    }
  }

  async function open(c: CommitInfo) {
    selected = c.sha;
    detail = null;
    file = null;
    try {
      const d = await api<CommitDetail>(token, "GET", `/spaces/${spaceId}/git/commit?${new URLSearchParams({ rev: c.sha })}`);
      if (selected !== c.sha) return;
      detail = d;
      if (!compact) file = d.diff.files[0]?.path ?? null;
    } catch (e) {
      error = (e as Error).message;
    }
  }

  $effect(() => {
    void spaceId;
    untrack(async () => {
      commits = [];
      selected = null;
      detail = null;
      onlyBranch = false;
      try {
        branches = await api<Branches>(token, "GET", `/spaces/${spaceId}/git/branches`);
        base = ["main", "master", "origin/main", "origin/master", "develop"].find((b) => bases.includes(b)) ?? bases[0] ?? "";
      } catch {
        branches = null;
      }
      load(false);
    });
  });

  function toggleOnly() {
    onlyBranch = !onlyBranch;
    load(false);
  }

  function back() {
    if (file && compact) file = null;
    else {
      selected = null;
      detail = null;
    }
  }

  const kindBadge: Record<string, string> = { added: "A", modified: "M", deleted: "D", renamed: "R", copied: "C", type_changed: "T" };
</script>

<div class="history" class:compact class:open={selected !== null} class:file-open={file !== null}>
  <div class="list">
    <div class="toolbar">
      <span class="branch" title="Current branch">⎇ {branches?.current ?? "detached"}</span>
      {#if bases.length}
        <label class="only"><input type="checkbox" checked={onlyBranch} onchange={toggleOnly} /> only this branch vs</label>
        <select bind:value={base} onchange={() => onlyBranch && load(false)} aria-label="Base branch">
          {#each bases as b}<option value={b}>{b}</option>{/each}
        </select>
      {/if}
    </div>
    {#if error}<div class="error">{error}</div>{/if}
    <div class="commits">
      {#each commits as c (c.sha)}
        <button class="commit" class:active={c.sha === selected} onclick={() => open(c)}>
          <span class="subject">{c.subject}{#if c.parents.length > 1}<span class="merge">merge</span>{/if}</span>
          <span class="meta"><code>{c.short}</code> · {c.author} · {ago(c.date)}</span>
        </button>
      {:else}
        <div class="empty">{loading ? "Loading…" : onlyBranch ? `No commits beyond ${base}.` : "No commits yet."}</div>
      {/each}
      {#if hasMore}<button class="more" onclick={() => load(true)} disabled={loading}>{loading ? "Loading…" : "Load more"}</button>{/if}
    </div>
  </div>

  <div class="detail">
    {#if detail}
      <header>
        <button class="ghost back" onclick={back} aria-label="Back">‹</button>
        <div class="head">
          <b>{detail.commit.subject}</b>
          <span class="meta"><code>{detail.commit.short}</code> · {detail.commit.author} · {new Date(detail.commit.date).toLocaleString()}</span>
        </div>
      </header>
      {#if detail.commit.body && !(compact && file)}<pre class="body">{detail.commit.body}</pre>{/if}
      <div class="split">
        <div class="files">
          {#if detail.diff.truncated}<div class="warn">Diff too large: showing the first part only.</div>{/if}
          {#each detail.diff.files as f (f.path)}
            <button class="row" class:active={f.path === file} onclick={() => (file = f.path)} title={f.old_path ? `${f.old_path} → ${f.path}` : f.path}>
              <span class="badge {f.kind}">{kindBadge[f.kind] ?? "M"}</span>
              <span class="path">{f.path}</span>
              <span class="plus">+{f.additions}</span><span class="minus">−{f.deletions}</span>
            </button>
          {:else}
            <div class="empty">No file changes.</div>
          {/each}
        </div>
        <div class="diff">
          {#if current}
            <div class="filebar"><span class="path">{current.path}</span></div>
            <div class="body-diff"><DiffView file={current} split={false} /></div>
          {:else if !compact}
            <div class="empty">Select a file.</div>
          {/if}
        </div>
      </div>
    {:else if selected}
      <div class="empty">Loading…</div>
    {:else}
      <div class="empty center">Select a commit to see its files and changes.</div>
    {/if}
  </div>
</div>

<style>
  .history { display: grid; grid-template-columns: minmax(240px, 340px) 1fr; height: 100%; min-height: 0; }
  .list { display: flex; flex-direction: column; min-height: 0; border-right: 1px solid var(--line); }
  .toolbar { display: flex; align-items: center; gap: 6px; padding: 6px 10px; border-bottom: 1px solid var(--line); flex-wrap: wrap; font-size: 12px; }
  .branch { font-family: var(--mono); color: var(--accent); margin-right: auto; }
  .only { display: flex; align-items: center; gap: 4px; color: var(--muted); }
  .only input { width: auto; }
  select { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 3px 4px; max-width: 140px; }
  .commits { flex: 1; overflow: auto; }
  .commit { display: flex; flex-direction: column; gap: 2px; width: 100%; text-align: left; background: transparent; border-radius: 0; padding: 8px 10px; border-bottom: 1px solid #1a1e28; }
  .commit:hover { background: var(--panel); }
  .commit.active { background: #1f2533; }
  .subject { font-size: 13px; overflow-wrap: anywhere; }
  .merge { font-size: 10px; color: #a371f7; border: 1px solid #4b3a7a; border-radius: 6px; padding: 0 5px; margin-left: 6px; }
  .meta { font-size: 11px; color: var(--muted); }
  code { color: var(--accent); font-family: var(--mono); }
  .more { margin: 8px auto; display: block; }
  .detail { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  header { display: flex; align-items: flex-start; gap: 8px; padding: 8px 10px; border-bottom: 1px solid var(--line); }
  .head { display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .back { display: none; font-size: 20px; line-height: 1; }
  .body { margin: 0; padding: 8px 12px; white-space: pre-wrap; font-family: var(--mono); font-size: 12px; color: var(--muted); border-bottom: 1px solid var(--line); max-height: 30%; overflow: auto; }
  .split { display: grid; grid-template-columns: minmax(200px, 280px) 1fr; flex: 1; min-height: 0; }
  .files { overflow: auto; border-right: 1px solid var(--line); }
  .row { display: flex; align-items: center; gap: 6px; width: 100%; background: transparent; border-radius: 0; padding: 6px 10px; font-size: 12px; text-align: left; }
  .row:hover { background: var(--line); }
  .row.active { background: #1f2533; }
  .row .path { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; }
  .badge { font-family: var(--mono); font-size: 11px; width: 14px; text-align: center; }
  .badge.added { color: #3fb950; }
  .badge.deleted { color: #f85149; }
  .badge.modified, .badge.type_changed { color: #e3b341; }
  .badge.renamed, .badge.copied { color: var(--accent); }
  .plus { color: #3fb950; font-size: 11px; font-family: var(--mono); }
  .minus { color: #f85149; font-size: 11px; font-family: var(--mono); }
  .diff { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .filebar { padding: 5px 10px; border-bottom: 1px solid var(--line); font-family: var(--mono); font-size: 12px; }
  .body-diff { flex: 1; min-height: 0; }
  .warn { padding: 6px 10px; font-size: 12px; color: #e3b341; }
  .error { background: #3a1d26; color: var(--danger); padding: 8px 10px; font-size: 13px; }
  .empty { color: var(--muted); padding: 14px; font-size: 13px; }
  .center { display: grid; place-items: center; height: 100%; }
  /* Narrow (phone, or a narrow right panel): one level at a time — commits, a commit's files, a file's diff. */
  .compact { grid-template-columns: 1fr; }
  .compact .list { border-right: 0; }
  .compact .detail { display: none; }
  .compact.open .list { display: none; }
  .compact.open .detail { display: flex; }
  .compact .back { display: inline-block; }
  .compact .split { grid-template-columns: 1fr; }
  .compact .files { border-right: 0; }
  .compact .diff { display: none; }
  .compact.file-open .files { display: none; }
  .compact.file-open .diff { display: flex; }
</style>
