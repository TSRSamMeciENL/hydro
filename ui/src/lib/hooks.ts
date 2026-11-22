// Hook health per agent, loaded only once a daemon reports it (`AgentInfo.hooks`), so its texts stay out of the
// first load.
import type { AgentInfo } from "./api";

/** How long a silent agent that is still starting may take to load its hooks before it counts as not reporting. */
export const HOOK_GRACE = 30_000;

/** reporting / silent (not reporting) / pending (silent, still starting, within the grace); null when unknown. */
export type HookHealth = "reporting" | "silent" | "pending" | null;

/** When this page first saw each console's agent, for the starting grace. */
const SEEN = new Map<string, number>();

/** How `a`'s hooks are doing; `key` names the console (its grace counts from when it was first seen). */
export function hookHealth(a: AgentInfo | null | undefined, key: string, now: number, seen = SEEN): HookHealth {
  if (!a?.hooks) return null;
  if (!seen.has(key)) seen.set(key, now);
  if (a.hooks === "reporting") return "reporting";
  return a.state !== "starting" || now - seen.get(key)! >= HOOK_GRACE ? "silent" : "pending";
}

/** The tooltip line; empty while it is not known yet. */
export const hookTip = (h: HookHealth) =>
  h === "reporting" ? "Reporting through hooks" : h === "silent" ? "Not reporting through hooks — state is guessed from the terminal" : "";

/** "reporting" / "not reporting" for the Processes and Settings lists. */
export const hookWords = (h: HookHealth) =>
  h === "reporting" ? "reporting" : h === "silent" ? "not reporting" : h === "pending" ? "checking…" : "unknown";

/** The agent row's "no hooks" marker: shown once a silent agent is past its starting grace. */
export const silent = (a: AgentInfo, key: string, now: number) => hookHealth(a, key, now) === "silent";

/** The agent tooltip's hooks line. */
export const tip = (a: AgentInfo, key: string, now: number) => hookTip(hookHealth(a, key, now));
