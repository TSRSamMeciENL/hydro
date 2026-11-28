<script lang="ts">
  // The wide desktop's review panel body: the Files/Changes/History/PRs tabs (a rail when collapsed) and the open
  // view. Loaded right after the shell paints; the panel itself (its width and border) stays in App.svelte.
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
    space,
    token,
    width,
    opened,
    loaders,
    onpick,
    onopen,
    onreview,
  }: {
    views: [View, string, string][];
    panel: View;
    collapsed: boolean;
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
  } = $props();
</script>

<div class="ptabs" class:rail={collapsed} role="tablist" aria-label="Revisión" aria-orientation={collapsed ? "vertical" : "horizontal"}>
  {#each views as [v, label, icon]}
    {@const open = panel === v && !collapsed}
    <button
      class="ptab"
      class:on={open}
      role="tab"
      aria-selected={panel === v}
      aria-expanded={panel === v ? !collapsed : undefined}
      title={open ? `Contraer el panel (${label})` : collapsed ? `Mostrar ${label}` : label}
      onclick={() => onpick(v)}
    >
      <span class="pill"><Icon name={icon} size={collapsed ? RAIL_ICON : 20} /></span>{label}
    </button>
  {/each}
</div>
{#if !collapsed}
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
  /* Expanded: a strip of icon + label tabs over a hairline, the open one with a 2 px accent below it (artboard 06);
     as tall as the centre's tab strip so their hairlines meet. */
  .ptabs { display: flex; align-items: stretch; height: var(--strip); padding: 0 2px 0 4px; border-bottom: var(--hair); flex: none; }
  .ptab { position: relative; display: flex; align-items: center; gap: 6px; padding: 0 9px; border-radius: 0; background: transparent; color: var(--on-surface-variant); font: 500 12px/16px var(--font); }
  .ptab .pill { display: grid; place-items: center; }
  .ptab .pill :global(svg) { width: 14px; height: 14px; }
  .ptab.on { color: var(--on-surface); }
  .ptab.on::after { content: ""; position: absolute; left: 6px; right: 6px; bottom: -1px; height: 2px; border-radius: 2px; background: var(--primary); }
  /* Collapsed: a rail of tabs; the panel's border is the divider, so no handle and no gap. */
  .ptabs.rail { flex-direction: column; align-items: stretch; height: auto; padding: 4px 2px; gap: 2px; border-bottom: 0; }
  /* 10 px labels on one line inside the 52 px rail, so "Archivos", "Cambios", "Historial" and "PRs" are never clipped (S10). */
  .ptabs.rail .ptab { flex-direction: column; gap: 2px; width: 100%; padding: 6px 0; border-radius: var(--r-xs); font: 500 10px/12px var(--font); white-space: nowrap; overflow: hidden; }
  .ptabs.rail .ptab .pill :global(svg) { width: 18px; height: 18px; }
  .panel-body { flex: 1; min-height: 0; position: relative; container-type: inline-size; }
</style>
