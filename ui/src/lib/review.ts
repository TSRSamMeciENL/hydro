// The review views and the Processes page as plain data (design/hydro-material/01-desktop-workspace.html,
// 02-desktop-review.html): changed-file rows, agents behind commits and console status chips.
import type { CommitInfo, ConsoleProcess } from "./api";

/** A changed file as its folder (muted, with the trailing slash) and its name. */
export function splitPath(path: string): { dir: string; name: string } {
  const i = path.lastIndexOf("/");
  return { dir: path.slice(0, i + 1), name: path.slice(i + 1) };
}

const AGENT_WORDS = ["pi", "claude", "codex", "opencode", "gemini", "aider"];

function agentIn(name: string): string | null {
  const words = name.toLowerCase().split(/[^a-z0-9]+/);
  return AGENT_WORDS.find((a) => words.includes(a)) ?? null;
}

/** The agent kind that wrote a commit: its author, else a `Co-Authored-By:` trailer naming one. */
export function commitAgent(c: CommitInfo): string | null {
  const own = agentIn(c.author);
  if (own) return own;
  for (const m of c.body.matchAll(/^co-authored-by:\s*([^<\n]*)/gim)) {
    const kind = agentIn(m[1]);
    if (kind) return kind;
  }
  return null;
}

export type ConsoleStatus = "working" | "waiting" | "starting" | "idle" | "error" | "exited";

/** The chip of a console: an agent's own state wins over output activity (output in the last 5 s). */
export function consoleStatus(c: ConsoleProcess): ConsoleStatus {
  if (c.exited) return "exited";
  if (c.agent) return c.agent.state;
  return c.idle_secs !== null && c.idle_secs < 5 ? "working" : "idle";
}

/** The text of a console's chip on the Processes page. */
export function consoleLabel(c: ConsoleProcess): string {
  const status = consoleStatus(c);
  if (status === "waiting") return "Te necesita";
  if (status === "error") return "Error";
  if (status === "starting") return "Iniciando";
  if (status === "idle" && c.agent) return "Inactivo";
  return idleLabel(c);
}

export function idleLabel(c: ConsoleProcess): string {
  if (c.exited) return "finalizada";
  if (c.idle_secs === null) return "aún sin salida";
  const s = c.idle_secs;
  if (s < 5) return "activa ahora";
  if (s < 60) return `en silencio ${s} s`;
  if (s < 3600) return `en silencio ${Math.floor(s / 60)} min`;
  return `en silencio ${Math.floor(s / 3600)} h`;
}
