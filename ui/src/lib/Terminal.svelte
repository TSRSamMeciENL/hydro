<script lang="ts">
  import { onMount } from "svelte";
  import { Terminal } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import "@xterm/xterm/css/xterm.css";
  import { consoleSocketUrl } from "./api";
  import { applyEdit, keyToSequence, SENTINEL } from "./directInput";
  import { inUse, nudge, sizeToSend, usable, type Grid } from "./terminalSize";
  import type { WebglAddon } from "@xterm/addon-webgl";

  let { token, consoleId }: { token: string; consoleId: string } = $props();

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

  function send(msg: unknown) {
    if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
  }

  onMount(() => {
    const narrow = matchMedia("(max-width: 760px)").matches;
    term = new Terminal({
      cursorBlink: true,
      fontSize: narrow ? 12 : 13,
      fontFamily: "'Cascadia Mono', 'JetBrains Mono', Menlo, Consolas, monospace",
      scrollback: 10000,
      theme: { background: "#0b0e12", foreground: "#d6dae1", cursor: "#9ecaff", selectionBackground: "#2c3450" },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host);

    let disposed = false;
    /** The last size sent to the daemon, so the same grid is not sent twice (see `sizeToSend`). */
    let sent: Grid | undefined;
    /** The WebGL renderer while it is loaded (desktop only); its glyph atlas is what a blurry terminal has wrong. */
    let renderer: WebglAddon | undefined;
    let exited = false;
    /** While the scrollback is replayed, replies xterm generates to old queries must not reach the shell. */
    let replaying = false;
    let retry: ReturnType<typeof setTimeout> | undefined;
    /** When the page was last shown (performance clock); a page loaded visible counts from its load. */
    let shownAt = document.hidden ? -Infinity : 0;
    /** Fits the terminal unless it is hidden or collapsed (a minimized window, a hidden layer): then it keeps its size. */
    const fits = () => usable(fit.proposeDimensions()) && (fit.fit(), true);

    /** Whether this device is the one in use, which is what makes the daemon apply a size at all. */
    const useFlag = () => inUse(!document.hidden, navigator.userActivation?.isActive, performance.now() - shownAt);

    /** Tells the daemon the grid the terminal shows, unless this fit has nothing new to say (`force`: attaching). */
    const resize = (force = false) => {
      if (!fits()) return;
      const size = sizeToSend({ cols: term.cols, rows: term.rows }, sent, force);
      if (!size) return;
      sent = size;
      // The console takes this size only while the user is on this device; other devices' sizes are just kept.
      send({ type: "resize", cols: size.cols, rows: size.rows, in_use: useFlag() });
      // The keyboard opening shrinks the console: the line being typed stays on screen.
      if (field && document.activeElement === field) term.scrollToBottom();
    };

    /**
     * Measures the host again and tells the daemon the grid it then shows. The fit below runs with whatever cell size the
     * terminal has at that moment, which is not the host's: xterm measures its cell when its renderer (WebGL, loaded on
     * demand) and the system font are ready. Neither changes the host's size, so no resize observer fires; a terminal
     * mounted in an already laid out host would keep a grid that does not fill it, with the shell wrapping early, until
     * something else resized the window (phase 17, S6). They ask for this fit instead.
     */
    const refit = () => resize();

    /**
     * Redraws what is already in the buffer: the WebGL renderer's glyph atlas is built at whatever cell it had when it
     * loaded, and glyphs stay blurry (and stale spans of rows stay blank) until it is rebuilt at the cell the font and the
     * fit settle on.
     */
    const repaint = () => {
      if (disposed || term.rows < 1) return;
      renderer?.clearTextureAtlas();
      term.refresh(0, term.rows - 1);
    };

    /**
     * Makes the console's program redraw its screen by changing the grid and giving it back (`nudge` in terminalSize.ts):
     * a TUI repaints every row on a resize, which is the only way a just-attached terminal gets back the drawing the
     * replay dropped.
     */
    const redrawProgram = () => {
      const frames = nudge({ cols: term.cols, rows: term.rows });
      if (!frames.length) return;
      const in_use = useFlag();
      for (const f of frames) send({ type: "resize", cols: f.cols, rows: f.rows, in_use });
      // The console ends on the grid the terminal shows, so the next fit compares against that one.
      sent = frames[frames.length - 1];
    };

    /** The status line's Redraw button: measure again, rebuild the atlas, make the program repaint. */
    redrawNow = () => {
      resize(true);
      repaint();
      redrawProgram();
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
            if (renderer === webgl) renderer = undefined;
            refit();
          });
          term.loadAddon(webgl);
          renderer = webgl;
          // The atlas this addon built on load used the cell it could measure then; rebuilding it at the settled cell is
          // what takes the terminal from blurry to sharp.
          repaint();
          refit();
        })
        .catch(() => {
          // Falls back to the DOM renderer.
        });
    }
    // System fonts load after the first layout, and a cell measured before that is the wrong width.
    document.fonts?.ready.then(() => refit()).catch(() => {});

    const connect = () => {
      const socket = new WebSocket(consoleSocketUrl(token, consoleId));
      socket.binaryType = "arraybuffer";
      socket.onopen = () => {
        // The daemon replays its scrollback on every attach.
        term.reset();
        replaying = true;
        // Attaching asserts this device's size, even when it is the one already in use.
        resize(true);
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
              repaint();
              resize(true);
              redrawProgram();
            });
          } else if (msg.type === "exit") {
            exited = true;
            term.write(`\r\n\x1b[90m[process exited${msg.code == null ? "" : " with code " + msg.code}]\x1b[0m\r\n`);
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
        if (!disposed) unbindTouch = t.bindTouch(host, term);
      });
      // Android hiding the keyboard (back, its hide key) leaves the field focused: blur it so the button still opens it.
      import("./keyboard").then((k) => {
        if (!disposed) stopKeyboard = k.watchKeyboard(window, () => document.activeElement === field, () => field?.blur());
      });
    }

    const input = term.onData((data) => {
      if (!replaying) send({ type: "input", data });
    });
    const observer = new ResizeObserver(() => resize());
    observer.observe(host);
    // Opening the app or bringing its window back is using this device.
    const onShown = () => {
      if (document.hidden) return;
      shownAt = performance.now();
      // Coming back is using this device: it takes the console's size back, even if it never changed here.
      resize(true);
    };
    document.addEventListener("visibilitychange", onShown);
    fits();
    connect();
    if (!narrow) term.focus();

    return () => {
      disposed = true;
      redrawNow = undefined;
      renderer = undefined;
      unbindTouch();
      stopKeyboard();
      clearTimeout(retry);
      observer.disconnect();
      document.removeEventListener("visibilitychange", onShown);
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
    aria-label="Terminal input"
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
