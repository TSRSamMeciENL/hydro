// Tests for scripts/seal-fcm.mjs, which seals a Firebase service account for hydrod's built-in push credential.
// A fake service account is used: the script never checks the key's cryptography, hydrod does.
import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { createDecipheriv } from "node:crypto";
import { mkdtempSync, readFileSync, writeFileSync, existsSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const SCRIPT = join(dirname(fileURLToPath(import.meta.url)), "seal-fcm.mjs");
const AAD = Buffer.from("hydro-fcm-v1", "utf8");
const NONCE_LEN = 12;
const TAG_LEN = 16;

// Exact bytes, unusual formatting included: sealing must return them character for character.
const ACCOUNT = JSON.stringify({
  type: "service_account",
  project_id: "demo-hydro",
  private_key_id: "5f1d0c0ffee5ecret",
  private_key: "-----BEGIN PRIVATE KEY-----\nbm90IGEga2V5\n-----END PRIVATE KEY-----\n",
  client_email: "push@demo-hydro.iam.gserviceaccount.com",
  token_uri: "https://oauth2.googleapis.com/token",
}, null, 2);

function scratch() {
  const dir = mkdtempSync(join(tmpdir(), "hydro-seal-fcm-"));
  const source = join(dir, "service-account.json");
  writeFileSync(source, ACCOUNT);
  return { dir, source, out: join(dir, "out") };
}

function run(source, out) {
  return spawnSync(process.execPath, [SCRIPT, source, out], { encoding: "utf8" });
}

function sealedFiles(dir) {
  return readdirSync(dir).sort();
}

test("writes a 32-byte key and a nonce-then-ciphertext-then-tag sealed file", () => {
  const { source, out } = scratch();
  const res = run(source, out);
  assert.equal(res.status, 0, res.stderr);
  assert.equal(res.stdout, "", "nothing is printed about the content");
  assert.deepEqual(sealedFiles(out), ["fcm.key", "fcm.sealed"]);

  const key = readFileSync(join(out, "fcm.key"));
  assert.equal(key.length, 32);
  const sealed = readFileSync(join(out, "fcm.sealed"));
  assert.equal(sealed.length, NONCE_LEN + Buffer.byteLength(ACCOUNT) + TAG_LEN);
});

test("the sealed file decrypts to the exact service account bytes", () => {
  const { source, out } = scratch();
  assert.equal(run(source, out).status, 0);
  const key = readFileSync(join(out, "fcm.key"));
  const sealed = readFileSync(join(out, "fcm.sealed"));

  const decipher = createDecipheriv("aes-256-gcm", key, sealed.subarray(0, NONCE_LEN));
  decipher.setAAD(AAD);
  decipher.setAuthTag(sealed.subarray(sealed.length - TAG_LEN));
  const plain = Buffer.concat([decipher.update(sealed.subarray(NONCE_LEN, sealed.length - TAG_LEN)), decipher.final()]);
  assert.equal(plain.toString("utf8"), ACCOUNT);
});

test("another AAD or a flipped byte fails to decrypt", () => {
  const { source, out } = scratch();
  assert.equal(run(source, out).status, 0);
  const key = readFileSync(join(out, "fcm.key"));
  const sealed = readFileSync(join(out, "fcm.sealed"));

  const open = (aad, bytes) => {
    const decipher = createDecipheriv("aes-256-gcm", key, bytes.subarray(0, NONCE_LEN));
    decipher.setAAD(aad);
    decipher.setAuthTag(bytes.subarray(bytes.length - TAG_LEN));
    return Buffer.concat([decipher.update(bytes.subarray(NONCE_LEN, bytes.length - TAG_LEN)), decipher.final()]);
  };
  assert.throws(() => open(Buffer.from("hydro-fcm-v2"), sealed), /unable to authenticate/i);
  const flipped = Buffer.from(sealed);
  flipped[NONCE_LEN + 1] ^= 0x01;
  assert.throws(() => open(AAD, flipped), /unable to authenticate/i);
  // A different key does not open it either.
  const wrongKey = Buffer.from(key);
  wrongKey[0] ^= 0x01;
  assert.throws(() => {
    const decipher = createDecipheriv("aes-256-gcm", wrongKey, sealed.subarray(0, NONCE_LEN));
    decipher.setAAD(AAD);
    decipher.setAuthTag(sealed.subarray(sealed.length - TAG_LEN));
    return Buffer.concat([decipher.update(sealed.subarray(NONCE_LEN, sealed.length - TAG_LEN)), decipher.final()]);
  }, /unable to authenticate/i);
});

test("invalid service accounts exit 1 with one line naming the problem and write nothing", () => {
  const cases = [
    ["not JSON", "{ nope", /is not JSON/],
    ["wrong type", JSON.stringify({ ...JSON.parse(ACCOUNT), type: "authorized_user" }), /"type" is not "service_account"/],
    ["missing project_id", JSON.stringify({ ...JSON.parse(ACCOUNT), project_id: "  " }), /missing project_id/],
    ["missing client_email", JSON.stringify({ ...JSON.parse(ACCOUNT), client_email: "" }), /missing client_email/],
    ["missing private_key", JSON.stringify({ ...JSON.parse(ACCOUNT), private_key: undefined }), /missing private_key/],
  ];
  for (const [name, text, expected] of cases) {
    const dir = mkdtempSync(join(tmpdir(), "hydro-seal-fcm-"));
    const source = join(dir, "service-account.json");
    const out = join(dir, "out");
    writeFileSync(source, text);
    const res = run(source, out);
    assert.equal(res.status, 1, name);
    assert.equal(res.stdout, "", name);
    const lines = res.stderr.trimEnd().split("\n");
    assert.equal(lines.length, 1, `${name}: ${res.stderr}`);
    assert.match(lines[0], expected, name);
    // The offending value is never echoed.
    assert.ok(!lines[0].includes("-----BEGIN PRIVATE KEY-----") && !lines[0].includes("authorized_user"), name);
    assert.equal(existsSync(out), false, `${name}: a refused account writes nothing`);
    rmSync(dir, { recursive: true, force: true });
  }
});

test("a missing argument or file exits 1", () => {
  const { dir, source } = scratch();
  const usage = spawnSync(process.execPath, [SCRIPT], { encoding: "utf8" });
  assert.equal(usage.status, 1);
  assert.equal(usage.stderr.trimEnd().split("\n").length, 1, usage.stderr);
  assert.match(usage.stderr, /usage:/);

  const res = run(join(dir, "absent.json"), join(dir, "out"));
  assert.equal(res.status, 1);
  assert.match(res.stderr, /cannot read /);
  assert.equal(existsSync(join(dir, "out")), false);
  assert.ok(source);
});
