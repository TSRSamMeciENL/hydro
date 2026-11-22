// Generates the app icons from icons-src (brand mark 14, design/hydro-brand/14-chorro-de-salida.html) into
// src-tauri/icons of the app it runs in (`npm run icons` in apps/desktop or apps/mobile).
//
// `tauri icon` renders every size from one source, so the small sizes would be downscales of the 512 master. This
// script runs it for the full set (and, in apps/mobile, the Android adaptive layers), then rebuilds icon.ico with the
// hand-tuned masters: 16 px from hydro-16.svg, 24 and 32 px from hydro-24.svg, 48/64/256 from the 512 master. In
// apps/mobile it also renders the legacy (pre API 26) ic_launcher and ic_launcher_round from the adaptive layers.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const src = resolve(dirname(fileURLToPath(import.meta.url)), "../icons-src");
const app = process.cwd();
const icons = join(app, "src-tauri", "icons");
const android = join(app, "src-tauri", "gen", "android", "app", "src", "main", "res");
const cli = join(app, "node_modules", "@tauri-apps", "cli", "tauri.js");

const tauri = (...args) => execFileSync(process.execPath, [cli, ...args], { cwd: app, stdio: "inherit" });

// Renders `svg` at each size to <dir>/<size>x<size>.png with the same rasterizer `tauri icon` uses.
const render = (svg, sizes, dir) => tauri("icon", join(src, svg), "-p", sizes.join(","), "-o", dir);

// An ICO whose entries are PNGs (Windows Vista and later), smallest first.
function ico(entries) {
  const head = Buffer.alloc(6 + 16 * entries.length);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(entries.length, 4);
  let offset = head.length;
  entries.forEach(({ size, png }, i) => {
    const at = 6 + 16 * i;
    head[at] = size % 256;
    head[at + 1] = size % 256;
    head.writeUInt16LE(1, at + 4);
    head.writeUInt16LE(32, at + 6);
    head.writeUInt32LE(png.length, at + 8);
    head.writeUInt32LE(offset, at + 12);
    offset += png.length;
  });
  return Buffer.concat([head, ...entries.map((e) => e.png)]);
}

tauri("icon", join(src, "icons.json"), "-o", icons);

const tmp = mkdtempSync(join(tmpdir(), "hydro-icons-"));
try {
  render("hydro-16.svg", [16], join(tmp, "16"));
  render("hydro-24.svg", [24, 30, 32], join(tmp, "24"));
  render("hydro.svg", [48, 64, 256], join(tmp, "512"));
  const png = (master, size) => readFileSync(join(tmp, master, `${size}x${size}.png`));
  writeFileSync(
    join(icons, "icon.ico"),
    ico([
      { size: 16, png: png("16", 16) },
      { size: 24, png: png("24", 24) },
      { size: 32, png: png("24", 32) },
      { size: 48, png: png("512", 48) },
      { size: 64, png: png("512", 64) },
      { size: 256, png: png("512", 256) },
    ]),
  );
  copyFileSync(join(tmp, "24", "32x32.png"), join(icons, "32x32.png"));
  copyFileSync(join(tmp, "24", "30x30.png"), join(icons, "Square30x30Logo.png"));

  if (existsSync(android)) {
    const dpi = { mdpi: 48, hdpi: 72, xhdpi: 96, xxhdpi: 144, xxxhdpi: 192 };
    for (const [svg, name] of [["android-legacy-square.svg", "ic_launcher"], ["android-legacy-round.svg", "ic_launcher_round"]]) {
      const dir = join(tmp, name);
      render(svg, Object.values(dpi), dir);
      for (const [density, size] of Object.entries(dpi)) {
        copyFileSync(join(dir, `${size}x${size}.png`), join(android, `mipmap-${density}`, `${name}.png`));
      }
    }
  }
} finally {
  rmSync(tmp, { recursive: true, force: true });
}
