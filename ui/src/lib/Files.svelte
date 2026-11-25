<script lang="ts">
  import { tick, untrack } from "svelte";
  import { api, getPreferences, onPreferences, setPreferences, type ChangeKind, type GitStatus, type Space, type TreeEntry } from "./api";
  import { Conflict, downloadClick, downloadUrl, formatSize, upload } from "./transfer";
  import { ask } from "./dialog";
  import { ignoredPaths, indexStatus, rowStatus, treeRows } from "./explorer";
  import { deleteMessage, joinPath, parentPath, unsavedMessage, validName } from "./fileEdit";
  import { countTree, fsOp } from "./fileOps";
  import { fileIcon } from "./fileIcons";
  import { openFileRows, openFiles, type OpenFilesAction } from "./tabs";
  import { onReveal, revealSteps, type Reveal } from "./tabStrip";
  import Icon from "./Icon.svelte";
  import Sheet from "./Sheet.svelte";
  import Viewer from "./Viewer.svelte";

  let {
    token,
    space,
    compact = false,
    onopen,
    opened,
  }: {
    token: string;
    space: Space;
    compact?: boolean;
    /** Desktop: files open as center tabs, so only the explorer shows here; `opened` is what those tabs hold. A single
     * click opens a `preview` tab, a double click a kept one. */
    onopen?: (path: string, how?: "preview") => void;
    opened?: { files: string[]; file: string | null };
  } = $props();

  let children = $state<Record<string, TreeEntry[]>>({});
  let expanded = $state<Record<string, boolean>>({ "": true });
  let ignored = $state(new Set<string>());
  /** The daemon's `show_ignored` preference, also changed from Settings: this machine's value for every client. */
  let showIgnored = $state(false);
  let filter = $state("");
  let currentDir = $state("");
  /** Open files in tab order and the one on screen. */
  /** The open file's editor holds text that differs from disk; closing its tab must ask first. */
  let editDirty = $state(false);
  /** The viewer on screen, so a discard answered here also drops the editor's stored draft. */
  let viewer = $state<{ dropDraft: () => void } | undefined>(undefined);
  let tabs = $state<string[]>([]);
  let active = $state<string | null>(null);
  /** Narrow layouts show the tree or the open file; this is the file. */
  let viewing = $state(false);
  /** Phones: the bottom sheet listing the open files. */
  let sheet = $state(false);
  let status = $state<GitStatus | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);
  /** What a download from the open files sheet did (the Android app saves into Downloads), shown briefly. */
  let saved = $state<{ text: string; failed: boolean } | null>(null);
  let savedTimer: ReturnType<typeof setTimeout> | undefined;
  let picker: HTMLInputElement;
  /** New file / new folder / rename, each answered with one name in a small sheet. */
  type Prompt =
    | { kind: "create" | "mkdir"; dir: string; value: string; error: string | null }
    | { kind: "rename"; from: string; value: string; error: string | null };
  /** The add menu (new file or folder) and the actions menu of one row. */
  let add = $state<{ dir: string } | null>(null);
  let actions = $state<TreeEntry | null>(null);
  let prompt = $state<Prompt | null>(null);

  let git = $derived(indexStatus(status));
  let kinds = $derived(new Map<string, ChangeKind>((status?.files ?? []).map((f) => [f.path, f.kind])));
  let rows = $derived(treeRows(children, expanded, filter, ignored));
  let openPaths = $derived(onopen ? (opened?.files ?? []) : tabs);
  let shownPath = $derived(onopen ? (opened?.file ?? null) : active);

  async function load(dir: string) {
    const get = (all: boolean) => {
      const q = new URLSearchParams({ path: dir });
      if (all) q.set("all", "1");
      return api<TreeEntry[]>(token, "GET", `/spaces/${space.id}/tree?${q}`);
    };
    try {
      if (showIgnored) {
        // The plain listing leaves ignored entries out; what only the full one has is ignored.
        const [all, visible] = await Promise.all([get(true), get(false)]);
        ignored = new Set([...ignored, ...ignoredPaths(all, visible)]);
        children[dir] = all;
      } else {
        children[dir] = await get(false);
      }
      error = null;
    } catch (e) {
      error = (e as Error).message;
    }
  }

  /** Git marks; a space outside a repository simply has none. */
  async function loadStatus(id: string) {
    const s = await api<GitStatus>(token, "GET", `/spaces/${id}/git/status`).catch(() => null);
    if (id !== space.id) return;
    // Polling would otherwise redraw the whole tree every time.
    if (JSON.stringify(s) !== JSON.stringify(untrack(() => status))) status = s;
  }

  // The spaces list is refetched every few seconds; only a different space id resets the tree.
  let spaceId = $derived(space.id);

  // Whether ignored files show is the daemon's preference, not this panel's: Settings changes it while this panel
  // stays mounted, and its own button stores it there.
  $effect(() => {
    const t = token;
    let live = true;
    untrack(() => {
      getPreferences(t).then((p) => live && (showIgnored = p.show_ignored), () => {});
    });
    const off = onPreferences((p) => (showIgnored = p.show_ignored));
    return () => {
      live = false;
      off();
    };
  });

  /** Shows or hides the ignored entries of this machine, for this panel and every other client (Settings). */
  async function toggleIgnored() {
    const next = !showIgnored;
    showIgnored = next;
    try {
      await setPreferences(token, { show_ignored: next });
    } catch (e) {
      showIgnored = !next;
      error = (e as Error).message;
    }
  }

  $effect(() => {
    // Reload from the root whenever the space or the ignored filter changes. The reset itself is untracked:
    // it writes \`children\`, which load() also reads.
    void spaceId;
    void showIgnored;
    untrack(() => {
      children = {};
      expanded = { "": true };
      ignored = new Set();
      currentDir = "";
      load("");
    });
  });

  $effect(() => {
    const id = spaceId;
    untrack(() => {
      tabs = [];
      active = null;
      viewing = false;
      sheet = false;
      filter = "";
      status = null;
      editDirty = false;
    });
    const tick = () => document.hidden || loadStatus(id);
    tick();
    const timer = setInterval(tick, 5000);
    return () => clearInterval(timer);
  });

  function toggle(entry: TreeEntry) {
    currentDir = entry.path;
    expanded[entry.path] = !expanded[entry.path];
    if (expanded[entry.path] && !children[entry.path]) load(entry.path);
  }

  function apply(action: OpenFilesAction) {
    ({ tabs, active, viewing, sheet } = openFiles({ tabs, active, viewing, sheet }, action));
  }

  function open(entry: TreeEntry, keep = false) {
    currentDir = entry.path.includes("/") ? entry.path.slice(0, entry.path.lastIndexOf("/")) : "";
    if (onopen) onopen(entry.path, keep ? undefined : "preview");
    else apply({ type: "open", path: entry.path });
  }

  function close(path: string) {
    void closeWithGuard(path);
  }

  let tree = $state<HTMLDivElement>();
  /** The row a tab or breadcrumb asked to see, marked for a moment. */
  let revealed = $state<string | null>(null);
  let revealTimer: ReturnType<typeof setTimeout> | undefined;

  /** "Reveal in Files": opens the folders above the path, then scrolls to its row and focuses it. */
  async function reveal(r: Reveal) {
    filter = "";
    for (const dir of ["", ...revealSteps(r.path)]) {
      expanded[dir] = true;
      if (!children[dir]) await load(dir);
    }
    currentDir = r.dir ? r.path : parentPath(r.path);
    await tick();
    const row = [...(tree?.querySelectorAll<HTMLElement>("[data-path]") ?? [])].find((el) => el.dataset.path === r.path);
    row?.scrollIntoView({ block: "nearest" });
    row?.focus();
    revealed = r.path;
    clearTimeout(revealTimer);
    revealTimer = setTimeout(() => (revealed = null), 1500);
  }

  $effect(() => untrack(() => onReveal((r) => void reveal(r))));

  async function closeWithGuard(path: string) {
    if (path === active && editDirty && !(await ask(unsavedMessage(baseName(path))))) return;
    // The user answered: the text goes with the tab, and so does the draft it was kept in.
    if (path === active) viewer?.dropDraft();
    editDirty = false;
    apply({ type: "close", path });
  }

  function copyPath(path: string) {
    navigator.clipboard?.writeText(path).catch(() => {});
    apply({ type: "sheet", open: false });
  }

  function collapseAll() {
    expanded = { "": true };
    filter = "";
  }

  async function onPick() {
    const files = picker.files;
    if (!files?.length) return;
    busy = true;
    try {
      try {
        await upload(token, space.id, currentDir, files, false);
      } catch (e) {
        if (!(e instanceof Conflict) || !(await ask({ title: "Overwrite?", message: `${e.message}.`, confirm: "Overwrite", danger: true }))) throw e;
        await upload(token, space.id, currentDir, files, true);
      }
      await load(currentDir);
      expanded[currentDir] = true;
      loadStatus(space.id);
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
      picker.value = "";
    }
  }

  async function download(e: MouseEvent, path: string) {
    try {
      const said = await downloadClick(e, token, space.id, path);
      if (!said) return;
      saved = { text: said, failed: false };
    } catch (err) {
      saved = { text: (err as Error).message, failed: true };
    }
    clearTimeout(savedTimer);
    savedTimer = setTimeout(() => (saved = null), 5000);
  }

  const baseName = (path: string) => path.slice(path.lastIndexOf("/") + 1);

  /** `api` bound to this panel's machine, for the write calls of the lazy `fileOps` module. */
  function call<T>(method: string, path: string, body?: unknown): Promise<T> {
    return api<T>(token, method, path, body);
  }

  /** Reads a folder again after a change; the folder it happened in opens.
   */
  async function reloadDir(dir: string) {
    expanded[dir] = true;
    await load(dir);
    loadStatus(space.id);
  }

  function startNew(kind: "create" | "mkdir", dir: string) {
    add = null;
    actions = null;
    prompt = { kind, dir, value: "", error: null };
  }

  function startRename(entry: TreeEntry) {
    actions = null;
    prompt = { kind: "rename", from: entry.path, value: entry.name, error: null };
  }

  async function submit() {
    const p = prompt;
    if (!p || busy) return;
    const name = p.value.trim();
    const bad = validName(name);
    if (bad) {
      prompt = { ...p, error: bad };
      return;
    }
    busy = true;
    try {
      if (p.kind === "rename") {
        const to = joinPath(parentPath(p.from), name);
        await fsOp(call, space.id, { op: "rename", path: p.from, to });
        prompt = null;
        for (let i = 0; i < tabs.length; i++) if (tabs[i] === p.from) tabs[i] = to;
        if (active === p.from) active = to;
        await reloadDir(parentPath(p.from));
      } else {
        await fsOp(call, space.id, { op: p.kind, path: joinPath(p.dir, name) });
        prompt = null;
        await reloadDir(p.dir);
      }
    } catch (e) {
      prompt = { ...p, error: (e as Error).message };
    } finally {
      busy = false;
    }
  }

  async function remove(entry: TreeEntry) {
    actions = null;
    let entries: number | null = null;
    if (entry.dir) {
      try {
        entries = await countTree(call, space.id, entry.path);
      } catch (e) {
        // Never delete a folder without being able to say how much goes with it.
        error = `Could not count what ${entry.name} holds: ${(e as Error).message}`;
        return;
      }
    }
    if (!(await ask(deleteMessage(entry.name, entries)))) return;
    busy = true;
    try {
      await fsOp(call, space.id, { op: "delete", path: entry.path, ...(entry.dir ? { recursive: true } : {}) });
      // The deletion was already confirmed; its own confirmation does not cover unsaved text, but the file is gone.
      if (entry.path === active) {
        viewer?.dropDraft();
        editDirty = false;
      }
      for (const path of [...tabs]) {
        if (path === entry.path || path.startsWith(`${entry.path}/`)) close(path);
      }
      await reloadDir(parentPath(entry.path));
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }
</script>

<div class="files" class:solo={!!onopen} class:viewing={viewing && active !== null}>
  <section class="explorer" aria-label="Project files">
    <div class="tools">
      <span class="label-s lb" title={currentDir || space.name}>EXPLORER</span>
      <span class="grow pn" title={space.name}>{space.name}</span>
      <button class="icon-btn sm" title="New file or folder in /{currentDir}" aria-label="New file or folder" onclick={() => (add = { dir: currentDir })}><Icon name="i-add" size={16} /></button>
      <button class="icon-btn sm" title={busy ? "Uploading…" : `Upload to /${currentDir}`} aria-label="Upload files" disabled={busy} onclick={() => picker.click()}><Icon name="i-upload" size={16} /></button>
      <button class="icon-btn sm" title="Collapse all" aria-label="Collapse all" onclick={collapseAll}><Icon name="i-back" size={16} /></button>
      <button class="icon-btn sm" class:on={showIgnored} aria-pressed={showIgnored} title="Show ignored files" aria-label="Show ignored files" onclick={toggleIgnored}><Icon name="i-tune" size={16} /></button>
      <input type="file" multiple hidden bind:this={picker} onchange={onPick} />
    </div>
    <label class="filter">
      <Icon name="i-search" size={16} />
      <input type="search" placeholder="Filter files…" bind:value={filter} aria-label="Filter files" />
    </label>
    {#if error}<div class="error">{error}</div>{/if}
    <div class="tree" role="tree" aria-label="Files" bind:this={tree}>
      {#each rows as row (row.entry.path)}
        {@const e = row.entry}
        {@const st = rowStatus(row, git)}
        <div class="rowline">
          <button
            class="row {st.tone ?? ''}"
            class:open={openPaths.includes(e.path)}
            class:active={e.path === shownPath}
            class:revealed={e.path === revealed}
            data-path={e.path}
            role="treeitem"
            aria-level={row.depth + 1}
            aria-expanded={e.dir ? row.expanded : undefined}
            aria-selected={e.path === shownPath}
            style:padding-left="{8 + row.depth * 12}px"
            title={e.path}
            onclick={() => (e.dir ? toggle(e) : open(e))}
            ondblclick={() => !e.dir && onopen && open(e, true)}
          >
            {#each { length: row.depth } as _, i}<span class="guide" style:left="{14 + i * 12}px"></span>{/each}
            <span class="chev">{e.dir ? (row.expanded ? "▾" : "▸") : ""}</span>
            <Icon name={fileIcon(e.path, e.dir)} size={16} />
            <span class="name">{e.name}</span>
            {#if st.tone === "ign" && ignored.has(e.path) && !ignored.has(parentPath(e.path))}<span class="ign-tag">ignored</span>{/if}
            {#if st.dot}<span class="dotg {st.tone}" role="img" aria-label="has changes" title="Has changes"></span>
            {:else if st.letter}<span class="g {st.tone}">{st.letter}</span>
            {:else if compact && !e.dir}<span class="size">{formatSize(e.size)}</span>{/if}
          </button>
          <button class="icon-btn sm more" title="Actions for {e.name}" aria-label="Actions for {e.name}" onclick={() => (actions = e)}><Icon name="i-more" size={16} /></button>
        </div>
      {:else}
        <div class="empty">{filter.trim() ? "No loaded file matches." : "Empty folder."}</div>
      {/each}
    </div>
    {#if showIgnored || status?.branch}
      <footer class="pfoot"><span>{showIgnored ? "Ignored files shown · this machine" : ""}</span><span class="grow"></span><span class="branch">{status?.branch ?? ""}</span></footer>
    {/if}
  </section>
  {#if !onopen}
  <section class="editor" aria-label="Open files">
    {#if tabs.length}
      <div class="otabs-row">
      <div class="otabs" role="tablist" aria-label="Open files">
        {#each tabs as path (path)}
          {@const mark = git.files.get(path)}
          <div class="otab" class:active={path === active}>
            <button role="tab" aria-selected={path === active} title={path} onclick={() => { active = path; viewing = true; }} onauxclick={(ev) => ev.button === 1 && close(path)}>
              <Icon name={fileIcon(path)} size={16} />{baseName(path)}{#if mark}<span class="g {mark.tone}">{mark.letter}</span>{/if}
            </button>
            <button class="x" title="Close" aria-label="Close {baseName(path)}" onclick={() => close(path)}><Icon name="i-close" size={16} /></button>
          </div>
        {/each}
      </div>
      <button class="icon-btn sm list" title="Open files" aria-label="Open files list" onclick={() => apply({ type: "sheet", open: true })}><Icon name="i-files" size={18} /></button>
      </div>
    {/if}
    <div class="view">
      {#if active}
        <Viewer bind:this={viewer} {token} spaceId={space.id} path={active} change={kinds.get(active) ?? null} onback={() => (viewing = false)} onopen={(path) => apply({ type: "open", path })} oneditdirty={(dirty) => (editDirty = dirty)} />
      {:else}
        <div class="placeholder">Select a file to view it.</div>
      {/if}
    </div>
  </section>
  {/if}
</div>
{#if sheet}
  <Sheet title="Open files · {tabs.length}" onclose={() => apply({ type: "sheet", open: false })}>
    {#each openFileRows(tabs, active, git) as f (f.path)}
      <div class="of" class:on={f.active}>
        <button class="pick" onclick={() => apply({ type: "open", path: f.path })}>
          <Icon name={fileIcon(f.path)} size={24} />
          <span class="tx"><b>{f.name}</b><span>{f.folder}{f.status ? ` · ${f.status}` : ""}</span></span>
        </button>
        <button class="icon-btn" aria-label="Close {f.name}" onclick={() => close(f.path)}><Icon name="i-close" size={18} /></button>
      </div>
    {/each}
    <div class="acts">
      {#if active}
        <a href={downloadUrl(token, space.id, active)} onclick={(e) => download(e, active!)} download><span class="ci down"><Icon name="i-upload" /></span>Download</a>
        <button onclick={() => copyPath(active!)}><span class="ci"><Icon name="i-link" /></span>Copy path</button>
      {/if}
      <button onclick={() => apply({ type: "closeAll" })}><span class="ci"><Icon name="i-close" /></span>Close all</button>
    </div>
    {#if saved}<div class="saved" class:error={saved.failed} role="status">{saved.text}</div>{/if}
  </Sheet>
{/if}
{#if add}
  <Sheet title="New in /{add.dir || space.name}" onclose={() => (add = null)}>
    <button class="menu" onclick={() => startNew("create", add!.dir)}>New file</button>
    <button class="menu" onclick={() => startNew("mkdir", add!.dir)}>New folder</button>
  </Sheet>
{/if}
{#if actions}
  <Sheet title={actions.name} onclose={() => (actions = null)}>
    {#if actions.dir}
      <button class="menu" onclick={() => startNew("create", actions!.path)}>New file in this folder</button>
      <button class="menu" onclick={() => startNew("mkdir", actions!.path)}>New folder in this folder</button>
    {/if}
    <button class="menu" onclick={() => startRename(actions!)}>Rename</button>
    <button class="menu danger" onclick={() => remove(actions!)}>Delete</button>
  </Sheet>
{/if}
{#if prompt}
  <Sheet
    title={prompt.kind === "rename" ? "Rename" : prompt.kind === "mkdir" ? "New folder" : "New file"}
    onclose={() => (prompt = null)}
  >
    <form
      class="prompt"
      onsubmit={(e) => {
        e.preventDefault();
        void submit();
      }}
    >
      <input bind:value={prompt.value} aria-label="Name" placeholder="name.txt" autocomplete="off" spellcheck="false" />
      {#if prompt.error}<p class="prompt-error" role="alert">{prompt.error}</p>{/if}
      <div class="prompt-actions">
        <button type="button" class="btn text" onclick={() => (prompt = null)}>Cancel</button>
        <button type="submit" class="btn filled" disabled={busy}>{prompt.kind === "rename" ? "Rename" : "Create"}</button>
      </div>
    </form>
  </Sheet>
{/if}

<style>
  .files { display: grid; grid-template-columns: minmax(220px, 290px) 1fr; height: 100%; min-height: 0; }
  .explorer { display: flex; flex-direction: column; min-height: 0; border-right: var(--hair); }
  .solo { grid-template-columns: 1fr; }
  .solo .explorer { border-right: 0; }
  /* Explorer head (artboard 07): label-caps title, the project in mono, then the tools; the filter under it. */
  .tools { display: flex; align-items: center; gap: 1px; height: 28px; padding: 0 4px 0 12px; color: var(--on-surface-variant); flex: none; min-width: 0; }
  .tools .lb { letter-spacing: 0.08em; flex: none; }
  .tools .pn { flex: 1; min-width: 0; margin-left: 6px; font: 11px var(--mono); color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tools .on { background: var(--secondary-container); color: var(--on-secondary-container); }
  .filter { display: flex; align-items: center; gap: 6px; height: 24px; margin: 0 8px 4px; padding: 0 8px; border: 1px solid var(--outline); border-radius: var(--r-xs); background: var(--surface-lowest); color: var(--on-surface-variant); flex: none; }
  .filter:focus-within { border-color: var(--primary); }
  .filter :global(svg) { width: 14px; height: 14px; flex: none; }
  .filter input { border: 0; background: transparent; padding: 0; height: 100%; font-size: 12px; }
  .tree { overflow: auto; flex: 1; padding: 2px 0 8px; }
  .rowline { display: flex; align-items: center; min-width: 0; padding-right: 4px; }
  .rowline .row { flex: 1; min-width: 0; }
  /* The whole line is the row: hover and selection cover its action button too (no sticky hover after a tap). */
  @media (hover: hover) { .rowline:hover { background: var(--hover); } }
  .rowline .row:hover { box-shadow: none; }
  .rowline:has(.row.open) { background: color-mix(in srgb, var(--primary) 6%, transparent); }
  .rowline:has(.row.active) { background: var(--row-on); }
  .row.revealed { outline: 1px solid var(--primary); outline-offset: -1px; }
  /* One row's actions: hidden until the row is hovered or focused, always there on the phone. */
  .rowline .more { display: none; width: 20px; height: 20px; }
  .rowline:hover .more, .rowline:focus-within .more { display: inline-grid; }
  .menu { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 48px; padding: 0 20px; border-radius: 0; background: transparent; text-align: left; font-size: 14px; color: var(--on-surface); }
  .menu.danger { color: var(--error); }
  .prompt { display: grid; gap: 10px; padding: 4px 20px 8px; }
  .prompt-error { margin: 0; font-size: 12px; color: var(--error); }
  .prompt-actions { display: flex; justify-content: flex-end; gap: 8px; }
  /* Tree rows at --row (26 px; artboard 07 draws 22 px): 12 px per level, 1 px guides, a 2 px accent when selected. */
  .row { display: flex; align-items: center; gap: 5px; width: 100%; height: var(--row); padding: 0 4px 0 0; position: relative; background: transparent; border-radius: 0; text-align: left; font-size: 12.5px; white-space: nowrap; color: var(--on-surface); }
  .row.active::before { content: ""; position: absolute; left: 0; top: 0; bottom: 0; width: 2px; background: var(--primary); }
  .row :global(svg) { width: 14px; height: 14px; flex: none; }
  .row .chev { width: 12px; color: var(--on-surface-variant); font-size: 9px; text-align: center; flex: none; }
  .row .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .row .guide { position: absolute; top: 0; bottom: 0; width: 1px; background: var(--outline-variant); }
  /* Changed names in a softer amber than the M letter (artboard 07's #f2c97d, mixed from the tokens). */
  .row.mod .name { color: color-mix(in srgb, var(--waiting) 65%, var(--on-surface)); }
  .row.new .name { color: var(--add-fg); }
  .row.del .name, .row.conflict .name { color: var(--del-fg); }
  .row.ign .name { color: var(--outline); }
  .ign-tag { font: 10px/14px var(--mono); color: var(--outline); flex: none; }
  .rowline:hover .ign-tag, .rowline:has(.row.active) .ign-tag, .rowline:hover .row.ign .name, .rowline:has(.row.active) .row.ign .name { color: var(--on-surface-variant); }
  .g { font: 600 11px/1 var(--mono); min-width: 12px; text-align: center; flex: none; }
  .g.mod { color: var(--waiting); }
  .g.new { color: var(--done); }
  .g.del, .g.conflict { color: var(--del-fg); }
  .dotg { width: 6px; height: 6px; margin: 0 3px; border-radius: 50%; flex: none; background: var(--waiting); }
  .dotg.new { background: var(--done); }
  .dotg.del, .dotg.conflict { background: var(--del-fg); }
  .size { font: 11px var(--mono); color: var(--on-surface-variant); flex: none; }
  .empty { padding: 8px 12px; font-size: 12px; color: var(--on-surface-variant); }
  .pfoot { display: flex; align-items: center; gap: 6px; height: var(--status); padding: 0 10px; border-top: var(--hair); color: var(--outline); font: 11px var(--mono); white-space: nowrap; overflow: hidden; flex: none; }
  .pfoot span { overflow: hidden; text-overflow: ellipsis; }
  .pfoot .grow { flex: 1; }
  .pfoot .branch { flex: none; max-width: 50%; }
  .editor { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .otabs-row { display: flex; align-items: flex-end; background: var(--surface-container); flex: none; min-width: 0; }
  .otabs-row .list { display: none; }
  .otabs { display: flex; align-items: flex-end; gap: 2px; height: 40px; padding: 0 6px; overflow-x: auto; flex: 1; min-width: 0; }
  .otab { display: flex; align-items: center; height: 34px; padding-right: 4px; border-radius: var(--r-sm) var(--r-sm) 0 0; color: var(--on-surface-variant); flex-shrink: 0; }
  .otab.active { background: var(--surface-lowest); color: var(--on-surface); }
  .otab > button[role="tab"] { display: flex; align-items: center; gap: 8px; height: 100%; padding: 0 4px 0 12px; background: transparent; color: inherit; font-size: 13px; white-space: nowrap; border-radius: var(--r-sm) 0 0 0; }
  .otab .g { font-size: 10px; }
  .otab .x { width: 22px; height: 22px; padding: 0; display: grid; place-items: center; border-radius: 50%; background: transparent; color: var(--on-surface-variant); }
  .view { flex: 1; min-width: 0; min-height: 0; }
  .error { background: var(--closed-bg); color: var(--error); padding: 6px 10px; font-size: 12px; }
  /* Touch: 40 px rows and an always visible actions button (05 §3). */
  @media (max-width: 760px), (pointer: coarse) {
    .tools { height: 44px; }
    .icon-btn.sm { width: 40px; height: 40px; }
    .filter { height: 40px; margin: 0 10px 6px; padding: 0 12px; border-radius: var(--r-sm); }
    .filter input { font-size: 14px; }
    .row { height: 40px; gap: 7px; font-size: 13.5px; }
    .row :global(svg) { width: 16px; height: 16px; }
    .rowline .more { display: inline-grid; width: 40px; height: 40px; }
  }
  @container (max-width: 760px) {
    .files { grid-template-columns: 1fr; }
    .explorer { border-right: 0; }
    .editor { display: none; }
    .viewing .explorer { display: none; }
    .viewing .editor { display: flex; }
    /* Open files as chips, with the sheet listing them all (artboard 07). */
    .otabs-row { align-items: center; background: transparent; padding: 6px 4px 6px 0; }
    .otabs-row .list { display: inline-grid; }
    .otabs { height: auto; align-items: center; gap: 8px; padding: 0 12px; scrollbar-width: none; }
    .otab { height: 32px; padding-right: 2px; border-radius: var(--r-sm); border: 1px solid var(--outline-variant); }
    .otab.active { background: var(--secondary-container); color: var(--on-secondary-container); border-color: transparent; }
    .otab > button[role="tab"] { padding: 0 2px 0 8px; gap: 6px; font-size: 12px; border-radius: var(--r-sm) 0 0 var(--r-sm); }
    .otab .x { width: 24px; height: 24px; color: inherit; }
  }
  .of { display: flex; align-items: center; gap: 4px; height: 52px; padding: 0 12px 0 0; }
  .of.on { background: var(--row-on); }
  .of .pick { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; height: 100%; padding: 0 0 0 20px; background: transparent; border-radius: 0; text-align: left; }
  .of .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; line-height: 17px; }
  .of .tx b { font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .of .tx span { font-size: 12px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .acts { display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px; padding: 10px 12px 0; border-top: 1px solid var(--outline-variant); margin-top: 6px; }
  .acts > * { display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 10px 0; border-radius: var(--r-md); font-size: 12px; color: var(--on-surface-variant); background: transparent; text-decoration: none; }
  .ci { width: 48px; height: 48px; border-radius: 16px; background: var(--surface-high); display: grid; place-items: center; color: var(--on-surface); }
  .ci.down :global(svg) { rotate: 180deg; }
  .saved { margin: 6px 12px 0; padding: 6px 10px; border-radius: var(--r-sm); background: var(--surface-high); color: var(--on-surface); font-size: 13px; overflow-wrap: anywhere; }
  .saved.error { background: var(--closed-bg); color: var(--error); }
</style>
