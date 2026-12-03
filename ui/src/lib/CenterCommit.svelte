<script lang="ts">
  // The centre's commit tab (sidebar-redesign S11): a commit picked in the right panel's Historial, its diff at the full
  // width of the centre — the header, the message, the files and the picked file's diff, reusing History's detail and
  // DiffView. Its own lazy chunk; the tab's ×, Esc or the back button return to the console.
  import { untrack } from "svelte";
  import { api, errorMessage, type CommitDetail, type FileDiff, type Space } from "./api";
  import DiffView from "./DiffView.svelte";
  import Icon from "./Icon.svelte";
  import LoadBar from "./LoadBar.svelte";
  import Skeleton from "./Skeleton.svelte";
  import { gitMark } from "./explorer";
  import { fileIcon } from "./fileIcons";
  import { beginLoad, finishLoad, loadView, newLoad, resetLoad } from "./loading";
  import { splitPath } from "./review";
  import type { CenterReview } from "./centerTabs";

  let { token, space, review, onclose }: { token: string; space: Space; review: CenterReview; onclose: () => void } = $props();

  let sha = $derived(review.view === "commit" ? review.sha : "");

  let detail = $state<CommitDetail | null>(null);
  let file = $state<string | null>(null);
  let spaceId = $derived(space.id);
  let current = $derived<FileDiff | null>(detail?.diff.files.find((f) => f.path === file) ?? null);
  let seq = 0;
  /** S9: a first load draws a skeleton; a reload keeps the commit and shows only the bar. */
  let busy = $state(newLoad());
  let view = $derived(loadView(busy));

  async function fetchCommit(): Promise<CommitDetail> {
    return api<CommitDetail>(token, "GET", `/spaces/${spaceId}/git/commit?${new URLSearchParams({ rev: sha })}`);
  }

  $effect(() => {
    void spaceId;
    void sha;
    untrack(async () => {
      const mine = ++seq;
      detail = null;
      file = null;
      resetLoad(busy);
      beginLoad(busy);
      try {
        const d = await fetchCommit();
        if (mine !== seq) return;
        detail = d;
        file = d.diff.files[0]?.path ?? null;
        finishLoad(busy);
      } catch (e) {
        if (mine === seq) finishLoad(busy, errorMessage(e));
      }
    });
  });

  /** "Reintentar": the same commit again. */
  async function reload() {
    const mine = ++seq;
    beginLoad(busy);
    try {
      const d = await fetchCommit();
      if (mine !== seq) return;
      detail = d;
      file = d.diff.files[0]?.path ?? null;
      finishLoad(busy);
    } catch (e) {
      if (mine === seq) finishLoad(busy, errorMessage(e));
    }
  }

  const when = (iso: string) => {
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? "" : d.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });
  };
</script>

