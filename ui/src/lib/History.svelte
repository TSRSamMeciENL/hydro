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
        <button class="commit" class:active={c.sha === selected} onclick={() => open(c)}>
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
              <Icon name={fileIcon(f.path)} size={18} />
              <span class="path">{#if compact}<span class="dir">{p.dir}</span>{/if}{p.name}</span>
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
  .list { display: flex; flex-direction: column; min-height: 0; border-right: 1px solid var(--outline-variant); }
  .colhead { display: flex; align-items: center; gap: 8px; padding: 10px 14px; min-height: 52px; flex-wrap: wrap; }
  .colhead .chip { overflow: hidden; text-overflow: ellipsis; max-width: 100%; }
  .colhead select { max-width: 130px; }
  .grow { flex: 1; }
  .only { white-space: nowrap; }
  .commits { flex: 1; overflow: auto; padding-bottom: 8px; }
  .commit { display: grid; grid-template-columns: 24px 1fr auto; gap: 2px 8px; width: 100%; padding: 9px 14px; position: relative; text-align: left; background: transparent; border-radius: 0; }
  .commit .line { position: absolute; left: 25px; top: 13px; bottom: -13px; width: 2px; background: var(--outline-variant); }
  .commit .node { width: 12px; height: 12px; border-radius: 50%; border: 2px solid var(--outline); background: var(--surface-low); margin: 4px 0 0 5px; z-index: 1; }
  .commit.active { background: rgba(158, 202, 255, 0.1); }
  .commit.active .node { border-color: var(--primary); background: var(--primary); }
  .subj { font-size: 13px; font-weight: 500; line-height: 18px; overflow-wrap: anywhere; }
  .when { font-size: 12px; color: var(--on-surface-variant); }
  .meta { grid-column: 2 / -1; font-size: 12px; color: var(--on-surface-variant); display: flex; gap: 6px; align-items: center; min-width: 0; }
  .author { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sha { font: 12px var(--mono); color: var(--primary); }
  .merge { font-size: 10px; font-weight: 500; color: var(--on-secondary-container); background: var(--secondary-container); border-radius: var(--r-full); padding: 0 6px; margin-left: 6px; }
  .more { margin: 8px 14px; }
  .detail { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .dhead { display: flex; align-items: flex-start; gap: 8px; padding: 12px 16px; border-bottom: 1px solid var(--outline-variant); }
  .dhead h2 { margin: 0 0 4px; font-size: 15px; line-height: 21px; font-weight: 600; overflow-wrap: anywhere; }
  .head { display: flex; flex-direction: column; min-width: 0; }
  .back { display: none; margin: -4px 0 0 -8px; }
  .body { margin: 0; padding: 8px 16px; white-space: pre-wrap; font: 12px/18px var(--mono); color: var(--on-surface-variant); border-bottom: 1px solid var(--outline-variant); max-height: 30%; overflow: auto; flex: none; }
  /* Wide: the commit's files as a two-column grid above the diff (artboard 02). */
  .split { display: flex; flex-direction: column; flex: 1; min-height: 0; }
  .files { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); align-content: start; padding: 6px; border-bottom: 1px solid var(--outline-variant); max-height: 35%; overflow: auto; flex: none; }
  .files .note, .files .empty { grid-column: 1 / -1; }
  .row { display: flex; align-items: center; gap: 8px; width: 100%; height: 30px; background: transparent; border-radius: var(--r-sm); padding: 0 10px; font-size: 13px; text-align: left; min-width: 0; }
  .row.active { background: rgba(158, 202, 255, 0.12); }
  .row .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dir { color: var(--on-surface-variant); }
  .diff { display: flex; flex-direction: column; min-width: 0; min-height: 0; flex: 1; }
  .diffhead { display: flex; align-items: center; gap: 10px; padding: 10px 16px; min-width: 0; }
  .diffhead .path { font-family: var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .body-diff { flex: 1; min-height: 0; margin: 0 8px 8px; border-radius: var(--r-md); background: var(--surface-lowest); overflow: hidden; }
  .empty { color: var(--on-surface-variant); padding: 14px; font-size: 13px; }
  .center { display: grid; place-items: center; height: 100%; }
  /* Narrow (phone, or a narrow right panel): one level at a time — commits, a commit's files, a file's diff. */
  .compact { grid-template-columns: 1fr; }
  .compact .list { border-right: 0; }
  .compact .detail { display: none; }
  .compact.open .list { display: none; }
  .compact.open .detail { display: flex; }
  .compact .back { display: inline-grid; }
  .compact .files { display: block; max-height: none; flex: 1; border-bottom: 0; }
  .compact .row { height: 44px; }
  .compact .diff { display: none; }
  .compact.file-open .files { display: none; }
  .compact.file-open .diff { display: flex; }
</style>
