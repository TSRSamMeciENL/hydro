<script lang="ts">
  import { onMount } from "svelte";
  import { Terminal } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import "@xterm/xterm/css/xterm.css";
  import { consoleSocketUrl, credentials, remote } from "./api";
  import { applyEdit, keyToSequence, SENTINEL } from "./directInput";
  import { clipboardKey, copySelection } from "./terminalClipboard";
  import { fits, inUse, sizeToSend, usable, type Grid } from "./terminalSize";

  // `boundkey`: whether the app runs an action on this key. It is taken out of xterm's hands so the app's dispatcher
  // performs it; a key nobody bound (a plain Ctrl+letter above all) still reaches the shell.
  let { token, consoleId, boundkey = () => false }: { token: string; consoleId: string; boundkey?: (e: KeyboardEvent) => boolean } = $props();

  let host: HTMLDivElement;
  let term: Terminal;
  let ws: WebSocket | null = null;
  const touch = matchMedia("(pointer: coarse)").matches;

  /** Invisible field that receives the phone keyboard (see directInput.ts). */
  let field: HTMLTextAreaElement | undefined = $state();
  let last = SENTINEL;
  let composing = false;

  /** The redraw the status line's button runs; `onMount` owns the terminal and sets it. */
  let redrawNow: (() => void) | undefined;

  /**
   * Shows the console again: measures the host, rebuilds the renderer's glyph atlas and makes the console's program
   * redraw its screen. For the terminal that comes up blank or blurry, usually right after switching console (the relayed
   * scrollback carries no cursor drawing of a TUI, and the glyph atlas may have been built before the cell size settled).
   */
  export function redraw() {
    redrawNow?.();
  }

  /** Sends raw input, used by the key bar. */
  export function sendKey(data: string) {
    type(data);
    // The line changed outside the field: start over so a later correction does not delete the wrong text.
    if (field && !composing) {
      field.value = SENTINEL;
      last = SENTINEL;
    }
    // On phones the keyboard field keeps focus; focusing xterm would close the keyboard.
    if (!touch) term?.focus();
  }

  /** Puts the cursor in xterm; phones open the keyboard only from the key bar's keyboard button. */
  export function focus() {
    if (!touch) term?.focus();
  }

  /** Shows or hides the phone keyboard. */
  export function toggleKeyboard() {
    if (!field) return;
    if (document.activeElement === field) field.blur();
    else openKeyboard();
  }

  function openKeyboard() {
    if (!field) return;
    field.focus({ preventScroll: true });
    caretToEnd();
  }

  function caretToEnd() {
    if (field && !composing) field.setSelectionRange(field.value.length, field.value.length);
  }

  function onFieldInput() {
    if (!field) return;
    const step = applyEdit(last, field.value, composing);
    if (step.send) type(step.send);
    if (field.value !== step.value) field.value = step.value;
    last = step.value;
    caretToEnd();
  }

  function onFieldKey(e: KeyboardEvent) {
    const seq = keyToSequence(e);
    if (seq === null || !field) return;
    e.preventDefault();
    type(seq);
    if (e.key === "Enter") {
      field.value = SENTINEL;
      last = SENTINEL;
    }
  }

  /** Input from the phone: like xterm's own typing, it brings the cursor's line back into view. */
  function type(data: string) {
    send({ type: "input", data });
    term?.scrollToBottom();
  }

  /** Attaches the images among pasted files; the code loads only when a file is pasted. */
  function attach(files: File[]) {
    import("./consoleClipboard")
      .then((c) => c.attachPasted(files, token, consoleId, remote(token), credentials(token), sendKey))
      .catch((err) => note(`no se pudo adjuntar la imagen: ${(err as Error).message}`));
  }

  /** Uploads files dropped on the console and types the copies' paths (drop-files S1); loads only on a drop. */
  function attachDrop(files: File[]) {
    import("./consoleClipboard")
      .then((c) => c.attachDropped(files, token, consoleId, remote(token), credentials(token), sendKey))
      .catch((err) => note(`no se pudo adjuntar el archivo: ${(err as Error).message}`));
  }

  /** A grey line of Hydro's own in the terminal; the shell never sees it. */
  function note(text: string) {
    term?.write(`\r\n\x1b[90m[${text}]\x1b[0m\r\n`);
  }

  function send(msg: unknown) {
    if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
  }

  /** The terminal's cursor follows the accent chosen in Ajustes (odd/tasks/accent-color.md S6), read from the resolved
   * --primary token; a newly picked color fires `hydro:accent` on the window. */
  function accentColor(): string {
    return getComputedStyle(document.documentElement).getPropertyValue("--primary").trim() || "#ffffff";
  }

  onMount(() => {
    const narrow = matchMedia("(max-width: 760px)").matches;
    term = new Terminal({
      cursorBlink: true,
      fontSize: narrow ? 12 : 13,
      fontFamily: "'Cascadia Mono', 'JetBrains Mono', Menlo, Consolas, monospace",
      scrollback: 10000,
      theme: { background: "#0b0e12", foreground: "#d6dae1", cursor: accentColor(), selectionBackground: "#2c3450" },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host);
    // xterm labels its own field in English; the page's text is Spanish (sidebar-redesign S9).
    term.textarea?.setAttribute("aria-label", "Entrada de la terminal");
    const copy = () => copySelection(term.getSelection(), document, navigator.clipboard);
    term.attachCustomKeyEventHandler((e) => {
      if (e.type === "keydown" && boundkey(e)) return false;
      const action = clipboardKey(e, term.hasSelection());
      if (action === "copy") {
        e.preventDefault();
        copy();
        term.clearSelection();
      }
      // A paste key is left to the browser, whose paste event xterm (text) or `onPaste` (images) then handles.
      return action === null;
    });
    // A pasted screenshot goes to the console's machine and its path is typed, like the phone's attach button (S1b).
    // Text wins (`pasted`): a paste with text stays xterm's; one with only files is ours, decided now, before xterm.
    const onPaste = (e: ClipboardEvent) => {
      const data = e.clipboardData;
      if (!data || data.getData("text/plain") || !data.files.length) return;
      e.preventDefault();
      e.stopImmediatePropagation();
      void attach(Array.from(data.files));
    };
    host.addEventListener("paste", onPaste, true);
    // A file dragged onto the console in a browser (drop-files S1, S2): the browser would open it in place of Hydro and
    // never tells the page its path, so it is uploaded and the copy's path typed. The desktop app never gets here: its
    // shell takes file drops natively and types the real paths (App.svelte `__hydroDrop`). Dragged text stays xterm's.
    const onDragOver = (e: DragEvent) => {
      if (!e.dataTransfer?.types.includes("Files")) return;
      e.preventDefault();
      e.dataTransfer.dropEffect = "copy";
    };
    const onDrop = (e: DragEvent) => {
      const files = e.dataTransfer?.types.includes("Files") ? Array.from(e.dataTransfer.files) : [];
      if (!files.length) return;
      e.preventDefault();
      e.stopPropagation();
      term.focus();
      void attachDrop(files);
    };
    host.addEventListener("dragover", onDragOver);
    host.addEventListener("drop", onDrop);
    // Selecting with the mouse copies, as in Windows Terminal; xterm settles the selection on the same mouseup, so the
    // copy runs right after it. Phones copy from the long press sheet instead.
    const onMouseUp = () => setTimeout(copy);
    if (!touch) host.addEventListener("mouseup", onMouseUp);

    let disposed = false;
    /** The last size sent to the daemon, so the same grid is not sent twice (see `sizeToSend`). */
    let sent: Grid | undefined;
    let exited = false;
    /** While the scrollback is replayed, replies xterm generates to old queries must not reach the shell. */
    let replaying = false;
    let retry: ReturnType<typeof setTimeout> | undefined;
    /** When the page was last shown (performance clock); a page loaded visible counts from its load. */
    let shownAt = document.hidden ? -Infinity : 0;
    /** Fits the terminal unless it is hidden or collapsed (a minimized window, a hidden layer): then it keeps its size. */
    const measure = () => usable(fit.proposeDimensions()) && (fit.fit(), true);

    /** Whether this device is the one in use, which is what makes the daemon apply a size at all. */
    const useFlag = () => inUse(!document.hidden, navigator.userActivation?.isActive, performance.now() - shownAt);

    /** Tells the daemon the grid the terminal shows, unless this fit has nothing new to say (`force`: attaching). */
    const resize = (force = false) => {
      if (!measure()) return;
      const size = sizeToSend({ cols: term.cols, rows: term.rows }, sent, force);
      if (!size) return;
      sent = size;
      // The console takes this size only while the user is on this device; other devices' sizes are just kept.
      send({ type: "resize", cols: size.cols, rows: size.rows, in_use: useFlag() });
      // The keyboard opening shrinks the console: the line being typed stays on screen.
      if (field && document.activeElement === field) term.scrollToBottom();
    };

    /**
     * Fits the terminal once the frame that changed it has run. The mount, the socket opening, the renderer loading and
     * the system font finishing all ask for a fit, several of them before any layout has happened: measured in the same
     * task, each measured an unsettled host and fitted its own grid, and the daemon got every one of them (S3). Their
     * asks for one frame are one fit, made after the layout, and the strongest ask keeps its force.
     */
    const scheduled = fits(
      (run) => requestAnimationFrame(run),
      (id) => cancelAnimationFrame(id),
      (want) => resize(want === "force"),
    );

    /**
     * The status line's Redraw button and the replay ending: measure again, rebuild the glyph atlas, make the program
     * repaint (`redraw` in terminalRedraw.ts, loaded on first use so it stays out of the first-load bundle).
     */
    redrawNow = () => {
      resize(true);
      import("./terminalRedraw").then((r) => {
        // The nudge's last frame is the grid the console ends on, so the next fit compares against it.
        if (!disposed) sent = r.redraw(term, usable, send, useFlag()) ?? sent;
      }, () => {});
    };

    if (!narrow && !touch) {
      // Loaded on demand: phones never download the WebGL renderer.
      import("@xterm/addon-webgl")
        .then(({ WebglAddon }) => {
          // A quick switch away disposes the terminal before the renderer arrives: never load it into a disposed one.
          if (disposed) return;
          const webgl = new WebglAddon();
          webgl.onContextLoss(() => {
            // The DOM renderer takes over with its own cell size.
            webgl.dispose();
            scheduled.ask("fit");
          });
          term.loadAddon(webgl);
          // The atlas this addon built on load used the cell it could measure then; rebuilding it at the settled cell is
          // what takes the terminal from blurry to sharp. The renderer also measures its own cell when it draws, which is
          // not the one the fits before it measured.
          term.clearTextureAtlas();
          scheduled.ask("fit");
        })
        .catch(() => {
          // Falls back to the DOM renderer, whose cell only the next frame measures.
          scheduled.ask("fit");
        });
    }
    // System fonts load after the first layout, and a cell measured before that is the wrong width.
    document.fonts?.ready.then(() => scheduled.ask("fit")).catch(() => {});

    const connect = () => {
      const socket = new WebSocket(consoleSocketUrl(token, consoleId));
      socket.binaryType = "arraybuffer";
      socket.onopen = () => {
        // The daemon replays its scrollback on every attach.
        term.reset();
        replaying = true;
        // Attaching asserts this device's size, even when it is the one already in use. It is measured in the next
        // frame so the daemon gets the settled grid before its replay, never a pre-layout one.
        scheduled.ask("force");
      };
      socket.onmessage = (ev) => {
        if (typeof ev.data === "string") {
          const msg = JSON.parse(ev.data);
          if (msg.type === "replayed") {
            // Cleared once xterm has processed everything written so far.
            term.write("", () => {
              replaying = false;
              // Attaching replays the scrollback without the cursor moves a TUI draws with, and the atlas may still be the
              // first one: show the screen again now rather than when the agent next writes something.
              redrawNow?.();
            });
          } else if (msg.type === "exit") {
            exited = true;
            note(`proceso finalizado${msg.code == null ? "" : " con código " + msg.code}`);
          }
        } else {
          term.write(new Uint8Array(ev.data));
        }
      };
      socket.onclose = () => {
        if (!disposed && !exited) retry = setTimeout(connect, 1000);
      };
      ws = socket;
    };

    // Phone keyboards compose words in xterm's textarea and resend them after edits (duplicated text), so on touch
    // devices typing goes through the input bar and the textarea never raises the keyboard.
    let unbindTouch = () => {};
    let stopKeyboard = () => {};
    if (touch && term.textarea) {
      term.textarea.setAttribute("inputmode", "none");
      // xterm focuses its own textarea on clicks, including the taps bindTouch turns into clicks for the TUI; on
      // phones a tap must reach the TUI and never raise the keyboard, which only the key bar's button opens.
      term.textarea.focus = () => {};
      // Loaded on touch devices only, like the keyboard watcher.
      import("./touch").then((t) => {
        if (!disposed) unbindTouch = t.bindTouch(host, term, () => {
          // A long press opens the console's text to copy (S2b).
          import("./consoleClipboard").then((c) => c.openCopySheet(term)).catch(() => note("no se pudo abrir el texto para copiar"));
        });
      });
      // Android hiding the keyboard (back, its hide key) leaves the field focused: blur it so the button still opens it.
      import("./keyboard").then((k) => {
        if (!disposed) stopKeyboard = k.watchKeyboard(window, () => document.activeElement === field, () => field?.blur());
      });
    }

    const input = term.onData((data) => {
      if (!replaying) send({ type: "input", data });
    });
    const observer = new ResizeObserver(() => scheduled.ask("fit"));
    observer.observe(host);
    // Opening the app or bringing its window back is using this device.
    const onShown = () => {
      if (document.hidden) return;
      shownAt = performance.now();
      // Coming back is using this device: it takes the console's size back, even if it never changed here.
      scheduled.ask("force");
    };
    document.addEventListener("visibilitychange", onShown);
    // Already-open terminals repaint their cursor when the accent changes in Ajustes.
    const onAccent = () => (term.options.theme = { ...term.options.theme, cursor: accentColor() });
    window.addEventListener("hydro:accent", onAccent);
    scheduled.ask("fit");
    connect();
    if (!narrow) term.focus();

    return () => {
      disposed = true;
      redrawNow = undefined;
      scheduled.cancel();
      unbindTouch();
      stopKeyboard();
      clearTimeout(retry);
      observer.disconnect();
      host.removeEventListener("paste", onPaste, true);
      host.removeEventListener("dragover", onDragOver);
      host.removeEventListener("drop", onDrop);
      host.removeEventListener("mouseup", onMouseUp);
      document.removeEventListener("visibilitychange", onShown);
      window.removeEventListener("hydro:accent", onAccent);
      input.dispose();
      ws?.close();
      term.dispose();
    };
  });
</script>

<div class="term" bind:this={host}></div>
{#if touch}
  <textarea
    class="direct"
    bind:this={field}
    value={SENTINEL}
    oninput={onFieldInput}
    onkeydown={onFieldKey}
    oncompositionstart={() => (composing = true)}
    oncompositionend={() => {
      composing = false;
      onFieldInput();
    }}
    autocomplete="off"
    autocapitalize="off"
    spellcheck="false"
    enterkeyhint="enter"
    aria-label="Entrada de la terminal"
  ></textarea>
{/if}

<style>
  .direct {
    position: absolute;
    left: 0;
    bottom: 0;
    width: 100%;
    height: 24px;
    opacity: 0;
    /* 16px stops iOS from zooming in on focus. */
    font-size: 16px;
    border: 0;
    padding: 0;
    resize: none;
    pointer-events: none;
    caret-color: transparent;
  }
  .term {
    position: absolute;
    inset: 0;
    padding: 4px 0 0 6px;
  }
</style>
