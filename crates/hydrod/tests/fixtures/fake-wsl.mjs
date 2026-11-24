// Stand-in for wsl.exe in tests. argv[2] is a scenario directory; every call is appended to calls.jsonl with its
// arguments. `-l -v` prints list.txt in UTF-16LE with a BOM, as wsl.exe does, or, without list.txt, fails like
// wsl.exe on a machine without WSL. Anything else is a console: it prints its arguments and stays open until its
// input ends.
import { appendFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [dir, ...args] = process.argv.slice(2);
appendFileSync(join(dir, "calls.jsonl"), JSON.stringify({ args }) + "\n");

const CRLF = Buffer.from([13, 10]);
const utf16 = (text) => Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from(text, "utf16le")]);
const line = (text) => Buffer.concat([Buffer.from(text, "utf8"), CRLF]);

// Scenarios that hang, each for a bounded while so a run that does not kill the call still ends (and fails, rather
// than hanging the suite). Their pid is written for the test to check they are killed.
//   hang-list.txt: listing the distros (`-l`) never answers.
//   hang.txt:     the call for the script's own file never answers; every other call answers "nothing here".
//   hang-all.txt: every call but a list never answers (a distro whose files, or anything else, never answer).
const path = args[7] ?? "";
if (existsSync(join(dir, "hang-list.txt")) && args.includes("-l")) {
  writeFileSync(join(dir, "hang-list.pid"), String(process.pid));
  setTimeout(() => process.exit(0), 60_000);
} else if (existsSync(join(dir, "hang-all.txt")) && !args.includes("-l")) {
  writeFileSync(join(dir, "hang-all.pid"), String(process.pid));
  setTimeout(() => process.exit(1), 30_000);
} else if (existsSync(join(dir, "hang.txt")) && path.endsWith("/.hydro/hook.sh")) {
  writeFileSync(join(dir, "hang.pid"), String(process.pid));
  setTimeout(() => process.exit(0), 12_000);
} else if (args.includes("-c") && (args.at(-1) ?? "").includes("/proc/[0-9]*") && existsSync(join(dir, "probe.txt"))) {
  // The daemon's probe (`assets/wsl-probe.sh`): the scenario's own answer, one line per process.
  process.stdout.write(readFileSync(join(dir, "probe.txt")));
  process.exit(0);
} else if (args.includes("-l")) {
  // Listing works even in the hang scenario: only the script's own file hangs there.
  const list = join(dir, "list.txt");
  if (!existsSync(list)) {
    process.stdout.write(utf16("Windows Subsystem for Linux is not installed." + String.fromCharCode(13, 10)));
    process.exit(1);
  }
  process.stdout.write(utf16(readFileSync(list, "utf8")));
  process.exit(0);
} else if (existsSync(join(dir, "hang.txt"))) {
  process.exit(1);
} else {
  process.stdout.write(line(`fake-wsl ${JSON.stringify(args)}`));
  process.stdin.on("data", () => {});
  process.stdin.on("end", () => process.exit(0));
}
