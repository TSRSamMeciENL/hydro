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
    onlyDiff = false,
    onopen,
  }: {
    token: string;
    space: Space;
    compact?: boolean;
    /** The file the centre's Changes tab opens on (handed over by the right panel, S11). */
    file?: string | null;
    /** On a wide desktop the right panel is a list: a row hands its file to the centre instead of opening a diff. */
    onselect?: (path: string) => void;
    /** The right panel is open on Cambios: the centre keeps only the diff, its header and the file actions. */
    onlyDiff?: boolean;
    /** "Abrir en el editor": opens the file in a centre tab. */
    onopen?: (path: string) => void;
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
  /** The branch the panel's footer names: the repository's current one, from the branch list. */
  let branchName = $derived(branches?.current ?? null);
  /** What the list and the diff show while they load (S9): a first-load skeleton, or the bar over data. */
  let busy = $state(newLoad());
  let view = $derived(loadView(busy));
  let split = $state(localStorage.getItem("hydro.split") === "1");
  let narrow = $derived(compact);
  /** The header's ⋯ menu (artboard 02): the one view option the mockup's five header pieces leave out. */
  let more = $state(false);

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

  /** The ⋯ menu's two layouts: the same kept preference the diff header toggles. */
  function setSplit(on: boolean) {
    if (on !== split) toggleSplit();
    more = false;
  }

  function choose(path: string) {
    if (onselect) onselect(path);
    else picked = path;
  }

  /** The header's previous/next file (artboard 02), wrapping around the changed files. */
  function step(delta: number) {
    const files = diff?.files ?? [];
    if (!files.length) return;
    const i = Math.max(0, files.findIndex((f) => f.path === selected));
    choose(files[(i + delta + files.length) % files.length].path);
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
    <Icon name={fileIcon(f.path)} size={15} />
    <span class="path"><span class="nm {mark.tone}">{p.name}</span><span class="dir">{p.dir ? p.dir.slice(0, -1) : "./"}</span></span>
    <span class="meta"><span class="plus">+{f.additions}</span><span class="minus">−{f.deletions}</span><span class="st {mark.tone}">{mark.letter}</span></span>
  </button>
{/snippet}

<div class="changes" class:viewing={!onselect && selected !== null} class:only-list={!!onselect} class:only-diff={onlyDiff}>
  {#if !onlyDiff}
  <div class="list">
    {#if onselect}
      <!-- The right panel's own head (S8, artboard 02): 44 px, the diff glyph, how many files changed, refresh, ⋯. -->
      <div class="rhead">
        <Icon name="i-diff" size={15} />
        <b>Cambios</b>
        {#if diff}<span class="n">{diff.files.length}</span>{/if}
        <span class="grow"></span>
        <button class="icon-btn sm" onclick={load} disabled={busy.loading} title="Actualizar" aria-label="Actualizar"><Icon name="i-refresh" size={15} /></button>
        <button class="icon-btn sm" title="Más" aria-label="Más" aria-haspopup="menu" aria-expanded={more} onclick={() => (more = !more)}><Icon name="i-more" size={15} /></button>
      </div>
      {#if more}
        <div class="vmenu" role="menu" aria-label="Diseño del diff" tabindex="-1" onkeydown={(ev) => ev.key === "Escape" && (more = false)} onfocusout={(ev) => !ev.currentTarget.contains(ev.relatedTarget as Node) && (more = false)}>
          <button role="menuitem" tabindex="-1" class:on={!split} onclick={() => setSplit(false)}><Icon name="i-diff" size={16} />Vista unificada</button>
          <button role="menuitem" tabindex="-1" class:on={split} onclick={() => setSplit(true)}><Icon name="i-split" size={16} />Vista lado a lado</button>
        </div>
      {/if}
    {/if}
    {#if view.bar}<LoadBar label="Cargando cambios" />{/if}
    <div class="toolbar">
      <div class="segmented" role="group" aria-label="Cambios que mostrar">
        {#each sources as [s, label]}
          <button class:on={source === s} aria-pressed={source === s} onclick={() => (source = s)}>{label}</button>
        {/each}
      </div>
      {#if !onselect}
        <!-- The centre and the phone have no header of their own: the reload stays beside the sources. -->
        <span class="grow"></span>
        <button class="icon-btn sm" onclick={load} disabled={busy.loading} title="Actualizar" aria-label="Actualizar"><Icon name="i-refresh" size={15} /></button>
      {/if}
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
        <button class="btn tonal sm" onclick={load}><Icon name="i-refresh" size={15} /> Reintentar</button>
      </div>
    {:else if view.skeleton}
      <div class="files" aria-busy="true">
        {#each SKELETON_ROWS as w, i (i)}
          <div class="skrow"><Skeleton width={15} height={15} /><Skeleton width={w} height={10} /><span class="grow"></span><Skeleton width={26} height={8} /><Skeleton width={12} height={8} /></div>
        {/each}
      </div>
    {:else if diff}
      {#if diff.truncated}<div class="note">Diff demasiado grande: se muestra solo la primera parte.</div>{/if}
      <div class="files">
        {#each diff.files as f (f.path)}
          {@render fileRow(f)}
        {:else}
          <div class="empty">Sin cambios.</div>
        {/each}
      </div>
    {/if}
    {#if onselect && branchName}
      <!-- The panel's footer (artboard 02 `.rfoot`): the branch and the totals of what changed. -->
      <footer class="rfoot">
        <Icon name="i-branch" size={13} />
        <span class="branch">{branchName}</span>
        <span class="grow"></span>
        {#if diff}<span class="plus">+{totals.add}</span><span class="minus">−{totals.del}</span>{/if}
      </footer>
    {/if}
  </div>
  {/if}
  {#if !onselect}
    <div class="view">
      {#if view.bar}<LoadBar label="Cargando diff" />{/if}
      {#if view.skeleton}
        <div class="diffskeleton" aria-busy="true">
          {#each SKELETON_DIFF as w, i (i)}
            <div class="skline"><span class="skn">{i + 1}</span>{#if w}<Skeleton width={w} height={9} />{/if}</div>
          {/each}
        </div>
      {:else if view.reason}
        <div class="loaderror" role="alert">
          <Icon name="i-close" size={20} />
          <div class="what">No se pudieron cargar los cambios</div>
          <p class="why">{view.reason}</p>
          <button class="btn tonal sm" onclick={load}><Icon name="i-refresh" size={15} /> Reintentar</button>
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
          {#if onlyDiff}
            <button class="icon-btn sm" aria-label="Archivo anterior" title="Archivo anterior" onclick={() => step(-1)}><Icon name="i-up" size={15} /></button>
            <button class="icon-btn sm next" aria-label="Archivo siguiente" title="Archivo siguiente" onclick={() => step(1)}><Icon name="i-up" size={15} /></button>
            {#if onopen}<button class="icon-btn sm" aria-label="Abrir en el editor" title="Abrir en el editor" onclick={() => onopen(current.path)}><Icon name="i-external" size={15} /></button>{/if}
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
  /* The right panel is open on Cambios: no second list, the diff takes the whole centre. */
  .changes.only-diff { grid-template-columns: minmax(0, 1fr); }
  .list { display: flex; flex-direction: column; border-right: var(--hair); min-width: 0; min-height: 0; position: relative; }
  /* The panel's own head (S8, artboard 02 `.rhead`): the drawer's brand-row height, the glyph, the title, its count. */
  .rhead { display: flex; align-items: center; gap: 8px; height: 44px; padding: 0 6px 0 14px; border-bottom: var(--hair); color: var(--on-surface-variant); flex: none; min-width: 0; }
  .rhead b { font-size: 13.5px; font-weight: 600; color: var(--on-surface); }
  .rhead .n { height: 16px; min-width: 16px; padding: 0 5px; border-radius: var(--r-full); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10.5px/16px var(--mono); text-align: center; }
  /* The ⋯ menu (artboard 02): one surface for both popovers, the layout in use marked. */
  .vmenu { position: absolute; z-index: 20; top: 42px; right: 6px; min-width: 190px; padding: 4px; background: var(--surface-high); border: var(--hair); border-radius: var(--r-sm); box-shadow: var(--shadow-pop); }
  .vmenu button { display: flex; align-items: center; gap: 10px; width: 100%; height: 32px; padding: 0 10px; border-radius: var(--r-xs); background: transparent; text-align: left; font: var(--t-body); font-weight: 400; color: var(--on-surface); }
  .vmenu button:hover, .vmenu button:focus-visible { background: var(--row-on); box-shadow: none; }
  .vmenu button.on { color: var(--primary); }
  .vmenu :global(svg) { width: 16px; height: 16px; flex: none; }
  /* Tools row: the sources as the mockup's segmented pill, then the reload in the head above. */
  .toolbar { display: flex; align-items: center; gap: 6px; padding: 10px 12px 6px; flex: none; }
  .toolbar .segmented { min-width: 0; overflow-x: auto; scrollbar-width: none; }
  .segmented button { white-space: nowrap; }
  .grow { flex: 1; }
  .refs { display: flex; align-items: center; gap: 6px; padding: 0 8px 6px 10px; color: var(--on-surface-variant); }
  .refs select { flex: 1; }
  .refs :global(svg) { width: 14px; height: 14px; flex: none; }
  /* The footer (artboard 02 `.rfoot`): 34 px, the branch on its glyph and the totals at the right. */
  .rfoot { display: flex; align-items: center; gap: 8px; height: 34px; padding: 0 14px; border-top: var(--hair); color: var(--on-surface-variant); font: 11.5px/16px var(--mono); white-space: nowrap; overflow: hidden; flex: none; margin-top: auto; }
  .rfoot .branch { overflow: hidden; text-overflow: ellipsis; }
  .files { overflow: auto; flex: 0 1 auto; padding: 0 0 8px; min-height: 0; }
  /* A changed file at --tree-row (26 px) and 13 px, with the drawer's list padding (S8): icon, name then its folder,
     the status letter and right-aligned +/−. The 6 px inset comes out of the row's own width: 100 % plus that margin
     made 306 px inside 294 px, so a horizontal scrollbar clipped the −N column (S9, T9 defect B4). */
  .row { position: relative; display: flex; align-items: center; gap: 7px; width: calc(100% - 12px); height: var(--tree-row); background: transparent; border-radius: var(--r-xs); margin: 0 6px; padding: 0 8px; font: 13px/20px var(--font); text-align: left; white-space: nowrap; }
  .row :global(svg) { width: 15px; height: 15px; flex: none; }
  .row.active { background: var(--row-on); }
  .row.active::before { content: ""; position: absolute; left: 0; top: 0; bottom: 0; width: 2px; background: var(--primary); }
  .row .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* The row's right end (artboard 02 `.meta`): +N, −N and the letter, in that order. */
  .row .meta { display: flex; align-items: center; gap: 8px; flex: none; font: 11px/16px var(--mono); color: var(--outline); }
  /* Git's modified files keep the amber (S5), never the waiting violet. */
  .nm.mod { color: var(--git-mod); }
  .nm.new { color: var(--add-fg); }
  .nm.del { color: var(--del-fg); text-decoration: line-through; }
  .nm.conflict { color: var(--del-fg); }
  .dir { margin-left: 6px; font: 12px/16px var(--font); color: var(--outline); }
  .row:hover .dir, .row.active .dir { color: var(--on-surface-variant); }
  .row .plus, .row .minus { flex: none; }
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
  .next :global(svg) { rotate: 180deg; }
  /* The diff runs edge to edge under its header (artboard 02), not inside a second bordered card. */
  .body { flex: 1; min-height: 0; background: var(--surface-lowest); overflow: hidden; }
  @media (max-width: 760px), (pointer: coarse) {
    .row { height: 44px; }
    .icon-btn.sm { width: 40px; height: 40px; }
    /* The phone's Revisión list (artboard 08 screen 4): each changed file is a 12 px card on the panel surface,
       its name over the folder, the totals and the letter at the right. */
    .files { display: flex; flex-direction: column; gap: 6px; padding: 2px 8px 8px; }
    .row { width: 100%; height: auto; min-height: 52px; margin: 0; padding: 6px 10px; gap: 10px; border: 1px solid var(--panel-line); border-radius: var(--r-md); background: var(--panel-bg); align-items: flex-start; }
    .row :global(svg) { width: 17px; height: 17px; margin-top: 2px; }
    .row.active { background: var(--row-on); }
    .row.active::before { display: none; }
    .row .path { display: flex; flex-direction: column; align-items: flex-start; gap: 0; }
    .row .nm { font-size: 14px; line-height: 18px; max-width: 100%; overflow: hidden; text-overflow: ellipsis; }
    .row .dir { margin-left: 0; font: 11px/14px var(--font); }
    .row .meta { margin-top: 2px; }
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
