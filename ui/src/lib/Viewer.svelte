<script lang="ts">
  import { untrack, type Snippet } from "svelte";
  import { downloadClick, downloadUrl, formatSize } from "./transfer";
  import { api, type ChangeKind, type Diff, type FileDiff, type FileView } from "./api";
  import { baseName, unsavedMessage } from "./fileEdit";
  import type { FileWritten } from "./fileOps";
  import { ask } from "./dialog";
  import { gitMark, gutterMarks, isMarkdown, movedPath } from "./explorer";
  import { onMoved } from "./tabStrip";
  import { bodyKind, needsHead } from "./editorTools";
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
    showCrumbs = true,
    guardSwitch = true,
    header,
  }: {
    token: string;
    spaceId: string;
    path: string;
    change?: ChangeKind | null;
    onback: () => void;
    /** Opens a project file a Markdown link points to. */
    onopen?: (path: string) => void;
    /** The editor's unsaved state and the file it belongs to (a rename moves that path), so a parent that can unmount
     * the viewer asks before closing it. */
    oneditdirty?: (dirty: boolean, path: string) => void;
    /** False where the parent already shows the file's path above the viewer (the desktop centre tab's breadcrumbs):
     * the bar then keeps only its actions. */
    showCrumbs?: boolean;
    /** Whether showing another file while this one has unsaved text asks first. The Files panel and the phone viewer
     * keep it (their own tab row has no unsaved dot); a desktop centre tab turns it off: the strip's dot and the
     * draft in `sessionStorage` already keep the text, so a switch never asks and never loses anything. */
    guardSwitch?: boolean;
    /** The shell's breadcrumbs, drawn on the editor's header row beside its actions (artboard 05). */
    header?: Snippet;
  } = $props();

  const stored = (key: string, fallback: boolean) => {
    const v = localStorage.getItem(key);
    return v === null ? fallback : v === "1";
  };

  let view = $state<FileView | null>(null);
  /** The text the editor holds (design/hydro-compact 08: always editable). It stays on the file it was read from, so
   * a switch held back for unsaved text keeps editing that file; `n` re-mounts the editor for every new read. */
  let doc = $state<{ key: string; path: string; raw: string; modified?: number; body: "text" | "readonly" | "head"; n: number } | null>(null);
  let reads = 0;
  let error = $state<string | null>(null);
  /** What a download or a copy did (the Android app saves into Downloads), shown briefly. */
  let saved = $state<{ text: string; failed: boolean } | null>(null);
  let savedTimer: ReturnType<typeof setTimeout> | undefined;
  let showChanges = $state(stored("hydro.marks", true));
  /** Reported by the editor: its text differs from what was read. */
  let draftDirty = $state(false);
  /** The viewer was asked to show another file while the editor had unsaved text; the load waits for the answer. */
  let deferred = $state(false);
  let asking = false;
  let fileDiff = $state<FileDiff | null>(null);
  /** Bumped by a save, so the changed-line marks are fetched again. */
  let diffTick = $state(0);

  let marks = $derived(showChanges ? gutterMarks(fileDiff) : new Map());
  let shownPath = $derived(doc?.path ?? path);
  let crumbs = $derived(shownPath.split("/"));
  // The spaces list and git status refresh every few seconds and pass a new space object each time; reading
  // `spaceId` straight from it reloaded the file, replacing the text and resetting its scroll. Only another file does.
  let key = $derived(viewKey(spaceId, path));
  let kind = $derived(change);
  let git = $derived(kind && doc?.path === path ? { ...gitMark(kind), additions: fileDiff?.additions ?? 0, deletions: fileDiff?.deletions ?? 0 } : null);
  let shown: string | null = null;

  const loadEditor = () => import("./FileEditor.svelte");

  /** The rendered editor, so a parent that already got the user's answer can settle its draft before it unmounts. */
  let editor = $state<{ dropDraft: () => void } | undefined>(undefined);

  /** Forgets the draft of the file being edited: the user chose to drop the unsaved text (a switch, a closed tab, a
   * deleted file). Without this the editor would write it back while unmounting. */
  export function dropDraft() {
    editor?.dropDraft();
  }

  // Files announces what a rename or a confirmed delete moved. A rename is the SAME document (the daemon keeps its
  // mtime and Files moved its draft): the text, the base mtime and the caret stay, the tab follows the new path and a
  // save goes there; no reload and no "Discard changes?" question. A delete was already confirmed: the draft is
  // dropped here, before the strip unmounts this editor and it writes the text back as an orphan draft.
  $effect(() =>
    onMoved((m) => {
      if (m.space !== spaceId || doc === null) return;
      if (m.to === null) {
        if (movedPath(doc.path, m.from, m.from) !== null) {
          editor?.dropDraft();
          endEdit();
          // Its tab closes (or the next one takes its place): no reload and never a second "Discard changes?".
          deferred = false;
          doc = null;
          view = null;
          shown = null;
        }
        return;
      }
      const to = movedPath(doc.path, m.from, m.to);
      if (to === null) return;
      shown = viewKey(spaceId, to);
      doc = { ...doc, path: to, key: shown };
    }),
  );

  $effect(() => {
    const next = key;
    if (keepsScroll(shown, next)) return;
    shown = next;
    // Back on the file a held-back switch kept on screen: nothing to load, the editor is still there.
    if (doc !== null && doc.key === next && deferred) {
      deferred = false;
      return;
    }
    // Unsaved text is never dropped silently: ask first, and keep editing the old file if the answer is no. A centre
    // tab does not ask (phase 18 A1): the draft keeps the text and its tab keeps the dot.
    if (guardSwitch && doc !== null && doc.key !== next && draftDirty) {
      deferred = true;
      untrack(confirmLeave);
      return;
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

  /** The editor is leaving its file. With `kept` the text stays as a draft (a centre tab switch): the shell's dot
   * stays on that tab, which says the text is still there to restore. */
  function endEdit(kept = false) {
    const was = doc?.path ?? path;
    draftDirty = false;
    if (!kept) oneditdirty?.(false, was);
  }

  /** The answer to a switch that was held back for unsaved text. */
  async function confirmLeave() {
    if (doc === null || asking) return;
    asking = true;
    const discard = await ask(unsavedMessage(baseName(doc.path)));
    asking = false;
    if (!discard) return;
    deferred = false;
    editor?.dropDraft();
    endEdit();
    load();
  }

  /** The editor stays on the file it saved; a switch that waited for it goes ahead now. */
  function savedEdit(written: FileWritten) {
    if (view) view = { ...view, size: written.size, modified: written.modified };
    diffTick++;
    if (deferred) {
      deferred = false;
      endEdit();
      load();
    }
  }

  /** Reads the file; a text file over 2 MiB comes back as its first 2 MiB (`head=1`), read-only. */
  async function load() {
    const target = path;
    const sid = spaceId;
    const k = key;
    endEdit(!guardSwitch && draftDirty);
    view = null;
    doc = null;
    error = null;
    try {
      const q = new URLSearchParams({ path: target });
      let v = await api<FileView>(token, "GET", `/spaces/${sid}/file/view?${q}`);
      if (target !== path) return;
      if (needsHead(v)) {
        q.set("head", "1");
        v = await api<FileView>(token, "GET", `/spaces/${sid}/file/view?${q}`);
        if (target !== path) return;
      }
      view = v;
      const body = bodyKind(v);
      if (v.content.kind === "text" && body !== "binary" && body !== "too_large") {
        doc = { key: k, path: target, raw: v.content.text, modified: v.modified, body, n: ++reads };
      }
    } catch (e) {
      if (target === path) error = (e as Error).message;
    }
  }

  // Changed-line marks come from the file's worktree diff, fetched only for files git reports as changed.
  $effect(() => {
    void key;
    void diffTick;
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

  function note(text: string, failed = false) {
    saved = { text, failed };
    clearTimeout(savedTimer);
    savedTimer = setTimeout(() => (saved = null), 5000);
  }

  async function download(e: MouseEvent) {
    try {
      const said = await downloadClick(e, token, spaceId, shownPath);
      if (said) note(said);
    } catch (err) {
      note((err as Error).message, true);
    }
  }

  async function copyPath() {
    try {
      await navigator.clipboard.writeText(shownPath);
      note("Ruta copiada.");
    } catch {
      note("Este navegador no permitió copiar la ruta.", true);
    }
  }

  function toggleMarks() {
    showChanges = !showChanges;
    localStorage.setItem("hydro.marks", showChanges ? "1" : "0");
  }
</script>

{#snippet crumbbar()}
  {#if showCrumbs}{@render pathCrumbs()}{/if}
{/snippet}

{#snippet pathCrumbs()}
  <button class="icon-btn sm back" onclick={onback} aria-label="Volver a los archivos"><Icon name="i-back" size={18} /></button>
  <span class="crumbs" title={shownPath}>
    {#each crumbs as part, i}
      {#if i < crumbs.length - 1}<span class="dir">{part}</span><span class="sep" aria-hidden="true">›</span>{:else}<b>{part}</b>{/if}
    {/each}
  </span>
{/snippet}

{#snippet tools()}
  {#if doc}
    <button class="ib marks" aria-pressed={showChanges} aria-label="Marcar las líneas cambiadas" title="Marcar las líneas cambiadas" onclick={toggleMarks}><Icon name="i-diff" size={16} /></button>
  {/if}
  <a class="ib download" href={downloadUrl(token, spaceId, shownPath)} onclick={download} download title="Descargar" aria-label="Descargar"><Icon name="i-upload" size={16} /></a>
{/snippet}

{#snippet getIt()}
  <a class="act" href={downloadUrl(token, spaceId, shownPath)} onclick={download} download>Descargar</a>
{/snippet}

<div class="viewer">
  {#if doc}
    {#await loadEditor()}
      <header class="crumbbar">{@render crumbbar()}</header>
      <div class="notice">Cargando…</div>
    {:then ed}
      {#key doc.n}
        <ed.default
          bind:this={editor}
          {token}
          {spaceId}
          path={doc.path}
          raw={doc.raw}
          modified={doc.modified}
          size={view?.size ?? doc.raw.length}
          body={doc.body}
          {marks}
          {git}
          markdown={isMarkdown(doc.path)}
          crumbs={header ?? crumbbar}
          {tools}
          download={getIt}
          onsaved={savedEdit}
          ondirty={(dirty: boolean) => {
            draftDirty = dirty;
            oneditdirty?.(dirty, doc?.path ?? path);
          }}
          onopen={(p: string) => onopen?.(p)}
        />
      {/key}
    {:catch e}
      <header class="crumbbar">{@render crumbbar()}</header>
      <div class="notice error">{(e as Error).message}</div>
    {/await}
  {:else}
    <header class="crumbbar">{@render crumbbar()}<span class="grow"></span>{@render tools()}</header>
    {#if error}
      <div class="notice error">{error}</div>
    {:else if !view}
      <div class="notice">Cargando…</div>
    {:else}
      <!-- Binary, or over 2 MiB and not text the daemon can cut (design/hydro-compact 08, states 07 and 08). -->
      <div class="void">
        <Icon name="i-files" size={24} />
        {#if view.content.kind === "binary"}
          <h3>Archivo binario · {formatSize(view.size)}</h3>
          <p>Hydro solo abre texto. Descárgalo para abrirlo con otro programa.</p>
        {:else}
          <h3>Demasiado grande para abrirlo · {formatSize(view.size)}</h3>
          <p>Hydro abre y edita archivos de hasta 2 MiB. Descárgalo, o ábrelo desde una consola.</p>
        {/if}
        <div class="row">
          {@render getIt()}
          <button class="act" onclick={copyPath}>Copiar ruta</button>
        </div>
      </div>
      <footer class="sbar"><span>Solo lectura · {view.content.kind === "binary" ? "binario" : "demasiado grande"}</span><span class="grow"></span><span>{formatSize(view.size)}</span></footer>
    {/if}
  {/if}
  {#if saved}<div class="saved" class:failed={saved.failed} role="status">{saved.text}</div>{/if}
</div>

<style>
  .viewer { position: relative; display: flex; flex-direction: column; height: 100%; min-width: 0; background: var(--surface-lowest); container: viewer / inline-size; }
  .crumbbar { display: flex; align-items: center; gap: 4px; height: var(--crumb); padding: 0 4px 0 8px; border-bottom: var(--hair); font: var(--t-meta); color: var(--on-surface-variant); min-width: 0; flex: none; }
  .back { display: none; }
  .crumbs { display: flex; align-items: center; min-width: 0; overflow: hidden; white-space: nowrap; flex-shrink: 1; font: var(--t-meta); color: var(--on-surface-variant); }
  .crumbs .dir { flex-shrink: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; padding: 1px 3px; }
  .crumbs .sep { padding: 0 1px; color: var(--outline); flex: none; }
  .crumbs b { padding: 1px 3px; color: var(--on-surface); font-weight: 500; flex: none; }
  .grow { flex: 1; }
  .ib { width: 24px; height: 22px; padding: 0; display: inline-grid; place-items: center; background: transparent; color: var(--on-surface-variant); border-radius: var(--r-xs); flex: none; }
  .ib[aria-pressed="true"] { background: var(--surface-highest); color: var(--on-surface); }
  .ib:hover { background: var(--hover); }
  .download :global(svg) { rotate: 180deg; }
  .act { display: inline-flex; align-items: center; height: 22px; padding: 0 8px; font: var(--t-meta); color: inherit; background: transparent; border: 1px solid currentColor; border-radius: var(--r-xs); text-decoration: none; flex: none; }
  .void .act { color: var(--on-surface-variant); border-color: var(--outline); height: 24px; }
  .act:hover { background: var(--hover); }
  .notice { padding: 24px; color: var(--on-surface-variant); }
  .notice.error { color: var(--error); }
  .void { flex: 1; min-height: 0; display: grid; place-content: center; justify-items: center; gap: 8px; padding: 16px; text-align: center; color: var(--outline); }
  .void h3 { margin: 0; font: var(--t-title); color: var(--on-surface); }
  .void p { margin: 0; max-width: 420px; font: var(--t-body); color: var(--on-surface-variant); }
  .void .row { display: flex; gap: 6px; justify-content: center; margin-top: 2px; }
  .sbar { display: flex; align-items: center; gap: 14px; height: var(--status); padding: 0 12px 0 15px; border-top: var(--hair); background: var(--surface-low); font: 12px/1 var(--mono); color: var(--on-surface-variant); white-space: nowrap; flex: none; }
  .saved { position: absolute; left: 50%; bottom: 36px; transform: translateX(-50%); max-width: calc(100% - 24px); padding: 6px 12px; border: var(--hair); border-radius: var(--r-xs); background: var(--surface-high); color: var(--on-surface); font: var(--t-body); overflow-wrap: anywhere; box-shadow: var(--shadow-pop); z-index: 5; }
  .saved.failed { background: var(--closed-bg); color: var(--error); }
  /* A phone-wide bar keeps Find, Save and Download; the marks stay as they were last set. */
  @container viewer (max-width: 480px) {
    .marks { display: none; }
  }
  @container viewer (max-width: 760px) {
    .back { display: inline-grid; }
    .crumbbar { padding-left: 2px; }
    .crumbs .dir, .crumbs .sep { display: none; }
  }
  @media (max-width: 760px), (pointer: coarse) {
    .crumbbar { height: 48px; }
    .ib { width: 40px; height: 40px; }
    .act, .void .act { height: 40px; padding: 0 16px; font-size: 13px; border-radius: var(--r-full); }
  }
</style>
