// Saving a downloaded file. Android's WebView ignores `blob:` links with `download`, so the app injects `hydroFiles`
// (a WebMessageListener limited to http://tauri.localhost, MainActivity.kt) that writes the bytes into the phone's
// Downloads folder. Only bytes cross the bridge: the machine's key stays in the page's fetch.

/** The object WebViewCompat.addWebMessageListener injects: string messages out, `message` events back. */
export type FilesBridge = {
  postMessage(message: string): void;
  addEventListener(type: "message", listener: (e: { data: unknown }) => void): void;
};

type Reply = { id: string; ok: boolean; name?: string; folder?: string; error?: string };

/** Raw bytes per chunk message (base64 makes it a third larger on the wire). */
export const CHUNK = 512 * 1024;

export function filesBridge(scope: object = globalThis): FilesBridge | null {
  const b = (scope as { hydroFiles?: Partial<FilesBridge> }).hydroFiles;
  return b && typeof b.postMessage === "function" && typeof b.addEventListener === "function" ? (b as FilesBridge) : null;
}

// One listener per bridge; answers find their request by id.
const waiting = new WeakMap<FilesBridge, Map<string, (r: Reply) => void>>();
let nextId = 0;

function request(bridge: FilesBridge, message: object & { id: string }): Promise<Reply> {
  let pending = waiting.get(bridge);
  if (!pending) {
    const map = new Map<string, (r: Reply) => void>();
    bridge.addEventListener("message", (e) => {
      let r: Reply;
      try {
        r = JSON.parse(String(e.data));
      } catch {
        return;
      }
      const done = map.get(r?.id);
      if (!done) return;
      map.delete(r.id);
      done(r);
    });
    waiting.set(bridge, (pending = map));
  }
  const map = pending;
  return new Promise((resolve, reject) => {
    map.set(message.id, resolve);
    try {
      bridge.postMessage(JSON.stringify(message));
    } catch (e) {
      map.delete(message.id);
      reject(e);
    }
  });
}

function base64(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i += 0x8000) s += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return btoa(s);
}

/** Streams `blob` to the phone: begin, chunks, end, each waiting for its answer. Resolves with the name it got. */
export async function saveToDevice(bridge: FilesBridge, blob: Blob, name: string, mime = "", chunk = CHUNK): Promise<{ name: string; folder: string }> {
  const id = `${Date.now().toString(36)}-${++nextId}`;
  const step = async (message: object) => {
    const r = await request(bridge, { ...message, id });
    if (!r.ok) throw new Error(r.error || "No se pudo guardar el archivo");
    return r;
  };
  await step({ op: "begin", name, mime: mime || blob.type || "application/octet-stream" });
  try {
    for (let at = 0; at < blob.size; at += chunk) {
      await step({ op: "chunk", data: base64(new Uint8Array(await blob.slice(at, at + chunk).arrayBuffer())) });
    }
  } catch (e) {
    bridge.postMessage(JSON.stringify({ op: "abort", id }));
    throw e;
  }
  const r = await step({ op: "end" });
  return { name: r.name || name, folder: r.folder || "Downloads" };
}

/** Saves a downloaded file: through the app's bridge when there is one (returns what to tell the user), else a link. */
export async function saveBlob(blob: Blob, name: string, mime = "", scope: object = globalThis): Promise<string | null> {
  const bridge = filesBridge(scope);
  if (bridge) {
    const saved = await saveToDevice(bridge, blob, name, mime);
    return `Saved to ${saved.folder}: ${saved.name}`;
  }
  const link = (scope as { document: Document }).document.createElement("a");
  link.href = URL.createObjectURL(blob);
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 1000);
  return null;
}
