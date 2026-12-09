import { test } from "node:test";
import assert from "node:assert/strict";
import { countdown, deviceLabel, isLoopback, normalizeCode, normalizeUrl, pairError, pairPayload, pairWith, parsePairing, pcLabel, sameMachine, withAddress } from "../src/lib/pairing.ts";

test("the pairing QR content gives the machine's address and the code", () => {
  assert.deepEqual(parsePairing("hydro://pair?url=http://100.88.12.4:7420&code=HYD-7K2P-91QX"), { url: "http://100.88.12.4:7420", code: "HYD-7K2P-91QX" });
  assert.deepEqual(parsePairing("  hydro://pair?url=http%3A%2F%2Ffl-pc.tail1.ts.net%3A7420%2F&code=hyd-7k2p-91qx\n"), {
    url: "http://fl-pc.tail1.ts.net:7420",
    code: "HYD-7K2P-91QX",
  });
  assert.equal(parsePairing("https://example.com/?url=http://a:1&code=HYD-7K2P-91QX"), null);
  assert.equal(parsePairing("hydro://pair?url=http://a:1"), null);
  assert.equal(parsePairing("hydro://pair?url=ftp://a&code=HYD-7K2P-91QX"), null);
  assert.equal(parsePairing("hydro://pair?url=http://a:1&code=nope"), null);
});

test("a typed address becomes the machine's origin; only http and https", () => {
  assert.equal(normalizeUrl("100.88.12.4:7420"), "http://100.88.12.4:7420");
  assert.equal(normalizeUrl(" https://fl-pc.tail1.ts.net/some/path "), "https://fl-pc.tail1.ts.net");
  assert.equal(normalizeUrl("HTTP://Fl-PC:7420/"), "http://fl-pc:7420");
  assert.equal(normalizeUrl("ftp://fl-pc"), null);
  assert.equal(normalizeUrl(""), null);
  assert.equal(normalizeUrl("http://"), null);
});

test("a typed code is uppercased and dashed; anything else is not a code", () => {
  assert.equal(normalizeCode(" hyd-7k2p-91qx "), "HYD-7K2P-91QX");
  assert.equal(normalizeCode("HYD 7K2P 91QX"), "HYD-7K2P-91QX");
  assert.equal(normalizeCode("hyd7k2p91qx"), "HYD-7K2P-91QX");
  assert.equal(normalizeCode("HYD-7K2P"), null);
  assert.equal(normalizeCode("ABC-7K2P-91QX"), null);
  assert.equal(normalizeCode(""), null);
});

test("daemon errors are recognised by their exact text", () => {
  assert.equal(pairError("código inválido o caducado"), "Código inválido o caducado. Un código sirve una vez y caduca a los 5 minutos: crea uno nuevo en el ordenador.");
  assert.equal(pairError("nombre demasiado largo"), "Nombre demasiado largo: 64 caracteres como máximo.");
  assert.equal(pairError("platform too long"), "Plataforma demasiado larga: 64 caracteres como máximo.");
  assert.equal(pairError("too many attempts, try again later"), "Demasiados intentos; vuelve a probar más tarde (en 5 minutos).");
  assert.equal(pairError("owner only"), "Solo el propietario del ordenador puede hacer esto.");
  assert.equal(pairError("something new"), "something new");
});

