// Sprite symbol ids (see Sprite.svelte) for agents, as in design/hydro-material/04-system-icons.html; file types are in
// fileIcons.ts.

const AGENTS = new Set(["pi", "claude", "codex", "opencode", "gemini", "aider"]);

/** The icon of an agent kind reported by the daemon; kinds without their own glyph use the generic agent. */
export function agentIcon(kind: string | null | undefined): string {
  const k = (kind ?? "").toLowerCase();
  return AGENTS.has(k) ? `a-${k}` : "i-agent";
}
