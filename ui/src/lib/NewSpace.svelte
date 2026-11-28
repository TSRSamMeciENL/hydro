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
    <span class="hint">Elige la carpeta del proyecto{machine ? ` en ${machine}` : ""}</span>
    <button class="ghost" onclick={oncancel} aria-label="Cancelar">✕</button>
  </header>
  <div class="nav">
    <button onclick={() => listing?.parent && go(listing.parent)} disabled={!listing?.parent || loading} title="Subir una carpeta">↑</button>
    <button onclick={() => go(listing?.home ?? undefined)} disabled={loading} title="Inicio">⌂</button>
    {#if roots.length > 1}
      <select aria-label={roots.some((r) => r.wsl) ? "Unidad o distro WSL" : "Unidad"} value="" onchange={(e) => go((e.currentTarget as HTMLSelectElement).value)}>
        <option value="" disabled>Unidad</option>
        {#each roots as r (r.path)}<option value={r.path}>{r.name}</option>{/each}
      </select>
    {/if}
    <span class="path" title={listing?.path}>{listing?.path ?? "…"}</span>
    {#if listing && wslDistro(listing.path)}<span class="wsl" title="En {wslDistro(listing.path)} (WSL): sus consolas corren en WSL">WSL</span>{/if}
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
      <div class="empty">{loading ? "Cargando…" : "No hay carpetas aquí."}</div>
    {/each}
  </div>
  <form class="footer" onsubmit={(ev) => { ev.preventDefault(); create(); }}>
    <label>
      <span>Nombre {#if listing && !nameEdited}<em>({listing.name_source === "git" ? "desde git" : "desde la carpeta"})</em>{/if}</span>
      <input bind:value={name} oninput={() => (nameEdited = true)} placeholder="Nombre del proyecto" required />
    </label>
    <button type="submit" disabled={!listing || !name.trim() || creating}>
      {creating ? "Creando…" : "Abrir esta carpeta"}
    </button>
  </form>
</div>

<style>
  .picker { display: flex; flex-direction: column; height: 100%; min-height: 0; font: var(--t-body); }
  header { display: flex; align-items: center; gap: 10px; height: 48px; padding: 0 8px 0 20px; border-bottom: var(--hair); }
  .hint { flex: 1; color: var(--on-surface-variant); font: var(--t-body); }
  .nav { display: flex; align-items: center; gap: 6px; padding: 6px 10px; border-bottom: var(--hair); }
  .nav button { padding: 5px 10px; }
  .nav select { font: inherit; color: var(--text); background: var(--bg); border: 1px solid var(--outline); border-radius: var(--r-xs); padding: 4px 6px; }
  .path { flex: 1; min-width: 0; font: var(--t-meta); color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; }
  .wsl { flex-shrink: 0; padding: 0 5px; border-radius: var(--r-sm); background: var(--surface-highest); color: var(--on-surface-variant); font: 600 10px/16px var(--mono); letter-spacing: 0.04em; }
  .list { flex: 1; overflow: auto; }
  .row { display: flex; align-items: center; gap: 10px; width: 100%; height: 32px; text-align: left; background: transparent; border-radius: 0; padding: 0 14px; border-bottom: var(--hair); }
  .row:hover { background: var(--panel); }
  .icon { width: 18px; text-align: center; color: var(--muted); }
  .name { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .git { font: 600 10.5px/16px var(--mono); color: var(--done); background: var(--done-container); border-radius: var(--r-xs); padding: 0 6px; }
  .empty { color: var(--muted); padding: 16px; }
  .error { background: var(--closed-bg); color: var(--danger); padding: 8px 12px; }
  .footer { display: flex; align-items: flex-end; gap: 10px; padding: 10px 20px calc(10px + env(safe-area-inset-bottom)); border-top: var(--hair); background: var(--surface-container); }
  .footer label { flex: 1; display: flex; flex-direction: column; gap: 4px; font: var(--t-meta); color: var(--outline); text-transform: uppercase; letter-spacing: 0.08em; }
  .footer em { font-style: normal; text-transform: none; letter-spacing: 0; color: var(--accent); }
  .footer input { font: var(--t-body); text-transform: none; letter-spacing: 0; }
  @container (max-width: 760px) {
    .footer { flex-direction: column; align-items: stretch; }
    .row { height: 48px; }
  }
</style>
