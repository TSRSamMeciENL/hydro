<script lang="ts">
  import { tick, untrack } from "svelte";
  import { api, errorMessage, isRemote, type ChangeKind, type GitStatus, type Space, type TreeEntry } from "./api";
  import { getPreferences, onPreferences, setPreferences } from "./prefs";
  import { Conflict, downloadClick, downloadStream, downloadToDevice, downloadUrl, failTransfer, finishTransfer, newTransfer, openSaved, showDownloads, upload, withProgress, type Transfer, type TransferCard } from "./transfer";
  import { filesBridge, saveBlob } from "./saveFile";
  import { beginLoad, finishLoad, loadView, newLoad, resetLoad } from "./loading";
  import { ask } from "./dialog";
  import { focusAfterDelete, ignoredPaths, indexStatus, movedPath, movePaths, nameRange, revealItem, revealKey, rowStatus, showsReveal, treeKey, treeRows, withDeleted } from "./explorer";
  import { deleteMessage, dropDrafts, joinPath, moveDrafts, parentPath, unsavedMessage, validName, type DraftStorage } from "./fileEdit";
  import { countTree, fsOp, revealInExplorer } from "./fileOps";
  import { fileIcon } from "./fileIcons";
  import { nextActive } from "./tabs";
  import { openFileRows, openFiles, type OpenFiles, type OpenFilesAction } from "./openFiles";
  import { absolutePath, announceMoved, onReveal, revealSteps, type Reveal } from "./tabStrip";
  import { footer, fresh, idleRemote, listings, loadListing, mergeFiles, remoteSearch, searchUrl, type FileList, type Listing, type Remote } from "./quickOpen";
  import { foldersOf, searchFiles, type Hit } from "./fileSearch";
  import type { MachineInfo } from "./machines";
  import { onFilesCommand } from "./shortcuts";
  import Icon from "./Icon.svelte";
  import DownloadCard from "./DownloadCard.svelte";
  import LoadBar from "./LoadBar.svelte";
  import Skeleton from "./Skeleton.svelte";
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
  /** The project's whole file list, the one quick open searches: a filter looks there, not only in the loaded tree. */
  let listing = $state<Listing | null>(null);
  let listingLoading = $state(false);
  let listingError = $state<string | null>(null);
  /** The daemon's own name search: the listing stops at its cap, so a log under an ignored `storage/logs` (or any file
   * the capped list left out) is only found by asking `?q=`. It follows this machine's ignored-files setting, exactly
   * as the listing does. */
  let remote = $state<Remote>(idleRemote());
  let remoteCtl: ReturnType<typeof remoteSearch> | null = null;
  /** The folders of the ignored matches, so a row inside an ignored folder is not tagged twice, as in the tree. */
  let ignoredDirs = $derived(new Set([...remote.ignored].flatMap(foldersOf)));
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
  /** The phone's download card (S11): the streamed transfer and, when done, what the Android app saved. */
  let transfer = $state<TransferCard | null>(null);
  let transferCtrl: AbortController | null = null;
  /** Numbers this panel's downloads, so one transfer's late reading never lands on another's card. */
  let transferSeq = 0;
  /** The files tree's first load (S9): the bar at once, a skeleton after 150 ms, then reason + Reintentar on failure. */
  let treeLoad = $state(newLoad());
  let treeView = $derived(loadView(treeLoad));
  /** Skeleton rows shaped like the tree: depth and name width, from artboard 15. */
  const SKELETON_TREE = [
    { depth: 0, w: 118 },
    { depth: 0, w: 103 },
    { depth: 1, w: 128 },
    { depth: 1, w: 111 },
    { depth: 2, w: 138 },
    { depth: 3, w: 98 },
    { depth: 3, w: 123 },
    { depth: 3, w: 114 },
    { depth: 1, w: 131 },
    { depth: 0, w: 105 },
    { depth: 0, w: 126 },
    { depth: 1, w: 94 },
    { depth: 2, w: 118 },
    { depth: 0, w: 103 },
    { depth: 0, w: 128 },
  ];
  let picker: HTMLInputElement;
  /** The filter field, which the Search in Files shortcut focuses. */
  let filterEl = $state<HTMLInputElement>();
  /** New file / new folder / rename, typed in a field inside the tree (artboard 07): a new row under the folder, or
   * the row's own name. Enter confirms, Escape or leaving the field cancels; nothing is created without Enter. */
  type Edit =
    | { kind: "create" | "mkdir"; dir: string; value: string; error: string | null }
    | { kind: "rename"; from: string; dir: boolean; value: string; error: string | null };
  let edit = $state<Edit | null>(null);
  /** A row's actions: a bottom sheet on touch (the ⋮ button, a long press), a menu at the pointer on desktop. */
  let actions = $state<TreeEntry | null>(null);
  let menu = $state<{ entry: TreeEntry; x: number; y: number } | null>(null);
  let menuEl = $state<HTMLDivElement>();
  /** The header's ⋯ menu (artboard 01): the actions the mockup's three buttons leave out of the head. */
  let tools = $state<{ x: number; y: number } | null>(null);
  let toolsEl = $state<HTMLDivElement>();

  let git = $derived(indexStatus(status));
  let kinds = $derived(new Map<string, ChangeKind>((status?.files ?? []).map((f) => [f.path, f.kind])));
  /** Files git reports deleted: not on disk, so the listing misses them; they come back as struck-through D rows. */
  let deleted = $derived((status?.files ?? []).filter((f) => f.kind === "deleted").map((f) => f.path));
  let rows = $derived(withDeleted(treeRows(children, expanded, "", ignored), deleted, children, ""));
  /** A non-empty filter searches the whole listing; an empty one leaves the tree exactly as it is. */
  let searching = $derived(filter.trim() !== "");
  let found = $derived(searchFiles(mergeFiles(listing?.files ?? [], remote.files), filter));
  let openPaths = $derived(onopen ? (opened?.files ?? []) : tabs);
  let shownPath = $derived(onopen ? (opened?.file ?? null) : active);

  async function load(dir: string) {
    const first = dir === "" && !treeLoad.loaded;
    if (first) beginLoad(treeLoad);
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
      if (first) finishLoad(treeLoad);
    } catch (e) {
      error = (e as Error).message;
      if (first) finishLoad(treeLoad, (e as Error).message);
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

  // The desktop shortcuts that act in this panel (S6): Search in Files focuses the filter, New file starts a file in
  // the folder on screen (and leaves the filter, so its field shows). A command that arrives before the panel mounts
  // is handed over as it does.
  $effect(() =>
    onFilesCommand((c) => {
      if (c === "search") return void focusFilter();
      filter = "";
      void startNew("create", currentDir);
    }),
  );

  // Whether ignored files show is the daemon's preference, not this panel's: Settings changes it while this panel
  // stays mounted, and its own button stores it there.
  $effect(() => {
    const t = token;
    let live = true;
    untrack(() => {
      getPreferences(api, t).then((p) => live && (showIgnored = p.show_ignored), () => {});
    });
    const off = onPreferences((p) => (showIgnored = p.show_ignored));
    return () => {
      live = false;
      off();
    };
  });

  $effect(() => {
    // One request per space and ignored-files setting, shared with quick open: only a filter needs the whole list.
    const id = spaceId;
    const a = showIgnored;
    const t = token;
    if (!searching) return;
    const cached = listings.get(id);
    if (fresh(cached, id, a, Date.now())) {
      listing = cached!;
      listingError = null;
      return;
    }
    let live = true;
    untrack(() => {
      if (listing?.space !== id) listing = null;
    });
    listingLoading = true;
    listingError = null;
    loadListing((path) => api<{ files: string[]; truncated?: boolean }>(t, "GET", path), id, a)
      .then(
        (l) => live && (listing = l),
        (e) => live && (listingError = (e as Error).message),
      )
      .finally(() => live && (listingLoading = false));
    return () => {
      live = false;
    };
  });

  // One controller per space and ignored-files setting: flipping the setting asks the daemon again.
  $effect(() => {
    const t = token;
    const id = spaceId;
    const a = showIgnored;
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

  // The typed text reaches the daemon's search debounced; an empty filter clears it and leaves the tree.
  $effect(() => {
    const text = filter;
    void showIgnored;
    untrack(() => remoteCtl?.update(text));
  });

  /** A search row: a folder is revealed and opened in the tree (reveal opens the folders above it), a file opens as a
   * tree row's file does. */
  async function pick(hit: Hit) {
    if (!hit.dir) {
      open({ name: hit.name, path: hit.path, dir: false, size: 0 });
      return;
    }
    await reveal({ path: hit.path, dir: true });
    expanded[hit.path] = true;
    if (!children[hit.path]) await load(hit.path);
  }

  /** Shows or hides the ignored entries of this machine, for this panel and every other client (Settings). */
  async function toggleIgnored() {
    const next = !showIgnored;
    showIgnored = next;
    try {
      await setPreferences(api, token, { show_ignored: next });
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
      resetLoad(treeLoad);
      listing = null;
      listingError = null;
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
    ({ tabs, active, viewing, sheet } = openFiles({ tabs, active, viewing, sheet }, action, nextActive));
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
    await closeAnswered([path]);
  }

  /**
   * Closes tabs whose text the user already answered for (a discard, a confirmed delete): the text goes, and so does
   * the draft it was kept in. The viewer leaves before the next tab takes its place, so it never asks a second time.
   */
  async function closeAnswered(paths: string[]) {
    let next: OpenFiles = { tabs, active, viewing, sheet };
    for (const path of paths) next = openFiles(next, { type: "close", path }, nextActive);
    if (active !== null && paths.includes(active)) {
      viewer?.dropDraft();
      editDirty = false;
      active = null;
      await tick();
    }
    ({ tabs, active, viewing, sheet } = next);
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
        if (!(e instanceof Conflict) || !(await ask({ title: "¿Sobrescribir?", message: `${e.message}.`, confirm: "Sobrescribir", danger: true }))) throw e;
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

  /**
   * A phone download streams with progress into the card (S11): the bytes go to the Android app's save path, or to a
   * blob link in a phone browser. The desktop keeps its plain anchor and today's fetch; nothing changes there.
   */
  async function download(e: MouseEvent, path: string) {
    // The card floats over the panel: an open sheet would sit under it, so the sheet goes as the download starts.
    sheet = false;
    actions = null;
    menu = null;
    const bridge = filesBridge();
    const phoneUi = matchMedia("(max-width: 760px)").matches;
    if (!bridge && !phoneUi) {
      try {
        const said = await downloadClick(e, token, space.id, path);
        if (!said) return;
        saved = { text: said, failed: false };
      } catch (err) {
        saved = { text: (err as Error).message, failed: true };
      }
      clearTimeout(savedTimer);
      savedTimer = setTimeout(() => (saved = null), 5000);
      return;
    }
    e.preventDefault();
    cancelTransfer();
    const ctrl = new AbortController();
    transferCtrl = ctrl;
    const name = baseName(path);
    const id = ++transferSeq;
    transfer = newTransfer(id, name, !!bridge);
    const onProgress = (p: Transfer) => {
      transfer = withProgress(transfer, id, p);
    };
    const opts = { headers: { Authorization: `Bearer ${token}` }, signal: ctrl.signal };
    try {
      let done: { name: string; folder: string };
      if (bridge) {
        done = await downloadToDevice(downloadUrl(token, space.id, path), name, { ...opts, scope: globalThis }, onProgress);
      } else {
        const got = await downloadStream(downloadUrl(token, space.id, path), opts, onProgress);
        await saveBlob(got.blob, name, got.mime);
        done = { name, folder: "Downloads" };
      }
      transfer = finishTransfer(transfer, id, done);
    } catch (err) {
      if (ctrl.signal.aborted) {
        if (transfer?.id === id) transfer = null;
        return;
      }
      transfer = failTransfer(transfer, id, (err as Error).message);
    } finally {
      if (transferCtrl === ctrl) transferCtrl = null;
    }
  }

  /** The ✕ of the running card: the request stops and the card goes. */
  function cancelTransfer() {
    transferCtrl?.abort();
    transferCtrl = null;
    transfer = null;
  }

  function closeTransfer() {
    transfer = null;
  }

  /** "Abrir": the Android app opens the saved file with whatever handles its type. */
  function openTransfer() {
    if (transfer?.phase === "done") openSaved(transfer.name);
  }

  /** "Ver en Descargas": the system downloads app, where the saved file is listed. */
  function downloadsTransfer() {
    showDownloads();
  }

  $effect(() => () => transferCtrl?.abort());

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

  /** `sessionStorage`, where the editor keeps unsaved text; null where the browser refuses it. */
  function drafts(): DraftStorage | null {
    try {
      return sessionStorage;
    } catch {
      return null;
    }
  }

  /** Touch and phones get the bottom sheet for a row's actions; a mouse gets the menu at the pointer. */
  const touchLayout = () => matchMedia("(max-width: 760px), (pointer: coarse)").matches;

  /** The phone layout: the file-manager action of that PC is hidden there (S10). */
  let phone = $state(false);
  $effect(() => {
    const mq = matchMedia("(max-width: 760px)");
    const sync = () => (phone = mq.matches);
    sync();
    mq.addEventListener("change", sync);
    return () => mq.removeEventListener("change", sync);
  });

  /** The PC running that hydrod, when this client is not on it: the action then says where it opens (S10). */
  let machineName = $state<string | null>(null);
  $effect(() => {
    const t = token;
    // Back on this PC, or a phone: the action opens here and never names another machine.
    machineName = null;
    if (!showsReveal(phone) || !isRemote(t)) return;
    let live = true;
    api<MachineInfo>(t, "GET", "/machine").then(
      (m) => live && (machineName = m.name || null),
      () => {},
    );
    return () => {
      live = false;
    };
  });

  /** Opens the row's folder on the PC running that hydrod: the folder itself, or the file's with the file selected. */
  async function openInExplorer(entry: TreeEntry) {
    closeActions();
    try {
      await revealInExplorer(call, space.id, entry.path);
    } catch (e) {
      error = (e as Error).message;
    }
  }

  function rowEl(path: string): HTMLElement | undefined {
    return [...(tree?.querySelectorAll<HTMLElement>("button[data-path]") ?? [])].find((el) => el.dataset.path === path);
  }

  /** Search in Files: the filter takes the focus with what it already says selected, so typing replaces it. */
  async function focusFilter() {
    await tick();
    filterEl?.focus({ preventScroll: true });
    filterEl?.select();
  }

  async function focusRow(path: string | null) {
    await tick();
    const row = path === null ? undefined : rowEl(path);
    row?.scrollIntoView({ block: "nearest" });
    row?.focus({ preventScroll: true });
  }

  /** A new file or folder in `dir`: the folder opens and a field appears as its first row. */
  async function startNew(kind: "create" | "mkdir", dir: string) {
    actions = null;
    menu = null;
    currentDir = dir;
    if (dir) {
      expanded[dir] = true;
      if (!children[dir]) await load(dir);
    }
    edit = { kind, dir, value: "", error: null };
  }

  function startRename(entry: TreeEntry) {
    actions = null;
    menu = null;
    edit = { kind: "rename", from: entry.path, dir: entry.dir, value: entry.name, error: null };
  }

  /** Escape or leaving the field: nothing changes; Escape puts the focus back on the row the edit started from. */
  function cancelEdit(refocus: boolean) {
    const e = edit;
    if (!e || busy) return;
    edit = null;
    if (refocus) void focusRow(e.kind === "rename" ? e.from : e.dir || null);
  }

  /** The field's own check as the name is typed (an empty name is only refused on Enter). */
  function typed(value: string) {
    if (!edit) return;
    edit.value = value;
    edit.error = value.trim() ? validName(value.trim()) : null;
  }

  /** Focuses the field once it is in the tree; a rename selects the name without its extension. */
  function focusField(input: HTMLInputElement) {
    untrack(() => {
      input.focus({ preventScroll: true });
      input.scrollIntoView({ block: "nearest" });
      if (edit?.kind === "rename") input.setSelectionRange(...nameRange(edit.value, edit.dir));
    });
  }

  function fieldKey(ev: KeyboardEvent) {
    if (ev.key === "Enter") void submit();
    else if (ev.key === "Escape") cancelEdit(true);
    else return;
    ev.preventDefault();
    ev.stopPropagation();
  }

  async function submit() {
    const p = edit;
    if (!p || busy) return;
    const name = p.value.trim();
    const bad = validName(name);
    if (bad) {
      p.error = bad;
      return;
    }
    if (p.kind === "rename" && name === baseName(p.from)) return cancelEdit(true);
    busy = true;
    try {
      if (p.kind === "rename") {
        const to = joinPath(parentPath(p.from), name);
        await fsOp(call, space.id, { op: "rename", path: p.from, to });
        busy = false;
        edit = null;
        await renamed(p.from, to);
        await reloadDir(parentPath(p.from));
        void focusRow(to);
      } else {
        const path = joinPath(p.dir, name);
        await fsOp(call, space.id, { op: p.kind, path });
        busy = false;
        edit = null;
        await reloadDir(p.dir);
        void focusRow(path);
        // As in VS Code, a new file opens to be written.
        if (p.kind === "create") open({ name, path, dir: false, size: 0 }, true);
      }
    } catch (e) {
      // The daemon's answer (an existing name is a 409, a refused one a 400) shows under the field, which stays.
      if (edit === p) p.error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  /**
   * What follows a rename: unsaved text stays attached to the file (its draft moves to the new path), open tabs
   * point at the new path, and folders that were open under a renamed folder stay open.
   */
  async function renamed(from: string, to: string) {
    const store = drafts();
    const held = active !== null ? movedPath(active, from, to) : null;
    if (held !== null) {
      // The editor writes its text into the draft as it unmounts; the new path then restores it, mtime and all.
      active = null;
      editDirty = false;
      await tick();
    }
    if (store) moveDrafts(store, space.id, from, to);
    tabs = movePaths(tabs, from, to);
    if (held !== null) active = held;
    // Desktop tabs live in the app shell: it hears the move (see tabStrip.ts `onMoved`).
    announceMoved({ space: space.id, from, to });
    const open: Record<string, boolean> = {};
    for (const [dir, on] of Object.entries(expanded)) open[movedPath(dir, from, to) ?? dir] = on;
    expanded = open;
    for (const dir of Object.keys(children)) if (movedPath(dir, from, to) !== null) delete children[dir];
    currentDir = movedPath(currentDir, from, to) ?? currentDir;
    for (const dir of Object.keys(open)) if (open[dir] && movedPath(dir, to, to) !== null) void load(dir);
  }

  async function remove(entry: TreeEntry) {
    actions = null;
    menu = null;
    let entries: number | null = null;
    if (entry.dir) {
      try {
        entries = await countTree(call, space.id, entry.path);
      } catch (e) {
        // Never delete a folder without being able to say how much goes with it.
        error = `No se pudo contar lo que contiene ${entry.name}: ${(e as Error).message}`;
        return;
      }
    }
    if (!(await ask(deleteMessage(entry.name, entries)))) {
      void focusRow(entry.path);
      return;
    }
    const next = focusAfterDelete(rows.filter((r) => !r.deleted).map((r) => r.entry.path), entry.path);
    busy = true;
    try {
      await fsOp(call, space.id, { op: "delete", path: entry.path, ...(entry.dir ? { recursive: true } : {}) });
      // The delete was confirmed: unsaved text of what it took goes with it, without a second question.
      await closeAnswered(tabs.filter((path) => movedPath(path, entry.path, entry.path) !== null));
      const store = drafts();
      if (store) dropDrafts(store, space.id, entry.path);
      announceMoved({ space: space.id, from: entry.path, to: null });
      await reloadDir(parentPath(entry.path));
      void focusRow(next);
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  /** F2, Delete, Shift+Alt+R and Shift+F10 (or the menu key) on a row. */
  function rowKey(ev: KeyboardEvent, entry: TreeEntry) {
    if (revealKey(ev)) {
      ev.preventDefault();
      void openInExplorer(entry);
      return;
    }
    const act = treeKey(ev);
    if (!act) return;
    ev.preventDefault();
    if (act === "rename") startRename(entry);
    else if (act === "delete") void remove(entry);
    else openActions(entry, ev.currentTarget as HTMLElement);
  }

  /** The row's actions: the sheet on touch, else a menu at the pointer (or under the row from the keyboard). */
  function openActions(entry: TreeEntry, el: HTMLElement, at?: MouseEvent) {
    if (touchLayout()) {
      actions = entry;
      return;
    }
    const r = (el.closest(".rowline") ?? el).getBoundingClientRect();
    menu = { entry, x: at ? at.clientX : r.left + 24, y: at ? at.clientY : r.bottom };
    tick().then(() => menuEl?.querySelector<HTMLElement>("[role='menuitem']")?.focus());
  }

  /** Closes the menu or the sheet; the focus goes back to the row unless an action takes it elsewhere. */
  function closeActions(refocus = true) {
    const entry = menu?.entry ?? actions;
    menu = null;
    actions = null;
    if (refocus && entry) void focusRow(entry.path);
  }

  function menuKeys(ev: KeyboardEvent) {
    const items = [...(menuEl?.querySelectorAll<HTMLElement>("[role='menuitem']") ?? [])];
    const i = items.indexOf(document.activeElement as HTMLElement);
    if (ev.key === "Escape") closeActions();
    else if (ev.key === "Tab") closeActions(false);
    else if (ev.key === "ArrowDown" || ev.key === "ArrowUp") items[(i + (ev.key === "ArrowDown" ? 1 : -1) + items.length) % items.length]?.focus();
    else if (ev.key === "Home" || ev.key === "End") items[ev.key === "Home" ? 0 : items.length - 1]?.focus();
    else return;
    ev.preventDefault();
    ev.stopPropagation();
  }

  // Outside the menu a press closes it.
  $effect(() => {
    if (!menu) return;
    const down = (ev: PointerEvent) => !menuEl?.contains(ev.target as Node) && closeActions(false);
    addEventListener("pointerdown", down, true);
    return () => removeEventListener("pointerdown", down, true);
  });

  /** The header's ⋯ menu, under its button. */
  function openTools(ev: MouseEvent) {
    const r = (ev.currentTarget as HTMLElement).getBoundingClientRect();
    tools = { x: r.right - 236, y: r.bottom + 4 };
  }

  // Outside the header's menu a press closes it too.
  $effect(() => {
    if (!tools) return;
    const down = (ev: PointerEvent) => !toolsEl?.contains(ev.target as Node) && (tools = null);
    addEventListener("pointerdown", down, true);
    return () => removeEventListener("pointerdown", down, true);
  });

  /** The folder a row's New file / New folder goes into: the folder itself, or the file's folder. */
  const folderOf = (entry: TreeEntry) => (entry.dir ? entry.path : parentPath(entry.path));

  function copyText(text: string) {
    closeActions();
    navigator.clipboard?.writeText(text).catch(() => {});
  }

</script>

<div class="files" class:solo={!!onopen} class:viewing={viewing && active !== null}>
  <!-- The open files, always at the top: the tree and the viewer swap below it, so going back to the root to open
       another file keeps every chip in reach (the user: "necesito ver siempre las pestañas cuando navego entre
       archivos"). Hidden while no file is open; the sheet lists them with their folders and git state. -->
  {#if !onopen && tabs.length}
    <div class="otabs-row">
      <div class="otabs" role="tablist" aria-label="Archivos abiertos">
        {#each tabs as path (path)}
          {@const mark = git.files.get(path)}
          <div class="otab" class:active={path === active}>
            <button role="tab" aria-selected={path === active} title={path} onclick={() => { active = path; viewing = true; }} onauxclick={(ev) => ev.button === 1 && close(path)}>
              <Icon name={fileIcon(path)} size={16} />{baseName(path)}{#if mark}<span class="g {mark.tone}">{mark.letter}</span>{/if}
            </button>
            <button class="x" title="Cerrar" aria-label="Cerrar {baseName(path)}" onclick={() => close(path)}><Icon name="i-close" size={16} /></button>
          </div>
        {/each}
      </div>
      <button class="icon-btn sm list" title="Archivos abiertos" aria-label="Lista de archivos abiertos" onclick={() => apply({ type: "sheet", open: true })}><Icon name="i-files" size={18} /></button>
    </div>
  {/if}
  <section class="explorer" aria-label="Archivos del proyecto">
    <div class="rhead">
      <Icon name="i-folder" size={15} />
      <b class="pn" title={space.name}>{space.name}</b>
      <span class="grow"></span>
      <button class="icon-btn sm ofiles" title="Archivos abiertos ({tabs.length})" aria-label="Archivos abiertos ({tabs.length})" aria-haspopup="dialog" onclick={() => apply({ type: "sheet", open: true })}><Icon name="i-files" size={15} />{#if tabs.length}<span class="app-badge" aria-hidden="true">{tabs.length}</span>{/if}</button>
      <button class="icon-btn sm" title="Nuevo archivo en /{currentDir}" aria-label="Nuevo archivo" onclick={() => startNew("create", currentDir)}><Icon name="i-file-add" size={15} /></button>
      <button class="icon-btn sm newfolder" title="Nueva carpeta en /{currentDir}" aria-label="Nueva carpeta" onclick={() => startNew("mkdir", currentDir)}><Icon name="i-folder-add" size={15} /></button>
      <button class="icon-btn sm" title="Más acciones" aria-label="Más acciones" aria-haspopup="menu" aria-expanded={!!tools} onclick={openTools}><Icon name="i-more" size={15} /></button>
      <input type="file" multiple hidden bind:this={picker} onchange={onPick} />
    </div>
    {#if tools}
      <div
        class="cmenu"
        role="menu"
        aria-label="Más acciones"
        tabindex="-1"
        bind:this={toolsEl}
        onkeydown={(ev) => ev.key === "Escape" && (tools = null)}
        style:left="{Math.max(4, Math.min(tools.x, innerWidth - 244))}px"
        style:top="{Math.max(4, Math.min(tools.y, innerHeight - 200))}px"
      >
        {#if tabs.length}
          <button role="menuitem" tabindex="-1" onclick={() => { tools = null; apply({ type: "sheet", open: true }); }}><Icon name="i-files" size={16} />Archivos abiertos<span class="r">{tabs.length}</span></button>
        {/if}
        <button role="menuitem" tabindex="-1" disabled={busy} onclick={() => { tools = null; picker.click(); }}><Icon name="i-upload" size={16} />Subir archivos a /{currentDir}</button>
        <button role="menuitem" tabindex="-1" onclick={() => { tools = null; collapseAll(); }}><Icon name="i-panel-l" size={16} />Contraer todo</button>
        <button role="menuitemcheckbox" tabindex="-1" aria-checked={showIgnored} onclick={() => { tools = null; toggleIgnored(); }}><Icon name="i-eye" size={16} />{showIgnored ? "Ocultar los archivos ignorados" : "Mostrar los archivos ignorados"}</button>
      </div>
    {/if}
    {#if treeView.bar}<LoadBar label="Cargando archivos" />{/if}
    <label class="filter">
      <Icon name="i-search" size={14} />
      <input type="search" placeholder="Buscar archivos" bind:this={filterEl} bind:value={filter} aria-label="Buscar archivos" />
      <kbd>Ctrl K</kbd>
    </label>
    <!-- Phones (artboard 03 screen 6): the folder on screen under the toolbar, 30 px, the project at its root. -->
    <div class="crumbrow" title={absolutePath(space.cwd, currentDir)} aria-hidden="true"><span>{space.name}</span>{#each currentDir.split("/").filter(Boolean) as part, i (i)}<span class="sep">/</span><span>{part}</span>{/each}</div>
    {#if error}<div class="error">{error}</div>{/if}
    {#if searching}
      <!-- A filter searches the project's whole file list (the one quick open uses), files and folders alike. -->
      <div class="tree" role="tree" aria-label="Archivos que coinciden con {filter}" bind:this={tree}>
        {#each found.rows as hit (hit.path)}
          <div class="rowline">
            <button
              class="row"
              class:revealed={hit.path === revealed}
              data-path={hit.path}
              role="treeitem"
              aria-level="1"
              aria-selected="false"
              title={hit.path}
              onclick={() => void pick(hit)}
            >
              <span class="chev"></span>
              <Icon name={hit.dir ? "i-folder" : fileIcon(hit.path)} size={15} />
              <span class="name">{hit.name}</span>
              {#if hit.folder}<span class="sfolder label-s">{hit.folder}</span>{/if}
              {#if !hit.dir && remote.ignored.has(hit.path) && !ignoredDirs.has(hit.folder)}<span class="ign-tag">ignorado</span>{/if}
            </button>
          </div>
        {:else}
          <div class="empty">
            {#if listingError}{listingError}
            {:else if remote.error}{errorMessage(remote.error)}
            {:else if listingLoading || !listing}Cargando los archivos del proyecto…
            {:else}Ningún archivo o carpeta coincide.{/if}
          </div>
        {/each}
        {#if listing}
          <div class="note label-s">{found.folders + found.files} {found.folders + found.files === 1 ? "coincidencia" : "coincidencias"}{found.more ? `, se muestran las primeras ${found.rows.length}` : ""}</div>
          {#if listing.truncated}<div class="note label-s">{footer(listing.files.length, true)}</div>{/if}
          {#if remote.truncated}<div class="note label-s">La búsqueda en el proyecto se cortó: escribe más para acotarla.</div>{/if}
        {/if}
      </div>
    {:else if treeView.reason}
      <div class="loaderror" role="alert">
        <Icon name="i-close" size={20} />
        <div class="what">No se pudieron cargar los archivos</div>
        <p class="why">{treeView.reason}</p>
        <button class="btn tonal sm" onclick={() => load("")}><Icon name="i-refresh" size={15} /> Reintentar</button>
      </div>
    {:else if treeView.skeleton}
      <div class="tree sktree" aria-busy="true">
        {#each SKELETON_TREE as row, i (i)}
          <div class="skrow" style:padding-left="{8 + row.depth * 14}px"><Skeleton width={12} height={10} /><Skeleton width={15} height={13} /><Skeleton width={row.w} height={10} /></div>
        {/each}
      </div>
    {:else}
    <div class="tree" role="tree" aria-label="Archivos" bind:this={tree}>
      {#if edit && edit.kind !== "rename" && edit.dir === ""}{@render field(0, edit.kind === "mkdir" ? "i-folder" : "i-file")}{/if}
      {#each rows as row (row.entry.path)}
        {@const e = row.entry}
        {@const st = rowStatus(row, git)}
        {#if row.deleted}
          <div class="rowline ghost" role="treeitem" aria-level={row.depth + 1} aria-selected="false" aria-disabled="true" aria-label="{e.name}, eliminado" title="{e.path} · eliminado en el árbol de trabajo: no está en disco (su diff está en Cambios)">
            <span class="row del" style:padding-left="{8 + row.depth * 14}px">
              <span class="chev"></span>
              <Icon name={fileIcon(e.path)} size={15} />
              <span class="name">{e.name}</span>
              <span class="g del" title="Eliminado">D</span>
            </span>
          </div>
        {:else if edit?.kind === "rename" && edit.from === e.path}
          {@render field(row.depth, fileIcon(e.path, e.dir))}
        {:else}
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
              aria-haspopup="menu"
              style:padding-left="{8 + row.depth * 14}px"
              title={e.path}
              onclick={() => (e.dir ? toggle(e) : open(e))}
              ondblclick={() => !e.dir && onopen && open(e, true)}
              onkeydown={(ev) => rowKey(ev, e)}
              oncontextmenu={(ev) => {
                ev.preventDefault();
                openActions(e, ev.currentTarget, ev);
              }}
            >
              <span class="chev">{#if e.dir}<Icon name={row.expanded ? "i-chev-d" : "i-chev-r"} size={12} />{/if}</span>
              <Icon name={e.dir ? (row.expanded ? "i-folder-open" : "i-folder") : fileIcon(e.path)} size={15} />
              <span class="name">{e.name}</span>
              {#if st.tone === "ign" && ignored.has(e.path) && !ignored.has(parentPath(e.path))}<span class="ign-tag">ignorado</span>{/if}
              {#if st.letter}<span class="g {st.tone}">{st.letter}</span>{/if}
            </button>
            <span class="racts">
              <button class="icon-btn sm hover" tabindex="-1" title="Renombrar (F2)" aria-label="Renombrar {e.name}" onclick={() => startRename(e)}><Icon name="i-edit" size={16} /></button>
              <button class="icon-btn sm hover" tabindex="-1" title="Eliminar (Del)" aria-label="Eliminar {e.name}" onclick={() => remove(e)}><Icon name="i-trash" size={16} /></button>
              <button class="icon-btn sm more" title="Más (Shift+F10)" aria-label="Acciones de {e.name}" aria-haspopup="menu" onclick={(ev) => openActions(e, ev.currentTarget)}><Icon name="i-more" size={16} /></button>
            </span>
          </div>
        {/if}
        {#if edit && edit.kind !== "rename" && edit.dir === e.path && e.dir && row.expanded}{@render field(row.depth + 1, edit.kind === "mkdir" ? "i-folder" : "i-file")}{/if}
      {:else}
        {#if !edit}<div class="empty">Carpeta vacía.</div>{/if}
      {/each}
    </div>
    {/if}
    {#if status?.branch}
      <footer class="pfoot">
        <Icon name="i-branch" size={13} />
        <span class="branch">{status.branch}</span>
        <span class="grow"></span>
        {#if status.files.length}<span>{status.files.length} cambio{status.files.length === 1 ? "" : "s"}</span>{/if}
      </footer>
    {/if}
  </section>
  {#if !onopen}
  <section class="editor" aria-label="Archivos abiertos">
    <div class="view">
      {#if active}
        <Viewer bind:this={viewer} {token} spaceId={space.id} path={active} change={kinds.get(active) ?? null} onback={() => (viewing = false)} onopen={(path) => apply({ type: "open", path })} oneditdirty={(dirty) => (editDirty = dirty)} />
      {:else}
        <div class="placeholder">Selecciona un archivo para verlo.</div>
      {/if}
    </div>
  </section>
  {/if}
</div>
{#if transfer}<DownloadCard name={transfer.name} done={transfer.done} total={transfer.total} bps={transfer.bps} phase={transfer.phase} folder={transfer.folder} error={transfer.error} canopen={transfer.canopen} oncancel={cancelTransfer} onclose={closeTransfer} onopen={openTransfer} ondownloads={downloadsTransfer} />{/if}
{#if sheet}
  <Sheet title="Archivos abiertos · {tabs.length}" onclose={() => apply({ type: "sheet", open: false })}>
    {#each openFileRows(tabs, active, git) as f (f.path)}
      <div class="of" class:on={f.active}>
        <button class="pick" onclick={() => apply({ type: "open", path: f.path })}>
          <Icon name={fileIcon(f.path)} size={24} />
          <span class="tx"><b>{f.name}</b><span>{f.folder}{f.status ? ` · ${f.status}` : ""}</span></span>
        </button>
        <button class="icon-btn" aria-label="Cerrar {f.name}" onclick={() => close(f.path)}><Icon name="i-close" size={18} /></button>
      </div>
    {/each}
    <div class="acts">
      {#if active}
        <a href={downloadUrl(token, space.id, active)} onclick={(e) => download(e, active!)} download><span class="ci down"><Icon name="i-upload" /></span>Descargar</a>
        <button onclick={() => copyPath(active!)}><span class="ci"><Icon name="i-link" /></span>Copiar ruta</button>
      {/if}
      <button onclick={() => apply({ type: "closeAll" })}><span class="ci"><Icon name="i-close" /></span>Cerrar todos</button>
    </div>
    {#if saved}<div class="saved" class:error={saved.failed} role="status">{saved.text}</div>{/if}
  </Sheet>
{/if}
{#snippet field(depth: number, icon: string)}
  {#if edit}
    {@const what = edit.kind === "rename" ? `Nombre nuevo para ${edit.from}` : edit.kind === "mkdir" ? `Nueva carpeta en /${edit.dir}` : `Nuevo archivo en /${edit.dir}`}
    {@const name = edit.value.trim() || "…"}
    <div class="rowline editing">
      <div class="row edit" role="treeitem" aria-level={depth + 1} aria-selected="false" style:padding-left="{8 + depth * 14}px">
        <span class="chev"></span>
        <Icon name={icon} size={15} />
        <input
          class="name-in"
          value={edit.value}
          aria-label={what}
          aria-invalid={!!edit.error}
          aria-describedby="tree-tip"
          placeholder={edit.kind === "mkdir" ? "nombre de carpeta" : "nombre.txt"}
          enterkeyhint="done"
          autocomplete="off"
          autocapitalize="off"
          spellcheck="false"
          readonly={busy}
          {@attach focusField}
          oninput={(ev) => typed(ev.currentTarget.value)}
          onkeydown={fieldKey}
          onblur={() => cancelEdit(false)}
        />
      </div>
    </div>
    {#if edit.error}
      <div class="tip err" id="tree-tip" role="alert" style:margin-left="{30 + depth * 12}px">{edit.error}</div>
    {:else}
      <div class="tip" id="tree-tip" style:margin-left="{30 + depth * 12}px">
        Enter {edit.kind === "rename" ? "cambia el nombre" : "crea"} <b>{edit.kind === "rename" ? `${baseName(edit.from)} → ${name}` : name}</b> · Esc cancela
      </div>
    {/if}
  {/if}
{/snippet}
{#if actions}
  {@const entry = actions}
  <Sheet title={entry.name} onclose={() => closeActions()}>
    {#if !entry.dir}
      <a class="menu" href={downloadUrl(token, space.id, entry.path)} onclick={(e) => download(e, entry.path)} download><Icon name="i-download" size={20} />Descargar</a>
    {/if}
    <button class="menu" onclick={() => startNew("create", folderOf(entry))}><Icon name="i-file-add" size={20} />Nuevo archivo<span class="at">/{folderOf(entry)}</span></button>
    <button class="menu" onclick={() => startNew("mkdir", folderOf(entry))}><Icon name="i-folder-add" size={20} />Nueva carpeta<span class="at">/{folderOf(entry)}</span></button>
    {#if showsReveal(phone)}
      <button class="menu" onclick={() => openInExplorer(entry)}><Icon name="i-folder-open" size={20} />{revealItem(entry.dir, machineName).label}</button>
    {/if}
    <button class="menu" onclick={() => startRename(entry)}><Icon name="i-edit" size={20} />Renombrar</button>
    <button class="menu danger" onclick={() => remove(entry)}><Icon name="i-trash" size={20} />Eliminar…</button>
    <button class="menu" onclick={() => copyText(absolutePath(space.cwd, entry.path))}><Icon name="i-link" size={20} />Copiar ruta</button>
    <button class="menu" onclick={() => copyText(entry.path)}><Icon name="i-link" size={20} />Copiar ruta relativa</button>
  </Sheet>
{/if}
{#if menu}
  {@const entry = menu.entry}
  <div
    class="cmenu"
    role="menu"
    aria-label="Acciones de {entry.name}"
    tabindex="-1"
    bind:this={menuEl}
    onkeydown={menuKeys}
    style:left="{Math.max(4, Math.min(menu.x, innerWidth - 244))}px"
    style:top="{Math.max(4, Math.min(menu.y, innerHeight - 260))}px"
  >
    {#if !entry.dir}
      <a role="menuitem" tabindex="-1" href={downloadUrl(token, space.id, entry.path)} onclick={(e) => download(e, entry.path)} download><Icon name="i-download" size={16} />Descargar</a>
      <div role="separator"></div>
    {/if}
    <button role="menuitem" tabindex="-1" onclick={() => startNew("create", folderOf(entry))}><Icon name="i-file-add" size={16} />Nuevo archivo<span class="r">/{folderOf(entry)}</span></button>
    <button role="menuitem" tabindex="-1" onclick={() => startNew("mkdir", folderOf(entry))}><Icon name="i-folder-add" size={16} />Nueva carpeta</button>
    {#if showsReveal(phone)}
      <div role="separator"></div>
      <button role="menuitem" tabindex="-1" onclick={() => openInExplorer(entry)}><Icon name="i-folder-open" size={16} />{revealItem(entry.dir, machineName).label}<kbd>{revealItem(entry.dir, machineName).hint}</kbd></button>
    {/if}
    <div role="separator"></div>
    <button role="menuitem" tabindex="-1" onclick={() => startRename(entry)}><Icon name="i-edit" size={16} />Renombrar<kbd>F2</kbd></button>
    <button role="menuitem" tabindex="-1" class="danger" onclick={() => remove(entry)}><Icon name="i-trash" size={16} />Eliminar<kbd>Del</kbd></button>
    <div role="separator"></div>
    <button role="menuitem" tabindex="-1" title={absolutePath(space.cwd, entry.path)} onclick={() => copyText(absolutePath(space.cwd, entry.path))}>Copiar ruta</button>
    <button role="menuitem" tabindex="-1" onclick={() => copyText(entry.path)}>Copiar ruta relativa</button>
  </div>
{/if}

<style>
  /* minmax(0, …): a long name never widens its column past the panel (it ends in an ellipsis instead). */
  .files { display: grid; grid-template-columns: minmax(220px, 290px) minmax(0, 1fr); grid-template-rows: auto minmax(0, 1fr); height: 100%; min-height: 0; }
  /* The open files strip owns the first row of the editor column; the tree spans both rows on the left. */
  .explorer { display: flex; flex-direction: column; min-height: 0; border-right: var(--hair); grid-column: 1; grid-row: 1 / -1; }
  .solo { grid-template-columns: minmax(0, 1fr); }
  .solo .explorer { border-right: 0; }
  /* The right panel's header (S8, artboard 01), the drawer's brand row: 44 px, the folder glyph, the project, the
     three actions the mockup draws. The rest live in its ⋯ menu. */
  .rhead { display: flex; align-items: center; gap: 6px; height: 44px; padding: 0 6px 0 14px; border-bottom: var(--hair); color: var(--on-surface-variant); flex: none; min-width: 0; }
  .rhead .pn { flex: 1; min-width: 0; font: 600 13.5px/18px var(--font); color: var(--on-surface); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* Phone only (artboard 03 screen 6): the open-files button and the folder crumbs; desktop keeps its head. */
  .ofiles, .crumbrow { display: none; }
  .crumbrow { align-items: center; gap: 4px; height: 30px; padding: 0 16px; font: var(--t-meta); color: var(--on-surface-variant); white-space: nowrap; overflow: hidden; flex: none; }
  .crumbrow .sep { color: var(--outline); }
  .crumbrow span { overflow: hidden; text-overflow: ellipsis; }
  /* The shared search field (S8, artboard 01 `.search`): 30 px, r 8, a dark inset and the shortcut at the right. */
  .filter { display: flex; align-items: center; gap: 8px; height: 30px; margin: 8px 10px; padding: 0 10px; border: 1px solid var(--panel-line); border-radius: var(--r-sm); background: var(--search-bg); color: var(--outline); flex: none; }
  .filter:focus-within { border-color: var(--primary); }
  .filter :global(svg) { width: 14px; height: 14px; flex: none; }
  .filter input { border: 0; background: transparent; padding: 0; height: 100%; font: 13px/18px var(--font); color: var(--on-surface); min-width: 0; }
  .filter input::placeholder { color: var(--outline); }
  .filter kbd { margin-left: auto; padding: 0 4px; border: 1px solid var(--panel-line); border-radius: var(--r-xs); font: 11px/16px var(--mono); color: var(--outline); flex: none; }
  .tree { overflow: auto; flex: 1; padding: 2px 0 8px; }
  .rowline { display: flex; align-items: center; min-width: 0; margin: 0 6px; padding-right: 4px; border-radius: var(--r-xs); }
  .rowline .row { flex: 1; min-width: 0; }
  /* The whole line is the row: hover and selection cover its action button too (no sticky hover after a tap). */
  @media (hover: hover) { .rowline:hover { background: var(--hover); } }
  .rowline .row:hover { box-shadow: none; }
  .rowline:has(.row.open) { background: color-mix(in srgb, var(--primary) 6%, transparent); }
  .rowline:has(.row.active) { background: var(--row-on); }
  .row.revealed { outline: 1px solid var(--primary); outline-offset: -1px; }
  /* One row's actions (artboard 07): rename, delete and more, shown while the row is hovered or focused; on touch
     only the ⋮, always there. */
  .racts { display: none; align-items: center; gap: 1px; flex: none; }
  .rowline:hover .racts, .rowline:focus-within .racts { display: flex; }
  .racts .icon-btn.sm { width: 20px; height: 20px; }
  /* Phone sheet items (design/hydro-sidebar 03): 52 px rows with the value at the right. */
  .menu { display: flex; align-items: center; gap: 12px; width: 100%; min-height: var(--p-row); padding: 0 20px; border-radius: 0; background: transparent; text-align: left; font: var(--t-body); color: var(--on-surface); text-decoration: none; }
  .menu.danger { color: var(--error); }
  .menu .at { margin-left: auto; max-width: 55%; font: var(--t-meta); color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* A file git reports deleted: struck through with its D, not openable, no actions. */
  .ghost .row { cursor: default; }
  .ghost .row .name { text-decoration: line-through; }
  /* The inline name field and the line under it: the hint, or the reason the name is refused. */
  .rowline.editing { background: transparent; }
  .row.edit .name-in { flex: 1; min-width: 0; height: 20px; padding: 0 4px; border: 1px solid var(--primary); border-radius: var(--r-xs); background: var(--surface-lowest); font: var(--t-body); }
  .row.edit .name-in[aria-invalid="true"] { border-color: var(--error); }
  .tip { margin: 0 8px 2px 30px; padding: 3px 8px; border: 1px solid var(--outline); border-top: 0; border-radius: 0 0 var(--r-xs) var(--r-xs); background: var(--surface-high); font: var(--t-meta); color: var(--on-surface-variant); overflow-wrap: anywhere; }
  .tip b { font: 500 12px var(--mono); color: var(--on-surface); }
  .tip.err { border-color: var(--error); color: var(--error); }
  /* The menu recipe (design/hydro-sidebar 03): 32 px rows on --surface-high, --r-sm, --shadow-pop, the key at the right. */
  .cmenu { position: fixed; z-index: 45; min-width: 240px; max-width: min(320px, calc(100vw - 8px)); padding: 4px; background: var(--surface-high); border: var(--hair); border-radius: var(--r-sm); box-shadow: var(--shadow-pop); }
  .cmenu [role="menuitem"] { display: flex; align-items: center; gap: 10px; width: 100%; height: 32px; padding: 0 10px; background: transparent; border-radius: var(--r-xs); text-align: left; font: var(--t-body); font-weight: 400; color: var(--on-surface); white-space: nowrap; }
  .cmenu [role="menuitem"] > :global(svg) { width: 16px; height: 16px; flex: none; color: var(--on-surface-variant); }
  .cmenu [role="menuitem"]:hover, .cmenu [role="menuitem"]:focus-visible { background: var(--row-on); box-shadow: none; }
  .cmenu [role="menuitem"].danger { color: var(--error); }
  .cmenu kbd, .cmenu .r { margin-left: auto; font: var(--t-meta); color: var(--outline); }
  .cmenu .r { max-width: 110px; overflow: hidden; text-overflow: ellipsis; }
  .cmenu [role="menuitem"]:hover :is(kbd, .r), .cmenu [role="menuitem"]:focus-visible :is(kbd, .r) { color: var(--on-surface-variant); }
  .cmenu [role="separator"] { height: 1px; margin: 4px 2px; background: var(--outline-variant); }
  /* Tree rows at --tree-row (26 px) and 13 px, the drawer's list padding (S8): 14 px per level, an outline chevron,
     a 2 px accent when selected. No indent guides, no folder dots and no file sizes (artboard 01). */
  .row { display: flex; align-items: center; gap: 7px; width: 100%; height: var(--tree-row); padding: 0 4px 0 0; position: relative; background: transparent; border-radius: 0; text-align: left; font: 13px/20px var(--font); white-space: nowrap; color: var(--on-surface); }
  .row.active::before { content: ""; position: absolute; left: 0; top: 0; bottom: 0; width: 2px; background: var(--primary); }
  .row :global(svg) { width: 15px; height: 15px; flex: none; }
  .row .chev { width: 12px; display: inline-flex; align-items: center; justify-content: center; color: var(--outline); flex: none; }
  .row .chev :global(svg) { width: 12px; height: 12px; }
  .row .name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  /* A search row's folder, at the right: where the file or folder is in the project. */
  .row .sfolder { flex: 0 1 auto; max-width: 60%; overflow: hidden; text-overflow: ellipsis; color: var(--on-surface-variant); }
  /* The line under a search: how many matched, and whether the daemon cut the list. */
  .note { margin: 4px 8px 0; color: var(--on-surface-variant); }
  /* Git's modified files keep the amber (S5, artboard 01), never the waiting violet. */
  .row.mod .name { color: var(--git-mod); }
  .row.new .name { color: var(--add-fg); }
  .row.del .name, .row.conflict .name { color: var(--del-fg); }
  .row.ign .name { color: var(--outline); }
  .ign-tag { font: 10px/14px var(--mono); color: var(--outline); flex: none; }
  .rowline:hover .ign-tag, .rowline:has(.row.active) .ign-tag, .rowline:hover .row.ign .name, .rowline:has(.row.active) .row.ign .name { color: var(--on-surface-variant); }
  .g { font: 600 11px/1 var(--mono); min-width: 12px; text-align: center; flex: none; }
  .g.mod { color: var(--git-mod); }
  .g.new { color: var(--done); }
  .g.del, .g.conflict { color: var(--del-fg); }
  .empty { padding: 8px 12px; font: var(--t-body); color: var(--on-surface-variant); }
  /* First load of the tree (S9, artboard 15): rows shaped like folders and files, then the reason and Reintentar. */
  .sktree { padding-top: 6px; }
  .skrow { display: flex; align-items: center; gap: 10px; height: var(--tree-row); padding: 0 14px; }
  .loaderror { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 24px 20px; text-align: center; }
  .loaderror :global(svg) { color: var(--error); }
  .loaderror .what { font: var(--t-body); }
  .loaderror .why { margin: 0; color: var(--on-surface-variant); font: var(--t-meta); overflow-wrap: anywhere; }
  .loaderror .btn { margin-top: 2px; }
  /* The panel's footer (artboard 01 `.rfoot`): 34 px, the branch on its glyph and how much changed. */
  .pfoot { display: flex; align-items: center; gap: 6px; height: 34px; padding: 0 14px; border-top: var(--hair); color: var(--on-surface-variant); font: 11.5px/16px var(--mono); white-space: nowrap; overflow: hidden; flex: none; }
  .pfoot span { overflow: hidden; text-overflow: ellipsis; }
  .pfoot .grow { flex: 1; }
  .pfoot .branch { flex: none; max-width: 50%; }
  .editor { display: flex; flex-direction: column; min-width: 0; min-height: 0; grid-column: 2; grid-row: 2; }
  .otabs-row { display: flex; align-items: flex-end; background: var(--surface-container); flex: none; min-width: 0; grid-column: 2; grid-row: 1; }
  .otabs-row .list { display: none; }
  .otabs { display: flex; align-items: flex-end; gap: 2px; height: 40px; padding: 0 6px; overflow-x: auto; flex: 1; min-width: 0; }
  .otab { display: flex; align-items: center; height: 34px; padding-right: 4px; border-radius: var(--r-sm) var(--r-sm) 0 0; color: var(--on-surface-variant); flex-shrink: 0; }
  .otab.active { background: var(--surface-lowest); color: var(--on-surface); }
  .otab > button[role="tab"] { display: flex; align-items: center; gap: 8px; height: 100%; padding: 0 4px 0 12px; background: transparent; color: inherit; font: var(--t-body); white-space: nowrap; border-radius: var(--r-sm) 0 0 0; }
  .otab .g { font-size: 10px; }
  .otab .x { width: 22px; height: 22px; padding: 0; display: grid; place-items: center; border-radius: 50%; background: transparent; color: var(--on-surface-variant); }
  .view { flex: 1; min-width: 0; min-height: 0; }
  .error { background: var(--closed-bg); color: var(--error); padding: 6px 10px; font: var(--t-meta); }
  /* Touch: 40 px rows and an always visible actions button (05 §3). */
  @media (max-width: 760px), (pointer: coarse) {
    .rhead { height: 44px; }
    .icon-btn.sm { width: 40px; height: 40px; }
    .filter { height: 40px; margin: 0 10px 6px; padding: 0 12px; border-radius: var(--r-sm); }
    .filter input { font-size: 14px; }
    .row { height: 40px; gap: 7px; font-size: 13.5px; }
    .row :global(svg) { width: 16px; height: 16px; }
    .racts { display: flex; }
    .racts .hover { display: none; }
    .racts .icon-btn.sm { width: 40px; height: 40px; }
    /* No ⋮ on a D row: its letter still lines up with the others. */
    .rowline.ghost { padding-right: 44px; }
    .row.edit .name-in { height: 32px; padding: 0 8px; font-size: 14px; }
    .tip { font: var(--t-meta); padding: 5px 10px; }
  }
  /* Phones (artboard 03 screen 6): dense 36 px tree rows whose whole line is the target, a 40×36 ⋮ per row, a 36 px
     filter with 40 px show-ignored / new / upload buttons, the 30 px crumbs and the open-files badge in the head. This
     is the documented exception to the 40 px touch target; desktop and the narrow desktop keep their sizes. */
  @media (max-width: 760px) {
    .rhead { height: 44px; padding: 0 4px; gap: 0; }
    .rhead .pn, .rhead .newfolder { display: none; }
    .ofiles { display: inline-grid; position: relative; }
    .filter { height: 36px; margin: 0 6px 4px; padding: 0 10px; }
    .crumbrow { display: flex; }
    .tree { padding-top: 0; }
    .row { height: var(--p-row-dense); gap: 6px; font-size: 13px; }
    .row :global(svg) { width: 18px; height: 18px; }
    .racts .icon-btn.sm { width: 40px; height: var(--p-row-dense); }
    .rowline.ghost { padding-right: 40px; }
  }
  @container (max-width: 760px) {
    .files { grid-template-columns: minmax(0, 1fr); }
    .explorer { border-right: 0; grid-column: 1; grid-row: 2; }
    /* The strip keeps its own first row: it stays while the tree shows and while the viewer shows (the user asked to
       see the tabs while navigating between files). */
    .otabs-row { grid-column: 1; grid-row: 1; align-items: center; background: transparent; padding: 6px 4px 6px 0; }
    .editor { display: none; grid-column: 1; grid-row: 2; }
    .viewing .explorer { display: none; }
    .viewing .editor { display: flex; }
    /* Open files as chips, with the sheet listing them all (artboard 07). */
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
  .of .tx span { font: var(--t-meta); color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .acts { display: grid; grid-template-columns: repeat(3, 1fr); gap: 4px; padding: 10px 12px 0; border-top: 1px solid var(--outline-variant); margin-top: 6px; }
  .acts > * { display: flex; flex-direction: column; align-items: center; gap: 6px; padding: 10px 0; border-radius: var(--r-md); font: var(--t-meta); color: var(--on-surface-variant); background: transparent; text-decoration: none; }
  .ci { width: 48px; height: 48px; border-radius: 16px; background: var(--surface-high); display: grid; place-items: center; color: var(--on-surface); }
  .ci.down :global(svg) { rotate: 180deg; }
  .saved { margin: 6px 12px 0; padding: 6px 10px; border-radius: var(--r-sm); background: var(--surface-high); color: var(--on-surface); font: var(--t-body); overflow-wrap: anywhere; }
  .saved.error { background: var(--closed-bg); color: var(--error); }
</style>
