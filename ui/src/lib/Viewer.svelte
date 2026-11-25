<script lang="ts">
  import { untrack } from "svelte";
  import { downloadClick, downloadUrl, formatSize } from "./transfer";
  import { api, type ChangeKind, type Diff, type FileDiff, type FileView } from "./api";
  import { baseName, forEdit, loadDraft, unsavedMessage, type DraftStorage } from "./fileEdit";
  import { ask } from "./dialog";
  import { gutterMarks, indentLevels, isMarkdown, markdownMode, type MarkdownMode } from "./explorer";
  import { escapeHtml, HIGHLIGHT_LIMIT } from "./text";
  import { keepsScroll, viewKey } from "./viewerScroll";
  import Icon from "./Icon.svelte";

  let {
    token,
    spaceId,
    path,
    change = null,
    onback,
    onopen,
    oneditdirty,
  }: {
    token: string;
    spaceId: string;
    path: string;
    change?: ChangeKind | null;
    onback: () => void;
    /** Opens a project file a Markdown link points to. */
    onopen?: (path: string) => void;
    /** The editor's unsaved state, so a parent that can unmount the viewer asks before closing it. */
    oneditdirty?: (dirty: boolean) => void;
  } = $props();

  const stored = (key: string, fallback: boolean) => {
    const v = localStorage.getItem(key);
    return v === null ? fallback : v === "1";
  };

  let view = $state<FileView | null>(null);
  let lines = $state<string[]>([]);
  let guides = $state<{ unit: number; levels: number[] }>({ unit: 4, levels: [] });
  let error = $state<string | null>(null);
  /** What a download did (the Android app saves into Downloads), shown briefly under the bar. */
  let saved = $state<{ text: string; failed: boolean } | null>(null);
  let savedTimer: ReturnType<typeof setTimeout> | undefined;
  // Phones wrap by default (artboard 07); a choice once made is kept.
  let wrap = $state(stored("hydro.wrap", matchMedia("(pointer: coarse)").matches));
  let showChanges = $state(stored("hydro.marks", true));
  /** The editor replaces the code view while it is open; saving reloads the file. It stays pinned to the file it was
   * opened on (and to the mtime it saw), so a tab switch while it has unsaved text never throws that text away. */
  let editingPath = $state<string | null>(null);
  let editingRaw = $state<string | null>(null);
  let editingModified = $state<number | undefined>(undefined);
  /** Reported by the editor: its text differs from what was read. */
  let draftDirty = $state(false);
  /** The viewer was asked to show another file while the editor had unsaved text; the load waits for the answer. */
  let deferred = $state(false);
  let asking = false;
  let fileDiff = $state<FileDiff | null>(null);
  let lang = $state("text");
  /** The file's text, for the Markdown preview. */
  let source = $state<string | null>(null);
  let mode = $state<MarkdownMode>(markdownMode(localStorage.getItem("hydro.markdown"), matchMedia("(pointer: coarse), (max-width: 760px)").matches));

  let marks = $derived(showChanges ? gutterMarks(fileDiff) : new Map());
  let crumbs = $derived(path.split("/"));
  let markdown = $derived(isMarkdown(path) && source !== null);
  let preview = $derived(markdown && mode === "preview");
  // The spaces list and git status refresh every few seconds and pass a new space object each time; reading
  // `spaceId` straight from it reloaded the file, replacing the code and resetting its scroll. Only another file does.
  let key = $derived(viewKey(spaceId, path));
  let kind = $derived(change);
  let shown: string | null = null;

  const loadMarkdown = () => import("./MarkdownView.svelte");
  const loadEditor = () => import("./FileEditor.svelte");

  /** The rendered editor, so a parent that already got the user's answer can settle its draft before it unmounts. */
  let editor = $state<{ dropDraft: () => void } | undefined>(undefined);

  /** Forgets the draft of the file being edited: the user chose to drop the unsaved text (a switch, a closed tab, a
   * deleted file). Without this the editor would write it back while unmounting. */
  export function dropDraft() {
    editor?.dropDraft();
  }

  /** `sessionStorage`, or null where the browser refuses it: then nothing was ever stored to restore. */
  function storage(): DraftStorage | null {
    try {
      return sessionStorage;
    } catch {
      return null;
    }
  }

  $effect(() => {
    const next = key;
    if (keepsScroll(shown, next)) return;
    shown = next;
    if (editingPath !== null && editingPath !== path) {
      // Unsaved text is never dropped silently: ask first, and keep editing the old file if the answer is no.
      if (draftDirty) {
        deferred = true;
        untrack(confirmLeave);
        return;
      }
      endEdit();
    }
    untrack(load);
  });

  $effect(() => {
    if (!draftDirty) return;
    const guard = (e: BeforeUnloadEvent) => {
      e.preventDefault();
      e.returnValue = "";
    };
    window.addEventListener("beforeunload", guard);
    return () => window.removeEventListener("beforeunload", guard);
  });

  function endEdit() {
    editingPath = null;
    editingRaw = null;
    editingModified = undefined;
    draftDirty = false;
    oneditdirty?.(false);
  }

  function startEdit() {
    if (source === null) return;
    editingPath = path;
    editingRaw = source;
    editingModified = view?.modified;
    draftDirty = false;
  }

  /** The answer to a switch that was held back for unsaved text. */
  async function confirmLeave() {
    const old = editingPath;
    if (old === null || asking) return;
    asking = true;
    const discard = await ask(unsavedMessage(baseName(old)));
    asking = false;
    if (!discard) return;
    deferred = false;
    editor?.dropDraft();
    endEdit();
    load();
  }

  function closeEdit() {
    const pending = deferred;
    deferred = false;
    endEdit();
    if (pending) load();
  }

  function savedEdit() {
    deferred = false;
    endEdit();
    load();
  }

  function load() {
    const target = path;
    const sid = spaceId;
    view = null;
    lines = [];
    source = null;
    error = null;
    api<FileView>(token, "GET", `/spaces/${spaceId}/file/view?${new URLSearchParams({ path: target })}`)
      .then(async (v) => {
        if (target !== path) return;
        view = v;
        if (v.content.kind !== "text") return;
        source = v.content.text;
        // Unsaved text from an editor an unmount took away (tab switch, space switch, closed center tab) reopens the
        // editor with it, marked as restored, instead of being dropped.
        if (editingPath === null && v.editable !== false) {
          const store = storage();
          const draft = store ? loadDraft(store, sid, target) : null;
          if (draft && draft.text !== forEdit(v.content.text)) {
            editingPath = target;
            editingRaw = v.content.text;
            editingModified = v.modified;
          }
        }
        const text = v.content.text.replace(/\r\n/g, "\n").replace(/\n$/, "");
        const raw = text.split("\n");
        guides = indentLevels(raw);
        lines = raw.map(escapeHtml);
        const hl = await import("./highlight");
        if (target !== path) return;
        lang = hl.languageFor(target);
        if (text.length <= HIGHLIGHT_LIMIT) {
          const colored = await hl.highlightLines(text, lang).catch(() => null);
          if (colored && target === path) lines = colored;
        }
      })
      .catch((e) => (error = e.message));
  }

  // Changed-line marks come from the file's worktree diff, fetched only for files git reports as changed.
  $effect(() => {
    void key;
    const changed = kind;
    untrack(() => {
      const target = path;
      fileDiff = null;
      if (!changed || changed === "deleted") return;
      api<Diff>(token, "GET", `/spaces/${spaceId}/git/diff?${new URLSearchParams({ path: target })}`)
        .then((d) => {
          if (target === path) fileDiff = d.files[0] ?? null;
        })
        .catch(() => {});
    });
  });

  function toggle(key: string, on: boolean) {
    localStorage.setItem(key, on ? "1" : "0");
    return on;
  }

  async function download(e: MouseEvent) {
    try {
      const said = await downloadClick(e, token, spaceId, path);
      if (!said) return;
      saved = { text: said, failed: false };
    } catch (err) {
      saved = { text: (err as Error).message, failed: true };
    }
    clearTimeout(savedTimer);
    savedTimer = setTimeout(() => (saved = null), 5000);
  }

  function setMode(next: MarkdownMode) {
    localStorage.setItem("hydro.markdown", next);
    mode = next;
  }
