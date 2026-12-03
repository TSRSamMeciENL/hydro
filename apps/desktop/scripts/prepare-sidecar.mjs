// Copies the release hydrod into src-tauri/binaries with the host triple Tauri expects for an external binary.
// Build it first: `cargo build --release -p hydrod` at the repository root. The release build is read from cargo's own
// target directory (`cargo metadata`), so a `CARGO_TARGET_DIR` or a `build.target-dir` in `.cargo/config.toml` is honoured.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const root = resolve(here, "../../..");
const ext = process.platform === "win32" ? ".exe" : "";
const triple = execFileSync("rustc", ["--print", "host-tuple"], { encoding: "utf8" }).trim();
const meta = JSON.parse(
  execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], { cwd: root, encoding: "utf8", maxBuffer: 64 << 20 }),
);
const source = join(meta.target_directory, "release", `hydrod${ext}`);
if (!existsSync(source)) {
  console.error(`${source} not found; run \`cargo build --release -p hydrod\` at the repository root`);
  process.exit(1);
}
const dest = join(here, "..", "src-tauri", "binaries", `hydrod-${triple}${ext}`);
mkdirSync(dirname(dest), { recursive: true });
copyFileSync(source, dest);
console.log(`${source} -> ${dest}`);
