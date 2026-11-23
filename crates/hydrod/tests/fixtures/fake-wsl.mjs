// Stand-in for wsl.exe in tests. argv[2] is a scenario directory; every call is appended to calls.jsonl with its
// arguments. `-l -v` prints list.txt in UTF-16LE with a BOM, as wsl.exe does, or, without list.txt, fails like
// wsl.exe on a machine without WSL. Anything else is a console: it prints its arguments and stays open until its
// input ends.
import { appendFileSync, existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [dir, ...args] = process.argv.slice(2);
appendFileSync(join(dir, "calls.jsonl"), JSON.stringify({ args }) + "\n");

const utf16 = (text) => Buffer.concat([Buffer.from([0xff, 0xfe]), Buffer.from(text, "utf16le")]);

if (args.includes("-l")) {
  const list = join(dir, "list.txt");
  if (!existsSync(list)) {
    process.stdout.write(utf16("Windows Subsystem for Linux is not installed.\r\n"));
    process.exit(1);
  }
  process.stdout.write(utf16(readFileSync(list, "utf8")));
  process.exit(0);
}

// A scenario where one file's call hangs: the script's own file never answers, and the call's pid is written for the
// test to check it is killed. It gives up after a while, so a run that does not kill it still ends (and fails,
// rather than hanging the suite). Every other call answers "nothing here".
const path = args[7] ?? "";
if (existsSync(join(dir, "hang.txt")) && path.endsWith("/.hydro/hook.sh")) {
  writeFileSync(join(dir, "hang.pid"), String(process.pid));
  setTimeout(() => process.exit(0), 12_000);
} else if (existsSync(join(dir, "hang.txt"))) {
  process.exit(1);
} else {
  process.stdout.write(`fake-wsl ${JSON.stringify(args)}\r\n`);
  process.stdin.on("data", () => {});
  process.stdin.on("end", () => process.exit(0));
}
