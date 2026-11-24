// Stand-in for the gh CLI in tests. argv[2] is a scenario directory holding responses.json; every call is appended
// to calls.jsonl with its arguments and stdin. Mirrors gh api: GET unless -X or fields/--input say otherwise, the
// response body on stdout, and on HTTP errors "gh: <reason> (HTTP <status>)" on stderr with exit code 1.
import { appendFileSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [dir, ...args] = process.argv.slice(2);
const stdin = args.includes("--input") ? readFileSync(0, "utf8") : null;
appendFileSync(join(dir, "calls.jsonl"), JSON.stringify({ args, stdin }) + "\n");
const scenario = JSON.parse(readFileSync(join(dir, "responses.json"), "utf8"));
// A call that never answers, for a bounded while so a run that does not kill it still ends: its pid is written for the
// test to check it is killed.
if (scenario.__hang) {
  writeFileSync(join(dir, "hang.pid"), String(process.pid));
  setTimeout(() => process.exit(1), 30_000);
  // Suspending the module body keeps the timer (and so the process) alive instead of answering.
  await new Promise(() => {});
} else if (scenario.__fail) {
  process.stderr.write(scenario.__fail.stderr);
  process.exit(scenario.__fail.code ?? 1);
}

let method = null;
let endpoint = null;
let accept = "";
for (let i = 0; i < args.length; i++) {
  const a = args[i];
  if (a === "api") continue;
  if (a === "-X" || a === "--method") method = args[++i];
  else if (a === "-H" || a === "--header") {
    const h = args[++i];
    if (/^accept:/i.test(h)) accept = h.slice(7).trim();
  } else if (a === "-f" || a === "-F" || a === "--raw-field" || a === "--field" || a === "--input") i++;
  else if (!a.startsWith("-")) endpoint = a;
}
method ??= args.some((a) => ["-f", "-F", "--input"].includes(a)) ? "POST" : "GET";

const key = `${method} ${endpoint}${accept.includes("diff") ? " diff" : ""}`;
const res = scenario[key] ?? { status: 404, reason: "Not Found", body: { message: "Not Found" } };
const status = res.status ?? 200;
const body = typeof res.body === "string" ? res.body : JSON.stringify(args.includes("--slurp") ? [res.body] : res.body);
process.stdout.write(body);
if (status >= 400) {
  process.stderr.write(`gh: ${res.reason ?? "Error"} (HTTP ${status})\n`);
  process.exit(1);
}
