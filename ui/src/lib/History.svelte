<script lang="ts">
  import { untrack } from "svelte";
  import { ago } from "./transfer";
  import { api, errorMessage, type Branches, type CommitDetail, type CommitInfo, type CommitLog, type FileDiff, type Space } from "./api";
  import DiffView from "./DiffView.svelte";
  import Icon from "./Icon.svelte";
  import { gitMark } from "./explorer";
  import { agentIcon } from "./icons";
  import { fileIcon } from "./fileIcons";
  import { commitAgent, splitPath } from "./review";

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
  let detailError = $state<string | null>(null);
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
      if (mine === seq) error = errorMessage(e);
    } finally {
      if (mine === seq) loading = false;
    }
  }

  async function open(c: CommitInfo) {
    selected = c.sha;
    detail = null;
    detailError = null;
    file = null;
    try {
      const d = await api<CommitDetail>(token, "GET", `/spaces/${spaceId}/git/commit?${new URLSearchParams({ rev: c.sha })}`);
      if (selected !== c.sha) return;
      detail = d;
      if (!compact) file = d.diff.files[0]?.path ?? null;
    } catch (e) {
      if (selected === c.sha) detailError = errorMessage(e);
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
      detailError = null;
    }
  }

  const when = (iso: string) => {
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? "" : d.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
  };
</script>