<div class="commitview">
  <header class="top">
    <button class="icon-btn sm back" onclick={onclose} aria-label="Volver a la consola"><Icon name="i-back" size={18} /></button>
    {#if detail}
      <div class="head">
        <h2>{detail.commit.subject}</h2>
        <span class="label-m on-variant"><span class="sha">{detail.commit.short}</span> · {detail.commit.author} · {when(detail.commit.date)} · {detail.diff.files.length} archivo{detail.diff.files.length === 1 ? "" : "s"}</span>
      </div>
    {:else}
      <span class="head"><span class="sha">{sha.slice(0, 7)}</span></span>
    {/if}
  </header>
  {#if view.bar}<LoadBar label="Cargando commit" />{/if}
  {#if view.reason}
    <div class="loaderror" role="alert">
      <Icon name="i-close" size={20} />
      <div class="what">No se pudo cargar el commit</div>
      <p class="why">{view.reason}</p>
      <button class="btn tonal sm" onclick={reload}><Icon name="i-refresh" size={15} /> Reintentar</button>
    </div>
  {:else if view.skeleton}
    <div class="commitskeleton" aria-busy="true">
      <div class="skhead"><Skeleton width={300} height={14} /><Skeleton width={220} height={9} /></div>
      <div class="skbody"><DiffView file={null} loading split={false} /></div>
    </div>
  {:else if detail}
    {#if detail.commit.body}<pre class="body">{detail.commit.body}</pre>{/if}
    <div class="cols">
      <div class="files">
        {#if detail.diff.truncated}<div class="note">Diff demasiado grande: se muestra solo la primera parte.</div>{/if}
        {#each detail.diff.files as f (f.path)}
          {@const mark = gitMark(f.kind)}
          {@const p = splitPath(f.path)}
          <button class="row" class:active={f.path === file} onclick={() => (file = f.path)} title={f.old_path ? `${f.old_path} → ${f.path}` : f.path}>
            <Icon name={fileIcon(f.path)} size={16} />
            <span class="path"><span class="nm">{p.name}</span>{#if p.dir}<span class="dir">{p.dir.slice(0, -1)}</span>{/if}</span>
            <span class="st {mark.tone}">{mark.letter}</span>
            <span class="plus">+{f.additions}</span><span class="minus">−{f.deletions}</span>
          </button>
        {:else}
          <div class="empty">Sin cambios en archivos.</div>
        {/each}
      </div>
      <div class="view">
        {#if current}
          <div class="filebar"><Icon name={fileIcon(current.path)} size={18} /><span class="path label-l" title={current.path}>{current.path}</span></div>
          <div class="diffbody"><DiffView file={current} split={false} /></div>
        {:else}
          <div class="placeholder">Selecciona un archivo.</div>
        {/if}
      </div>
    </div>
  {:else}
    <div class="placeholder">Cargando…</div>
  {/if}
</div>

<style>
  .commitview { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .top { display: flex; align-items: flex-start; gap: 6px; padding: 6px 10px; border-bottom: var(--hair); flex: none; min-width: 0; }
  .top h2 { margin: 0 0 2px; font: var(--t-title); overflow-wrap: anywhere; }
  .top .label-m { font-weight: 400; }
  .head { display: flex; flex-direction: column; min-width: 0; }
  .sha { font: var(--t-meta); color: var(--on-surface-variant); }
  .body { margin: 0; padding: 8px 10px; white-space: pre-wrap; font: var(--t-meta); color: var(--on-surface-variant); border-bottom: var(--hair); max-height: 30%; overflow: auto; flex: none; }
  .cols { display: grid; grid-template-columns: minmax(220px, 300px) 1fr; flex: 1; min-height: 0; }
  .files { overflow: auto; border-right: var(--hair); padding: 4px 0; min-width: 0; }
  .row { position: relative; display: flex; align-items: center; gap: 6px; width: 100%; height: var(--row); background: transparent; border-radius: 0; padding: 0 8px 0 14px; font: var(--t-body); text-align: left; white-space: nowrap; min-width: 0; }
  .row :global(svg) { width: 14px; height: 14px; flex: none; }
  .row.active { background: var(--row-on); }
  .row.active::before { content: ""; position: absolute; left: 0; top: 0; bottom: 0; width: 2px; background: var(--primary); }
  .row .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .row .plus, .row .minus { min-width: 30px; text-align: right; flex: none; }
  .dir { margin-left: 6px; font: var(--t-meta); color: var(--outline); }
  .row:hover .dir, .row.active .dir { color: var(--on-surface-variant); }
  .view { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .filebar { display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 3px 10px; min-width: 0; flex: none; }
  .filebar .path { font: 500 12px/20px var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .diffbody { flex: 1; min-height: 0; margin: 0 6px 6px; border: var(--hair); border-radius: var(--r-sm); background: var(--surface-lowest); overflow: hidden; }
  .empty { color: var(--on-surface-variant); padding: 10px 12px; font: var(--t-body); }
  .placeholder { display: grid; place-items: center; height: 100%; color: var(--on-surface-variant); }
  /* First-load skeleton (S9): the commit head over a diff-shaped body. */
  .commitskeleton { display: flex; flex-direction: column; min-height: 0; overflow: hidden; }
  .skhead { display: flex; flex-direction: column; gap: 8px; padding: 12px 14px; border-bottom: var(--hair); }
  .skbody { flex: 1; min-height: 0; overflow: hidden; }
  /* Failure: the reason and "Reintentar", centred. */
  .loaderror { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 24px 20px; text-align: center; }
  .loaderror :global(svg) { color: var(--error); }
  .loaderror .what { font: var(--t-body); }
  .loaderror .why { margin: 0; color: var(--on-surface-variant); font: var(--t-meta); overflow-wrap: anywhere; }
  .loaderror .btn { margin-top: 2px; }
  @media (max-width: 760px), (pointer: coarse) {
    .row { height: 44px; }
    .icon-btn.sm { width: 40px; height: 40px; }
  }
  @container (max-width: 760px) {
    .cols { grid-template-columns: minmax(0, 1fr); }
    .files { border-right: 0; }
  }
</style>
