// Sprite symbol ids (see Sprite.svelte) for agents and file types, as in design/hydro-material/04-system-icons.html.

const AGENTS = new Set(["pi", "claude", "codex", "opencode", "gemini", "aider"]);

/** The icon of an agent kind reported by the daemon; kinds without their own glyph use the generic agent. */
export function agentIcon(kind: string | null | undefined): string {
  const k = (kind ?? "").toLowerCase();
  return AGENTS.has(k) ? `a-${k}` : "i-agent";
}

/** Whole file names that win over their extension. */
const NAMES: Record<string, string> = {
  "package-lock.json": "lock",
  "pnpm-lock.yaml": "lock",
  "bun.lockb": "lock",
  ".gitignore": "git",
  ".gitattributes": "git",
  ".gitmodules": "git",
  ".gitkeep": "git",
};

const EXTENSIONS: Record<string, string> = {
  ts: "ts", tsx: "ts", mts: "ts", cts: "ts",
  js: "js", jsx: "js", mjs: "js", cjs: "js",
  vue: "vue",
  svelte: "svelte",
  rs: "rs",
  py: "py",
  go: "go",
  json: "json", jsonc: "json",
  md: "md", markdown: "md", mdx: "md",
  css: "css", scss: "css", sass: "css", less: "css",
  html: "html", htm: "html",
  toml: "toml",
  yml: "yaml", yaml: "yaml",
  sh: "sh", bash: "sh", zsh: "sh", ps1: "sh", psm1: "sh",
  lock: "lock",
};

/** The icon of a file or folder, chosen by its name first and then by its extension. */
export function fileIcon(path: string, dir = false): string {
  const name = (path.split(/[\/]/).pop() ?? "").toLowerCase();
  if (dir) return name === "src" ? "f-folder-src" : "f-folder";
  const dot = name.lastIndexOf(".");
  const kind = NAMES[name] ?? (dot >= 0 ? EXTENSIONS[name.slice(dot + 1)] : undefined);
  return kind ? `f-${kind}` : "f-file";
}
