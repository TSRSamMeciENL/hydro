import { test, mock } from "node:test";
import assert from "node:assert/strict";
import { attachImage, dropText, promptPath, typeDropped } from "../src/lib/attach.ts";

test("files dropped on a console become their full paths, one argument each, separated by spaces, never Enter", () => {
  assert.equal(dropText(["C:\\proj\\README.md"]), "C:\\proj\\README.md ");
  assert.equal(
    dropText(["C:\\proj\\a.ts", "C:\\Users\\Ana López\\notas de hoy.md", "D:\\b"]),
    'C:\\proj\\a.ts "C:\\Users\\Ana López\\notas de hoy.md" D:\\b ',
  );
  assert.equal(dropText([]), "", "nothing dropped types nothing");
  assert.ok(!dropText(["C:\\x"]).includes("\r"));
});

test("in a WSL console dropped Windows paths are typed as the distro sees them", () => {
  assert.equal(dropText(["C:\\proj\\src\\a.ts"], true), "/mnt/c/proj/src/a.ts ");
  assert.equal(dropText(["D:\\Mis Cosas\\b.md"], true), '"/mnt/d/Mis Cosas/b.md" ');
  assert.equal(dropText(["\\\\?\\E:\\x.txt"], true), "/mnt/e/x.txt ");
  assert.equal(dropText(["\\\\wsl.localhost\\Ubuntu\\home\\ana\\a.py", "\\\\wsl$\\Ubuntu\\etc\\hosts"], true), "/home/ana/a.py /etc/hosts ");
  assert.equal(dropText(["\\\\server\\share\\f.txt"], true), "\\\\server\\share\\f.txt ", "a path WSL has no name for is typed as it is");
  assert.equal(dropText(["C:\\proj\\a.ts"], false), "C:\\proj\\a.ts ", "a Windows console keeps the Windows path");
});

test("an attached image's path is typed as one argument: quoted when it has spaces, then a space, never Enter", () => {
  assert.equal(promptPath("C:\\Users\\ana\\AppData\\Roaming\\hydro\\attachments\\c1\\a1b2-shot.png"), "C:\\Users\\ana\\AppData\\Roaming\\hydro\\attachments\\c1\\a1b2-shot.png ");
  assert.equal(promptPath("C:\\Users\\Ana López\\AppData\\Roaming\\hydro\\attachments\\c1\\a1b2-shot.png"), '"C:\\Users\\Ana López\\AppData\\Roaming\\hydro\\attachments\\c1\\a1b2-shot.png" ');
  assert.ok(!promptPath("C:\\x.png").includes("\r"));
});

test("attachImage posts the file as the only `file` part to the console and resolves with the stored path", async (t) => {
  const calls: { url: string; init: RequestInit }[] = [];
  t.mock.method(globalThis, "fetch", async (url: string, init: RequestInit) => {
    calls.push({ url, init });
    return new Response(JSON.stringify({ path: "C:\\h\\attachments\\c1\\ab-shot.png", name: "ab-shot.png", size: 3 }), { status: 201 });
  });
  const file = new File([new Uint8Array([1, 2, 3])], "shot.png", { type: "image/png" });
  const path = await attachImage("tok", "c1", file, "http://100.64.0.2:7420", "omit");
  assert.equal(path, "C:\\h\\attachments\\c1\\ab-shot.png");
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, "http://100.64.0.2:7420/api/consoles/c1/attachments");
  assert.equal(calls[0].init.credentials, "omit", "a paired machine's key goes only in the header");
  assert.equal(calls[0].init.method, "POST");
  assert.equal((calls[0].init.headers as Record<string, string>).Authorization, "Bearer tok");
  const form = calls[0].init.body as FormData;
  assert.deepEqual([...form.keys()], ["file"]);
  assert.equal((form.get("file") as File).name, "shot.png");
});

test("in a WSL console attachImage resolves with the Linux path the daemon answers, which promptPath still quotes", async (t) => {
  t.mock.method(globalThis, "fetch", async () =>
    new Response(JSON.stringify({ path: "C:\\Users\\Ana López\\hydro\\attachments\\c1\\ab-shot.png", wsl_path: "/mnt/c/Users/Ana López/hydro/attachments/c1/ab-shot.png", name: "ab-shot.png", size: 3 }), { status: 201 }),
  );
  const path = await attachImage("tok", "c1", new File([new Uint8Array([1])], "shot.png", { type: "image/png" }));
  assert.equal(path, "/mnt/c/Users/Ana López/hydro/attachments/c1/ab-shot.png");
  assert.equal(promptPath(path), '"/mnt/c/Users/Ana López/hydro/attachments/c1/ab-shot.png" ');
});

test("attachImage rejects with the daemon's error text", async (t) => {
  t.mock.method(globalThis, "fetch", async () => new Response('{"error":"only images can be attached (png, jpg, gif, webp)"}', { status: 400, statusText: "Bad Request" }));
  await assert.rejects(attachImage("tok", "c1", new File(["x"], "a.txt")), { message: "only images can be attached (png, jpg, gif, webp)" });
  void mock;
});

test("dropped files are uploaded one by one and each copy's path typed as its own argument, never Enter (drop-files S1)", async () => {
  const uploaded: string[] = [];
  let typed = "";
  const upload = async (f: File) => {
    uploaded.push(f.name);
    return `/home/ana/.local/share/hydro/attachments/c1/ab-${f.name}`;
  };
  await typeDropped([new File(["x"], "notes.txt"), new File(["y"], "my report.pdf")], upload, (d) => (typed += d));
  assert.deepEqual(uploaded, ["notes.txt", "my report.pdf"]);
  assert.equal(typed, '/home/ana/.local/share/hydro/attachments/c1/ab-notes.txt "/home/ana/.local/share/hydro/attachments/c1/ab-my report.pdf" ');
  assert.ok(!typed.includes("\r"));
});

test("a failed upload stops the drop with the daemon's error and types nothing for it (drop-files S1)", async () => {
  let typed = "";
  const upload = async (f: File) => {
    if (f.name === "big.iso") throw new Error("archivo demasiado grande (máximo 20 MiB)");
    return `/x/ab-${f.name}`;
  };
  await assert.rejects(typeDropped([new File(["x"], "a.txt"), new File(["y"], "big.iso"), new File(["z"], "c.txt")], upload, (d) => (typed += d)), {
    message: "archivo demasiado grande (máximo 20 MiB)",
  });
  assert.equal(typed, "/x/ab-a.txt ", "the files before it were typed; none after it");
});
