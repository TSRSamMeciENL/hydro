<script lang="ts">
  import { untrack } from "svelte";
  import { api, errorMessage, type Branches, type Diff, type FileDiff, type Space } from "./api";
  import DiffView from "./DiffView.svelte";
  import Icon from "./Icon.svelte";
  import LoadBar from "./LoadBar.svelte";
  import Skeleton from "./Skeleton.svelte";
  import { gitMark } from "./explorer";
  import { fileIcon } from "./fileIcons";
  import { beginLoad, finishLoad, loadView, newLoad, resetLoad } from "./loading";
  import { splitPath } from "./review";

  let {
    token,
    space,
    compact = false,
    file = null,
    onselect,
  }: {
    token: string;
    space: Space;
    compact?: boolean;
    /** The file the centre's Changes tab opens on (handed over by the right panel, S11). */
    file?: string | null;
    /** On a wide desktop the right panel is a list: a row hands its file to the centre instead of opening a diff. */
    onselect?: (path: string) => void;
  } = $props();

  type Source = "worktree" | "staged" | "refs";
  let source = $state<Source>("worktree");
  let base = $state("");
  let head = $state("");
  let branches = $state<Branches | null>(null);
  let diff = $state<Diff | null>(null);
  /** The row picked inside this view (the centre, or the phone's one-level-at-a-time list). */
  let picked = $state<string | null>(untrack(() => (onselect ? null : file)));
  let lastFile = $state<string | null>(untrack(() => file));
  /** The row to draw as selected: the panel's highlight follows the centre's tab, never its own state. */
  let selected = $derived(onselect ? file : picked);
  let branchError = $state<string | null>(null);
  /** What the list and the diff show while they load (S9): a first-load skeleton, or the bar over data. */
  let busy = $state(newLoad());
  let view = $derived(loadView(busy));
  let split = $state(localStorage.getItem("hydro.split") === "1");
  let narrow = $derived(compact);

  /** Skeleton row widths, matching the shape of a changed file (icon, name, +, −). */
  const SKELETON_ROWS = [99, 77, 114, 88, 128, 70, 106, 93, 118, 80];
  /** Skeleton diff lines: a line number and its code, some of them blank. */
  const SKELETON_DIFF = [60, 97, 134, 0, 208, 245, 282, 319, 356, 93, 0, 167, 204, 241];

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
    beginLoad(busy);
    try {
      const d = await api<Diff>(token, "GET", `/spaces/${spaceId}/git/diff?${q}`);
      if (mine !== requestSeq) return;
      diff = d;
      if (!onselect && !d.files.some((f) => f.path === picked)) picked = narrow ? null : (d.files[0]?.path ?? null);
      finishLoad(busy);
    } catch (e) {
      if (mine !== requestSeq) return;
      // A failure keeps whatever was already on screen; the reason and "Reintentar" replace it only when it was empty.
      finishLoad(busy, errorMessage(e));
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
      resetLoad(busy);
      diff = null;
      // The centre's tab keeps the file it was opened on; the directory listing picks again on reload.
      picked = onselect ? null : lastFile;
      branches = null;
      base = "";
      head = "";
      load();
      loadBranches();
    });
  });

  // The centre's Changes tab picks the file the right panel handed it; a click inside the centre selects in place.
  $effect(() => {
    if (!onselect && file !== lastFile) {
      lastFile = file;
      picked = file;
    }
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

  function choose(path: string) {
    if (onselect) onselect(path);
    else picked = path;
  }

  const sources: [Source, string][] = [
    ["worktree", "Árbol de trabajo"],
    ["staged", "Preparados"],
    ["refs", "Comparar"],
  ];
</script>

{#snippet fileRow(f: FileDiff)}
  {@const mark = gitMark(f.kind)}
  {@const p = splitPath(f.path)}
  <button class="row" class:active={f.path === selected} onclick={() => choose(f.path)} title={f.old_path ? `${f.old_path} → ${f.path}` : f.path}>
    <Icon name={fileIcon(f.path)} size={16} />
    <span class="path"><span class="nm {mark.tone}">{p.name}</span>{#if p.dir}<span class="dir">{p.dir.slice(0, -1)}</span>{/if}</span>
    <span class="st {mark.tone}">{mark.letter}</span>
    <span class="plus">+{f.additions}</span><span class="minus">−{f.deletions}</span>
  </button>
{/snippet}

<div class="changes" class:viewing={!onselect && selected !== null} class:only-list={!!onselect}>
  <div class="list">
    {#if view.bar}<LoadBar label="Cargando cambios" />{/if}
    <div class="toolbar">
      <div class="segmented" role="group" aria-label="Cambios que mostrar">
        {#each sources as [s, label]}
          <button class:on={source === s} aria-pressed={source === s} onclick={() => (source = s)}>{label}</button>
        {/each}
      </div>
      <span class="grow"></span>
      <button class="icon-btn sm" onclick={load} disabled={busy.loading} title="Actualizar" aria-label="Actualizar">{busy.loading ? "…" : "↻"}</button>
    </div>
    {#if source === "refs"}
      <div class="refs">
        <Icon name="i-branch" size={16} />
        <select bind:value={base} aria-label="Rama base">
          {#each [...(branches?.local ?? []), ...(branches?.remote ?? [])] as b}<option value={b}>{b}</option>{/each}
        </select>
        <span>…</span>
        <select bind:value={head} aria-label="Rama final">
          {#each [...(branches?.local ?? []), ...(branches?.remote ?? [])] as b}<option value={b}>{b}</option>{/each}
        </select>
      </div>
      {#if branchError}<div class="alert">No se pueden listar las ramas: {branchError}</div>{/if}
    {/if}
    {#if view.reason}
      <div class="loaderror" role="alert">
        <Icon name="i-close" size={20} />
        <div class="what">No se pudieron cargar los cambios</div>
        <p class="why">{view.reason}</p>
        <button class="btn tonal sm" onclick={load}>↻ Reintentar</button>
      </div>
    {:else if view.skeleton}
      <div class="files" aria-busy="true">
        {#each SKELETON_ROWS as w, i (i)}
          <div class="skrow"><Skeleton width={15} height={15} /><Skeleton width={w} height={10} /><span class="grow"></span><Skeleton width={26} height={8} /><Skeleton width={12} height={8} /></div>
        {/each}
      </div>
    {:else if diff}
      <dl class="summary" aria-label="Resumen de la rama">
        {#if branches?.current}<dt>Rama</dt><dd title={branches.current}><b>{branches.current}</b></dd>{/if}
        {#if source === "refs"}<dt>Comparar</dt><dd title="{base} … {head}"><b>{base}</b> … <b>{head}</b></dd>{/if}
        <dt>Cambios</dt>
        <dd><b>{diff.files.length} archivo{diff.files.length === 1 ? "" : "s"}</b> <span class="plus">+{totals.add}</span> <span class="minus">−{totals.del}</span></dd>
      </dl>
      {#if diff.truncated}<div class="note">Diff demasiado grande: se muestra solo la primera parte.</div>{/if}
      <div class="sec label-s">{sources.find(([s]) => s === source)?.[1]}<span class="n">{diff.files.length}</span></div>
      <div class="files">
        {#each diff.files as f (f.path)}
          {@render fileRow(f)}
        {:else}
          <div class="empty">Sin cambios.</div>
        {/each}
      </div>
    {/if}
  </div>
  {#if !onselect}
    <div class="view">
      {#if view.bar}<LoadBar label="Cargando diff" />{/if}
      {#if view.skeleton}
        <div class="diffskeleton" aria-busy="true">
          {#each SKELETON_DIFF as w, i (i)}
            <div class="skline"><span class="skn">{i + 1}</span>{#if w}<Skeleton width={w} height={9} />{/if}</div>
          {/each}
        </div>
      {:else if current}
        <header class="diffhead">
          <button class="icon-btn sm back" onclick={() => (picked = null)} aria-label="Volver a los archivos modificados"><Icon name="i-back" size={18} /></button>
          <Icon name={fileIcon(current.path)} size={18} />
          <span class="path label-l" title={current.path}>{current.old_path ? `${current.old_path} → ` : ""}{current.path}</span>
          <span class="plus">+{current.additions}</span><span class="minus">−{current.deletions}</span>
          {#if !narrow}
            <div class="segmented" role="group" aria-label="Diseño del diff">
              <button class:on={!split} aria-pressed={!split} onclick={() => split && toggleSplit()}>Unificado</button>
              <button class:on={split} aria-pressed={split} onclick={() => !split && toggleSplit()} title="Lado a lado" aria-label="Lado a lado"><Icon name="i-split" size={16} /></button>
            </div>
          {/if}
        </header>
        <div class="body">
          <DiffView file={current} split={split && !narrow} />
        </div>
      {:else}
        <div class="placeholder">Selecciona un archivo para revisar sus cambios.</div>
      {/if}
    </div>
  {/if}
</div>

<style>
  .changes { display: grid; grid-template-columns: minmax(240px, 340px) minmax(0, 1fr); height: 100%; min-height: 0; }
  /* The right panel (S11): its list alone; the diff is the centre's job. */
  .changes.only-list { grid-template-columns: minmax(0, 1fr); }
  .list { display: flex; flex-direction: column; border-right: var(--hair); min-width: 0; min-height: 0; }
  /* Compact tools row at the drawer's header height (S8): the sources as a segmented control, refresh at the right. */
  .toolbar { display: flex; align-items: center; gap: 6px; min-height: 40px; padding: 4px 6px 4px 14px; flex: none; }
  .toolbar .segmented { min-width: 0; overflow-x: auto; scrollbar-width: none; }
  .segmented button { white-space: nowrap; }
  .grow { flex: 1; }
  .refs { display: flex; align-items: center; gap: 6px; padding: 0 8px 6px 10px; color: var(--on-surface-variant); }
  .refs select { flex: 1; }
  .refs :global(svg) { width: 14px; height: 14px; flex: none; }
  /* Branch summary: a hairline box of mono key/value lines. */
  .summary { display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 2px 8px; margin: 0 8px 6px; padding: 6px 8px; border: var(--hair); border-radius: var(--r-xs); font: var(--t-meta); color: var(--on-surface-variant); flex: none; }
  .summary dt { color: var(--outline); }
  .summary dd { margin: 0; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .summary b { color: var(--on-surface); font-weight: 500; }
  .sec { display: flex; align-items: center; gap: 6px; height: 26px; padding: 0 8px 0 10px; text-transform: uppercase; color: var(--on-surface-variant); flex: none; }
  .sec .n { font-weight: 500; letter-spacing: 0; color: var(--outline); }
  .files { overflow: auto; flex: 0 1 auto; padding: 0 0 8px; min-height: 0; }
  /* A changed file at --tree-row (26 px) and 13 px, with the drawer's list padding (S8): icon, name then its folder,
     the status letter and right-aligned +/−. The 6 px inset comes out of the row's own width: 100 % plus that margin
     made 306 px inside 294 px, so a horizontal scrollbar clipped the −N column (S9, T9 defect B4). */
  .row { position: relative; display: flex; align-items: center; gap: 7px; width: calc(100% - 12px); height: var(--tree-row); background: transparent; border-radius: var(--r-xs); margin: 0 6px; padding: 0 8px; font: 13px/20px var(--font); text-align: left; white-space: nowrap; }
  .row :global(svg) { width: 15px; height: 15px; flex: none; }
  .row.active { background: var(--row-on); }
  .row.active::before { content: ""; position: absolute; left: 0; top: 0; bottom: 0; width: 2px; background: var(--primary); }
  .row .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* Git's modified files keep the amber (S5), never the waiting violet. */
  .nm.mod { color: var(--git-mod); }
  .nm.new { color: var(--add-fg); }
  .nm.del { color: var(--del-fg); text-decoration: line-through; }
  .nm.conflict { color: var(--del-fg); }
  .dir { margin-left: 6px; font: var(--t-meta); color: var(--outline); }
  .row:hover .dir, .row.active .dir { color: var(--on-surface-variant); }
  .row .plus, .row .minus { min-width: 30px; text-align: right; flex: none; }
  .empty { color: var(--on-surface-variant); padding: 10px 12px; font: var(--t-body); }
  /* First load: rows shaped like the list, then diff lines with their numbers (artboard 14). */
  .skrow { display: flex; align-items: center; gap: 10px; height: var(--tree-row); padding: 0 14px; }
  .skrow .grow { flex: 1; }
  .diffskeleton { padding: 10px 0; overflow: hidden; }
  .skline { display: flex; align-items: center; gap: 14px; height: 20px; padding: 0 14px; }
  .skn { width: 32px; flex: none; text-align: right; color: var(--outline-variant); font: 12px var(--mono); }
  /* Failure: the reason and "Reintentar", centred like the empty states of the review views. */
  .loaderror { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 24px 20px; text-align: center; }
  .loaderror :global(svg) { color: var(--error); }
  .loaderror .what { font: var(--t-body); }
  .loaderror .why { margin: 0; color: var(--on-surface-variant); font: var(--t-meta); overflow-wrap: anywhere; }
  .loaderror .btn { margin-top: 2px; }
  .view { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .diffhead { display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 3px 6px 3px 10px; min-width: 0; flex: none; }
  .diffhead .path { flex: 1; min-width: 0; font: 500 12px/20px var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .back { display: none; margin-left: -4px; }
  .body { flex: 1; min-height: 0; margin: 0 6px 6px; border: var(--hair); border-radius: var(--r-sm); background: var(--surface-lowest); overflow: hidden; }
  @media (max-width: 760px), (pointer: coarse) {
    .row { height: 44px; }
    .icon-btn.sm { width: 40px; height: 40px; }
  }
  @container (max-width: 760px) {
    .changes { grid-template-columns: minmax(0, 1fr); }
    .list { border-right: 0; }
    .view { display: none; }
    .viewing .list { display: none; }
    .viewing .view { display: flex; }
    .back { display: inline-grid; }
  }
</style>
