<script lang="ts">
  import { untrack } from "svelte";
  import { api, errorMessage, type PullList, type Space } from "./api";
  import PrView from "./PrView.svelte";
  import Icon from "./Icon.svelte";
  import LoadBar from "./LoadBar.svelte";
  import Skeleton from "./Skeleton.svelte";
  import { beginLoad, finishLoad, loadView, newLoad, resetLoad } from "./loading";

  let {
    token,
    space,
    compact = false,
    onopenpr,
  }: {
    token: string;
    space: Space;
    compact?: boolean;
    /** On a wide desktop the right panel is a list: a pull request opens its "#N" tab in the centre (S11). */
    onopenpr?: (number: number) => void;
  } = $props();

  let prState = $state<"open" | "closed" | "all">("open");
  let list = $state<PullList | null>(null);
  let opened = $state<number | null>(null);
  let spaceId = $derived(space.id);
  let seq = 0;
  /** S9: a first load draws the skeleton, a reload keeps the list and shows only the bar. */
  let busy = $state(newLoad());
  let view = $derived(loadView(busy));

  /** Skeleton PR rows: the state circle, the title and its meta line. */
  const SKELETON_PRS = [198, 154, 227, 176];

  async function load() {
    const mine = ++seq;
    beginLoad(busy);
    try {
      const l = await api<PullList>(token, "GET", `/spaces/${spaceId}/github/prs?state=${prState}`);
      if (mine !== seq) return;
      list = l;
      finishLoad(busy);
    } catch (e) {
      if (mine !== seq) return;
      finishLoad(busy, errorMessage(e));
    }
  }

  $effect(() => {
    void spaceId;
    untrack(() => {
      opened = null;
      list = null;
      resetLoad(busy);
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

  /** A PR opens PrView here (narrow desktop, phone) or its own centre tab on a wide one. */
  function pickPr(n: number) {
    return onopenpr ? onopenpr(n) : (opened = n);
  }

  /** The row's tone: a draft first, then GitHub's state (artboard 04 `.chip.open/.draft/.merged/.closed`). */
  const tone = (pr: { draft: boolean; state: "open" | "closed" | "merged" }) => (pr.draft ? "draft" : pr.state);
  /** The state in words, in Spanish like every label the UI writes. */
  const words: Record<string, string> = { open: "abierto", draft: "borrador", merged: "fusionado", closed: "cerrado" };

  const states: [typeof prState, string][] = [
    ["open", "Abiertos"],
    ["closed", "Cerrados"],
    ["all", "Todos"],
  ];
</script>

{#if opened !== null}
  <PrView {token} {space} {compact} number={opened} onback={() => (opened = null)} />
{:else}
  <div class="pulls">
    {#if onopenpr}
      <!-- The panel's own head (S8, artboard 04 `.rhead`): 44 px, the PR glyph, its title, GitHub and the reload. -->
      <div class="rhead">
        <Icon name="i-pr" size={15} />
        <b>Pull requests</b>
        <span class="grow"></span>
        {#if list?.repo}
          <a class="icon-btn sm" href="https://github.com/{list.repo}/pulls" target="_blank" rel="noopener noreferrer" title="Abrir en GitHub" aria-label="Abrir en GitHub"><Icon name="i-external" size={15} /></a>
        {/if}
        <button class="icon-btn sm" onclick={load} disabled={busy.loading} title="Actualizar" aria-label="Actualizar"><Icon name="i-refresh" size={15} /></button>
      </div>
    {/if}
    <div class="tools">
      <div class="segmented" role="group" aria-label="Estado de los PR">
        {#each states as [s, label]}
          <button class:on={prState === s} aria-pressed={prState === s} onclick={() => (prState = s)}>{label}</button>
        {/each}
      </div>
      {#if !onopenpr}
        <span class="grow"></span>
        <button class="icon-btn sm" onclick={load} disabled={busy.loading} title="Actualizar" aria-label="Actualizar"><Icon name="i-refresh" size={15} /></button>
      {/if}
    </div>
    {#if view.bar}<LoadBar label="Cargando pull requests" />{/if}
    {#if view.reason}
      <div class="loaderror" role="alert">
        <Icon name="i-close" size={20} />
        <div class="what">No se pudieron cargar los PRs</div>
        <p class="why">{view.reason}</p>
        <button class="btn tonal sm" onclick={load}><Icon name="i-refresh" size={15} /> Reintentar</button>
      </div>
    {:else if view.skeleton}
      <div class="list" aria-busy="true">
        {#each SKELETON_PRS as w, i (i)}
          <div class="skpr"><Skeleton width={16} height={16} shape="circle" /><div class="skcol"><Skeleton width={w} height={10} /><div class="skmeta"><Skeleton width={28} height={8} /><Skeleton width={52} height={14} /><Skeleton width={36} height={8} /></div></div></div>
        {/each}
      </div>
    {:else if list}
      <div class="list">
        {#each list.prs as pr (pr.number)}
          <button class="pr" onclick={() => pickPr(pr.number)} title="#{pr.number} {pr.title}">
            <span class="icon {tone(pr)}"><Icon name={pr.state === "merged" ? "i-merge" : "i-pr"} size={16} /></span>
            <span class="main">
              <span class="title">{pr.title}</span>
              <span class="meta">
                <span class="num">#{pr.number}</span>
                <span class="tag {tone(pr)}">{words[tone(pr)]}</span>
                <span class="author">{pr.author}</span>
                <span class="br">{pr.head} → {pr.base}</span>
                <span class="ago">{ago(pr.updated_at)}</span>
              </span>
            </span>
          </button>
        {:else}
          <div class="empty">No hay PR{prState === "all" ? "" : prState === "open" ? " abiertos" : " cerrados"}.</div>
        {/each}
      </div>
    {:else if view.bar}
      <div class="empty">Cargando…</div>
    {/if}
    {#if onopenpr && list?.repo}
      <footer class="rfoot">{list.repo}</footer>
    {/if}
  </div>
{/if}

<style>
  .pulls { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  /* The panel's own head (S8, artboard 04 `.rhead`) at the drawer's brand-row height. */
  .rhead { display: flex; align-items: center; gap: 8px; height: 44px; padding: 0 6px 0 14px; border-bottom: var(--hair); color: var(--on-surface-variant); flex: none; min-width: 0; }
  .rhead b { font-size: 13.5px; font-weight: 600; color: var(--on-surface); }
  /* The state filter (artboard 04): the segmented pill above the list. */
  .tools { display: flex; align-items: center; gap: 6px; padding: 10px 12px 6px; flex: none; }
  .grow { flex: 1; }
  .list { overflow: auto; flex: 0 1 auto; min-height: 0; }
  /* A pull request (artboard 04 `.crow`): its state glyph, the title, then #N, the state in words, the author, the
     branches and the age on a mono line. */
  .pr { display: flex; gap: 10px; align-items: flex-start; width: calc(100% - 12px); margin: 0 6px; padding: 8px 10px; text-align: left; background: transparent; border-radius: var(--r-xs); color: var(--on-surface-variant); }
  .pr:hover { background: var(--hover); }
  .pr .icon { margin-top: 1px; flex: none; }
  .pr .icon :global(svg) { width: 16px; height: 16px; }
  /* State = colour + word (never colour alone). */
  .pr .icon.open { color: var(--done); }
  .pr .icon.merged { color: var(--merged); }
  .pr .icon.closed { color: var(--error); }
  .pr .icon.draft { color: var(--outline); }
  .main { display: flex; flex-direction: column; gap: 2px; min-width: 0; flex: 1; }
  .title { font: 13px/18px var(--font); color: var(--on-surface); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { display: flex; align-items: center; gap: 8px; min-width: 0; font: 11.5px/16px var(--mono); color: var(--outline); white-space: nowrap; overflow: hidden; }
  .num, .ago { flex: none; }
  /* At the panel's 296 px the author and the branches give way, never #N or the state. */
  .author, .br { flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .pr:hover .meta { color: var(--on-surface-variant); }
  .tag { flex: none; height: 18px; padding: 0 7px; border-radius: var(--r-full); font: 600 11px/18px var(--font); }
  .tag.open { background: var(--add-bg); color: var(--done); }
  .tag.draft { background: var(--surface-highest); color: var(--on-surface-variant); }
  .tag.merged { background: var(--merged-bg); color: var(--merged); }
  .tag.closed { background: var(--closed-bg); color: var(--error); }
  .empty { color: var(--on-surface-variant); padding: 10px 12px; font: var(--t-body); }
  /* The panel's footer (artboard 04 `.rfoot`): 34 px, the repository the PRs come from. */
  .rfoot { margin-top: auto; display: flex; align-items: center; gap: 8px; height: 34px; padding: 0 14px; border-top: var(--hair); color: var(--on-surface-variant); font: 11.5px/16px var(--mono); white-space: nowrap; overflow: hidden; flex: none; }
  /* First-load skeleton of a PR row (S9): state circle, title, then the meta chips. */
  .skpr { display: flex; gap: 10px; padding: 9px 12px; }
  .skcol { flex: 1; display: flex; flex-direction: column; gap: 7px; padding-top: 2px; }
  .skmeta { display: flex; gap: 8px; }
  /* Failure: the reason and "Reintentar", centred. */
  .loaderror { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 24px 20px; text-align: center; }
  .loaderror :global(svg) { color: var(--error); }
  .loaderror .what { font: var(--t-body); }
  .loaderror .why { margin: 0; color: var(--on-surface-variant); font: var(--t-meta); overflow-wrap: anywhere; }
  .loaderror .btn { margin-top: 2px; }
  @media (max-width: 760px), (pointer: coarse) {
    /* The phone's Revisión list (artboard 08 screen 4): each pull request is a 12 px card on the panel surface. */
    .list { display: flex; flex-direction: column; gap: 6px; padding: 2px 8px 8px; }
    .pr { width: 100%; margin: 0; min-height: 52px; padding: 8px 10px; border: 1px solid var(--panel-line); border-radius: var(--r-md); background: var(--panel-bg); }
    .title { font-size: 14px; line-height: 18px; }
    .icon-btn.sm { width: 40px; height: 40px; }
  }
</style>
