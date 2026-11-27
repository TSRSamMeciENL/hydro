<script lang="ts">
  // The file editor (design/hydro-compact 06 and 08), always live: a plain textarea holding exactly the file's text
  // (newlines put back on save), with an overlay gutter, the caret's line, indent guides and find hits drawn in the
  // same 20 px rows behind or beside it, so the textarea keeps its own caret, selection, IME and touch handles.
  // Ctrl/Cmd+S saves (the phone has a Save button), Ctrl+F finds, Ctrl+G goes to a line, Alt+Z wraps.
  // Unsaved text also lives in `sessionStorage` while it is being typed, so a tab switch, a console tab, a space
  // switch or a closed center tab (any unmount, which nothing in the app shell can ask about) never loses it: the
  // next time the file is opened the draft comes back here with a note and a Discard action.
  import { onMount, tick, untrack, type Snippet } from "svelte";
  import { api, HttpError, type FileView } from "./api";
  import { clearDraft, draftIsStale, forEdit, forSave, loadDraft, saveDraft, type DraftStorage } from "./fileEdit";
  import { createAutosave, loadAutosave, type SaveResult } from "./autosave";
  import { writeFile, type FileWritten } from "./fileOps";
  import { ask } from "./dialog";
  import type { LineMark } from "./explorer";
  import type { LineColours, Part } from "./highlight";
  import {
    changedLines,
    colourPlan,
    currentMatch,
    detectEol,
    detectIndent,
    findAll,
    findLabel,
    FIND_LIMIT,
    headBanner,
    languageName,
    latest,
    lineIndex,
    lineOffset,
    lineRows,
    lineStarts,
    mdMode,
    parseGoto,
    position,
    shownMdMode,
    statusParts,
    stepMatch,
    visualColumns,
    wrapRows,
    type MdMode,
  } from "./editorTools";
  import Icon from "./Icon.svelte";

  let {
    token,
    spaceId,
    path,
    raw,
    modified,
    size,
    body = "text",
    marks,
    git = null,
    markdown = false,
    crumbs,
    tools,
    download,
    onsaved,
    ondirty,
    onopen,
  }: {
    token: string;
    spaceId: string;
    path: string;
    /** The file's text as the viewer read it, newlines included. */
    raw: string;
    /** The mtime the viewer was given: the daemon refuses the save if the file changed since. */
    modified?: number;
    /** The file's size on disk (the real size for the first 2 MiB of a bigger file). */
    size: number;
    /** text: editable; readonly: not UTF-8, shown but never saved; head: the first 2 MiB of a bigger file. */
    body?: "text" | "readonly" | "head";
    /** Changed-line marks against HEAD, by line number. */
    marks?: Map<number, LineMark>;
    /** The git letter and counts of this file, for the status bar. */
    git?: { letter: string; tone: string; additions: number; deletions: number } | null;
    markdown?: boolean;
    /** The breadcrumbs, at the start of the editor bar. */
    crumbs?: Snippet;
    /** The viewer's own buttons, at the end of the editor bar. */
    tools?: Snippet;
    /** A Download action for the read-only banners. */
    download?: Snippet;
    /** The save landed; the editor stays, now based on what was written. */
    onsaved?: (written: FileWritten) => void;
    /** Whether the text differs from what was read, so the viewer never drops it silently. */
    ondirty?: (dirty: boolean) => void;
    /** Opens a project file a Markdown link points to. */
    onopen?: (path: string) => void;
  } = $props();

  function call<T>(method: string, p: string, body?: unknown): Promise<T> {
    return api<T>(token, method, p, body);
  }

  /** `sessionStorage`, or null where the browser refuses it (private mode): drafts are then only in memory. */
  function storage(): DraftStorage | null {
    try {
      return sessionStorage;
    } catch {
      return null;
    }
  }

  function stored(key: string, fallback: boolean): boolean {
    try {
      const v = localStorage.getItem(key);
      return v === null ? fallback : v === "1";
    } catch {
      return fallback;
    }
  }

  function keep(key: string, value: string) {
    try {
      localStorage.setItem(key, value);
    } catch {
      // A refused localStorage only forgets the choice.
    }
  }

  const editable = untrack(() => body === "text");
  // The viewer mounts one editor per file read, so its file never changes; it is kept here because the unmount that
  // stores the draft runs after the parent has already let go of the props.
  const file = untrack(() => ({ spaceId, path }));
  // The draft this file may already have, from an editor that was unmounted with text still in it. A draft based on
  // another version of the file is still restored (the text is what matters), but the save sends the mtime it was
  // based on, so the daemon answers the usual conflict instead of overwriting what is on disk now.
  let draft = untrack(() => {
    const store = editable ? storage() : null;
    return store ? loadDraft(store, file.spaceId, file.path) : null;
  });
  // What was opened and its mtime on disk; a save or a reload replaces both.
  let original = $state(untrack(() => raw));
  let base = $state(untrack(() => modified));
  let text = $state(untrack(() => (draft ? draft.text : forEdit(raw))));
  // A draft without the mtime it was based on counts as based on another version (-1 never matches), so Save conflicts.
  let seen = $state(untrack(() => (draft ? (draft.modified ?? (modified === undefined ? undefined : -1)) : modified)));
  /** The text on screen came back from a draft rather than from disk. */
  let restored = $state(untrack(() => draft !== null && draft.text !== forEdit(raw)));
  /** ...and the file changed on disk after that draft was based on it. */
  let stale = $state(untrack(() => draft !== null && draftIsStale(draft, modified)));
  let busy = $state(false);
  let error = $state<string | null>(null);
  let conflict = $state(false);
  let baseText = $derived(forEdit(original));
  // The textarea's value only ever holds LF newlines, so the text is unsaved exactly when it differs from what was read.
  let dirty = $derived(editable && text !== baseText);
  // Autosave (Settings → Autosave, on by default per device): a dirty file is written 1 s after typing stops, through
  // the same save path Ctrl+S uses, and a file changed on disk (409) stops it until the user answers.
  const autosave = untrack(() => createAutosave({ save: autosaveWrite }));
  let draftTimer: ReturnType<typeof setTimeout> | undefined;
  /** False once the draft was settled (saved or dropped), so leaving the editor does not write it back. */
  let keepDraft = true;
  let name = $derived(path.slice(path.lastIndexOf("/") + 1));
  let eol = $derived(detectEol(original));
  let indent = $state(untrack(() => detectIndent(text)));
  const TAB = 4;

  // Soft wrap and the Markdown view are kept per device; Markdown wraps by default, phones wrap everything.
  const wrapKey = untrack(() => (markdown ? "hydro.wrapMarkdown" : "hydro.wrap"));
  let wrap = $state(untrack(() => stored(wrapKey, markdown || matchMedia("(pointer: coarse)").matches)));
  const phoneLike = matchMedia("(pointer: coarse), (max-width: 760px)").matches;
  const firstMode = mdMode(localStorage.getItem("hydro.markdown"), phoneLike);
  let mode = $state<MdMode>(firstMode);
  let lastSingle = $state<"code" | "preview">(localStorage.getItem("hydro.markdownSingle") === "preview" || firstMode === "preview" ? "preview" : "code");
  /** The editor is wide enough (900 px) for Split. */
  let wide = $state(true);
  let shown = $derived(markdown ? shownMdMode(mode, wide, lastSingle) : "code");
  let mdSource = $state(untrack(() => text));
  const loadMarkdown = () => import("./MarkdownView.svelte");

  // Geometry of the overlay. The textarea keeps its own scroll; the gutter and the layers behind it follow it by
  // transform, and only the rows in view (plus a margin) are drawn, so a 2 MiB file costs the same as a small one.
  let root: HTMLDivElement;
  let edBox: HTMLDivElement;
  let area: HTMLTextAreaElement;
  let probe: HTMLSpanElement;
  let nums: HTMLDivElement;
  let layerY: HTMLDivElement;
  let layerXY: HTMLDivElement;
  const PAD_TOP = 4;
  const PAD_RIGHT = 24;
  const MARGIN = 40;
  let cw = $state(7.8);
  let lh = 20;
  let cols = 0;
  let starts: number[] = untrack(() => lineStarts(text));
  let shownLength = untrack(() => text.length);
  /** Rows per line and their running total, only while wrapping. */
  let rows: Int32Array | null = null;
  let tops: Float64Array | null = null;
  let lines = $state(untrack(() => starts.length));
  let digits = $derived(Math.max(3, String(lines).length));
  let gutter = $derived(Math.round(digits * cw + 30));
  let padLeft = $derived(gutter + 8);
  let hbar = $state(0);
  let st = 0;
  let sl = 0;
  let windowFrom = 0;
  let windowTo = 0;
  let numbers = $state<{ i: number; y: number; h: number }[]>([]);
  let guides = $state<{ y: number; w: number }[]>([]);
  let hits = $state<{ x: number; y: number; w: number; on: boolean }[]>([]);
  let band = $state<{ y: number; h: number } | null>(null);
  let cur = $state({ line: 1, col: 1, selected: 0 });
  let frame = 0;
  let textChanged = false;
  let force = false;

  // Syntax colours (design/hydro-compact 08), drawn the way VS Code shows them while typing: the textarea's text turns
  // transparent (its caret, selection, IME and touch handles stay its own) over a layer that draws the same lines,
  // coloured, in the gutter's rows. The layer always shows the current text: every input redraws the edited lines at
  // once, plain; only their colours wait (150 ms after typing stops, then idle slices: `highlight.ts` `LineColours`).
  // The textarea's own text shows instead while an IME composes, on touch while the field has focus, and when its rows
  // disagree with the overlay's (`colourPlan`).
  const coarse = matchMedia("(pointer: coarse)").matches;
  let composing = $state(false);
  let focused = $state(false);
  let drift = $state(false);
  let plan = $derived(colourPlan({ path, length: text.length, composing, coarse, focused, drift }));
  let wantColours = $derived(plan.load);
  let colours: LineColours<unknown> | null = null;
  let ready = $state(false);
  let showing = $derived(ready && plan.show);
  const loads = latest();
  let loading = false;
  let idleId = 0;
  let idleTimer: ReturnType<typeof setTimeout> | undefined;
  type CodeLine = { i: number; y: number; line: string; src: Part[] | null; parts: Part[] };
  let code = $state.raw<CodeLine[]>([]);
  let drawn = new Map<number, CodeLine>();
  let layerCode = $state<HTMLDivElement>();
  let vbar = $state(0);
  let lineW = $state(0);

  const top = (i: number) => (tops ? tops[i] : i);
  const lineEnd = (i: number) => (i + 1 < starts.length ? starts[i + 1] - 1 : text.length);

  /** The line whose rows hold content row `row`. */
  function lineAtRow(row: number): number {
    if (!tops) return Math.min(Math.max(0, Math.floor(row)), starts.length - 1);
    let lo = 0;
    let hi = starts.length - 1;
    while (lo < hi) {
      const mid = (lo + hi + 1) >> 1;
      if (tops[mid] <= row) lo = mid;
      else hi = mid - 1;
    }
    return lo;
  }

  function totals(r: Int32Array) {
    const t = new Float64Array(r.length + 1);
    for (let i = 0; i < r.length; i++) t[i + 1] = t[i] + r[i];
    tops = t;
  }

  /** Line starts (and wrapped rows) after the text changed; a wrapped file re-measures only the lines an edit touched. */
  function reindex(full: boolean) {
    const neu = lineStarts(text);
    if (wrap && cols > 0) {
      if (!full && rows && rows.length === starts.length) {
        const ch = changedLines(starts, neu, text.length - shownLength);
        const next = new Int32Array(neu.length);
        next.set(rows.subarray(0, ch.from), 0);
        next.set(rows.subarray(ch.oldTo), ch.newTo);
        starts = neu;
        for (let i = ch.from; i < ch.newTo; i++) next[i] = lineRows(text, neu[i], lineEnd(i), cols, TAB);
        // A same-length edit (one character replaced by another) moves no line start: re-measure the caret's line.
        const k = lineIndex(neu, area?.selectionStart ?? 0);
        next[k] = lineRows(text, neu[k], lineEnd(k), cols, TAB);
        rows = next;
      } else {
        starts = neu;
        rows = wrapRows(text, neu, cols, TAB);
      }
      totals(rows);
    } else {
      starts = neu;
      rows = null;
      tops = null;
    }
    shownLength = text.length;
    lines = starts.length;
  }

  /** Character width, columns and the scrollbar the gutter must leave uncovered. */
  function measure() {
    if (!area || !probe) return;
    cw = probe.getBoundingClientRect().width / 64 || cw;
    lh = parseFloat(getComputedStyle(area).lineHeight) || lh;
    cols = Math.floor((area.clientWidth - padLeft - PAD_RIGHT) / cw + 0.001);
    hbar = area.offsetHeight - area.clientHeight;
    vbar = area.offsetWidth - area.clientWidth;
    lineW = Math.max(0, area.clientWidth - padLeft - PAD_RIGHT);
    wide = root.clientWidth >= 900;
  }

  function frameWork() {
    if (area) glue();
    if (textChanged) {
      textChanged = false;
      reindex(false);
      force = true;
    }
    caret();
    paint();
  }

  function schedule(textToo = false) {
    if (textToo) textChanged = true;
    if (frame) return;
    frame = requestAnimationFrame(() => {
      frame = 0;
      frameWork();
    });
  }

  /** The frame's work now, in the input's own task: the coloured layer never shows a frame of the old text. */
  function frameNow() {
    cancelAnimationFrame(frame);
    frame = 0;
    textChanged = true;
    frameWork();
  }

  /** The layers follow the textarea's scroll: in its scroll event and again in the frame, so they never lag it. */
  function glue() {
    st = area.scrollTop;
    sl = area.scrollLeft;
    layerY.style.transform = `translateY(${-st}px)`;
    layerXY.style.transform = `translate(${-sl}px, ${-st}px)`;
    nums.style.transform = `translateY(${-st}px)`;
    if (layerCode) layerCode.style.transform = `translate(${-sl}px, ${-st}px)`;
  }

  function onscroll() {
    glue();
    schedule();
  }

  /** The caret's line and column (the selection's moving end), its selection length and its line band. */
  function caret() {
    if (!area) return;
    const s = area.selectionStart;
    const e = area.selectionEnd;
    const at = area.selectionDirection === "backward" ? s : e;
    const p = position(starts, Math.min(at, text.length));
    cur = { line: p.line, col: p.col, selected: e - s };
    // While Go to line previews a line, that line is the one tinted.
    const i = going && target && !("error" in target) ? target.line - 1 : p.line - 1;
    band = { y: PAD_TOP + top(i) * lh, h: (rows ? rows[i] : 1) * lh };
  }

  /** Indent level of a line, or null for a blank one (it takes the lower level of its neighbours). */
  function indentLevel(i: number, unit: number): number | null {
    const s = starts[i];
    const e = lineEnd(i);
    let k = s;
    while (k < e && (text.charCodeAt(k) === 32 || text.charCodeAt(k) === 9)) k++;
    return k === e ? null : Math.floor(visualColumns(text, s, k, TAB) / unit);
  }

  /** Redraws the rows in view when the view left the drawn window, or when the text or the find changed. */
  function paint() {
    if (!area) return;
    const a = lineAtRow((st - PAD_TOP) / lh);
    const b = lineAtRow((st + area.clientHeight) / lh) + 1;
    if (!force && a >= windowFrom && b <= windowTo) return;
    force = false;
    windowFrom = Math.max(0, a - MARGIN);
    windowTo = Math.min(starts.length, b + MARGIN);
    const unit = indent.tabs ? TAB : indent.size;
    const ns: { i: number; y: number; h: number }[] = [];
    const levels: (number | null)[] = [];
    for (let i = windowFrom; i < windowTo; i++) {
      ns.push({ i, y: PAD_TOP + top(i) * lh, h: (rows ? rows[i] : 1) * lh });
      levels.push(indentLevel(i, unit));
    }
    const after: number[] = new Array(levels.length);
    for (let k = levels.length - 1, next = 0; k >= 0; k--) after[k] = next = levels[k] ?? next;
    const gs: { y: number; w: number }[] = [];
    for (let k = 0, before = 0; k < levels.length; k++) {
      const lv = levels[k] ?? Math.min(before, after[k]);
      if (levels[k] !== null) before = levels[k]!;
      if (lv > 0) gs.push({ y: ns[k].y, w: lv * unit * cw });
    }
    numbers = ns;
    guides = gs;
    hits = hitsIn(windowFrom, windowTo);
    if (colours) {
      drawCode();
      checkDrift();
    }
  }

  /** The drawn window's lines for the coloured layer: a line whose colours are not known for its text now is plain. */
  function drawCode() {
    const next = new Map<number, CodeLine>();
    const out: CodeLine[] = [];
    for (let i = windowFrom; i < windowTo; i++) {
      const line = text.slice(starts[i], lineEnd(i));
      const y = PAD_TOP + top(i) * lh;
      const src = colours ? colours.parts(i, line) : null;
      const old = drawn.get(i);
      // An unchanged line keeps its object, so Svelte leaves its spans alone.
      const l = old && old.y === y && old.line === line && old.src === src ? old : { i, y, line, src, parts: src ?? (line ? [{ t: line, c: "" }] : []) };
      next.set(i, l);
      out.push(l);
    }
    drawn = next;
    code = out;
  }

  /** A glyph that makes its row taller (an emoji from a fallback font) moves every row below it in the textarea but not
   * in the overlay; the textarea's height tells. Then the textarea's own text is shown. */
  function checkDrift() {
    const want = (tops ? tops[starts.length] : starts.length) * lh + 2 * PAD_TOP;
    drift = want > area.clientHeight + lh && Math.abs(area.scrollHeight - want) >= lh / 2;
  }

  const idle = (run: (d: IdleDeadline) => void): number =>
    typeof requestIdleCallback === "function"
      ? requestIdleCallback(run, { timeout: 500 })
      : (setTimeout(() => run({ didTimeout: true, timeRemaining: () => 0 }), 16) as unknown as number);

  function stopIdle() {
    clearTimeout(idleTimer);
    if (idleId) (typeof cancelIdleCallback === "function" ? cancelIdleCallback : clearTimeout)(idleId);
    idleId = 0;
  }

  /** Colours follow 150 ms after typing stops, in idle slices of at most 10 ms. */
  function recolour(delay = 150) {
    stopIdle();
    idleTimer = setTimeout(slice, delay);
  }

  function slice() {
    idleId = idle((deadline) => {
      idleId = 0;
      const c = colours;
      if (!c) return;
      const t0 = performance.now();
      const got = c.run(() => performance.now() - t0 < 10 && (deadline.didTimeout || deadline.timeRemaining() > 1));
      if (got && got.from < windowTo && got.to > windowFrom) drawCode();
      if (c.pending) slice();
    });
  }

  // Shiki is loaded only for a file in a language it colours, under the size limit; the answer is used only if it is
  // still the newest request, and it starts from the text as it is then, not as it was when asked.
  function startColours() {
    if (colours || loading) return;
    loading = true;
    const ticket = loads.next();
    import("./highlight")
      .then(async (hl) => {
        const tok = await hl.shikiTokenizer(hl.languageFor(path));
        if (!loads.current(ticket)) return;
        colours = new hl.LineColours(tok, text);
        drawCode();
        ready = true;
        await tick();
        if (area) glue();
        recolour(0);
      })
      // Colours are optional: a grammar that fails to load leaves the text plain.
      .catch(() => {})
      .finally(() => {
        if (loads.current(ticket)) loading = false;
      });
  }

  function stopColours() {
    loads.next();
    loading = false;
    stopIdle();
    colours = null;
    ready = false;
    code = [];
    drawn = new Map();
  }

  $effect(() => {
    const want = wantColours;
    untrack(() => (want ? startColours() : stopColours()));
  });

  // Find (Ctrl+F): matches are searched in the textarea's own string; the current one is selected in it.
  let finding = $state(false);
  let query = $state("");
  let matchCase = $state(false);
  let wholeWord = $state(false);
  let found: number[] = [];
  let total = $state(0);
  let hit = $state(-1);
  let findInput = $state<HTMLInputElement>();
  /** Where the search starts from: the caret when Find opened, then the current match. */
  let anchor = 0;
  let findTimer: ReturnType<typeof setTimeout> | undefined;

  function firstAtOrAfter(offset: number): number {
    let lo = 0;
    let hi = found.length;
    while (lo < hi) {
      const mid = (lo + hi) >> 1;
      if (found[mid] < offset) lo = mid + 1;
      else hi = mid;
    }
    return lo;
  }

  function hitsIn(from: number, to: number) {
    const out: { x: number; y: number; w: number; on: boolean }[] = [];
    if (!finding || !found.length) return out;
    const end = to < starts.length ? starts[to] : text.length + 1;
    for (let k = firstAtOrAfter(starts[from]); k < found.length && found[k] < end && out.length < 400; k++) {
      const m = found[k];
      const i = lineIndex(starts, m);
      const vc = visualColumns(text, starts[i], m, TAB);
      const w = visualColumns(text, m, m + query.length, TAB, vc);
      const row = rows && cols > 0 ? Math.floor(vc / cols) : 0;
      const col = rows && cols > 0 ? vc % cols : vc;
      out.push({ x: padLeft + col * cw, y: PAD_TOP + (top(i) + row) * lh, w: w * cw, on: k === hit });
    }
    return out;
  }

  /** Searches again; after an edit the match at or after the caret stays current. */
  function search(from: number) {
    found = findAll(text, query, { caseSensitive: matchCase, wholeWord });
    total = found.length;
    hit = currentMatch(found, from);
    force = true;
    paint();
  }

  /** Selects the current match in the textarea and scrolls it into view. */
  function showHit() {
    if (hit < 0) return;
    const m = found[hit];
    anchor = m;
    area.setSelectionRange(m, m + query.length);
    reveal(m);
    caret();
    force = true;
    paint();
  }

  function onquery() {
    search(anchor);
    showHit();
  }

  function step(back: boolean) {
    if (!total) return;
    hit = stepMatch(hit, total, back);
    showHit();
  }

  async function openFind() {
    const s = area.selectionStart;
    const e = area.selectionEnd;
    const picked = text.slice(s, e);
    if (picked && picked.length < 200 && !picked.includes("\n")) query = picked;
    anchor = s;
    finding = true;
    await tick();
    findInput?.focus();
    findInput?.select();
    search(anchor);
  }

  /** Esc: the selection stays on the match and the caret goes back to the text. */
  function closeFind() {
    finding = false;
    clearTimeout(findTimer);
    force = true;
    paint();
    area.focus();
  }

  /** Scrolls the textarea so `offset` is in view, a third from the top when it has to move. */
  function reveal(offset: number) {
    const i = lineIndex(starts, offset);
    const vc = visualColumns(text, starts[i], offset, TAB);
    const row = rows && cols > 0 ? Math.floor(vc / cols) : 0;
    const y = PAD_TOP + (top(i) + row) * lh;
    if (y < area.scrollTop || y + lh > area.scrollTop + area.clientHeight) area.scrollTop = Math.max(0, y - area.clientHeight / 3);
    if (!rows) {
      const x = padLeft + vc * cw;
      if (x - area.scrollLeft < padLeft || x + 40 > area.scrollLeft + area.clientWidth) area.scrollLeft = Math.max(0, x - area.clientWidth / 2);
    }
    onscroll();
  }

  // Go to line (Ctrl+G, or a click on Ln, Col): previews the line while typing, Esc goes back to where the caret was.
  let going = $state(false);
  let gotoText = $state("");
  let gotoInput = $state<HTMLInputElement>();
  let before = { s: 0, e: 0, st: 0, sl: 0 };
  let target = $derived(going ? parseGoto(gotoText, lines) : null);

  async function openGoto() {
    if (finding) finding = false;
    before = { s: area.selectionStart, e: area.selectionEnd, st: area.scrollTop, sl: area.scrollLeft };
    gotoText = "";
    going = true;
    await tick();
    gotoInput?.focus();
  }

  function previewGoto() {
    if (target && !("error" in target)) reveal(starts[target.line - 1]);
    caret();
  }

  function goTo() {
    if (!target || "error" in target) return;
    const off = lineOffset(text, starts, target.line, target.col ?? 1);
    going = false;
    area.focus();
    area.setSelectionRange(off, off);
    reveal(off);
    caret();
  }

  function cancelGoto() {
    going = false;
    area.focus();
    area.setSelectionRange(before.s, before.e);
    area.scrollTop = before.st;
    area.scrollLeft = before.sl;
    onscroll();
    caret();
  }

  function gotoHint(): string {
    if (target && "error" in target) return target.error;
    if (target) return `Ir a la línea ${target.line}${target.col ? `, columna ${target.col}` : ""} de ${lines}. Enter va, Esc vuelve.`;
    return `Escribe una línea de 1 a ${lines}, o línea:columna · ahora en ${cur.line}:${cur.col}.`;
  }

  /** Replaces the whole text (a reload, a revert, a dropped draft); typing never goes through here. */
  function setText(next: string) {
    const caretAt = Math.min(area?.selectionStart ?? 0, next.length);
    text = next;
    if (area) {
      area.value = next;
      area.setSelectionRange(caretAt, caretAt);
    }
    reindex(true);
    force = true;
    if (colours) {
      colours.setText(next);
      recolour(0);
    }
    schedule();
  }

  function oninput() {
    text = area.value;
    if (colours) {
      colours.setText(text);
      recolour();
      frameNow();
    } else schedule(true);
    if (finding) {
      clearTimeout(findTimer);
      findTimer = setTimeout(() => search(area.selectionStart), 150);
    }
    // Read on every edit, so a switch flipped in Settings applies to the file that is open.
    if (editable && loadAutosave(localStorage)) autosave.edit();
    else autosave.settled();
  }

  $effect(() => {
    ondirty?.(dirty);
  });

  // Keep the draft in step with the text, debounced (a 2 MiB file does not fit in a keystroke).
  $effect(() => {
    const value = text;
    const dirtyNow = dirty;
    clearTimeout(draftTimer);
    const store = editable ? storage() : null;
    if (!store) return;
    untrack(() => {
      if (!dirtyNow) {
        clearDraft(store, file.spaceId, file.path);
        return;
      }
      // New text after a save or a discard is kept like any other.
      keepDraft = true;
      draftTimer = setTimeout(() => saveDraft(store, file.spaceId, file.path, seen, value), 300);
    });
  });

  // Being unmounted is how the app shell leaves this editor (phone tab, console tab, space switch, closed center tab):
  // whatever is in the field is written at once, so text typed in the last 300 ms is kept too. An autosave still
  // waiting for its second is written first when it can be; the draft below is the fallback if that write does not
  // land.
  $effect(() =>
    () => {
      clearTimeout(draftTimer);
      void autosave.flush().then(() => autosave.stop(), () => autosave.stop());
      const store = editable ? storage() : null;
      if (!store) return;
      untrack(() => {
        if (keepDraft && dirty) saveDraft(store, file.spaceId, file.path, seen, text);
      });
    },
  );

  // The viewer keeps this editor mounted when Files renames the file (the same document, same text and base mtime):
  // the path follows, so a save goes to the new path and the draft is stored under the new key. No stale conflict: a
  // rename keeps the mtime the editor already has.
  $effect(() => {
    const next = path;
    if (next === file.path) return;
    untrack(() => {
      const store = editable ? storage() : null;
      if (store && keepDraft && dirty) saveDraft(store, file.spaceId, next, seen, text);
      file.path = next;
    });
  });

  // The Markdown preview follows the text 150 ms after typing stops.
  $effect(() => {
    const value = text;
    if (shown === "code") return;
    const t = setTimeout(() => (mdSource = value), 150);
    return () => clearTimeout(t);
  });

  function forgetDraft() {
    clearTimeout(draftTimer);
    keepDraft = false;
    const store = storage();
    if (store) clearDraft(store, file.spaceId, file.path);
  }

  /** Writes the text once and reports what happened; the callers decide what the autosave makes of it. */
  async function attempt(): Promise<SaveResult> {
    if (busy || !dirty) return "saved";
    busy = true;
    error = null;
    conflict = false;
    const content = forSave(original, text);
    try {
      const written = await writeFile(call, spaceId, path, content, seen);
      forgetDraft();
      original = content;
      base = written.modified;
      seen = written.modified;
      restored = false;
      stale = false;
      onsaved?.(written);
      return "saved";
    } catch (e) {
      if (e instanceof HttpError && e.status === 409) {
        conflict = true;
        return "conflict";
      }
      error = (e as Error).message;
      return "failed";
    } finally {
      busy = false;
    }
  }

  /** The autosave's write: the same attempt, without Ctrl+S's own bookkeeping. */
  function autosaveWrite(): Promise<SaveResult> {
    return attempt();
  }

  /** Ctrl+S and the Save button: at once, and whatever the autosave was waiting to write has nothing left. */
  async function save() {
    if (busy || !dirty) return;
    const outcome = await attempt();
    if (outcome === "conflict") autosave.conflict();
    else {
      // A save the user asked for is their answer to a conflict; a failed one only lets the next edit retry.
      if (outcome === "saved") autosave.resume();
      autosave.settled();
    }
  }

  /** Reads the file again, dropping what was typed here (a conflict's Reload). */
  async function reload() {
    busy = true;
    try {
      const v = await api<FileView>(token, "GET", `/spaces/${spaceId}/file/view?${new URLSearchParams({ path })}`);
      if (v.content.kind !== "text" || v.editable === false) {
        error = "El archivo ya no es texto que Hydro pueda editar.";
        return;
      }
      forgetDraft();
      original = v.content.text;
      base = v.modified;
      seen = v.modified;
      setText(forEdit(v.content.text));
      restored = false;
      stale = false;
      conflict = false;
      error = null;
      // Reload is one of the two answers to a conflict: autosave waits for the next edit again.
      autosave.resume();
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  /** Keeps the text on screen: takes the file's new mtime, then saves over it once the user confirms. */
  async function keepMine() {
    if (!(await ask({ title: `¿Sobrescribir ${name} en disco?`, message: "La versión en disco se reemplaza por la tuya.", confirm: "Sobrescribir", danger: true }))) return;
    busy = true;
    try {
      const v = await api<FileView>(token, "GET", `/spaces/${spaceId}/file/view?${new URLSearchParams({ path })}`);
      if (v.modified === undefined) throw new Error("Este daemon no informa de cuándo cambió el archivo; recarga en su lugar.");
      seen = v.modified;
      stale = false;
    } catch (e) {
      error = (e as Error).message;
      return;
    } finally {
      busy = false;
    }
    await save();
  }

  /** Drops the restored text at once (the user's own undo) and shows the file as it is on disk now. */
  function discardDraft() {
    forgetDraft();
    setText(forEdit(original));
    seen = base;
    restored = false;
    stale = false;
    conflict = false;
  }

  /** Revert asks first: it throws away everything typed since the file was read. */
  async function revert() {
    if (dirty && !(await ask({ title: "¿Descartar los cambios?", message: `${name} conserva lo que hay en disco.`, confirm: "Descartar", danger: true }))) return;
    discardDraft();
  }

  /** The same, for a parent that already asked: the text on screen is being abandoned. */
  export function dropDraft() {
    forgetDraft();
  }

  function toggleWrap() {
    wrap = !wrap;
    keep(wrapKey, wrap ? "1" : "0");
    void tick().then(relayout);
  }

  function setMode(next: MdMode) {
    mode = next;
    keep("hydro.markdown", next);
    if (next !== "split") {
      lastSingle = next;
      keep("hydro.markdownSingle", next);
    }
  }

  /** Measures again and redraws everything: the width, the wrap or the gutter changed. */
  function relayout() {
    if (!area || shown === "preview") return;
    measure();
    reindex(true);
    force = true;
    caret();
    paint();
  }

  // The gutter grows with the line count's digits (999 → 1000), which narrows the text: wrapped rows change.
  $effect(() => {
    void gutter;
    untrack(() => void tick().then(relayout));
  });

  // Back from Preview, the textarea comes back where it was.
  $effect(() => {
    if (shown === "preview") return;
    untrack(
      () =>
        void tick().then(() => {
          if (!area) return;
          area.scrollTop = st;
          area.scrollLeft = sl;
          relayout();
          onscroll();
        }),
    );
  });

  /** Ctrl/Cmd+S saves, Ctrl+F finds, Ctrl+G goes to a line, Alt+Z wraps, F3 steps, Esc closes what is open. */
  function onkeydown(ev: KeyboardEvent) {
    const mod = (ev.ctrlKey || ev.metaKey) && !ev.altKey;
    const pressed = ev.key.toLowerCase();
    if (mod && pressed === "s") {
      ev.preventDefault();
      void save();
    } else if (mod && pressed === "f" && shown !== "preview") {
      ev.preventDefault();
      void openFind();
    } else if (mod && pressed === "g" && shown !== "preview") {
      ev.preventDefault();
      void openGoto();
    } else if (ev.altKey && !ev.ctrlKey && !ev.metaKey && ev.code === "KeyZ") {
      ev.preventDefault();
      toggleWrap();
    } else if (ev.key === "F3" && finding) {
      ev.preventDefault();
      step(ev.shiftKey);
    } else if (ev.key === "Escape" && (going || finding)) {
      ev.preventDefault();
      if (going) cancelGoto();
      else closeFind();
    }
  }

  /** Tab indents instead of leaving the field, through the browser's own editing so Undo still works. */
  function areaKeys(ev: KeyboardEvent) {
    if (ev.key !== "Tab" || !editable || ev.ctrlKey || ev.altKey || ev.metaKey) return;
    ev.preventDefault();
    if (!document.execCommand("insertText", false, "\t")) {
      area.setRangeText("\t", area.selectionStart, area.selectionEnd, "end");
      oninput();
    }
  }

  let parts = $derived(
    statusParts({ line: cur.line, col: cur.col, selected: cur.selected, indent, utf8: body !== "readonly", eol, language: languageName(path), wrap, size }),
  );
  let unit = $derived(indent.tabs ? TAB : indent.size);
  let noMatch = $derived(finding && !!query && total === 0);

  onMount(() => {
    // A file opens at its first line (setting the value leaves the caret at the end).
    area.value = text;
    area.setSelectionRange(0, 0);
    relayout();
    onscroll();
    // The work waits for the next frame: measuring and moving the layers inside the observer's own callback changed
    // the observed boxes again and the page logged "ResizeObserver loop completed with undelivered notifications" on
    // every keystroke (phase 18 A3).
    let roFrame = 0;
    const ro = new ResizeObserver(() => {
      cancelAnimationFrame(roFrame);
      roFrame = requestAnimationFrame(() => {
        if (shown === "preview") return;
        const was = cols;
        measure();
        if (wrap && cols !== was) reindex(true);
        force = true;
        frameWork();
      });
    });
    ro.observe(edBox);
    ro.observe(root);
    const selection = () => {
      if (document.activeElement === area) schedule();
    };
    document.addEventListener("selectionchange", selection);
    // A reload or a closed page inside the draft's 300 ms debounce still keeps what was typed, and a pending
    // autosave gets its write started (best effort: the page may be gone before the answer).
    const flush = () => {
      void autosave.flush();
      const store = editable ? storage() : null;
      if (store && keepDraft && dirty) saveDraft(store, file.spaceId, file.path, seen, text);
    };
    addEventListener("pagehide", flush);
    return () => {
      stopColours();
      ro.disconnect();
      cancelAnimationFrame(roFrame);
      removeEventListener("pagehide", flush);
      document.removeEventListener("selectionchange", selection);
      cancelAnimationFrame(frame);
      clearTimeout(findTimer);
    };
  });
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="editor" class:wrap bind:this={root} onkeydown={onkeydown}>
  <header class="bar">
    {@render crumbs?.()}
    <span class="acts">
      {#if markdown}
        <span class="seg" role="group" aria-label="Vista Markdown">
          <button aria-pressed={shown === "code"} onclick={() => setMode("code")}>Código</button>
          {#if wide}<button aria-pressed={shown === "split"} onclick={() => setMode("split")}>Dividida</button>{/if}
          <button aria-pressed={shown === "preview"} onclick={() => setMode("preview")}>Vista previa</button>
        </span>
      {/if}
      {#if shown !== "preview"}
        <button class="ib" aria-pressed={finding} aria-label="Buscar" title="Buscar (Ctrl+F)" onclick={() => (finding ? closeFind() : openFind())}><Icon name="i-search" size={16} /></button>
      {/if}
      {#if editable}
        <button class="tbtn revert" class:clean={!dirty} onclick={revert} disabled={busy || !dirty}>Revertir</button>
        <button class="fbtn save" class:clean={!dirty} onclick={save} disabled={busy || !dirty} title="Guardar (Ctrl+S)">{busy ? "Guardando…" : "Guardar"}<kbd>Ctrl S</kbd></button>
      {/if}
      {@render tools?.()}
    </span>
  </header>
  {#if body === "head"}
    <div class="ban ro" role="status"><span class="grow"><b>{headBanner(size)}</b></span>{@render download?.()}</div>
  {:else if body === "readonly"}
    <div class="ban ro" role="status">
      <span class="grow"><b>Solo lectura:</b> este archivo no es UTF-8. Los caracteres que Hydro no puede leer se ven como �; guardar cambiaría esos bytes.</span>
      {@render download?.()}
    </div>
  {/if}
  {#if restored}
    <div class="ban info" role="status">
      <span class="grow"><b>Se recuperaron tus cambios sin guardar.</b>{#if stale}{" "}El archivo cambió en disco desde entonces; al guardar se te pedirá recargar primero.{/if}</span>
      <button class="tbtn" onclick={discardDraft} disabled={busy}>Descartar</button>
    </div>
  {/if}
  {#if conflict}
    <div class="ban warn" role="alert">
      <span class="grow"><b>{name}</b> cambió en disco después de abrirlo. No se guardó nada.</span>
      <button class="tbtn" onclick={reload} disabled={busy}>Recargar</button>
      <button class="tbtn" onclick={keepMine} disabled={busy}>Conservar el mío</button>
    </div>
  {:else if error}
    <div class="ban err" role="alert"><span class="grow">{error}</span></div>
  {/if}
  <div class="body" class:split={shown === "split"}>
    <div class="ed" class:hidden={shown === "preview"} class:colour={showing} bind:this={edBox}>
      <span class="probe" bind:this={probe} aria-hidden="true">{"0".repeat(64)}</span>
      <div class="layer" aria-hidden="true">
        <div class="ly" bind:this={layerY}>
          {#if band}<div class="band" style:top="{band.y}px" style:height="{band.h}px" style:left="{gutter}px"></div>{/if}
        </div>
        <div class="lxy" bind:this={layerXY}>
          {#each guides as g, i (i)}<div class="guide" style:top="{g.y}px" style:left="{padLeft}px" style:width="{g.w}px" style:--step="{unit * cw}px"></div>{/each}
          {#each hits as h, i (i)}<div class="hit" class:on={h.on} style:top="{h.y}px" style:left="{h.x}px" style:width="{h.w}px"></div>{/each}
        </div>
        {#if ready}
          <!-- File text only ever as text nodes: a file holding markup stays text. -->
          <div class="code" class:off={!showing} style:right="{vbar}px" style:bottom="{hbar}px">
            <div class="lc" bind:this={layerCode} style:--pl="{padLeft}px" style:--lw="{lineW}px">
              {#each code as l (l.i)}<div class="cl" style:top="{l.y}px">{#each l.parts as p}<span class="{p.c}">{p.t}</span>{/each}</div>{/each}
            </div>
          </div>
        {/if}
      </div>
      <textarea
        bind:this={area}
        class:wrap
        readonly={!editable}
        {oninput}
        oncompositionstart={() => (composing = true)}
        oncompositionend={() => {
          composing = false;
          if (colours) frameNow();
        }}
        onfocus={() => (focused = true)}
        onblur={() => {
          focused = false;
          composing = false;
        }}
        onkeydown={areaKeys}
        {onscroll}
        onpointerup={() => schedule()}
        onkeyup={() => schedule()}
        style:padding-left="{padLeft}px"
        aria-label="Texto de {path}"
        autocapitalize="off"
        autocomplete="off"
        spellcheck="false"
      ></textarea>
      <div class="gutter" aria-hidden="true" style:width="{gutter}px" style:bottom="{hbar}px">
        <div class="nums" bind:this={nums}>
          {#each numbers as n (n.i)}<div class="n {marks?.get(n.i + 1) ?? ''}" class:on={n.i === cur.line - 1} style:top="{n.y}px" style:height="{n.h}px">{n.i + 1}</div>{/each}
        </div>
      </div>
      {#if finding}
        <div class="find" role="search">
          <span class="fi" class:none={noMatch}>
            <input
              bind:this={findInput}
              value={query}
              oninput={(ev) => {
                query = ev.currentTarget.value;
                onquery();
              }}
              onkeydown={(ev) => {
                if (ev.key === "Enter") {
                  ev.preventDefault();
                  step(ev.shiftKey);
                }
              }}
              placeholder="Buscar"
              aria-label="Buscar en {name}"
              autocapitalize="off"
              autocomplete="off"
              spellcheck="false"
            />
            <button class="opt" aria-pressed={matchCase} aria-label="Distinguir mayúsculas" title="Distinguir mayúsculas" onclick={() => ((matchCase = !matchCase), onquery())}>Aa</button>
            <button class="opt word" aria-pressed={wholeWord} aria-label="Palabra completa" title="Palabra completa" onclick={() => ((wholeWord = !wholeWord), onquery())}>ab</button>
          </span>
          <span class="cnt" aria-live="polite">{findLabel(hit, total, FIND_LIMIT, query)}</span>
          <button class="ib up" aria-label="Coincidencia anterior" title="Coincidencia anterior (Shift+Enter)" disabled={!total} onclick={() => step(true)}><Icon name="i-chev" size={16} /></button>
          <button class="ib down" aria-label="Siguiente coincidencia" title="Siguiente coincidencia (Enter)" disabled={!total} onclick={() => step(false)}><Icon name="i-chev" size={16} /></button>
          <button class="ib" aria-label="Cerrar la búsqueda" title="Cerrar (Escape)" onclick={closeFind}><Icon name="i-close" size={16} /></button>
        </div>
      {/if}
      {#if going}
        <div class="qo" role="dialog" aria-label="Ir a la línea" onfocusout={() => setTimeout(() => going && !root.querySelector(".qo")?.contains(document.activeElement) && (going = false))}>
          <span class="in">
            <input
              bind:this={gotoInput}
              value={gotoText}
              oninput={(ev) => {
                gotoText = ev.currentTarget.value;
                previewGoto();
              }}
              onkeydown={(ev) => {
                if (ev.key === "Enter") {
                  ev.preventDefault();
                  goTo();
                }
              }}
              placeholder="Línea, o línea:columna"
              aria-label="Línea, o línea:columna"
              autocomplete="off"
            />
          </span>
          <div class="hint" class:bad={target !== null && "error" in target} aria-live="polite">{gotoHint()}</div>
        </div>
      {/if}
    </div>
    {#if markdown && shown !== "code"}
      <div class="preview">
        {#await loadMarkdown() then md}
          <md.default source={mdSource} {path} onopen={(p: string) => onopen?.(p)} />
        {:catch e}
          <div class="ban err">{(e as Error).message}</div>
        {/await}
      </div>
    {/if}
  </div>
  <footer class="sbar">
    {#if dirty}
      <span class="uns">Sin guardar<span class="fold">{conflict ? " · conflicto" : restored ? " · restaurado" : ""}</span></span>
      <span class="fold keyhint">Ctrl+S guarda</span>
    {:else if !editable}
      <span class="ro">Solo lectura{body === "head" ? " · primeros 2 MiB" : ""}</span>
    {/if}
    {#if plan.note}
      <span class="plain" title={plan.note}>{plan.note}</span>
    {/if}
    {#if git}
      <span class="git"><span class="st {git.tone}">{git.letter}</span>{#if git.additions || git.deletions}<span class="plus">+{git.additions}</span><span class="minus">−{git.deletions}</span>{/if}</span>
    {/if}
    <span class="grow"></span>
    <button class="sb" title="Ir a la línea (Ctrl+G)" onclick={openGoto}>{parts[0]}</button>
    <span class="fold">{parts[1]}</span>
    <span class:fold={body !== "readonly"} class:warn={body === "readonly"}>{parts[2]}</span>
    <span class="fold">{parts[3]}</span>
    <span class="lang">{parts[4]}</span>
    <button class="sb" aria-pressed={wrap} title="Ajuste de línea (Alt+Z)" onclick={toggleWrap}>{parts[5]}</button>
    <span class="fold">{parts[6]}</span>
  </footer>
</div>

<style>
  .editor { display: flex; flex-direction: column; height: 100%; min-height: 0; min-width: 0; background: var(--surface-lowest); container: editor / inline-size; }
  .bar { display: flex; align-items: center; gap: 4px; height: var(--crumb); padding: 0 4px 0 8px; border-bottom: var(--hair); font-size: 12px; color: var(--on-surface-variant); flex: none; min-width: 0; }
  .acts { display: flex; align-items: center; gap: 4px; margin-left: auto; flex: none; }
  .ib { width: 24px; height: 22px; padding: 0; display: inline-grid; place-items: center; background: transparent; color: var(--on-surface-variant); border-radius: var(--r-xs); flex: none; }
  .ib[aria-pressed="true"] { background: var(--surface-highest); color: var(--on-surface); }
  .ib:disabled { color: var(--outline); }
  .tbtn { height: 20px; padding: 0 8px; font-size: 11.5px; color: var(--on-surface-variant); background: transparent; border: 1px solid var(--outline); border-radius: var(--r-xs); flex: none; }
  .fbtn { display: inline-flex; align-items: center; gap: 6px; height: 20px; padding: 0 8px; font-size: 11.5px; font-weight: 600; color: var(--on-primary); background: var(--primary); border-radius: var(--r-xs); flex: none; }
  .fbtn:disabled { background: var(--surface-highest); color: var(--on-surface-variant); }
  .fbtn kbd { font: 10.5px/14px var(--mono); padding: 0 4px; border-radius: 3px; border: 1px solid color-mix(in srgb, currentColor 35%, transparent); }
  /* Nothing to save: no Save or Revert on desktop (artboard 08, 01). */
  .clean { display: none; }
  .seg { display: inline-flex; border: 1px solid var(--outline); border-radius: var(--r-xs); overflow: hidden; flex: none; }
  .seg button { height: 20px; padding: 0 8px; font-size: 11.5px; color: var(--on-surface-variant); background: transparent; border-radius: 0; }
  .seg button + button { border-left: 1px solid var(--outline); }
  .seg button[aria-pressed="true"] { background: var(--secondary-container); color: var(--on-secondary-container); }
  .ban { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; min-height: 30px; padding: 4px 6px 4px 10px; border-bottom: var(--hair); font-size: 12px; line-height: 16px; flex: none; }
  .ban .grow { flex: 1; min-width: 12em; }
  .ban b { font-weight: 600; color: inherit; }
  .ban.warn { background: var(--waiting-container); color: var(--on-waiting-container); }
  .ban.info { background: var(--secondary-container); color: var(--on-secondary-container); }
  .ban.ro { background: var(--surface-high); color: var(--on-surface-variant); }
  .ban.err { background: var(--closed-bg); color: var(--error); }
  .ban .tbtn { color: inherit; border-color: currentColor; }
  .body { flex: 1; min-height: 0; display: flex; }
  .ed { position: relative; flex: 1 1 0; min-width: 0; overflow: hidden; font: var(--ed-font) / var(--ed-lh) var(--mono); font-variant-ligatures: none; }
  .split .ed { border-right: var(--hair); }
  .hidden { display: none; }
  .probe { position: absolute; visibility: hidden; white-space: pre; pointer-events: none; }
  .layer { position: absolute; inset: 0; overflow: hidden; pointer-events: none; }
  .ly, .lxy, .nums { position: absolute; left: 0; top: 0; width: 100%; will-change: transform; }
  .band { position: absolute; right: 0; background: var(--cur-line); }
  .guide { position: absolute; height: var(--ed-lh); background: repeating-linear-gradient(to right, var(--guide) 0 1px, transparent 1px var(--step)); }
  .hit { position: absolute; height: var(--ed-lh); background: var(--hit); border-radius: 2px; }
  /* The current match: a stronger tint and a ring, not colour alone. */
  .hit.on { background: var(--hit-on); box-shadow: 0 0 0 1px var(--waiting); }
  textarea { position: absolute; inset: 0; width: 100%; height: 100%; margin: 0; padding: 4px 24px 4px 0; border: 0; border-radius: 0; resize: none; background: transparent; color: var(--on-surface); caret-color: var(--on-surface); font: inherit; font-variant-ligatures: none; tab-size: 4; -moz-tab-size: 4; white-space: pre; overflow: auto; outline: none; }
  /* Rows break at the column limit, spaces included, so the gutter can count them (editorTools `wrapRows`). */
  textarea.wrap { white-space: break-spaces; line-break: anywhere; word-break: break-all; overflow-wrap: anywhere; overflow-x: hidden; }
  textarea::selection { background: var(--sel); }
  /* Colours: the layer draws the text; the textarea keeps the caret, the selection's tint and every input. */
  .colour textarea, .colour textarea::selection { color: transparent; }
  .code { position: absolute; left: 0; top: 0; overflow: hidden; }
  .code.off { display: none; }
  .lc { position: absolute; left: 0; top: 0; width: 100%; will-change: transform; }
  /* The textarea's own box metrics, so a soft-wrapped line breaks where the textarea breaks it. */
  .cl { position: absolute; left: var(--pl); min-height: var(--ed-lh); white-space: pre; tab-size: 4; -moz-tab-size: 4; color: var(--on-surface); }
  .wrap .cl { width: var(--lw); white-space: break-spaces; line-break: anywhere; word-break: break-all; overflow-wrap: anywhere; }
  /* github-dark-default's classes (highlight.ts) on design tokens; all ≥ 6.1:1 on --surface-lowest. */
  .cl :global(.kw) { color: var(--error); }
  .cl :global(.str) { color: var(--primary); }
  .cl :global(.num) { color: color-mix(in srgb, var(--primary) 70%, var(--primary-container)); }
  .cl :global(.fn) { color: var(--merged); }
  .cl :global(.cm) { color: var(--outline); }
  .cl :global(.ty) { color: var(--waiting); }
  .cl :global(.tag) { color: var(--done); }
  textarea:focus-visible { outline: none; box-shadow: none; }
  .gutter { position: absolute; left: 0; top: 0; overflow: hidden; background: var(--surface-lowest); z-index: 1; }
  /* Focus shows as the gutter's edge in the accent colour (the textarea has no ring of its own). */
  .ed:focus-within .gutter { box-shadow: inset -1px 0 var(--primary); }
  .n { position: absolute; left: 0; right: 0; padding-right: 16px; text-align: right; color: var(--ln-fg); user-select: none; }
  .n.on { color: var(--ln-fg-on); }
  .n.add::before, .n.mod::before, .n.del::before { content: ""; position: absolute; left: 6px; top: 0; bottom: 0; width: 3px; }
  .n.add::before { background: var(--add-fg); }
  .n.mod::before { background: var(--waiting); }
  .n.del::before { bottom: auto; height: 6px; background: var(--del-fg); }
  .find { position: absolute; top: 0; right: 22px; display: flex; align-items: center; gap: 2px; max-width: calc(100% - 8px); height: 34px; padding: 0 4px; background: var(--surface-high); border: var(--hair); border-top: 0; border-radius: 0 0 var(--r-xs) var(--r-xs); box-shadow: var(--pop-shadow); font: 12px var(--font); z-index: 2; }
  .fi { display: flex; align-items: center; flex: 0 1 230px; min-width: 0; height: 24px; padding: 0 2px 0 6px; border: 1px solid var(--primary); border-radius: 3px; background: var(--surface-lowest); }
  .fi.none { border-color: var(--error); }
  .fi input { flex: 1; min-width: 0; height: 100%; padding: 0; border: 0; border-radius: 0; background: transparent; outline: none; font: 12.5px var(--mono); color: var(--on-surface); }
  .fi input:focus-visible { outline: none; }
  .opt { width: 20px; height: 18px; padding: 0; display: grid; place-items: center; font: 600 10.5px/1 var(--mono); color: var(--on-surface-variant); background: transparent; border-radius: 3px; flex: none; }
  .opt.word { text-decoration: underline; }
  .opt[aria-pressed="true"] { background: var(--primary-container); color: var(--on-primary-container); }
  .cnt { min-width: 62px; padding: 0 6px; font: 11.5px var(--mono); color: var(--on-surface-variant); white-space: nowrap; }
  .up :global(svg) { rotate: -90deg; }
  .down :global(svg) { rotate: 90deg; }
  .qo { position: absolute; left: 50%; top: 4px; transform: translateX(-50%); width: min(560px, calc(100% - 24px)); padding: 6px; background: var(--surface-high); border: var(--hair); border-radius: var(--r-sm); box-shadow: var(--pop-shadow); z-index: 4; font: 12px/16px var(--font); }
  .qo .in { display: flex; align-items: center; height: 26px; padding: 0 8px; border: 1px solid var(--primary); border-radius: var(--r-xs); background: var(--surface-lowest); }
  .qo input { flex: 1; min-width: 0; height: 100%; padding: 0; border: 0; border-radius: 0; background: transparent; outline: none; font: 12.5px var(--font); color: var(--on-surface); }
  .qo input:focus-visible { outline: none; }
  .qo .hint { padding: 6px 4px 2px; font-size: 11.5px; color: var(--on-surface-variant); }
  .qo .hint.bad { color: var(--error); }
  .preview { flex: 1 1 0; min-width: 0; overflow-y: auto; overflow-x: hidden; background: var(--surface); }
  .sbar { display: flex; align-items: center; height: var(--status); padding: 0 4px 0 8px; border-top: var(--hair); background: var(--surface-low); font: 11.5px/1 var(--mono); color: var(--on-surface-variant); white-space: nowrap; overflow: hidden; flex: none; }
  .sbar > * { display: inline-flex; align-items: center; gap: 5px; height: 20px; padding: 0 7px; border-radius: 3px; flex: none; }
  .sbar > .grow { flex: 1; padding: 0; }
  .sb { background: transparent; color: inherit; font: inherit; }
  .sb:hover { color: var(--on-surface); }
  .uns, .warn { color: var(--waiting); font-weight: 600; }
  .sbar > .plain { display: block; flex: 0 1 auto; min-width: 0; overflow: hidden; text-overflow: ellipsis; line-height: 20px; }
  /* The centre narrows (a wide review panel, a 900 px window): hints go first, then the secondary fields. */
  @container editor (max-width: 999px) {
    .fbtn kbd, .keyhint { display: none; }
  }
  @container editor (max-width: 699px) {
    .sbar .fold { display: none; }
  }
  @container editor (max-width: 479px) {
    .sbar .lang { display: none; }
  }
  /* Touch: 40 px targets, and Save always in the bar (there is no Ctrl+S), enabled once there is something to save. */
  @media (max-width: 760px), (pointer: coarse) {
    .bar { height: 48px; gap: 6px; padding-right: 6px; }
    .ib { width: 40px; height: 40px; }
    .tbtn, .fbtn { height: 40px; padding: 0 14px; font-size: 13px; border-radius: var(--r-full); }
    .save.clean { display: inline-flex; }
    .fbtn kbd, .keyhint, .sbar .fold { display: none; }
    .seg button { height: 32px; padding: 0 10px; font-size: 12px; }
    .ban .tbtn { height: 36px; }
    .find { left: 4px; right: 4px; height: 48px; }
    .fi { flex: 1; height: 36px; }
    .opt { width: 32px; height: 32px; }
    .sbar { height: 28px; }
    .sbar > * { height: 26px; }
  }
</style>
