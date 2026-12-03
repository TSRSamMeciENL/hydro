// Download progress in the phone (odd/tasks/hydro-floating.md S11): the pure math of the card (percentage, "X de Y
// MB · N MB/s") and the streamed download that feeds it, with the saved bytes handed to the Android save path.
import { test } from "node:test";
import assert from "node:assert/strict";
import { register } from "node:module";
import type { Transfer } from "../src/lib/transfer.ts";
import type { FilesBridge } from "../src/lib/saveFile.ts";

// transfer.ts imports the API client (extensionless, the bundler's style); Node needs the extension, so a tiny resolve
// hook adds `.ts` to the module's own relative imports before the test loads it.
register(
  "data:text/javascript," +
    encodeURIComponent(`export async function resolve(s, c, n) {
      if (s.startsWith(".") && !/\\.[cm]?[jt]s$/.test(s)) {
        try { return await n(s + ".ts", c); } catch {}
      }
      return n(s, c);
    }`),
  import.meta.url,
);
const { amount, downloadPercent, downloadStream, downloadToDevice, failTransfer, finishTransfer, folderLabel, newTransfer, openSaved, progressLabel, rate, showDownloads, withProgress } =
  await import("../src/lib/transfer.ts");

const MiB = 1024 * 1024;

test("the percentage is whole, clamped to 0–100 and 0 while the total is unknown", () => {
  assert.equal(downloadPercent(0, 100), 0);
  assert.equal(downloadPercent(50, 100), 50);
  assert.equal(downloadPercent(64, 100), 64);
  assert.equal(downloadPercent(2, 3), 67, "rounded, never 66.6");
  assert.equal(downloadPercent(150, 100), 100, "never past 100");
  assert.equal(downloadPercent(-5, 100), 0);
  assert.equal(downloadPercent(10, 0), 0, "no Content-Length: no percentage");
  assert.equal(downloadPercent(10, null), 0);
});

test("amounts and speeds are MB with a Spanish decimal comma", () => {
  assert.equal(amount(0), "0,0 MB");
  assert.equal(amount(48.6 * MiB), "48,6 MB");
  assert.equal(amount(1.25 * MiB), "1,3 MB");
  assert.equal(amount(0.04 * MiB), "0,0 MB");
  assert.equal(rate(4.2 * MiB), "4,2 MB/s");
  assert.equal(rate(0), "0,0 MB/s");
});

test("the running line reads 'X de Y MB · N MB/s', without the speed until it is known", () => {
  assert.equal(progressLabel(31.1 * MiB, 48.6 * MiB, 4.2 * MiB), "31,1 de 48,6 MB · 4,2 MB/s");
  assert.equal(progressLabel(31.1 * MiB, 48.6 * MiB, null), "31,1 de 48,6 MB");
  assert.equal(progressLabel(31.1 * MiB, null, 4.2 * MiB), "31,1 MB · 4,2 MB/s", "no total: just what came");
});

test("the Android save path's folder reads Descargas in the Spanish UI", () => {
  assert.equal(folderLabel("Downloads"), "Descargas");
  assert.equal(folderLabel("Descargas"), "Descargas");
  assert.equal(folderLabel("Android/data/ec.perseo.hydro/files/Download"), "Android/data/ec.perseo.hydro/files/Download");
});

/** A response whose body answers the given chunks, in order, with these headers. */
function body(chunks: Uint8Array[], headers: Record<string, string> = {}) {
  let at = 0;
  return {
    ok: true,
    status: 200,
    statusText: "OK",
    headers: { get: (name: string) => headers[name.toLowerCase()] ?? null },
    body: {
      getReader: () => ({
        read: async () => (at < chunks.length ? { done: false, value: chunks[at++] } : { done: true, value: undefined }),
      }),
    },
  };
}

const bytes = (n: number, seed = 0) => Uint8Array.from({ length: n }, (_, i) => (i * 31 + seed) % 256);

/** A clock the test advances by hand; each call returns the next reading. */
function clock(readings: number[]) {
  let i = 0;
  return () => readings[Math.min(i++, readings.length - 1)];
}

