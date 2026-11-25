<script lang="ts">
  import { onMount } from "svelte";
  import { api, type DirListing, type Space } from "./api";
  import { pickerRoots, wslDistro } from "./wsl";

  /** Shown in the "Open project" sheet, which gives it the title; `machine` names where the folder is. */
  let { token, machine = "", oncreated, oncancel }: { token: string; machine?: string; oncreated: (space: Space) => void; oncancel: () => void } = $props();

  let listing = $state<DirListing | null>(null);
  let error = $state<string | null>(null);
  let loading = $state(false);
  let name = $state("");
  /** Once the user types a name, browsing no longer replaces it. */
  let nameEdited = $state(false);
  let creating = $state(false);
  let seq = 0;
  /** Drives, then WSL distros as `<distro> (WSL)`; their `\\wsl.localhost\…` paths are browsed like any other. */
  let roots = $derived(listing ? pickerRoots(listing) : []);

  async function go(path?: string) {
    const mine = ++seq;
    loading = true;
    try {
      const q = path ? `?${new URLSearchParams({ path })}` : "";
      const l = await api<DirListing>(token, "GET", `/fs/dirs${q}`);
      if (mine !== seq) return;
      listing = l;
      error = null;
      if (!nameEdited) name = l.suggested_name;
    } catch (e) {
      if (mine === seq) error = (e as Error).message;
    } finally {
      if (mine === seq) loading = false;
    }
  }

  onMount(() => {
    go(localStorage.getItem("hydro.lastBrowse") ?? undefined);
  });

  async function create() {
    if (!listing || !name.trim()) return;
    creating = true;
    try {
      const space = await api<Space>(token, "POST", "/spaces", { name: name.trim(), cwd: listing.path });
      if (listing.parent) localStorage.setItem("hydro.lastBrowse", listing.parent);
      oncreated(space);
    } catch (e) {
      error = (e as Error).message;
    } finally {
      creating = false;
    }
  }
</script>

<div class="picker">
  <header>
    <span class="hint">Choose the project folder{machine ? ` on ${machine}` : ""}</span>
    <button class="ghost" onclick={oncancel} aria-label="Cancel">✕</button>
  </header>
  <div class="nav">
    <button onclick={() => listing?.parent && go(listing.parent)} disabled={!listing?.parent || loading} title="Up one folder">↑</button>
    <button onclick={() => go(listing?.home ?? undefined)} disabled={loading} title="Home">⌂</button>
    {#if roots.length > 1}
      <select aria-label={roots.some((r) => r.wsl) ? "Drive or WSL distro" : "Drive"} value="" onchange={(e) => go((e.currentTarget as HTMLSelectElement).value)}>
        <option value="" disabled>Drive</option>
        {#each roots as r (r.path)}<option value={r.path}>{r.name}</option>{/each}
      </select>
    {/if}
    <span class="path" title={listing?.path}>{listing?.path ?? "…"}</span>
    {#if listing && wslDistro(listing.path)}<span class="wsl" title="In {wslDistro(listing.path)} (WSL): its consoles run in WSL">WSL</span>{/if}
  </div>
  {#if error}<div class="error">{error}</div>{/if}
  <div class="list">
    {#each listing?.entries ?? [] as e (e.path)}
      <button class="row" onclick={() => go(e.path)}>
        <span class="icon">{e.git ? "⎇" : "📁"}</span>
        <span class="name">{e.name}</span>
        {#if e.git}<span class="git">git</span>{/if}
      </button>
    {:else}
      <div class="empty">{loading ? "Loading…" : "No folders here."}</div>
    {/each}
  </div>
  <form class="footer" onsubmit={(ev) => { ev.preventDefault(); create(); }}>
    <label>
      <span>Name {#if listing && !nameEdited}<em>({listing.name_source === "git" ? "from git" : "from folder"})</em>{/if}</span>
      <input bind:value={name} oninput={() => (nameEdited = true)} placeholder="Space name" required />
    </label>
    <button type="submit" disabled={!listing || !name.trim() || creating}>
      {creating ? "Creating…" : "Open this folder"}
    </button>
  </form>
</div>

<style>
  .picker { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  header { display: flex; align-items: center; gap: 10px; padding: 8px 12px; border-bottom: 1px solid var(--line); }
  .hint { flex: 1; color: var(--muted); font-size: 12px; }
  .nav { display: flex; align-items: center; gap: 6px; padding: 6px 10px; border-bottom: 1px solid var(--line); }
  .nav button { padding: 5px 10px; }
  .nav select { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 5px; }
  .path { flex: 1; min-width: 0; font-family: var(--mono); font-size: 12px; color: var(--muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; }
  .wsl { flex-shrink: 0; padding: 0 5px; border-radius: var(--r-sm); background: var(--surface-highest); color: var(--on-surface-variant); font-size: 10px; font-weight: 600; line-height: 16px; letter-spacing: 0.04em; }
  .list { flex: 1; overflow: auto; }
  .row { display: flex; align-items: center; gap: 10px; width: 100%; text-align: left; background: transparent; border-radius: 0; padding: 9px 14px; border-bottom: 1px solid var(--surface-container); }
  .row:hover { background: var(--panel); }
  .icon { width: 18px; text-align: center; color: var(--muted); }
  .name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .git { font: 600 10.5px/16px var(--mono); color: var(--done); background: var(--done-container); border-radius: var(--r-xs); padding: 0 6px; }
  .empty { color: var(--muted); padding: 16px; }
  .error { background: var(--closed-bg); color: var(--danger); padding: 8px 12px; }
  .footer { display: flex; align-items: flex-end; gap: 10px; padding: 10px 12px calc(10px + env(safe-area-inset-bottom)); border-top: 1px solid var(--line); background: var(--panel); }
  .footer label { flex: 1; display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--muted); }
  .footer em { font-style: normal; color: var(--accent); }
  .footer input { font-size: 16px; }
  @container (max-width: 760px) {
    .footer { flex-direction: column; align-items: stretch; }
    .row { padding: 12px 14px; }
  }
</style>
