import { test } from "node:test";
import assert from "node:assert/strict";
import { afterStart, fromError, fromNetwork, fromStart, httpsState, httpsUrl, networkLine, tailscaleUrl, type HttpsStatus, type Network } from "../src/lib/pairingNetwork.ts";

const net = (over: Partial<Network["tailscale"]> = {}, port = 7420): Network => ({
  tailscale: { installed: true, running: true, ip: "100.125.66.87", dns_name: "fl-pc.tail1234.ts.net.", listening: true, ...over },
  port,
});

test("the phone's address is the MagicDNS name, else the Tailscale IP, on hydrod's port", () => {
  assert.equal(tailscaleUrl(net()), "http://fl-pc.tail1234.ts.net:7420");
  assert.equal(tailscaleUrl(net({ dns_name: null }, 9000)), "http://100.125.66.87:9000");
  assert.equal(tailscaleUrl(net({ dns_name: "" })), "http://100.125.66.87:7420");
  assert.equal(tailscaleUrl(net({ dns_name: null, ip: null })), null);
});

test("Tailscale not installed: ask to install it, no code", () => {
  assert.deepEqual(fromNetwork(net({ installed: false, running: false, ip: null, dns_name: null, listening: false })), { kind: "not-installed" });
});

test("installed but stopped or not listening: turn it on", () => {
  assert.deepEqual(fromNetwork(net({ running: false, listening: false })), { kind: "starting" });
  assert.deepEqual(fromNetwork(net({ listening: false })), { kind: "starting" });
  // Listening without an address the phone could use is not ready either.
  assert.deepEqual(fromNetwork(net({ ip: null, dns_name: null })), { kind: "starting" });
});

test("listening on Tailscale: ready, with the Tailscale address", () => {
  assert.deepEqual(fromNetwork(net()), { kind: "ready", url: "http://fl-pc.tail1234.ts.net:7420" });
  assert.deepEqual(fromNetwork(net({ dns_name: null })), { kind: "ready", url: "http://100.125.66.87:7420" });
});

test("turning it on may need a sign-in, with the login URL", () => {
  assert.deepEqual(fromStart({ needs_login: true, login_url: "https://login.tailscale.com/a/abc" }), { kind: "needs-login", url: "https://login.tailscale.com/a/abc" });
  assert.deepEqual(fromStart({ status: "needs_login", url: "https://login.tailscale.com/a/def" }), { kind: "needs-login", url: "https://login.tailscale.com/a/def" });
  assert.deepEqual(fromStart({ needs_login: true }), { kind: "needs-login", url: null });
  // A login URL that is not http(s) is not offered as a link.
  assert.deepEqual(fromStart({ needs_login: true, login_url: "javascript:alert(1)" }), { kind: "needs-login", url: null });
});

test("turning it on answers the network: ready when listening, else check again", () => {
  assert.deepEqual(fromStart(net()), { kind: "ready", url: "http://fl-pc.tail1234.ts.net:7420" });
  assert.equal(fromStart(net({ listening: false })), null);
  assert.equal(fromStart(undefined), null);
  assert.equal(fromStart({ ok: true }), null);
});

test("still not listening after turning it on is an error, not another start", () => {
  assert.deepEqual(afterStart(net()), { kind: "ready", url: "http://fl-pc.tail1234.ts.net:7420" });
  assert.deepEqual(afterStart(net({ installed: false, running: false, listening: false })), { kind: "not-installed" });
  assert.deepEqual(afterStart(net({ listening: false })), { kind: "error", message: "Tailscale está activo, pero hydrod aún no escucha en él. Vuelve a comprobar en un momento." });
});

test("an older daemon without /api/network (404) falls back to today's address flow", () => {
  assert.deepEqual(fromError("not found"), { kind: "unknown" });
  assert.deepEqual(fromError("HTTP 404 Not Found"), { kind: "unknown" });
  assert.deepEqual(fromError("no encontrado"), { kind: "unknown" }, "a Spanish daemon without the route");
  assert.deepEqual(fromError("HTTP 404 Not Found: no encontrado"), { kind: "unknown" });
});