test("the download is read as a stream: every chunk reports the bytes so far, the total and the speed", async () => {
  const seen: Transfer[] = [];
  const chunks = [bytes(1024, 1), bytes(1024, 2)];
  const fetch = (async () => body(chunks, { "content-length": "2048", "content-type": "video/mp4" })) as unknown as typeof globalThis.fetch;
  const got = await downloadStream("http://machine/api/spaces/s/file?path=a.mp4", { fetch, now: clock([0, 1000, 2000]) }, (p) => seen.push({ ...p }));
  assert.deepEqual(seen, [
    { done: 1024, total: 2048, bps: 1024 },
    { done: 2048, total: 2048, bps: 1024 },
  ]);
  assert.equal(got.total, 2048);
  assert.equal(got.mime, "video/mp4");
  assert.equal(got.blob.size, 2048);
  assert.equal(got.blob.type, "video/mp4");
  const want = new Uint8Array(chunks.reduce((n, c) => n + c.length, 0));
  chunks.reduce((at, c) => (want.set(c, at), at + c.length), 0);
  assert.deepEqual(new Uint8Array(await got.blob.arrayBuffer()), want);
});

test("without Content-Length the total is unknown and the speed waits for the clock to move", async () => {
  const seen: Transfer[] = [];
  const fetch = (async () => body([bytes(10)])) as unknown as typeof globalThis.fetch;
  const got = await downloadStream("http://machine/file", { fetch, now: clock([0, 0]) }, (p) => seen.push({ ...p }));
  assert.deepEqual(seen, [{ done: 10, total: null, bps: null }]);
  assert.equal(got.total, null);
});

test("the machine's own error is the failure reason, not the status line", async () => {
  const json = (async () => body([], {})) as unknown as typeof globalThis.fetch;
  const failed = (async () => ({ ok: false, status: 503, statusText: "Service Unavailable", headers: { get: () => null }, json: async () => ({ error: "la máquina no responde" }) })) as unknown as typeof globalThis.fetch;
  await assert.rejects(downloadStream("http://machine/file", { fetch: failed }, () => {}), { message: "la máquina no responde" });
  const plain = (async () => ({ ok: false, status: 404, statusText: "Not Found", headers: { get: () => null }, json: async () => null })) as unknown as typeof globalThis.fetch;
  await assert.rejects(downloadStream("http://machine/file", { fetch: plain }, () => {}), { message: "Not Found" });
  await assert.rejects(downloadStream("http://machine/file", { fetch: json, signal: AbortSignal.abort() }, () => {}), /cancelada/i);
});

test("cancelling stops reading at the next chunk and rejects with 'Descarga cancelada'", async () => {
  const ctrl = new AbortController();
  const seen: Transfer[] = [];
  const chunks = [bytes(4, 1), bytes(4, 2), bytes(4, 3)];
  const fetch = (async () => body(chunks, { "content-length": "12" })) as unknown as typeof globalThis.fetch;
  await assert.rejects(
    downloadStream("http://machine/file", { fetch, signal: ctrl.signal, now: clock([0, 10, 20, 30]) }, (p) => {
      seen.push({ ...p });
      ctrl.abort();
    }),
    /cancelada/i,
  );
  assert.equal(seen.length, 1, "nothing else was read");
});

/** The app's bridge (ui/src/lib/saveFile.ts): messages out, answers back under the same id. */
function fakeBridge() {
  const sent: { op: string; id: string; name?: string }[] = [];
  const listeners: ((e: { data: unknown }) => void)[] = [];
  const bridge: FilesBridge = {
    postMessage(message: string) {
      const m = JSON.parse(message) as { op: string; id: string; name?: string };
      sent.push(m);
      const reply = m.op === "end" ? { ok: true, name: "hydro-demo (1).mp4", folder: "Downloads" } : m.op === "begin" || m.op === "chunk" ? { ok: true } : null;
      if (reply) setTimeout(() => listeners.forEach((l) => l({ data: JSON.stringify({ id: m.id, ...reply }) })));
    },
    addEventListener(_type: "message", listener: (e: { data: unknown }) => void) {
      listeners.push(listener);
    },
  };
  return { bridge, sent };
}

