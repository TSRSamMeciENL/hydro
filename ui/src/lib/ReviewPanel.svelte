<script lang="ts">
  // The wide desktop's review panel (hydro-floating S1): the Revisión rail is always visible at the far right — the 44 px
  // column of Archivos/Cambios/Historial/PRs icons — and the panel body opens to its left. Loaded right after the shell
  // paints; the panel itself (its width and border) stays in App.svelte.
  import type { Component } from "svelte";
  import { errorMessage, type Space } from "./api";
  import { changesTab, commitTab, prTab, type CenterReview } from "./centerTabs";
  import { RAIL_ICON, type View } from "./panels";
  import type { CenterFiles } from "./tabs";
  import Icon from "./Icon.svelte";

  let {
    views,
    panel,
    collapsed,
    rail = false,
    space,
    token,
    width,
    opened,
    loaders,
    onpick,
    onopen,
    onreview,
    counts = { changes: null, prs: null },
    onrailtoggle,
  }: {
    views: [View, string, string][];
    panel: View;
    collapsed: boolean;
    /** The far-right rail: the four tab icons only. The body draws when this is false. */
    rail?: boolean;
    space: Space | null;
    token: string;
    width: number;
    opened: CenterFiles;
    loaders: Record<View, () => Promise<{ default: Component<any> }>>;
    onpick: (v: View) => void;
    onopen: (path: string) => void;
    /** A wide desktop opens every diff in the centre (S11): Cambios hands over its file, Historial its commit, PRs its
     * pull request. The panel itself stays a list and keeps the highlight. */
    onreview: (r: CenterReview) => void;
    /** The rail's two counts (artboard 01): the changed files and the open pull requests, when known. */
    counts?: { changes?: number | null; prs?: number | null };
    /** The rail's own toggle at the foot: folds or unfolds the panel beside it. */
    onrailtoggle?: () => void;
  } = $props();

  /** The badge of a rail tab: Cambios' count on --primary, PRs' on the neutral tone, nothing when it is not known. */
  function badge(v: View): number | null {
    const n = v === "changes" ? counts.changes : v === "prs" ? counts.prs : null;
    return typeof n === "number" && n > 0 ? n : null;
  }
</script>

{#if rail}
  <!-- The rail is always drawn, even while the panel is folded: one icon per review tab, its label in aria-label/title. -->
  <div class="rrail" role="tablist" aria-label="Revisión" aria-orientation="vertical">
    {#each views as [v, label, icon]}
      <button
        class="rbtn"
        class:on={panel === v && !collapsed}
        role="tab"
        aria-selected={panel === v}
        aria-expanded={panel === v ? !collapsed : undefined}
        title={label}
        aria-label={label}
        onclick={() => onpick(v)}
      >
        <Icon name={icon} size={RAIL_ICON} />
        {#if badge(v) !== null}
          <span class="rbadge" class:p={v === "changes"} aria-hidden="true">{badge(v)}</span>
          <span class="sr">{badge(v)} {v === "changes" ? "archivos cambiados" : "pull requests abiertas"}</span>
        {/if}
      </button>
    {/each}
    {#if onrailtoggle}
      <button class="rbtn foot" title="Mostrar u ocultar la Revisión" aria-label="Mostrar u ocultar la Revisión" aria-expanded={!collapsed} onclick={onrailtoggle}>
        <Icon name="i-panel-r" size={RAIL_ICON} />
      </button>
    {/if}
  </div>
{:else}
  <div class="panel-body">
    {#if space}
      {#key panel}
        {#await loaders[panel]()}
          <div class="placeholder">Cargando…</div>
        {:then view}
          {@const centre =
            panel === "changes"
              ? { onselect: (path: string) => onreview(changesTab(path)) }
              : panel === "history"
                ? { onopencommit: (c: { sha: string; short: string; subject: string }) => onreview(commitTab(c)) }
                : panel === "prs"
                  ? { onopenpr: (n: number) => onreview(prTab(n)) }
                  : {}}
          <view.default {token} {space} compact={width < 760} {onopen} {opened} {...centre} />
        {:catch e}
          <div class="alert">{errorMessage(e)}</div>
        {/await}
      {/key}
    {:else}
      <div class="placeholder">Abre un proyecto para revisar aquí sus archivos y cambios.</div>
    {/if}
  </div>
{/if}

<style>
  /* The far-right rail (hydro-floating S1): 32 px square buttons on 16 px line icons, the open one on --surface-high. */
  .rrail { display: flex; flex-direction: column; align-items: center; gap: 4px; height: 100%; padding: 6px 0; overflow: auto; }
  .rbtn { width: 32px; height: 32px; flex: none; display: grid; place-items: center; padding: 0; border-radius: var(--r-xs); background: transparent; color: var(--on-surface-variant); }
  .rbtn:hover { background: var(--hover); color: var(--on-surface); }
  .rbtn.on { background: var(--surface-high); color: var(--primary); }
  /* The rail's counts (artboard 01 `.rrail .ib .badge`): a 14 px pill at the button's top-right corner. */
  .rbtn { position: relative; }
  .rbadge { position: absolute; right: -3px; top: -2px; min-width: 14px; height: 14px; padding: 0 3px; border-radius: var(--r-full); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 9.5px/14px var(--mono); text-align: center; }
  .rbadge.p { background: var(--primary); color: var(--on-primary); }
  .rrail .foot { margin-top: auto; }
  .panel-body { flex: 1; min-height: 0; position: relative; container-type: inline-size; }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
</style>