</script>

<div class="viewer">
  <header class="crumbbar" class:md={markdown}>
    <button class="icon-btn sm back" onclick={onback} aria-label="Back to files"><Icon name="i-back" size={18} /></button>
    <span class="crumbs" title={path}>
      {#each crumbs as part, i}
        {#if i < crumbs.length - 1}<span class="dir">{part}</span><Icon name="i-chev" size={16} />{:else}<b>{part}</b>{/if}
      {/each}
    </span>
    {#if view}
      <span class="meta">
        {#if lines.length}{lines.length} lines{:else}{formatSize(view.size)}{/if}<span class="ro">{view.content.kind !== "text" || view.editable === false ? " · read-only" : ""}</span>{#if fileDiff}{" · "}<span class="plus">+{fileDiff.additions}</span> <span class="minus">−{fileDiff.deletions}</span>{/if}
      </span>
    {/if}
    <span class="grow"></span>
    {#if markdown}
      <span class="seg" role="group" aria-label="Markdown view">
        <button class:on={!preview} aria-pressed={!preview} onclick={() => setMode("code")}>Code</button>
        <button class:on={preview} aria-pressed={preview} onclick={() => setMode("preview")}>Preview</button>
      </span>
    {/if}
    {#if !preview}
      <button class="tg" class:on={showChanges} aria-pressed={showChanges} title="Mark changed lines" onclick={() => (showChanges = toggle("hydro.marks", !showChanges))}>
        <Icon name="i-diff" size={16} />Changes
      </button>
      <button class="tg" class:on={wrap} aria-pressed={wrap} title="Wrap long lines" onclick={() => (wrap = toggle("hydro.wrap", !wrap))}>Wrap</button>
    {/if}
    {#if view?.content.kind === "text" && view?.editable !== false}
      <!-- The pressed toggle does nothing: leaving edit mode is the editor's own Cancel, which knows whether there is
           unsaved text and asks before dropping it. -->
      <button class="tg" class:on={editingPath !== null} aria-pressed={editingPath !== null} title="Edit this file" onclick={() => editingPath === null && startEdit()}>Edit</button>
    {/if}
    <a class="icon-btn sm download" href={downloadUrl(token, spaceId, path)} onclick={download} download title="Download" aria-label="Download"><Icon name="i-upload" size={16} /></a>
  </header>
  {#if saved}<div class="saved" class:failed={saved.failed} role="status">{saved.text}</div>{/if}
  {#if editingPath !== null && editingRaw !== null}
    {#await loadEditor() then ed}
      <div class="editpane">
        {#key editingPath}
          <ed.default
            bind:this={editor}
            {token}
            {spaceId}
            path={editingPath}
            raw={editingRaw}
            modified={editingModified}
            onclose={closeEdit}
            onsaved={savedEdit}
            ondirty={(dirty: boolean) => {
              draftDirty = dirty;
              oneditdirty?.(dirty);
            }}
          />
        {/key}
      </div>
    {:catch e}
      <div class="notice error">{(e as Error).message}</div>
    {/await}
  {:else if error}
    <div class="notice error">{error}</div>
  {:else if !view}
    <div class="notice">Loading…</div>
  {:else if view.content.kind === "binary"}
    <div class="notice">Binary file. <a href={downloadUrl(token, spaceId, path)} onclick={download} download>Download it</a>.</div>
  {:else if view.content.kind === "too_large"}
    <div class="notice">Too large to display ({formatSize(view.size)}). <a href={downloadUrl(token, spaceId, path)} onclick={download} download>Download it</a>.</div>
  {:else if preview && source !== null}
    <div class="preview">
      {#await loadMarkdown() then md}
        <md.default {source} {path} onopen={(p: string) => onopen?.(p)} />
      {:catch e}
        <div class="notice error">{(e as Error).message}</div>
      {/await}
    </div>
  {:else}
    <div class="code" class:wrap aria-label="{path}, {lang}">
      <table style:--unit={guides.unit}>
        <tbody>
          {#each lines as line, i}
            <tr><td class="ln {marks.get(i + 1) ?? ''}">{i + 1}</td><td class="src" style:--ig={guides.levels[i] || null}>{@html line}{"\n"}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .viewer { display: flex; flex-direction: column; height: 100%; min-width: 0; background: var(--surface-lowest); }
  .crumbbar { display: flex; align-items: center; gap: 6px; height: 40px; padding: 0 6px 0 14px; border-bottom: var(--hair); font-size: 12px; color: var(--on-surface-variant); min-width: 0; flex: none; }
  .back { display: none; }
  .crumbs { display: flex; align-items: center; gap: 4px; min-width: 0; overflow: hidden; white-space: nowrap; flex-shrink: 1; }
  .crumbs .dir { flex-shrink: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .crumbs b { color: var(--on-surface); font-weight: 500; flex: none; }
  .meta { margin-left: 8px; white-space: nowrap; }
  .plus { color: var(--add-fg); font-family: var(--mono); }
  .minus { color: var(--del-fg); font-family: var(--mono); }
  .grow { flex: 1; }
  .tg { display: inline-flex; align-items: center; gap: 6px; height: 28px; padding: 0 10px; border-radius: var(--r-full); border: 1px solid var(--outline-variant); background: transparent; color: var(--on-surface-variant); font-size: 12px; flex: none; }
  .tg.on { background: var(--secondary-container); color: var(--on-secondary-container); border-color: transparent; }
  .seg { display: inline-flex; height: 28px; border: 1px solid var(--outline-variant); border-radius: var(--r-full); overflow: hidden; flex: none; }
  .seg button { height: 100%; padding: 0 10px; border-radius: 0; background: transparent; color: var(--on-surface-variant); font-size: 12px; }
  .seg button + button { border-left: 1px solid var(--outline-variant); }
  .seg button.on { background: var(--secondary-container); color: var(--on-secondary-container); }
  .preview { flex: 1; min-height: 0; overflow-y: auto; overflow-x: hidden; }
  .editpane { flex: 1; min-height: 0; }
  .download :global(svg) { rotate: 180deg; }
  .notice { padding: 24px; color: var(--on-surface-variant); }
  .notice.error { color: var(--error); }
  .saved { padding: 6px 14px; background: var(--surface-high); color: var(--on-surface); font-size: 13px; overflow-wrap: anywhere; flex: none; }
  .saved.failed { background: var(--closed-bg); color: var(--error); }
  .code { flex: 1; overflow: auto; padding-top: 6px; font: 13px/21px var(--mono); tab-size: 4; -moz-tab-size: 4; }
  table { border-collapse: collapse; min-width: 100%; }
  td { padding: 0; vertical-align: top; }
  .ln { width: 1px; white-space: nowrap; color: var(--outline); text-align: right; padding: 0 16px 0 10px; user-select: none; position: sticky; left: 0; background-color: var(--surface-lowest); min-width: 3ch; }
  /* Changed-line marks: a 3 px bar on the gutter's left edge. */
  .ln.add { box-shadow: inset 3px 0 var(--add-fg); }
  .ln.mod { box-shadow: inset 3px 0 var(--waiting); }
  .ln.del { background-image: linear-gradient(var(--del-fg), var(--del-fg)); background-size: 3px 6px; background-repeat: no-repeat; }
  .src { white-space: pre; padding-right: 24px; color: var(--on-surface); }
  /* Indent guides: one 1 px line per indentation unit, drawn under the leading whitespace. */
  .src { background-image: repeating-linear-gradient(to right, var(--surface-high) 0 1px, transparent 1px calc(var(--unit) * 1ch)); background-size: calc(var(--ig, 0) * var(--unit) * 1ch) 100%; background-repeat: no-repeat; }
  .wrap .src { white-space: pre-wrap; word-break: break-all; }
  tr:hover .src, tr:hover .ln { background-color: var(--surface-low); }
  @container (max-width: 760px) {
    .back { display: inline-grid; }
    .crumbbar { padding-left: 2px; }
    .crumbs .dir, .crumbs :global(svg), .ro, .tg :global(svg) { display: none; }
    .meta { margin-left: 4px; }
    .tg { padding: 0 8px; }
    .md .meta { display: none; }
    .seg button { padding: 0 8px; }
    .code { font-size: 12px; line-height: 20px; }
  }
</style>
