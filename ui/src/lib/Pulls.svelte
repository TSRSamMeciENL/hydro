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
    <div class="toolbar">
      <div class="segmented" role="group" aria-label="Estado de los PR">
        {#each states as [s, label]}
          <button class:on={prState === s} aria-pressed={prState === s} onclick={() => (prState = s)}>{label}</button>
        {/each}
      </div>
      <span class="grow"></span>
      {#if list?.repo}<span class="chip repo" title={list.repo}><Icon name="i-pr" size={16} /><span>{list.repo}</span></span>{/if}
      <button class="icon-btn sm" onclick={load} disabled={busy.loading} title="Actualizar" aria-label="Actualizar">{busy.loading ? "…" : "↻"}</button>
    </div>
    {#if view.bar}<LoadBar label="Cargando pull requests" />{/if}
    {#if view.reason}
      <div class="loaderror" role="alert">
        <Icon name="i-close" size={20} />
        <div class="what">No se pudieron cargar los PRs</div>
        <p class="why">{view.reason}</p>
        <button class="btn tonal sm" onclick={load}>↻ Reintentar</button>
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
            <span class="state {pr.draft ? 'draft' : pr.state}"><Icon name={pr.state === "closed" && !pr.draft ? "i-close" : "i-pr"} size={16} />{pr.draft ? "draft" : pr.state}</span>
            <span class="main">
              <span class="title">{pr.title}<span class="num">#{pr.number}</span></span>
              <span class="meta">{pr.author} · <span class="mono">{pr.head} → {pr.base}</span> · {ago(pr.updated_at)}</span>
            </span>
            <Icon name="i-chev" size={16} />
          </button>
        {:else}
          <div class="empty">No hay PR{prState === "all" ? "" : prState === "open" ? " abiertos" : " cerrados"}.</div>
        {/each}
      </div>
    {:else if view.bar}
      <div class="empty">Cargando…</div>
    {/if}
  </div>
{/if}

<style>
  .pulls { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  /* Compact tools row (artboard 07): the state filter as a segmented control, the repo chip, refresh. */
  .toolbar { display: flex; align-items: center; gap: 6px; min-height: 32px; padding: 4px 6px 4px 10px; min-width: 0; flex: none; }
  .grow { flex: 1; }
  .repo { height: 20px; padding: 0 6px; min-width: 0; overflow: hidden; font: var(--t-meta); }
  .repo :global(svg) { width: 14px; height: 14px; flex: none; }
  .repo span { overflow: hidden; text-overflow: ellipsis; }
  .list { overflow: auto; flex: 0 1 auto; min-height: 0; border-top: var(--hair); }
  /* A pull request: state chip (colour + word) over two lines, title + number, author · branches · age. */
  .pr { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 48px; text-align: left; background: transparent; border-radius: 0; padding: 4px 8px 4px 10px; color: var(--outline); border-bottom: var(--hair); }
  .pr > :global(svg) { width: 14px; height: 14px; flex: none; }
  .main { display: flex; flex-direction: column; min-width: 0; flex: 1; }
  .title { font: var(--t-body); color: var(--on-surface); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { font: var(--t-meta); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .num { margin-left: 4px; font: var(--t-meta); color: var(--outline); }
  .pr:hover .meta, .pr:hover .num { color: var(--on-surface-variant); }
  .mono { font: var(--t-meta); }
  .state { display: inline-flex; align-items: center; gap: 4px; min-width: 64px; height: 18px; padding: 0 6px 0 4px; border-radius: var(--r-xs); font: 600 11px/1 var(--mono); flex: none; }
  .state :global(svg) { width: 12px; height: 12px; flex: none; }
  .state.open { background: var(--done-container); color: var(--done); }
  .state.merged { background: var(--merged-bg); color: var(--merged); }
  .state.closed { background: var(--closed-bg); color: var(--error); }
  .state.draft { background: transparent; border: 1px dashed var(--outline); color: var(--on-surface-variant); }
  .empty { color: var(--on-surface-variant); padding: 10px 12px; font: var(--t-body); }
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
    .pr { min-height: 52px; }
    .icon-btn.sm { width: 40px; height: 40px; }
  }
</style>
