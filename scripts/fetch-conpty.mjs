// Downloads Microsoft's ConPTY (conpty.dll + OpenConsole.exe) into vendor/conpty/x64.
// The ConPTY built into Windows swallows the mouse-mode requests of TUI apps (ESC[?1000h, ESC[?1006h), so taps and
// clicks never reach them; this newer ConPTY passes them through. portable-pty loads conpty.dll from the exe's dir,
// and crates/hydrod/build.rs copies these files there on every build.
import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const VERSION = "1.25.261109001";
const SHA256 = "3d77f535df848e44225c2a8912ac844fecb23f3057732b639f3034b587496f09";
const URL = `https://api.nuget.org/v3-flatcontainer/microsoft.windows.console.conpty/${VERSION}/microsoft.windows.console.conpty.${VERSION}.nupkg`;
const FILES = {
  "conpty.dll": "runtimes/win-x64/native/conpty.dll",
  "OpenConsole.exe": "build/native/runtimes/x64/OpenConsole.exe",
};

const repo = join(dirname(fileURLToPath(import.meta.url)), "..");
const dest = join(repo, "vendor", "conpty", "x64");

const res = await fetch(URL);
if (!res.ok) throw new Error(`download failed: ${res.status} ${URL}`);
const pkg = Buffer.from(await res.arrayBuffer());
const actual = createHash("sha256").update(pkg).digest("hex");
if (actual !== SHA256) throw new Error(`checksum mismatch for ConPTY ${VERSION}: expected ${SHA256}, got ${actual}`);

const work = mkdtempSync(join(tmpdir(), "hydro-conpty-"));
try {
  const zip = join(work, "pkg.zip");
  writeFileSync(zip, pkg);
  // Windows' own bsdtar reads zip archives; Git's GNU tar earlier on PATH would not.
  const tar = process.platform === "win32" ? join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe") : "tar";
  execFileSync(tar, ["-xf", "pkg.zip", ...Object.values(FILES)], { cwd: work });
  mkdirSync(dest, { recursive: true });
  for (const [name, inner] of Object.entries(FILES)) copyFileSync(join(work, inner), join(dest, name));
} finally {
  rmSync(work, { recursive: true, force: true });
}
// build.rs only watches files that exist; touching it makes the next build copy the new files.
const now = new Date();
utimesSync(join(repo, "crates", "hydrod", "build.rs"), now, now);
console.log(`ConPTY ${VERSION} ready in ${dest}`);
