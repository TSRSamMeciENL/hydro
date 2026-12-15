import { test } from "node:test";
import assert from "node:assert/strict";
import { linkCode, pairLink, withoutCode } from "../src/lib/pairLink.ts";
import { linkError, normalizeCode, pairFromLink } from "../src/lib/pairing.ts";

const UA = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1";
const ORIGIN = "https://fl-pc.tail1234.ts.net";

test("the code a browser was opened with, from the address", () => {
  assert.equal(linkCode("?pair=HYD-7K2P-91QX"), "HYD-7K2P-91QX");
  assert.equal(normalizeCode(linkCode("?pair=hyd-7k2p-91qx") ?? ""), "HYD-7K2P-91QX", "in any case, as typed");
  assert.equal(linkCode("?pair="), null);
  assert.equal(linkCode("?token=abc"), null, "never the owner token");
  assert.equal(linkCode(""), null);
});

test("the link the dialog shows carries the one-time code", () => {
  assert.equal(pairLink("https://fl-pc.tail1234.ts.net", "HYD-7K2P-91QX"), "https://fl-pc.tail1234.ts.net/?pair=HYD-7K2P-91QX");
  assert.equal(pairLink("https://fl-pc.tail1234.ts.net/", "HYD-7K2P-91QX"), "https://fl-pc.tail1234.ts.net/?pair=HYD-7K2P-91QX");
});

test("the address without its code, so it never stays in the URL or the history", () => {
  assert.equal(withoutCode(`${ORIGIN}/?pair=HYD-7K2P-91QX`), `${ORIGIN}/`);
  assert.equal(withoutCode(`${ORIGIN}/?pair=HYD-7K2P-91QX&x=1`), `${ORIGIN}/?x=1`);
  assert.equal(withoutCode(`${ORIGIN}/`), `${ORIGIN}/`);
});

test("the link pairs this browser with its own device key", async () => {
  const seen: { url: string; body: Record<string, unknown> }[] = [];
  const fetcher = (async (input: string, init: RequestInit) => {
    seen.push({ url: String(input), body: JSON.parse(String(init.body)) });
    return new Response(JSON.stringify({ device_id: "d1", key: "KEY", machine: { name: "fl-pc" } }), { status: 201 });
  }) as unknown as typeof fetch;
  assert.equal(await pairFromLink("HYD-7K2P-91QX", ORIGIN, UA, fetcher), "KEY");
  assert.equal(seen[0].url, `${ORIGIN}/api/pair`);
  assert.equal(seen[0].body.code, "HYD-7K2P-91QX");
  assert.equal(seen[0].body.name, "Safari en iPhone");
  assert.equal(seen[0].body.platform, "iOS 17.4 · navegador");
});

test("a used or expired link says so and where to get a new one", async () => {
  const fetcher = (async () => new Response(JSON.stringify({ error: "código inválido o caducado" }), { status: 400 })) as unknown as typeof fetch;
  await assert.rejects(pairFromLink("HYD-7K2P-91QX", ORIGIN, UA, fetcher), (e: Error) => {
    assert.match(e.message, /ya no sirve/);
    assert.match(e.message, /Vincular un teléfono o PC/, "how to get a new link");
    return true;
  });
});

test("another failure is shown as it came, in the pairing dialog's words", () => {
  assert.equal(linkError("solo el propietario"), "Solo el propietario del ordenador puede hacer esto.");
  assert.match(linkError("código inválido o caducado"), /Ajustes › Equipos y dispositivos/);
  assert.match(linkError("demasiados intentos, inténtalo más tarde"), /Demasiados intentos/);
});
