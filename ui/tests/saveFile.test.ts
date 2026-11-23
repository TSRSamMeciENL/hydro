// Download in the Android app (phase 15, S1): the WebView drops `blob:` links, so the bytes go to the app's
// `hydroFiles` bridge, which writes them into the phone's Downloads folder and answers with the name it used.
import { test } from "node:test";
import assert from "node:assert/strict";
import { CHUNK, filesBridge, saveBlob, saveToDevice, type FilesBridge } from "../src/lib/saveFile.ts";

type Sent = { op: string; id: string; name?: string; mime?: string; data?: string };

/** The object WebViewCompat.addWebMessageListener injects: string messages out, `message` events back. */
function fakeBridge(answer: (m: Sent) => object | null = (m) => (m.op === "end" ? { ok: true, name: "notes (1).txt", folder: "Downloads" } : { ok: true })) {
  const sent: Sent[] = [];
  const listeners: ((e: { data: unknown }) => void)[] = [];
  const bridge: FilesBridge = {
    postMessage(message: string) {
      const m = JSON.parse(message) as Sent;
      sent.push(m);
      const reply = answer(m);
      if (reply) setTimeout(() => listeners.forEach((l) => l({ data: JSON.stringify({ id: m.id, ...reply }) })));
    },
    addEventListener(_type: "message", listener: (e: { data: unknown }) => void) {
      listeners.push(listener);
    },
  };
  return { bridge, sent };
}

const bytes = (n: number) => Uint8Array.from({ length: n }, (_, i) => (i * 31 + 7) % 256);
const decoded = (sent: Sent[]) => Buffer.concat(sent.filter((m) => m.op === "chunk").map((m) => Buffer.from(m.data!, "base64")));

test("the bridge is the injected hydroFiles object, only when it can post and listen", () => {
  const { bridge } = fakeBridge();
  assert.equal(filesBridge({ hydroFiles: bridge }), bridge);
  assert.equal(filesBridge({}), null);
  assert.equal(filesBridge({ hydroFiles: {} }), null);
  assert.equal(filesBridge({ hydroFiles: { postMessage() {} } }), null);
});

test("a file is sent as begin, base64 chunks in order and end under one id, and resolves with the saved name", async () => {
  const { bridge, sent } = fakeBridge();
  const data = bytes(10);
  const saved = await saveToDevice(bridge, new Blob([data]), "notes.txt", "text/plain", 4);
  assert.deepEqual(saved, { name: "notes (1).txt", folder: "Downloads" });
  assert.deepEqual(sent.map((m) => m.op), ["begin", "chunk", "chunk", "chunk", "end"]);
  assert.equal(new Set(sent.map((m) => m.id)).size, 1);
  assert.equal(sent[0].name, "notes.txt");
  assert.equal(sent[0].mime, "text/plain");
  assert.deepEqual(sent.filter((m) => m.op === "chunk").map((m) => Buffer.from(m.data!, "base64").length), [4, 4, 2]);
  assert.deepEqual(new Uint8Array(decoded(sent)), data);
});

test("chunks are 512 KiB of raw bytes by default and every byte value survives the round trip", async () => {
  const { bridge, sent } = fakeBridge();
  const data = bytes(CHUNK * 2 + 300);
  await saveToDevice(bridge, new Blob([data]), "big.bin");
  assert.equal(CHUNK, 512 * 1024);
  assert.deepEqual(sent.filter((m) => m.op === "chunk").map((m) => Buffer.from(m.data!, "base64").length), [CHUNK, CHUNK, 300]);
  assert.deepEqual(new Uint8Array(decoded(sent)), data);
  assert.equal(sent[0].mime, "application/octet-stream");
});

test("an empty file is begin then end", async () => {
  const { bridge, sent } = fakeBridge();
  await saveToDevice(bridge, new Blob([]), "empty.txt");
  assert.deepEqual(sent.map((m) => m.op), ["begin", "end"]);
});

test("each message waits for the previous answer, so the phone is never flooded", async () => {
  const held: (() => void)[] = [];
  const sent: Sent[] = [];
  const listeners: ((e: { data: unknown }) => void)[] = [];
  const bridge: FilesBridge = {
    postMessage(message: string) {
      const m = JSON.parse(message) as Sent;
      sent.push(m);
      held.push(() => listeners.forEach((l) => l({ data: JSON.stringify({ id: m.id, ok: true, name: "a.bin", folder: "Downloads" }) })));
    },
    addEventListener: (_t: "message", l: (e: { data: unknown }) => void) => void listeners.push(l),
  };
  const saving = saveToDevice(bridge, new Blob([bytes(8)]), "a.bin", undefined, 4);
  for (let i = 1; i <= 4; i++) {
    await new Promise((r) => setTimeout(r));
    assert.equal(sent.length, i);
    held.shift()!();
  }
  assert.equal((await saving).name, "a.bin");
});

test("an error answer rejects with its message and aborts the transfer", async () => {
  const { bridge, sent } = fakeBridge((m) => (m.op === "chunk" ? { ok: false, error: "no space left on the phone" } : m.op === "abort" ? null : { ok: true }));
  await assert.rejects(saveToDevice(bridge, new Blob([bytes(10)]), "x.bin", undefined, 4), { message: "no space left on the phone" });
  assert.deepEqual(sent.map((m) => m.op), ["begin", "chunk", "abort"]);
});

test("a failed begin rejects without sending any bytes", async () => {
  const { bridge, sent } = fakeBridge((m) => (m.op === "begin" ? { ok: false, error: "could not create the file" } : { ok: true }));
  await assert.rejects(saveToDevice(bridge, new Blob([bytes(3)]), "x.bin"), { message: "could not create the file" });
  assert.deepEqual(sent.map((m) => m.op), ["begin"]);
});

test("two downloads at once each get their own answers", async () => {
  const { bridge, sent } = fakeBridge((m) => (m.op === "end" ? { ok: true, name: `${m.id}.bin`, folder: "Downloads" } : { ok: true }));
  const [a, b] = await Promise.all([saveToDevice(bridge, new Blob([bytes(9)]), "a.bin", undefined, 2), saveToDevice(bridge, new Blob([bytes(5)]), "b.bin", undefined, 2)]);
  const ids = [...new Set(sent.map((m) => m.id))];
  assert.equal(ids.length, 2);
  assert.deepEqual([a.name, b.name], [`${ids[0]}.bin`, `${ids[1]}.bin`]);
});

test("saveBlob in the app saves through the bridge and says where", async () => {
  const { bridge } = fakeBridge();
  let clicked = false;
  const scope = { hydroFiles: bridge, document: { createElement: () => ({ click: () => (clicked = true) }) } };
  assert.equal(await saveBlob(new Blob([bytes(3)]), "notes.txt", "text/plain", scope), "Saved to Downloads: notes (1).txt");
  assert.equal(clicked, false);
});

test("saveBlob without the bridge (desktop, browser) clicks a blob: link with the file name, as before", async () => {
  const links: { href: string; download: string; clicked: boolean }[] = [];
  const scope = {
    document: {
      createElement(tag: string) {
        assert.equal(tag, "a");
        const link = { href: "", download: "", clicked: false, click: () => (link.clicked = true) };
        links.push(link);
        return link;
      },
    },
  };
  assert.equal(await saveBlob(new Blob([bytes(3)]), "notes.txt", "text/plain", scope), null);
  assert.equal(links.length, 1);
  assert.ok(links[0].href.startsWith("blob:"));
  assert.equal(links[0].download, "notes.txt");
  assert.ok(links[0].clicked);
});
