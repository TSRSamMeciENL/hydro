<script lang="ts">
  // Quick open (Ctrl+P, artboard 08 state 14; the strip's Go to file box of 06): a box at the top of the centre over
  // the project's files. Lazy: App mounts it while it is open. The list comes from `GET /spaces/{id}/files`, with
  // `?all=1` while the machine shows ignored files (the route does not read that preference itself, like the tree).
  import { onMount, tick, untrack } from "svelte";
  import { api, errorMessage, type Space } from "./api";
  import { getPreferences, onPreferences } from "./prefs";
  import { fileIcon } from "./fileIcons";
  import { footer, fresh, idleRemote, listings, loadListing, mergeFiles, moveIndex, pieces, recentFiles, remoteSearch, search, searchUrl, splitPath, type FileList, type Listing, type Remote } from "./quickOpen";
  import type { CenterFiles } from "./tabs";
  import Icon from "./Icon.svelte";

  let {
    token,
    space,
    strip,
    onopen,
    onclose,
  }: {
    token: string;
    space: Space;
    /** The space's centre tabs: the recent files. */
    strip: CenterFiles;
    /** Opens a centre tab: a preview tab unless `how` is left out (kept). */
    onopen: (path: string, how?: "preview") => void;
    onclose: () => void;
  } = $props();

  /** Where the focus was, to go back to on Escape. */
  const back = document.activeElement as HTMLElement | null;
  let box = $state<HTMLDivElement>();
  let input = $state<HTMLInputElement>();
  let list = $state<HTMLUListElement>();
  let query = $state("");
  let sel = $state(0);
  /** This machine's show-ignored preference; null until it answers. */
  let all = $state<boolean | null>(null);
  let listing = $state<Listing | null>(null);
  let loading = $state(false);
  let error = $state<string | null>(null);
  /** Bumped by Retry. */
  let attempt = $state(0);

  $effect(() => {
    const t = token;
    let live = true;
    untrack(() => getPreferences(api, t).then((p) => live && (all = p.show_ignored), () => live && (all = false)));
    const off = onPreferences((p) => (all = p.show_ignored));
    return () => {
      live = false;
      off();
    };
  });

  // One request per open, unless this space's list is fresh with the same setting. The Files panel's filter asks through
  // the same loader and cache, so the two never fetch the list twice.
  $effect(() => {
    const id = space.id;
    const a = all;
    const t = token;
    void attempt;
    if (a === null) return;
    const cached = listings.get(id);
    if (fresh(cached, id, a, Date.now())) {
      listing = cached!;
      error = null;
      return;
    }
    let live = true;
    untrack(() => {
      if (listing?.space !== id) listing = null;
    });
    loading = true;
    error = null;
    loadListing((path) => api<{ files: string[]; truncated?: boolean }>(t, "GET", path), id, a)
      .then(
        (l) => live && (listing = l),
        (e) => live && (error = errorMessage(e)),
      )
      .finally(() => live && (loading = false));
    return () => {
      live = false;
    };
  });

  let recent = $derived(recentFiles(strip));
  let typed = $derived(query.trim() !== "");
  // The daemon's own name search: the listing stops at its cap, so a log under `storage/logs` (or any file the capped
  // list left out) is only found by asking `?q=`. It follows this machine's ignored-files setting, like the listing.
  let remote = $state<Remote>(idleRemote());
  let remoteCtl: ReturnType<typeof remoteSearch> | null = null;
  $effect(() => {
    const t = token;
    const id = space.id;
    const a = all === true;
    const ctl = remoteSearch({
      ask: (text) => api<FileList>(t, "GET", searchUrl(id, text, a)),
      onchange: (r) => (remote = r),
    });
    remoteCtl = ctl;
    return () => {
      ctl.stop();
      remoteCtl = null;
      remote = idleRemote();
    };
  });
  $effect(() => {
    const text = query;
    void all;
    untrack(() => remoteCtl?.update(text));
  });
  /** The listing plus what the name search found past its cap, so an ignored log is found by typing its name. */
  let searchable = $derived(mergeFiles(listing ? listing.files : recent, remote.files));
  /** Until the list arrives the open files are searched. */
  let result = $derived(search(searchable, query, recent));
  let rows = $derived(result.rows);
  let ignored = $derived(remote.ignored);
  /** Shown under the box: the listing's failure, or the name search's. */
  let failure = $derived(error ?? (remote.error ? errorMessage(remote.error) : null));

  /** With nothing typed the file on screen is first: the previous one is picked, so Enter goes back to it. */
  function firstRow() {
    sel = !typed && strip.file !== null && rows[0]?.path === strip.file && rows[1]?.recent ? 1 : 0;
  }
  let count = $derived.by(() => {
    if (!listing) return loading ? "Cargando archivos…" : "";
    const n = result.matches;
    const shown = n > rows.length ? `, se muestran los primeros ${rows.length}` : "";
    const cut = remote.truncated ? " · la búsqueda del proyecto se cortó" : "";
    return footer(listing.files.length, listing.truncated) + (typed ? ` · ${n} ${n === 1 ? "coincidencia" : "coincidencias"}${shown}` : "") + cut;
  });
  $effect(() => {
    void rows;
    untrack(firstRow);
  });
  $effect(() => {
    list?.querySelector(`#qo-${sel}`)?.scrollIntoView({ block: "nearest" });
  });

  function close(refocus: boolean) {
    onclose();
    if (refocus && back?.isConnected && !back.closest("[inert]")) back.focus();
  }

  /** Enter or a click: a preview tab; Alt/Ctrl(+Enter or click) keeps it. The focus goes to its tab. */
  function open(path: string, keep: boolean) {
    onopen(path, keep ? undefined : "preview");
    close(false);
    tick().then(() => document.querySelector<HTMLElement>("[role='tab'][aria-selected='true']")?.focus());
  }

  function keys(e: KeyboardEvent) {
    const to = moveIndex(sel, e.key, rows.length);
    const p = e.key.toLowerCase() === "p" && (e.ctrlKey || e.metaKey);
    if (e.key === "Escape") close(true);
    else if (e.key === "Enter" && rows[sel]) open(rows[sel].path, e.altKey || e.ctrlKey || e.metaKey);
    else if (to !== null && !e.altKey) sel = to;
    // Ctrl+P again steps down, as in VS Code.
    else if (p && rows.length) sel = (sel + (e.shiftKey ? -1 : 1) + rows.length) % rows.length;
    else if (!p) return;
    e.preventDefault();
    e.stopPropagation();
  }

  /** Tab stays inside the box (the field, and Retry when it shows). */
  function trap(e: KeyboardEvent) {
    if (e.key !== "Tab" || !box) return;
    const els = [...box.querySelectorAll<HTMLElement>("input, button")];
    const i = els.indexOf(document.activeElement as HTMLElement);
    els[(i + (e.shiftKey ? -1 : 1) + els.length) % els.length]?.focus();
    e.preventDefault();
  }

  function retry() {
    attempt++;
    remoteCtl?.update(query);
    input?.focus();
  }

  onMount(() => {
    input?.focus();
    // A press outside closes it; the strip's Go to file box toggles it itself.
    const down = (e: PointerEvent) => {
      const t = e.target as Element;
      if (!box?.contains(t) && !t.closest?.(".goto")) close(false);
    };
    addEventListener("pointerdown", down, true);
    return () => removeEventListener("pointerdown", down, true);
  });

  const mac = /Mac|iPhone|iPad/.test(navigator.platform);
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="qo" role="dialog" aria-modal="true" aria-label="Ir a un archivo en {space.name}" tabindex="-1" bind:this={box} onkeydown={trap}>
  <label class="in">
    <Icon name="i-search" size={16} />
    <span class="sr">Nombre de archivo</span>
    <input
      bind:this={input}
      bind:value={query}
      role="combobox"
      aria-expanded="true"
      aria-controls="qo-list"
      aria-autocomplete="list"
      aria-activedescendant={rows[sel] ? `qo-${sel}` : undefined}
      placeholder="Ir a un archivo en {space.name}"
      spellcheck="false"
      autocomplete="off"
      onkeydown={keys}
    />
  </label>
  {#if failure}
    <div class="alert" role="alert"><span>{failure}</span><button class="btn tonal sm" onclick={retry}>Reintentar</button></div>
  {/if}
  <!-- Rows are never focused: the field keeps the focus and points at the picked row (aria-activedescendant). -->
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <ul id="qo-list" role="listbox" aria-label="Archivos" bind:this={list} onpointerdown={(e) => e.preventDefault()}>
    {#each rows as row, i (row.path)}
      {@const p = splitPath(row.path)}
      {#if !typed && (i === 0 ? row.recent : rows[i - 1].recent && !row.recent)}
        <li class="sec" aria-hidden="true">{row.recent ? "Abiertos hace poco" : "Archivos"}</li>
      {/if}
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <li id="qo-{i}" role="option" aria-selected={i === sel} title={row.path} onclick={(e) => open(row.path, e.altKey || e.ctrlKey || e.metaKey)} onpointermove={() => (sel = i)}>
        <Icon name={fileIcon(row.path)} size={16} />
        <span class="nm">{#each pieces(p.name, row.ranges, p.start) as s}{#if s.hit}<mark>{s.text}</mark>{:else}{s.text}{/if}{/each}</span>
        <span class="pa">{#each pieces(p.folder, row.ranges, 0) as s}{#if s.hit}<mark>{s.text}</mark>{:else}{s.text}{/if}{/each}</span>
        {#if ignored.has(row.path)}<span class="ign">ignorado</span>{/if}
        {#if row.recent && !typed}<span class="sr">, abierto hace poco</span>{/if}
      </li>
    {/each}
  </ul>
  {#if !rows.length && !failure}
    <div class="none">{loading || all === null ? "Cargando archivos…" : typed ? "Ningún archivo coincide." : "Este proyecto no tiene archivos."}</div>
  {/if}
  <div class="hint">
    <span role="status">{count}</span>
    <span class="keys" aria-hidden="true"><kbd>↑</kbd><kbd>↓</kbd> elegir · <kbd>Enter</kbd> vista previa · <kbd>{mac ? "⌥" : "Alt+"}Enter</kbd> mantener abierto · <kbd>Esc</kbd> cerrar</span>
  </div>
</div>

<style>
  /* The popover recipe (design/hydro-sidebar 03): --surface-high, --r-sm, --shadow-pop, 32 px items, hints at the right. */
  .qo { position: absolute; z-index: 20; left: 50%; top: 4px; transform: translateX(-50%); width: min(560px, calc(100% - 24px)); max-height: calc(100% - 8px); display: flex; flex-direction: column; padding: 6px; background: var(--surface-high); border: 1px solid var(--panel-line); border-radius: var(--r-sm); box-shadow: var(--shadow-pop); font: var(--t-body); }
  .qo:focus { outline: none; }
  .in { display: flex; align-items: center; gap: 6px; height: 32px; padding: 0 10px; flex: none; border: 1px solid var(--primary); border-radius: var(--r-xs); background: var(--surface-lowest); color: var(--on-surface-variant); }
  .in :global(svg) { width: 16px; height: 16px; flex: none; }
  /* The field's own ring is the box's --primary border. */
  .in input { flex: 1; min-width: 0; height: 100%; padding: 0; border: 0; background: transparent; color: var(--on-surface); font: var(--t-body); outline: none; }
  .in input::placeholder { color: var(--outline); }
  .alert { display: flex; align-items: center; gap: 8px; margin: 6px 0 0; flex: none; }
  .alert span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  ul { margin: 4px 0 0; padding: 0; list-style: none; overflow: auto; min-height: 0; max-height: min(480px, 60dvh); }
  li[role="option"] { display: flex; align-items: center; gap: 8px; height: 32px; padding: 0 10px; border-radius: var(--r-xs); white-space: nowrap; cursor: pointer; color: var(--on-surface); }
  li[role="option"] > :global(svg) { width: 16px; height: 16px; flex: none; }
  li[aria-selected="true"] { background: var(--row-on); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--primary) 40%, transparent); }
  .nm { flex: none; max-width: 60%; overflow: hidden; text-overflow: ellipsis; font: var(--t-body); font-weight: 600; }
  .pa { min-width: 0; overflow: hidden; text-overflow: ellipsis; font: var(--t-meta); color: var(--outline); }
  .ign { flex: none; font: 10px/14px var(--mono); color: var(--outline); }
  li[aria-selected="true"] .pa { color: var(--on-surface-variant); }
  mark { background: none; color: var(--primary); font-weight: 700; }
  .sec { padding: 6px 10px 2px; font: var(--t-label); letter-spacing: 0.08em; text-transform: uppercase; color: var(--outline); }
  .none { padding: 8px 10px; color: var(--on-surface-variant); }
  .hint { display: flex; flex-wrap: wrap; gap: 2px 12px; justify-content: space-between; margin-top: 4px; padding: 6px 4px 0; border-top: var(--hair); flex: none; font: var(--t-meta); color: var(--on-surface-variant); }
  .keys { color: var(--outline); }
  kbd { padding: 0 3px; margin-right: 2px; border: var(--hair); border-radius: var(--r-xs); font: 11px/14px var(--mono); color: var(--on-surface-variant); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
  @media (prefers-reduced-motion: no-preference) {
    .qo { animation: drop 0.08s ease-out; }
  }
  @keyframes drop {
    from { opacity: 0; transform: translate(-50%, -4px); }
  }
</style>
