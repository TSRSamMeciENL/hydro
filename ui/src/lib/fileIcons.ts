// The tree, tab and breadcrumb glyphs, kept out of the first load: importing this module adds their symbols to the page.
// They are the mockup's outline set (design/hydro-floating 01): one folder, one page, and the page with its own mark for
// code, text and settings files. 24 viewBox with no presentation attributes — Icon.svelte inherits fill none,
// currentColor and the 1.6 stroke from app.css `.ic`. The Files menu's actions (new, rename, delete) ride along: Files
// imports this module, so they are there before its first row is drawn.

const SYMBOLS = `<symbol id="i-folder" viewBox="0 0 24 24"><path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9l-.8-1.2A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z"/></symbol>
<symbol id="i-file" viewBox="0 0 24 24"><path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><path d="M14 3v6h6"/></symbol>
<symbol id="i-file-code" viewBox="0 0 24 24"><path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><path d="M14 3v6h6"/><path d="M10 13l-2 2 2 2M14 13l2 2-2 2"/></symbol>
<symbol id="i-file-text" viewBox="0 0 24 24"><path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><path d="M14 3v6h6"/><path d="M8 13h8M8 17h5"/></symbol>
<symbol id="i-file-cog" viewBox="0 0 24 24"><path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><path d="M14 3v6h6"/><circle cx="12" cy="15" r="2"/></symbol>
<symbol id="i-file-plus" viewBox="0 0 24 24"><path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z"/><path d="M14 3v6h6"/><path d="M12 12v6M9 15h6"/></symbol>
<symbol id="i-folder-plus" viewBox="0 0 24 24"><path d="M4 20h16a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.7-.9l-.8-1.2A2 2 0 0 0 7.9 3H4a2 2 0 0 0-2 2v13c0 1.1.9 2 2 2Z"/><path d="M12 10v6M9 13h6"/></symbol>
<!-- The names Files.svelte still calls, each an alias of the glyph above. -->
<symbol id="i-file-add" viewBox="0 0 24 24"><use href="#i-file-plus"/></symbol>
<symbol id="i-folder-add" viewBox="0 0 24 24"><use href="#i-folder-plus"/></symbol>
<symbol id="f-folder" viewBox="0 0 24 24"><use href="#i-folder"/></symbol>
<symbol id="f-file" viewBox="0 0 24 24"><use href="#i-file"/></symbol>
<symbol id="i-edit" viewBox="0 0 24 24"><path d="M12 20h9"/><path d="M16.5 3.5a2.1 2.1 0 0 1 3 3L7 19l-4 1 1-4z"/></symbol>
<symbol id="i-trash" viewBox="0 0 24 24"><path d="M3 6h18M8 6V4h8v2M19 6l-1 14H6L5 6"/></symbol>`;

if (typeof document !== "undefined") {
  document.body.insertAdjacentHTML("beforeend", `<svg width="0" height="0" style="position:absolute" aria-hidden="true">${SYMBOLS}</svg>`);
}

/** Whole file names that win over their extension. */
const NAMES: Record<string, string> = {
  "package-lock.json": "cog",
  "pnpm-lock.yaml": "cog",
  "bun.lockb": "cog",
  ".gitignore": "",
  ".gitattributes": "",
  ".gitmodules": "",
  ".gitkeep": "",
};

/** Extension → the page's own mark: code, text or settings; anything else is the plain page. */
const EXTENSIONS: Record<string, string> = {
  ts: "code", tsx: "code", mts: "code", cts: "code",
  js: "code", jsx: "code", mjs: "code", cjs: "code",
  vue: "code", svelte: "code", rs: "code", py: "code", go: "code",
  sh: "code", bash: "code", zsh: "code", ps1: "code", psm1: "code",
  md: "text", markdown: "text", mdx: "text", txt: "text",
  json: "cog", jsonc: "cog", toml: "cog", yml: "cog", yaml: "cog", lock: "cog",
};

/** The icon of a file or folder, chosen by its name first and then by its extension. */
export function fileIcon(path: string, dir = false): string {
  const name = (path.split(/[\/]/).pop() ?? "").toLowerCase();
  if (dir) return "i-folder";
  const dot = name.lastIndexOf(".");
  const kind = NAMES[name] ?? (dot >= 0 ? EXTENSIONS[name.slice(dot + 1)] : undefined);
  return kind === undefined ? "i-file" : `i-file${kind ? `-${kind}` : ""}`;
}