<div class="history" class:compact class:open={selected !== null} class:file-open={file !== null}>
  <div class="list">
    <div class="colhead">
      <span class="chip" title="Current branch"><Icon name="i-branch" size={16} />{branches?.current ?? "detached"}</span>
      {#if bases.length}
        <span class="grow"></span>
        <span class="label-m on-variant only">Only this branch vs</span>
        <select bind:value={base} onchange={() => onlyBranch && load(false)} aria-label="Base branch">
          {#each bases as b}<option value={b}>{b}</option>{/each}
        </select>
        <button class="switch" role="switch" aria-checked={onlyBranch} aria-label="Only this branch" onclick={toggleOnly}></button>
      {/if}
    </div>
    {#if error}<div class="alert">{error}</div>{/if}
    <div class="commits">
      {#each commits as c, i (c.sha)}
        {@const agent = commitAgent(c)}
        <button class="commit" class:active={c.sha === selected} onclick={() => open(c)} title="{c.short} · {c.subject}">
          {#if i < commits.length - 1 || hasMore}<span class="line"></span>{/if}
          <span class="node"></span>
          <span class="subj">{c.subject}{#if c.parents.length > 1}<span class="merge">merge</span>{/if}</span>
          <span class="when">{ago(c.date)}</span>
          <span class="meta"><span class="sha">{c.short}</span>{#if agent}<Icon name={agentIcon(agent)} size={16} />{/if}<span class="author">{c.author}</span></span>
        </button>
      {:else}
        <div class="empty">{loading ? "Loading…" : onlyBranch ? `No commits beyond ${base}.` : "No commits yet."}</div>
      {/each}
      {#if hasMore}<button class="btn text sm more" onclick={() => load(true)} disabled={loading}>{loading ? "Loading…" : "Load more"}</button>{/if}
    </div>
  </div>

  <div class="detail">
    {#if detail}
      <header class="dhead">
        <button class="icon-btn sm back" onclick={back} aria-label="Back"><Icon name="i-back" size={18} /></button>
        <div class="head">
          <h2>{detail.commit.subject}</h2>
          <span class="label-m on-variant"><span class="sha">{detail.commit.short}</span> · {detail.commit.author} · {when(detail.commit.date)} · {detail.diff.files.length} file{detail.diff.files.length === 1 ? "" : "s"}</span>
        </div>
      </header>
      {#if detail.commit.body && !(compact && file)}<pre class="body">{detail.commit.body}</pre>{/if}
      <div class="split">
        <div class="files">
          {#if detail.diff.truncated}<div class="note">Diff too large: showing the first part only.</div>{/if}
          {#each detail.diff.files as f (f.path)}
            {@const mark = gitMark(f.kind)}
            {@const p = splitPath(f.path)}
            <button class="row" class:active={f.path === file} onclick={() => (file = f.path)} title={f.old_path ? `${f.old_path} → ${f.path}` : f.path}>
              <Icon name={fileIcon(f.path)} size={16} />
              <span class="path">{p.name}{#if compact && p.dir}<span class="dir">{p.dir.slice(0, -1)}</span>{/if}</span>
              <span class="st {mark.tone}">{mark.letter}</span>
              <span class="plus">+{f.additions}</span><span class="minus">−{f.deletions}</span>
            </button>
          {:else}
            <div class="empty">No file changes.</div>
          {/each}
        </div>
        <div class="diff">
          {#if current}
            <div class="diffhead"><Icon name={fileIcon(current.path)} size={18} /><span class="label-l path" title={current.path}>{current.path}</span></div>
            <div class="body-diff"><DiffView file={current} split={false} /></div>
          {:else if !compact}
            <div class="empty">Select a file.</div>
          {/if}
        </div>
      </div>
    {:else if detailError}
      <header class="dhead"><button class="icon-btn sm back" onclick={back} aria-label="Back"><Icon name="i-back" size={18} /></button></header>
      <div class="alert">{detailError}</div>
    {:else if selected}
      <div class="empty">Loading…</div>
    {:else}
      <div class="empty center">Select a commit to see its files and changes.</div>
    {/if}
  </div>
</div>

<style>
  .history { display: grid; grid-template-columns: minmax(240px, 300px) 1fr; height: 100%; min-height: 0; }
  .list { display: flex; flex-direction: column; min-height: 0; border-right: var(--hair); }
  /* Compact tools row (artboard 07): branch chip, then "Only this branch vs <base>" and its switch. */
  .colhead { display: flex; align-items: center; gap: 6px; padding: 4px 6px 4px 10px; min-height: 32px; flex-wrap: wrap; flex: none; }
  .colhead .chip { height: 20px; padding: 0 6px; font: 11px var(--mono); overflow: hidden; text-overflow: ellipsis; max-width: 100%; }
  .colhead .chip :global(svg) { width: 14px; height: 14px; flex: none; }
  .colhead select { max-width: 130px; min-height: 22px; padding: 0 4px; font: 11px var(--mono); }
  .grow { flex: 1; }
  .only { white-space: nowrap; font-size: 11.5px; font-weight: 400; }
  .commits { flex: 1; overflow: auto; padding: 2px 0 8px; }
  /* A commit: graph node and line, subject + relative time, then sha, agent icon and author (two 16-18 px lines). */
  .commit { display: grid; grid-template-columns: 14px minmax(0, 1fr) auto; grid-template-rows: 18px 16px; column-gap: 8px; width: 100%; padding: 3px 10px 3px 12px; position: relative; text-align: left; background: transparent; border-radius: 0; }
  .commit .line { position: absolute; left: 18px; top: 14px; bottom: -14px; width: 1px; background: var(--outline-variant); }
  .commit .node { grid-row: 1; align-self: center; width: 9px; height: 9px; margin-left: 2px; border-radius: 50%; border: 2px solid var(--outline); background: var(--surface-low); position: relative; z-index: 1; }
  .commit.active { background: var(--row-on); }
  .commit.active::before { content: ""; position: absolute; left: 0; top: 0; bottom: 0; width: 2px; background: var(--primary); }
  .commit.active .node { border-color: var(--primary); background: var(--primary); }
  .subj { font-size: 12.5px; line-height: 18px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .when { font: 11px/18px var(--mono); color: var(--outline); }
  .meta { grid-column: 2 / -1; font-size: 11.5px; line-height: 16px; color: var(--outline); display: flex; gap: 6px; align-items: center; min-width: 0; }
  .meta :global(svg) { width: 14px; height: 14px; flex: none; }
  .commit:hover .when, .commit:hover .meta, .commit.active .when, .commit.active .meta { color: var(--on-surface-variant); }
  .author { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sha { font: 11px var(--mono); color: var(--on-surface-variant); }
  .merge { margin-left: 6px; padding: 0 4px; border-radius: 3px; background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10px/14px var(--mono); }
  .more { display: block; margin: 6px auto 0; }
  .detail { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .dhead { display: flex; align-items: flex-start; gap: 6px; padding: 6px 10px; border-bottom: var(--hair); flex: none; }
  .dhead h2 { margin: 0 0 2px; font-size: 13px; line-height: 18px; font-weight: 600; overflow-wrap: anywhere; }
  .dhead .label-m { font-size: 11.5px; font-weight: 400; }
  .head { display: flex; flex-direction: column; min-width: 0; }
  .back { display: none; margin: -2px 0 0 -4px; }
  .body { margin: 0; padding: 6px 10px; white-space: pre-wrap; font: 11.5px/16px var(--mono); color: var(--on-surface-variant); border-bottom: var(--hair); max-height: 30%; overflow: auto; flex: none; }
  /* Wide: the commit's files as a two-column grid above the diff (artboard 02). */
  .split { display: flex; flex-direction: column; flex: 1; min-height: 0; }
  .files { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); align-content: start; padding: 4px 0; border-bottom: var(--hair); max-height: 35%; overflow: auto; flex: none; }
  .files .note, .files .empty { grid-column: 1 / -1; }
  .row { position: relative; display: flex; align-items: center; gap: 6px; width: 100%; height: var(--row); background: transparent; border-radius: 0; padding: 0 8px 0 14px; font-size: 12.5px; text-align: left; white-space: nowrap; min-width: 0; }
  .row :global(svg) { width: 14px; height: 14px; flex: none; }
  .row.active { background: var(--row-on); }
  .row.active::before { content: ""; position: absolute; left: 0; top: 0; bottom: 0; width: 2px; background: var(--primary); }
  .row .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .row .plus, .row .minus { min-width: 30px; text-align: right; flex: none; }
  .dir { margin-left: 6px; font-size: 11.5px; color: var(--outline); }
  .row:hover .dir, .row.active .dir { color: var(--on-surface-variant); }
  .diff { display: flex; flex-direction: column; min-width: 0; min-height: 0; flex: 1; }
  .diffhead { display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 3px 10px; min-width: 0; flex: none; }
  .diffhead .path { font: 500 12px var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .body-diff { flex: 1; min-height: 0; margin: 0 6px 6px; border: var(--hair); border-radius: var(--r-sm); background: var(--surface-lowest); overflow: hidden; }
  .empty { color: var(--on-surface-variant); padding: 10px 12px; font-size: 12px; }
  .center { display: grid; place-items: center; height: 100%; }
  /* Narrow (phone, or a narrow right panel): one level at a time — commits, a commit's files, a file's diff. */
  .compact { grid-template-columns: 1fr; }
  .compact .list { border-right: 0; }
  .compact .detail { display: none; }
  .compact.open .list { display: none; }
  .compact.open .detail { display: flex; }
  .compact .back { display: inline-grid; }
  .compact .files { display: block; max-height: none; flex: 1; border-bottom: 0; }
  @media (max-width: 760px), (pointer: coarse) {
    .row { height: 44px; }
    .commit { grid-template-rows: 20px 18px; padding-block: 6px; }
    .colhead select { min-height: 36px; }
    .icon-btn.sm { width: 40px; height: 40px; }
  }
  .compact .diff { display: none; }
  .compact.file-open .files { display: none; }
  .compact.file-open .diff { display: flex; }
</style>