test("any other failure shows the daemon's own error text", () => {
  assert.deepEqual(fromError("tailscale up: exit status 1: backend error"), { kind: "error", message: "tailscale up: exit status 1: backend error" });
  assert.deepEqual(fromError("Cannot reach hydrod: Failed to fetch"), { kind: "error", message: "Cannot reach hydrod: Failed to fetch" });
});

test("the Devices page's Tailscale line", () => {
  assert.equal(networkLine(net()), "Accesible por Tailscale en http://fl-pc.tail1234.ts.net:7420");
  assert.equal(networkLine(net({ installed: false, running: false, ip: null, dns_name: null, listening: false })), "Tailscale no está instalado: los teléfonos aún no pueden llegar a este ordenador");
  assert.equal(networkLine(net({ running: false, listening: false })), "Tailscale detenido: se enciende al vincular un teléfono");
  assert.equal(networkLine(net({ listening: false })), "Tailscale activo, aún sin escuchar: se inicia al vincular un teléfono");
  assert.equal(networkLine(null), null);
});

// HTTPS (browser-phone T1, S3 A): `tailscale serve` publishes this daemon, and the phone opens it over HTTPS.

const https = (over: Partial<HttpsStatus> = {}) => ({ on: false, url: null, link: null, error: null, ...over });
const secure = (over: Partial<HttpsStatus> = {}) => ({ ...net(), https: https(over) });

test("HTTPS off: offer to turn it on", () => {
  assert.deepEqual(httpsState({ ...net(), https: https() }), { kind: "off" });
  assert.deepEqual(httpsState(net()), { kind: "unsupported" }, "a daemon that does not read Serve");
  assert.deepEqual(httpsState(null), { kind: "unsupported" });
});

test("HTTPS on: the https address, no port", () => {
  assert.equal(httpsUrl(secure({ on: true, url: "https://fl-pc.tail1234.ts.net" })), "https://fl-pc.tail1234.ts.net");
  assert.equal(httpsUrl(secure({ on: true })), null, "on without a MagicDNS name is no address");
  assert.equal(httpsUrl(net()), null);
  assert.deepEqual(httpsState(secure({ on: true, url: "https://fl-pc.tail1234.ts.net" })), { kind: "on", url: "https://fl-pc.tail1234.ts.net" });
});

test("HTTPS on without a MagicDNS name: a certificate with no host to be issued for", () => {
  assert.deepEqual(httpsState(secure({ on: true, url: null })), {
    kind: "error",
    message: "Tailscale publica HTTPS, pero no da un nombre MagicDNS para este equipo: actívalo en Tailscale para poder abrirlo desde el teléfono.",
  });
});

test("Serve not enabled on the tailnet: Tailscale's own link", () => {
  const link = "https://login.tailscale.com/f/serve?node=n1234";
  assert.deepEqual(httpsState(secure({ link })), { kind: "serve-off", link });
});

test("Tailscale's own message when Serve failed", () => {
  assert.deepEqual(httpsState(secure({ error: "serve status: backend error" })), { kind: "error", message: "serve status: backend error" });
});

test("with HTTPS on, the phone's address is the https one", () => {
  assert.deepEqual(fromNetwork(secure({ on: true, url: "https://fl-pc.tail1234.ts.net" })), { kind: "ready", url: "https://fl-pc.tail1234.ts.net" });
  assert.deepEqual(fromNetwork(secure({ on: true, url: "https://fl-pc.tail1234.ts.net", listening: false })), {
    kind: "ready",
    url: "https://fl-pc.tail1234.ts.net",
  }, "serve does not need hydrod to listen on the tailnet address");
  assert.deepEqual(fromNetwork(secure()), { kind: "ready", url: "http://fl-pc.tail1234.ts.net:7420" }, "without HTTPS, today's address");
});

test("the Devices page's line names HTTPS once Serve publishes it", () => {
  assert.equal(networkLine(secure({ on: true, url: "https://fl-pc.tail1234.ts.net" })), "Accesible por HTTPS en https://fl-pc.tail1234.ts.net");
  assert.equal(networkLine(secure()), "Accesible por Tailscale en http://fl-pc.tail1234.ts.net:7420", "without HTTPS, today's line");
});