test("linking calls the machine's POST /api/pair cross-origin, without credentials, and keeps its key", async () => {
  const calls: { url: string; init: RequestInit }[] = [];
  const ok = async (url: string, init: RequestInit) => {
    calls.push({ url, init });
    const body = { device_id: "d1", key: "secret-key", machine: { name: "home-server", os: "linux", version: "0.9.0", url: "http://100.88.12.4:7420" } };
    return new Response(JSON.stringify(body), { status: 201 });
  };
  const entry = await pairWith(ok as typeof fetch, "http://100.88.12.4:7420", "HYD-7K2P-91QX", "Chrome en Android", "Android 14 · navegador");
  assert.deepEqual(entry, { url: "http://100.88.12.4:7420", device_id: "d1", key: "secret-key", name: "home-server" });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, "http://100.88.12.4:7420/api/pair");
  assert.equal(calls[0].init.method, "POST");
  assert.equal(calls[0].init.credentials, "omit");
  assert.deepEqual(JSON.parse(calls[0].init.body as string), { code: "HYD-7K2P-91QX", name: "Chrome en Android", platform: "Android 14 · navegador" });

  const bad = async () => new Response(JSON.stringify({ error: "código inválido o caducado" }), { status: 400 });
  await assert.rejects(pairWith(bad as typeof fetch, "http://a:1", "HYD-7K2P-91QX", "n", "p"), { message: pairError("código inválido o caducado") });
  const locked = async () => new Response(JSON.stringify({ error: "too many attempts, try again later" }), { status: 429 });
  await assert.rejects(pairWith(locked as typeof fetch, "http://a:1", "HYD-7K2P-91QX", "n", "p"), { message: pairError("too many attempts, try again later") });
  const down = async () => {
    throw new TypeError("Failed to fetch");
  };
  await assert.rejects(pairWith(down as typeof fetch, "http://a:1", "HYD-7K2P-91QX", "n", "p"), {
    message: "No se puede llegar a http://a:1. Revisa la dirección y que este equipo esté en la misma red o tailnet.",
  });
});

test("the phone names itself after its browser and system, 64 characters at most", () => {
  const android = "Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Mobile Safari/537.36";
  assert.deepEqual(deviceLabel(android), { name: "Chrome en Android", platform: "Android 14 · navegador" });
  const iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 18_1 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Mobile/15E148 Safari/604.1";
  assert.deepEqual(deviceLabel(iphone), { name: "Safari en iPhone", platform: "iOS 18.1 · navegador" });
  const edge = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36 Edg/130.0";
  assert.deepEqual(deviceLabel(edge), { name: "Edge en Windows", platform: "Windows · navegador" });
  const odd = deviceLabel("x".repeat(300));
  assert.ok(odd.name.length <= 64 && odd.platform.length <= 64);
  assert.deepEqual(odd, { name: "Navegador", platform: "navegador" });
});

test("a pairing address on loopback is one a phone cannot reach", () => {
  assert.equal(isLoopback("http://127.0.0.1:7420"), true);
  assert.equal(isLoopback("http://127.8.9.1:7420"), true);
  assert.equal(isLoopback("http://localhost:7420"), true);
  assert.equal(isLoopback("http://[::1]:7420"), true);
  assert.equal(isLoopback("http://100.125.66.87:7420"), false);
  assert.equal(isLoopback("http://fl-pc.tail1.ts.net:7420"), false);
});

test("the browser's own machine needs no address, only the code (browser-phone L15 bug 1)", () => {
  assert.equal(sameMachine("https://desktop-lr7io7a.tailcbf793.ts.net", "https://desktop-lr7io7a.tailcbf793.ts.net/"), true, "the page that serves the UI is the machine pairing it");
  assert.equal(sameMachine("http://127.0.0.1:7420", "http://127.0.0.1:7420"), true);
  assert.equal(sameMachine("http://desktop-lr7io7a.tailcbf793.ts.net", "https://desktop-lr7io7a.tailcbf793.ts.net"), true, "tailscale serve puts https in front of the same daemon");
  assert.equal(sameMachine("http://otro-pc:7420", "https://desktop-lr7io7a.tailcbf793.ts.net"), false);
  assert.equal(sameMachine("http://127.0.0.1:7421", "http://127.0.0.1:7420"), false, "another port is another daemon");
  assert.equal(sameMachine("", "http://127.0.0.1:7420"), false, "nothing typed yet is no machine");
});

