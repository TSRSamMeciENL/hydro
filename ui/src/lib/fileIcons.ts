// File-type icons, kept out of the first load: importing this module adds their sprite symbols to the page (the
// generic file and folder ones stay in Sprite.svelte). The Files tree's action glyphs (new file/folder, rename,
// delete) ride along: Files imports this module, so they are there before its first row is drawn.

const SYMBOLS = `<symbol id="f-ts" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#3178C6"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#fff">TS</text></symbol>
<symbol id="f-js" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#F0DB4F"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#2b2600">JS</text></symbol>
<symbol id="f-rs" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#C4643A"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#fff">RS</text></symbol>
<symbol id="f-py" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#3776AB"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#fff">PY</text></symbol>
<symbol id="f-go" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#00ADD8"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#fff">GO</text></symbol>
<symbol id="f-md" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#4F7CAC"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="8.5" fill="#fff">M↓</text></symbol>
<symbol id="f-json" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#C9A227"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#231c00">&#123; &#125;</text></symbol>
<symbol id="f-css" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#2965F1"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="12" fill="#fff">#</text></symbol>
<symbol id="f-html" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#E44D26"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="8" fill="#fff">&lt;/&gt;</text></symbol>
<symbol id="f-toml" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#8B5E3C"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="8.5" fill="#fff">TO</text></symbol>
<symbol id="f-yaml" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#B83C4A"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="7" fill="#fff">YML</text></symbol>
<symbol id="f-sh" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#3E4A3D"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#9EE09E">$_</text></symbol>
<symbol id="f-vue" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#1E2B26"/><path d="M5 6h3.5L12 12l3.5-6H19l-7 12z" fill="#41B883"/><path d="M8.5 6H11l1 1.8L13 6h2.5L12 12z" fill="#35495E"/></symbol>
<symbol id="f-svelte" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#FF3E00"/><path d="M15.5 7.5c-1.6-1.4-4.3-1-5.6.7l-1.6 2c-1 1.4-.6 3.3.9 4.2M8.5 16.5c1.6 1.4 4.3 1 5.6-.7l1.6-2c1-1.4.6-3.3-.9-4.2" stroke="#fff" stroke-width="1.8" fill="none" stroke-linecap="round"/></symbol>
<symbol id="f-lock" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#4A4F57"/><path d="M8.5 11V9a3.5 3.5 0 0 1 7 0v2M7.5 11h9v6.5h-9z" stroke="#E1E2E8" stroke-width="1.6" fill="none" stroke-linejoin="round"/></symbol>
<symbol id="f-folder-src" viewBox="0 0 24 24"><path d="M2.5 6.5A1.5 1.5 0 0 1 4 5h5.2l2 2H20a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 20 19H4a1.5 1.5 0 0 1-1.5-1.5z" fill="#4CAF7A"/><path d="M10 11.5l-2 2 2 2M14 11.5l2 2-2 2" stroke="#fff" stroke-width="1.5" fill="none" stroke-linecap="round"/></symbol>
<symbol id="i-file-add" viewBox="0 0 24 24"><path d="M13 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V9zM13 3v6h6M12 12v6M9 15h6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>
<symbol id="i-folder-add" viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM12 10v6M9 13h6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>
<symbol id="i-edit" viewBox="0 0 24 24"><path d="M4 20h4L19 9a2.8 2.8 0 0 0-4-4L4 16zM13.5 6.5l4 4" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>
<symbol id="i-trash" viewBox="0 0 24 24"><path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>`;

if (typeof document !== "undefined") {
  document.body.insertAdjacentHTML("beforeend", `<svg width="0" height="0" style="position:absolute" aria-hidden="true">${SYMBOLS}</svg>`);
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
