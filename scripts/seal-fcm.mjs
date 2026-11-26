// Seals a Firebase service account for hydrod's built-in push credential (`HYDRO_FCM_SEALED_DIR` in the release
// workflow). Writes <out-dir>/fcm.key (32 random bytes) and <out-dir>/fcm.sealed: a 12-byte nonce, the AES-256-GCM
// ciphertext and its 16-byte tag, with the AAD "hydro-fcm-v1". Node's built-in crypto only, no dependency.
// Nothing about the account is printed; key, ciphertext and decrypted content never leave these two files.
import { createCipheriv, randomBytes } from "node:crypto";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const AAD = Buffer.from("hydro-fcm-v1", "utf8");
const KEY_LEN = 32;
const NONCE_LEN = 12;

/** One line on stderr naming the problem (never a value) and exit 1. */
function fail(why) {
  process.stderr.write(`seal-fcm: ${why}\n`);
  process.exit(1);
}

const [source, outDir] = process.argv.slice(2);
if (!source || !outDir) fail("usage: node scripts/seal-fcm.mjs <service-account.json> <out-dir>");

let raw;
try {
  raw = readFileSync(source);
} catch {
  fail(`cannot read ${source}`);
}

let account;
try {
  account = JSON.parse(raw.toString("utf8"));
} catch {
  fail(`${source} is not JSON`);
}
const field = (name) => (typeof account?.[name] === "string" ? account[name].trim() : "");
if (field("type") !== "service_account") fail(`${source}: "type" is not "service_account"`);
for (const name of ["project_id", "client_email", "private_key"]) {
  if (!field(name)) fail(`${source}: missing ${name}`);
}

const key = randomBytes(KEY_LEN);
const nonce = randomBytes(NONCE_LEN);
const cipher = createCipheriv("aes-256-gcm", key, nonce);
cipher.setAAD(AAD);
const sealed = Buffer.concat([nonce, cipher.update(raw), cipher.final(), cipher.getAuthTag()]);

try {
  mkdirSync(outDir, { recursive: true });
  writeFileSync(join(outDir, "fcm.key"), key, { mode: 0o600 });
  writeFileSync(join(outDir, "fcm.sealed"), sealed, { mode: 0o600 });
} catch {
  fail(`cannot write to ${outDir}`);
}
