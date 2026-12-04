<script lang="ts">
  import { untrack } from "svelte";
  import { ago } from "./transfer";
  import { api, errorMessage, type Branches, type CommitDetail, type CommitInfo, type CommitLog, type FileDiff, type Space } from "./api";
  import DiffView from "./DiffView.svelte";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";
  import LoadBar from "./LoadBar.svelte";
  import Skeleton from "./Skeleton.svelte";
  import { gitMark } from "./explorer";
  import { fileIcon } from "./fileIcons";
  import { beginLoad, finishLoad, loadView, newLoad, resetLoad } from "./loading";
  import { commitAgent, splitPath } from "./review";

  let {
    token,
    space,
    compact,
    onopencommit,
  }: { token: string; space: Space; compact: boolean; onopencommit?: (c: CommitInfo) => void } = $props();

  const PAGE = 50;
  let commits = $state<CommitInfo[]>([]);
  let hasMore = $state(false);
  let branches = $state<Branches | null>(null);
  let onlyBranch = $state(false);
  let base = $state("");
  let selected = $state<string | null>(null);
  let detail = $state<CommitDetail | null>(null);
  let file = $state<string | null>(null);
  let spaceId = $derived(space.id);
  let seq = 0;
  /** The commit list and the open commit's detail load independently (S9). */
  let busy = $state(newLoad());
  let view = $derived(loadView(busy));
  let detailBusy = $state(newLoad());
  let detailView = $derived(loadView(detailBusy));

  /** Skeleton commit rows: the graph node and the subject over its meta line. */
  const SKELETON_COMMITS = [186, 144, 213, 165, 240, 132, 198];

  let bases = $derived(
    [...(branches?.local ?? []), ...(branches?.remote ?? [])].filter((b) => b !== branches?.current),
  );
  let current = $derived<FileDiff | null>(detail?.diff.files.find((f) => f.path === file) ?? null);

  /** The branch chip's text: the branch's name, "separada (detached)" for a repository without one; nothing until the
   * branch list answers, so a first load never shows a "detached" that is only the absence of an answer (S9, B2). */
  let branchChip = $derived(branches === null ? null : (branches.current ?? "separada (detached)"));

  async function load(append: boolean, start = true) {
    const mine = ++seq;
    if (start) beginLoad(busy);
    const q = new URLSearchParams({ limit: String(PAGE), skip: String(append ? commits.length : 0) });
    if (onlyBranch && base) q.set("base", base);
    try {
      const l = await api<CommitLog>(token, "GET", `/spaces/${spaceId}/git/log?${q}`);
      if (mine !== seq) return;
      commits = append ? [...commits, ...l.commits] : l.commits;
      hasMore = l.has_more;
      finishLoad(busy);
    } catch (e) {
      if (mine === seq) finishLoad(busy, errorMessage(e));
    }
  }

  async function open(c: CommitInfo) {
    selected = c.sha;
    detail = null;
    file = null;
    resetLoad(detailBusy);
    beginLoad(detailBusy);
    try {
      const d = await api<CommitDetail>(token, "GET", `/spaces/${spaceId}/git/commit?${new URLSearchParams({ rev: c.sha })}`);
      if (selected !== c.sha) return;
      detail = d;
      if (!compact) file = d.diff.files[0]?.path ?? null;
      finishLoad(detailBusy);
    } catch (e) {
      if (selected === c.sha) finishLoad(detailBusy, errorMessage(e));
    }
  }

  /** "Reintentar" on the open commit: the same commit again. */
  function retryDetail() {
    const c = commits.find((x) => x.sha === selected);
    if (c) void open(c);
  }

  $effect(() => {
    void spaceId;
    untrack(async () => {
      resetLoad(busy);
      resetLoad(detailBusy);
      // The first load starts before the branch list is asked for, so the panel shows the bar and then its skeleton
      // instead of an empty log and a "detached" chip while that request is in flight (S9, B2).
      beginLoad(busy);
      commits = [];
      branches = null;
      selected = null;
      detail = null;
      onlyBranch = false;
      try {
        branches = await api<Branches>(token, "GET", `/spaces/${spaceId}/git/branches`);
        base = ["main", "master", "origin/main", "origin/master", "develop"].find((b) => bases.includes(b)) ?? bases[0] ?? "";
      } catch {
        branches = null;
      }
      load(false, false);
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
      resetLoad(detailBusy);
    }
  }

  /** On a wide desktop the right panel is a list: a commit opens its diff in the centre (S11). */
  function pickCommit(c: CommitInfo) {
    if (!onopencommit) return void open(c);
    selected = c.sha;
    onopencommit(c);
  }

  const when = (iso: string) => {
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? "" : d.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
  };
</script>

<div class="history" class:compact class:open={selected !== null && !onopencommit} class:file-open={file !== null} class:list-only={!!onopencommit}>
  <div class="list">
    {#if onopencommit}
      <!-- The panel's own head (S8, artboard 03 `.rhead`): 44 px, the history glyph and the title. -->
      <div class="rhead">
        <Icon name="i-history" size={15} />
        <b>Historial</b>
      </div>
    {/if}
    {#if view.bar}<LoadBar label="Cargando historial" />{/if}
    <div class="tools">
      <div class="segmented" role="group" aria-label="Qué historial mostrar">
        <button class:on={!onlyBranch} aria-pressed={!onlyBranch} onclick={() => onlyBranch && toggleOnly()}><Icon name="i-branch" size={13} />Rama actual</button>
        <button class:on={onlyBranch} aria-pressed={onlyBranch} onclick={() => !onlyBranch && toggleOnly()}>Todas</button>
      </div>
      {#if onlyBranch && bases.length}
        <span class="grow"></span>
        <span class="vs">frente a</span>
        <select bind:value={base} onchange={() => load(false)} aria-label="Rama base">
          {#each bases as b}<option value={b}>{b}</option>{/each}
        </select>
      {/if}
    </div>
    {#if view.reason}
      <div class="loaderror" role="alert">
        <Icon name="i-close" size={20} />
        <div class="what">No se pudo cargar el historial</div>
        <p class="why">{view.reason}</p>
        <button class="btn tonal sm" onclick={() => load(false)}><Icon name="i-refresh" size={15} /> Reintentar</button>
      </div>
    {:else if view.skeleton}
      <div class="commits" aria-busy="true">
        {#each SKELETON_COMMITS as w, i (i)}
          <div class="skcommit"><Skeleton width={18} height={18} /><div class="skcol"><Skeleton width={w} height={10} /><Skeleton width={110} height={8} /></div></div>
        {/each}
      </div>
    {:else}
    <div class="commits">
      {#each commits as c (c.sha)}
        {@const agent = commitAgent(c)}
        <button class="commit" class:active={c.sha === selected} onclick={() => pickCommit(c)} title="{c.short} · {c.subject}">
          {#if agent}<AgentIcon kind={agent} label={agent} size={18} />{:else}<span class="atile" aria-hidden="true">{c.author.slice(0, 1).toUpperCase()}</span>{/if}
          <span class="blk">
            <span class="subj">{c.subject}{#if c.parents.length > 1}<span class="merge">merge</span>{/if}</span>
            <span class="meta"><span class="sha">{c.short}</span><span class="when">{ago(c.date)}</span><span class="author">{c.author}</span></span>
          </span>
        </button>
      {:else}
        {#if !view.bar}<div class="empty">{onlyBranch ? `No hay commits más allá de ${base}.` : "Aún no hay commits."}</div>{/if}
      {/each}
      {#if hasMore}<button class="btn text sm more" onclick={() => load(true)} disabled={busy.loading}>{busy.loading ? "Cargando…" : "Cargar más"}</button>{/if}
    </div>
    {/if}
    {#if branchChip}
      <footer class="rfoot">
        <Icon name="i-branch" size={13} />
        <span class="branch">{branchChip}</span>
      </footer>
    {/if}
  </div>

  <div class="detail">
    {#if !onopencommit}
    {#if detailView.bar}<LoadBar label="Cargando commit" />{/if}
    {#if detailView.skeleton}
      <div class="detskeleton" aria-busy="true">
        <div class="dethead"><Skeleton width={300} height={14} /><Skeleton width={220} height={9} /></div>
        <DiffView file={null} loading split={false} />
      </div>
    {:else if detail}
      <header class="dhead">
        <button class="icon-btn sm back" onclick={back} aria-label="Volver"><Icon name="i-back" size={18} /></button>
        <div class="head">
          <h2>{detail.commit.subject}</h2>
          <span class="label-m on-variant"><span class="sha">{detail.commit.short}</span> · {detail.commit.author} · {when(detail.commit.date)} · {detail.diff.files.length} archivo{detail.diff.files.length === 1 ? "" : "s"}</span>
        </div>
      </header>
      {#if detail.commit.body && !(compact && file)}<pre class="body">{detail.commit.body}</pre>{/if}
      <div class="split">
        <div class="files">
          {#if detail.diff.truncated}<div class="note">Diff demasiado grande: se muestra solo la primera parte.</div>{/if}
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
            <div class="empty">Sin cambios en archivos.</div>
          {/each}
        </div>
        <div class="diff">
          {#if current}
            <div class="diffhead"><Icon name={fileIcon(current.path)} size={18} /><span class="label-l path" title={current.path}>{current.path}</span></div>
            <div class="body-diff"><DiffView file={current} split={false} /></div>
          {:else if !compact}
            <div class="empty">Selecciona un archivo.</div>
          {/if}
        </div>
      </div>
    {:else if detailView.reason}
      <header class="dhead"><button class="icon-btn sm back" onclick={back} aria-label="Volver"><Icon name="i-back" size={18} /></button></header>
      <div class="loaderror" role="alert">
        <Icon name="i-close" size={20} />
        <div class="what">No se pudo cargar el commit</div>
        <p class="why">{detailView.reason}</p>
        <button class="btn tonal sm" onclick={retryDetail}><Icon name="i-refresh" size={15} /> Reintentar</button>
      </div>
    {:else if selected}
      <div class="empty">Cargando…</div>
    {:else}
      <div class="empty center">Selecciona un commit para ver sus archivos y cambios.</div>
    {/if}
    {/if}
  </div>
</div>

<style>
  .history { display: grid; grid-template-columns: minmax(240px, 300px) 1fr; height: 100%; min-height: 0; }
  /* The right panel (S11): its commit list alone, highlighted on the picked one; the diff is the centre's job. */
  .history.list-only { grid-template-columns: minmax(0, 1fr); }
  .list-only .detail { display: none; }
  .list { display: flex; flex-direction: column; min-height: 0; border-right: var(--hair); }
  /* The panel's own head (S8, artboard 03 `.rhead`): the drawer's brand-row height, the glyph and the title. */
  .rhead { display: flex; align-items: center; gap: 8px; height: 44px; padding: 0 6px 0 14px; border-bottom: var(--hair); color: var(--on-surface-variant); flex: none; min-width: 0; }
  .rhead b { font-size: 13.5px; font-weight: 600; color: var(--on-surface); }
  /* Tools row (artboard 03): the branch scope as the mockup's segmented pill, then "frente a <rama>". */
  .tools { display: flex; align-items: center; gap: 8px; padding: 10px 12px 6px; min-height: 32px; flex-wrap: wrap; flex: none; }
  .tools .segmented button { display: inline-flex; align-items: center; gap: 6px; }
  .tools select { min-width: 0; max-width: 130px; min-height: 0; height: 22px; padding: 0 4px; border: 0; background: transparent; font: 11.5px/16px var(--mono); color: var(--on-surface-variant); }
  .vs { font: 11.5px/16px var(--font); color: var(--outline); white-space: normal; }
  .grow { flex: 1; }
  .commits { flex: 1; overflow: auto; padding: 2px 0 8px; }
  /* A commit (artboard 03 `.crow`): an 18 px agent tile instead of the old graph, the subject over its sha, age and
     author. */
  .commit { display: flex; gap: 10px; align-items: flex-start; width: calc(100% - 12px); margin: 0 6px; padding: 8px 10px; border-radius: var(--r-xs); background: transparent; text-align: left; position: relative; }
  .commit:hover { background: var(--hover); }
  .commit.active { background: var(--row-on); }
  .commit :global(.agent-ring svg) { width: 18px; height: 18px; }
  .atile { width: 18px; height: 18px; border-radius: var(--r-xs); background: var(--surface-high); color: var(--on-surface-variant); font: 700 11px/1 var(--font); display: grid; place-items: center; flex: none; }
  .blk { display: flex; flex-direction: column; gap: 2px; min-width: 0; flex: 1; }
  .subj { font: 13px/18px var(--font); color: var(--on-surface); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { display: flex; align-items: center; gap: 8px; min-width: 0; font: 11.5px/16px var(--mono); color: var(--outline); }
  .when { flex: none; }
  .commit:hover .when, .commit:hover .meta, .commit.active .when, .commit.active .meta { color: var(--on-surface-variant); }
  .author { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sha { font: var(--t-meta); color: var(--on-surface-variant); }
  .merge { margin-left: 6px; padding: 0 4px; border-radius: 3px; background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10px/14px var(--mono); }
  .more { display: block; margin: 6px auto 0; }
  /* The panel's footer (artboard 03 `.rfoot`): 34 px, the current branch on its glyph. */
  .rfoot { display: flex; align-items: center; gap: 6px; height: 34px; padding: 0 14px; border-top: var(--hair); color: var(--on-surface-variant); font: 11.5px/16px var(--mono); white-space: nowrap; overflow: hidden; flex: none; }
  .rfoot .branch { overflow: hidden; text-overflow: ellipsis; }
  .detail { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .dhead { display: flex; align-items: flex-start; gap: 6px; padding: 6px 10px; border-bottom: var(--hair); flex: none; }
  .dhead h2 { margin: 0 0 2px; font: var(--t-title); overflow-wrap: anywhere; }
  .dhead .label-m { font-weight: 400; }
  .head { display: flex; flex-direction: column; min-width: 0; }
  .back { display: none; margin: -2px 0 0 -4px; }
  .body { margin: 0; padding: 8px 10px; white-space: pre-wrap; font: var(--t-meta); color: var(--on-surface-variant); border-bottom: var(--hair); max-height: 30%; overflow: auto; flex: none; }
  /* Wide: the commit's files as a two-column grid above the diff (artboard 02). */
  .split { display: flex; flex-direction: column; flex: 1; min-height: 0; }
  .files { display: grid; grid-template-columns: repeat(auto-fill, minmax(200px, 1fr)); align-content: start; padding: 4px 0; border-bottom: var(--hair); max-height: 35%; overflow: auto; flex: none; }
  .files .note, .files .empty { grid-column: 1 / -1; }
  .row { position: relative; display: flex; align-items: center; gap: 6px; width: 100%; height: var(--row); background: transparent; border-radius: 0; padding: 0 8px 0 14px; font: var(--t-body); text-align: left; white-space: nowrap; min-width: 0; }
  .row :global(svg) { width: 14px; height: 14px; flex: none; }
  .row.active { background: var(--row-on); }
  .row.active::before { content: ""; position: absolute; left: 0; top: 0; bottom: 0; width: 2px; background: var(--primary); }
  .row .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .row .plus, .row .minus { min-width: 30px; text-align: right; flex: none; }
  .dir { margin-left: 6px; font: var(--t-meta); color: var(--outline); }
  .row:hover .dir, .row.active .dir { color: var(--on-surface-variant); }
  .diff { display: flex; flex-direction: column; min-width: 0; min-height: 0; flex: 1; }
  .diffhead { display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 3px 10px; min-width: 0; flex: none; }
  .diffhead .path { font: 500 12px/20px var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .body-diff { flex: 1; min-height: 0; margin: 0 6px 6px; border: var(--hair); border-radius: var(--r-sm); background: var(--surface-lowest); overflow: hidden; }
  .empty { color: var(--on-surface-variant); padding: 10px 12px; font: var(--t-body); }
  /* First-load skeletons, shaped like a commit row and like the open commit's header (S9). */
  .skcommit { display: flex; gap: 10px; padding: 9px 14px; }
  .skcol { flex: 1; display: flex; flex-direction: column; gap: 7px; padding-top: 2px; }
  .detskeleton { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .dethead { display: flex; flex-direction: column; gap: 8px; padding: 12px 14px; border-bottom: var(--hair); }
  /* Failure: the reason and "Reintentar", centred. */
  .loaderror { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 24px 20px; text-align: center; }
  .loaderror :global(svg) { color: var(--error); }
  .loaderror .what { font: var(--t-body); }
  .loaderror .why { margin: 0; color: var(--on-surface-variant); font: var(--t-meta); overflow-wrap: anywhere; }
  .loaderror .btn { margin-top: 2px; }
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
    .tools select { min-height: 36px; }
    .icon-btn.sm { width: 40px; height: 40px; }
    /* "frente a" wraps instead of losing its end on a 360 px phone (T9 advisory). */
    .vs { white-space: normal; }
  }
  .compact .diff { display: none; }
  .compact.file-open .files { display: none; }
  .compact.file-open .diff { display: flex; }
</style>