test("a phone download streams into the app's save path and resolves with the name and folder it got", async () => {
  const { bridge, sent } = fakeBridge();
  const seen: Transfer[] = [];
  const fetch = (async () => body([bytes(5, 1), bytes(5, 2)], { "content-length": "10", "content-type": "video/mp4" })) as unknown as typeof globalThis.fetch;
  const saved = await downloadToDevice(
    "http://machine/api/spaces/s/file?path=hydro-demo.mp4",
    "hydro-demo.mp4",
    { fetch, scope: { hydroFiles: bridge }, now: clock([0, 500, 1000]) },
    (p) => seen.push({ ...p }),
  );
  assert.deepEqual(saved, { name: "hydro-demo (1).mp4", folder: "Downloads" });
  assert.deepEqual(sent.map((m) => m.op), ["begin", "chunk", "end"], "10 bytes ride in one 512 KiB chunk");
  assert.equal(sent[0].name, "hydro-demo.mp4");
  assert.equal(seen.at(-1)?.done, 10);
});

test("Abrir and Ver en Descargas post to the app's own bridge, and do nothing without it", () => {
  const { bridge, sent } = fakeBridge();
  assert.equal(openSaved("hydro-demo (1).mp4", { hydroFiles: bridge }), true);
  assert.equal(showDownloads({ hydroFiles: bridge }), true);
  assert.deepEqual(sent.map((m) => m.op), ["open", "downloads"]);
  assert.equal(sent[0].name, "hydro-demo (1).mp4");
  assert.equal(openSaved("x.mp4", {}), false, "no bridge: the browser has no Downloads app to open");
  assert.equal(showDownloads({}), false);
});

// The card's state updates (S11 blocker): Files stored Svelte's $state proxy and compared it with the plain object it
// made per download, so every progress update and the done state returned early and the phone stayed at "0%, 0,0 MB".
// The flow now keeps its state in immutable readings, matched by the download's own id; this drives them as Files does.
test("a download's progress and its done state reach the card, matched by the download's id", () => {
  const started = newTransfer(7, "hydro-demo.mp4", true);
  assert.deepEqual({ phase: started.phase, done: started.done, total: started.total }, { phase: "running", done: 0, total: null });

  const mid = withProgress(started, 7, { done: 31.1 * MiB, total: 48.6 * MiB, bps: 4.2 * MiB });
  assert.notEqual(mid, started, "progress yields a new card, so the UI re-renders");
  assert.deepEqual({ done: mid!.done, total: mid!.total, bps: mid!.bps, phase: mid!.phase }, { done: 31.1 * MiB, total: 48.6 * MiB, bps: 4.2 * MiB, phase: "running" });
  assert.equal(downloadPercent(mid!.done, mid!.total), 64, "the card reads 64 %");

  const done = finishTransfer(mid, 7, { name: "hydro-demo.mp4", folder: "Downloads" });
  assert.deepEqual({ phase: done!.phase, folder: done!.folder, name: done!.name }, { phase: "done", folder: "Downloads", name: "hydro-demo.mp4" });
  assert.equal(done!.total, 48.6 * MiB);
  assert.equal(folderLabel(done!.folder!), "Descargas", "the card says Guardado en Descargas");
  assert.equal(done!.done, 48.6 * MiB, "done reads the whole file, even when no chunk reported the last bytes");

  const failed = failTransfer(started, 7, "la máquina no responde");
  assert.deepEqual({ phase: failed!.phase, error: failed!.error }, { phase: "failed", error: "la máquina no responde" });
});

test("a late reading from an older download leaves the card on screen alone", () => {
  const older = newTransfer(1, "a.mp4", true);
  const current = withProgress(newTransfer(2, "b.mp4", true), 2, { done: 10, total: 20, bps: null });
  assert.equal(withProgress(current, 1, { done: 99, total: 100, bps: null }), current, "same card, no update");
  assert.equal(finishTransfer(current, 1, { name: "a.mp4", folder: "Downloads" }), current, "an old download never marks this one done");
  assert.equal(failTransfer(older, 2, "x"), older, "nor fails it");
  assert.equal(withProgress(null, 1, { done: 1, total: 2, bps: null }), null, "a closed card stays closed");
  assert.equal(finishTransfer(null, 1, { name: "a", folder: "Downloads" }), null);
});