test("the owner's reachable address replaces the daemon's, keeping its port unless one is given", () => {
  assert.equal(withAddress("http://127.0.0.1:7420", "fl-pc.tail1.ts.net"), "http://fl-pc.tail1.ts.net:7420");
  assert.equal(withAddress("http://127.0.0.1:7420", "100.125.66.87:9000"), "http://100.125.66.87:9000");
  assert.equal(withAddress("http://127.0.0.1:7420", "https://fl-pc.tail1.ts.net"), "https://fl-pc.tail1.ts.net");
  assert.equal(withAddress("http://127.0.0.1:7420", " "), null);
  assert.equal(pairPayload("http://fl-pc.tail1.ts.net:7420", "HYD-7K2P-91QX"), "hydro://pair?url=http://fl-pc.tail1.ts.net:7420&code=HYD-7K2P-91QX");
  assert.deepEqual(parsePairing(pairPayload("http://fl-pc.tail1.ts.net:7420", "HYD-7K2P-91QX")), { url: "http://fl-pc.tail1.ts.net:7420", code: "HYD-7K2P-91QX" });
});

test("the code's expiry counts down in m:ss and ends at null", () => {
  const exp = "2026-11-21T10:05:00Z";
  assert.equal(countdown(exp, Date.parse("2026-11-21T10:00:00Z")), "5:00");
  assert.equal(countdown(exp, Date.parse("2026-11-21T10:00:28.4Z")), "4:32");
  assert.equal(countdown(exp, Date.parse("2026-11-21T10:04:59.5Z")), "0:01");
  assert.equal(countdown(exp, Date.parse("2026-11-21T10:05:00Z")), null);
  assert.equal(countdown("garbage", 0), null);
});

// ── linking another PC (hydro-floating S7, artboard 13 screen 2) ────────────────────────────────────────────────

const WINDOWS_UA = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/130.0 Safari/537.36";
const MAC_UA = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.1 Safari/605.1.15";

test("a PC that links itself names the platform as a desktop, never as a phone", () => {
  assert.deepEqual(pcLabel(WINDOWS_UA), { name: "Hydro PC", platform: "Windows · Hydro PC" });
  assert.deepEqual(pcLabel(MAC_UA), { name: "Hydro PC", platform: "macOS · Hydro PC" });
  assert.deepEqual(pcLabel("Mozilla/5.0 (X11; Linux x86_64)"), { name: "Hydro PC", platform: "Linux · Hydro PC" });
  assert.deepEqual(pcLabel("x".repeat(300)), { name: "Hydro PC", platform: "PC · Hydro PC" }, "something unknown is still a PC");
  assert.ok(!/android|ios|iphone|ipad|tablet/i.test(pcLabel(WINDOWS_UA).platform), "the daemon reads a phone by its platform");
});

test("an address with no Hydro behind it says so instead of showing an English 'Not Found'", () => {
  const none = "En esa dirección no hay ningún Hydro. Comprueba la dirección del otro equipo y que tenga Hydro abierto.";
  assert.equal(pairError("Not Found"), none);
  assert.equal(pairError("404"), none);
  assert.equal(pairError("no encontrado"), none);
  assert.equal(pairError("Bad Gateway"), none);
});

test("pairing with a machine that is not Hydro is refused instead of keeping an empty key", async () => {
  const page = async () => new Response("<!doctype html><title>Router</title>", { status: 200 });
  await assert.rejects(pairWith(page as unknown as typeof fetch, "http://100.1.1.1:7420", "HYD-7K2P-91QX", "Hydro PC", "Windows · Hydro PC"), {
    message: /no hay ningún Hydro/,
  });
  const missing = async () => new Response(JSON.stringify({ error: "Not Found" }), { status: 404 });
  await assert.rejects(pairWith(missing as unknown as typeof fetch, "http://100.1.1.1:7420", "HYD-7K2P-91QX", "Hydro PC", "Windows · Hydro PC"), {
    message: /no hay ningún Hydro/,
  });
  const pair = async () =>
    new Response(JSON.stringify({ device_id: "d2", key: "k2", machine: { name: "estudio-pc", os: "windows", version: "0.9.0", url: "http://100.101.4.2:7420" } }), { status: 201 });
  assert.deepEqual(await pairWith(pair as unknown as typeof fetch, "http://100.101.4.2:7420", "HYD-7K2P-91QX", "Hydro PC", "Windows · Hydro PC"), {
    url: "http://100.101.4.2:7420",
    device_id: "d2",
    key: "k2",
    name: "estudio-pc",
  });
});
