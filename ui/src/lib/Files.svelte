<script lang="ts">
  import { untrack } from "svelte";
  import { api, Conflict, formatSize, upload, type Space, type TreeEntry } from "./api";
  import Viewer from "./Viewer.svelte";

  let { token, space }: { token: string; space: Space } = $props();

  let children = $state<Record<string, TreeEntry[]>>({});
  let expanded = $state<Record<string, boolean>>({ "": true });
  let showIgnored = $state(false);
  let currentDir = $state("");
  let openFile = $state<string | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  let picker: HTMLInputElement;

  async function load(dir: string) {
    const q = new URLSearchParams({ path: dir });
    if (showIgnored) q.set("all", "1");
    try {
      children[dir] = await api<TreeEntry[]>(token, "GET", `/spaces/${space.id}/tree?${q}`);
      error = null;
    } catch (e) {
      error = (e as Error).message;
    }
  }

  // The spaces list is refetched every few seconds; only a different space id resets the tree.
  let spaceId = $derived(space.id);

  $effect(() => {
    // Reload from the root whenever the space or the ignored filter changes. The reset itself is untracked:
    // it writes \`children\`, which load() also reads.
    void spaceId;
    void showIgnored;
    untrack(() => {
      children = {};
      expanded = { "": true };
      currentDir = "";
      openFile = null;
      load("");
    });
  });

  function toggle(entry: TreeEntry) {
    currentDir = entry.path;
    expanded[entry.path] = !expanded[entry.path];
    if (expanded[entry.path] && !children[entry.path]) load(entry.path);
  }

  function open(entry: TreeEntry) {
    currentDir = entry.path.includes("/") ? entry.path.slice(0, entry.path.lastIndexOf("/")) : "";
    openFile = entry.path;
  }

  async function onPick() {
    const files = picker.files;
    if (!files?.length) return;
    busy = true;
    try {
      try {
        await upload(token, space.id, currentDir, files, false);
      } catch (e) {
        if (!(e instanceof Conflict) || !confirm(`${e.message}. Overwrite?`)) throw e;
        await upload(token, space.id, currentDir, files, true);
      }
      await load(currentDir);
      expanded[currentDir] = true;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
      picker.value = "";
    }
  }
</script>

<div class="files" class:viewing={openFile !== null}>
  <div class="tree">
    <div class="toolbar">
      <span class="dir" title={currentDir || space.name}>/{currentDir}</span>
      <label class="toggle"><input type="checkbox" bind:checked={showIgnored} /> ignored</label>
      <button onclick={() => picker.click()} disabled={busy}>{busy ? "Uploading…" : "Upload"}</button>
      <input type="file" multiple hidden bind:this={picker} onchange={onPick} />
    </div>
    {#if error}<div class="error">{error}</div>{/if}
    <div class="list">
      {@render level("", 0)}
    </div>
  </div>
  <div class="view">
    {#if openFile}
      <Viewer {token} spaceId={space.id} path={openFile} onback={() => (openFile = null)} />
    {:else}
      <div class="placeholder">Select a file to view it.</div>
    {/if}
  </div>
</div>

{#snippet level(dir: string, depth: number)}
  {#each children[dir] ?? [] as entry (entry.path)}
    {#if entry.dir}
      <button
        class="row"
        class:current={entry.path === currentDir}
        style:padding-left="{8 + depth * 14}px"
        onclick={() => toggle(entry)}
      >
        <span class="chev">{expanded[entry.path] ? "▾" : "▸"}</span>{entry.name}
      </button>
      {#if expanded[entry.path]}{@render level(entry.path, depth + 1)}{/if}
    {:else}
      <button
        class="row file"
        class:active={entry.path === openFile}
        style:padding-left="{22 + depth * 14}px"
        onclick={() => open(entry)}
      >
        <span class="name">{entry.name}</span><span class="size">{formatSize(entry.size)}</span>
      </button>
    {/if}
  {/each}
{/snippet}

<style>
  .files { display: grid; grid-template-columns: minmax(220px, 300px) 1fr; height: 100%; min-height: 0; }
  .tree { display: flex; flex-direction: column; border-right: 1px solid var(--line); min-height: 0; }
  .toolbar { display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-bottom: 1px solid var(--line); }
  .dir { flex: 1; font-family: var(--mono); font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .toggle { font-size: 12px; color: var(--muted); display: flex; align-items: center; gap: 4px; white-space: nowrap; }
  .toggle input { width: auto; }
  .list { overflow: auto; flex: 1; padding: 4px 0; }
  .row { display: flex; align-items: center; gap: 4px; width: 100%; text-align: left; background: transparent; border-radius: 0; padding: 5px 8px; font-size: 13px; white-space: nowrap; }
  .row:hover { background: var(--line); }
  .row.current, .row.active { background: #1f2533; }
  .chev { width: 12px; color: var(--muted); }
  .file .name { flex: 1; overflow: hidden; text-overflow: ellipsis; }
  .size { color: var(--muted); font-size: 11px; }
  .view { min-width: 0; min-height: 0; }
  .placeholder { display: grid; place-items: center; height: 100%; color: var(--muted); }
  .error { background: #3a1d26; color: var(--danger); padding: 6px 10px; font-size: 13px; }
  @container (max-width: 700px) {
    .files { grid-template-columns: 1fr; }
    .tree { border-right: 0; }
    .row { padding-top: 9px; padding-bottom: 9px; }
    .view { display: none; }
    .viewing .tree { display: none; }
    .viewing .view { display: block; }
  }
</style>
