<script lang="ts">
  import { onMount } from "svelte";
  import { Terminal } from "@xterm/xterm";
  import { FitAddon } from "@xterm/addon-fit";
  import "@xterm/xterm/css/xterm.css";
  import { consoleSocketUrl } from "./api";
  import { bindTouch } from "./touch";

  let { token, consoleId }: { token: string; consoleId: string } = $props();

  let host: HTMLDivElement;
  let term: Terminal;
  let ws: WebSocket | null = null;
  const touch = matchMedia("(pointer: coarse)").matches;

  /** Sends raw input, used by the key bar and the phone input bar. */
  export function sendKey(data: string) {
    send({ type: "input", data });
    // On phones focus stays in the input bar; focusing xterm would close the keyboard.
    if (!touch) term?.focus();
  }

  function send(msg: unknown) {
    if (ws?.readyState === WebSocket.OPEN) ws.send(JSON.stringify(msg));
  }

  onMount(() => {
    const narrow = matchMedia("(max-width: 700px)").matches;
    term = new Terminal({
      cursorBlink: true,
      fontSize: narrow ? 12 : 13,
      fontFamily: "'Cascadia Mono', 'JetBrains Mono', Menlo, Consolas, monospace",
      scrollback: 10000,
      theme: { background: "#0f1115", foreground: "#d6dae1", cursor: "#7aa2f7", selectionBackground: "#2c3450" },
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host);
    // WebGL paints blank on high-DPI mobile viewports; phones use the DOM renderer.
    if (!narrow && !touch) {
      // Loaded on demand: phones never download the WebGL renderer.
      import("@xterm/addon-webgl")
        .then(({ WebglAddon }) => {
          const webgl = new WebglAddon();
          webgl.onContextLoss(() => webgl.dispose());
          term.loadAddon(webgl);
        })
        .catch(() => {
          // Falls back to the DOM renderer.
        });
    }

    let exited = false;
    let disposed = false;
    let retry: ReturnType<typeof setTimeout> | undefined;

    const resize = () => {
      fit.fit();
      send({ type: "resize", cols: term.cols, rows: term.rows });
    };

    const connect = () => {
      const socket = new WebSocket(consoleSocketUrl(token, consoleId));
      socket.binaryType = "arraybuffer";
      socket.onopen = () => {
        // The daemon replays its scrollback on every attach.
        term.reset();
        resize();
      };
      socket.onmessage = (ev) => {
        if (typeof ev.data === "string") {
          const msg = JSON.parse(ev.data);
          if (msg.type === "exit") {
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
    if (touch) {
      term.textarea?.setAttribute("inputmode", "none");
      unbindTouch = bindTouch(host);
    }

    const input = term.onData((data) => send({ type: "input", data }));
    const observer = new ResizeObserver(() => resize());
    observer.observe(host);
    fit.fit();
    connect();
    if (!narrow) term.focus();

    return () => {
      disposed = true;
      unbindTouch();
      clearTimeout(retry);
      observer.disconnect();
      input.dispose();
      ws?.close();
      term.dispose();
    };
  });
</script>

<div class="term" bind:this={host}></div>

<style>
  .term {
    position: absolute;
    inset: 0;
    padding: 4px 0 0 6px;
  }
</style>
