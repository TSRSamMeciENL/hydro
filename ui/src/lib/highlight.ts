import { bundledLanguagesInfo, createHighlighter, type BundledLanguage, type Highlighter } from "shiki";
import { createJavaScriptRegexEngine } from "shiki/engine/javascript";
import { escapeHtml } from "./text";

const THEME = "github-dark-default";

let highlighter: Promise<Highlighter> | null = null;

function getHighlighter(): Promise<Highlighter> {
  // The JavaScript regex engine avoids shipping the Oniguruma WebAssembly binary.
  highlighter ??= createHighlighter({ themes: [THEME], langs: [], engine: createJavaScriptRegexEngine() });
  return highlighter;
}

const byName = new Map<string, string>();
for (const info of bundledLanguagesInfo) {
  byName.set(info.id, info.id);
  for (const alias of info.aliases ?? []) byName.set(alias, info.id);
}
const special: Record<string, string> = {
  dockerfile: "docker",
  makefile: "make",
  "cargo.lock": "toml",
  ".gitignore": "shellscript",
  ".env": "shellscript",
};

export function languageFor(path: string): string {
  const name = path.split("/").pop()!.toLowerCase();
  if (special[name]) return special[name];
  const ext = name.includes(".") ? name.split(".").pop()! : "";
  return byName.get(ext) ?? "text";
}

/** Returns one HTML string per line, with tokens colored. */
// Loaded lazily by the viewer, so the terminal-only path never downloads Shiki.
export async function highlightLines(text: string, lang: string): Promise<string[]> {
  const h = await getHighlighter();
  if (lang !== "text" && !h.getLoadedLanguages().includes(lang)) {
    await h.loadLanguage(lang as BundledLanguage);
  }
  const { tokens } = h.codeToTokens(text, { lang: lang as BundledLanguage, theme: THEME });
  return tokens.map((line) =>
    line.map((t) => `<span style="color:${t.color ?? "inherit"}">${escapeHtml(t.content)}</span>`).join(""),
  );
}

