// Copies the Firebase console's google-services.json into src-tauri/gen/android/app, where the Google Services
// Gradle plugin reads it. The file is gitignored: it stays with the user, outside the repository.
// Usage: `npm run firebase -- <path to google-services.json>` (default: %USERPROFILE%\.hydro-signing\google-services.json).
import { copyFileSync, existsSync, readFileSync } from "node:fs";
import { homedir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const PACKAGE = "ec.perseo.hydro";
const here = dirname(fileURLToPath(import.meta.url));
const source = resolve(process.argv[2] ?? join(homedir(), ".hydro-signing", "google-services.json"));
const dest = join(here, "..", "src-tauri", "gen", "android", "app", "google-services.json");

if (!existsSync(source)) {
  console.error(`${source} not found; download google-services.json for the Android app ${PACKAGE} from the Firebase console`);
  process.exit(1);
}
let config;
try {
  config = JSON.parse(readFileSync(source, "utf8"));
} catch (e) {
  console.error(`${source} is not valid JSON: ${e.message}`);
  process.exit(1);
}
const packages = (config.client ?? []).map((c) => c?.client_info?.android_client_info?.package_name);
if (!config.project_info?.project_id || !packages.includes(PACKAGE)) {
  console.error(`${source} has no Android client for ${PACKAGE} (found: ${packages.join(", ") || "none"}); register that package in the Firebase project`);
  process.exit(1);
}
copyFileSync(source, dest);
console.log(`${source} -> ${dest}`);
