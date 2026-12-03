// The console's context bar (odd/tasks/sidebar-redesign.md S3, artboard design/hydro-sidebar/01 cases 1 and 5-6): the
// branch, a "N changes" button while files are changed, a "#N open" button while the branch has an open or draft pull
// request, then the agent and its activity. On a narrow desktop window the two buttons give way to the
// Terminal · Files · Changes N · History · PRs N switch at the right end of the bar. Plain helpers, no value imports
// (ui-code.md); the bar draws only what Hydro already knows.
import type { PullRequest } from "./api";

export interface ChangesButton {
  count: number;
  text: string;
  label: string;
}

export interface PrButton {
  number: number;
  state: "open" | "draft";
  text: string;
  label: string;
}

/** The pull request of the branch on screen among the space's open ones, drafts included; null without a branch. */
export function openPr(prs: readonly PullRequest[] | null, branch: string | null): PullRequest | null {
  if (!branch || !prs) return null;
  return prs.find((p) => p.state === "open" && p.head === branch) ?? null;
}

/** "7 changes": only while the tree has changed files (a clean tree has no button). */
export function changesButton(n: number | null | undefined): ChangesButton | null {
  if (!n || n < 1) return null;
  const files = `${n} archivo${n === 1 ? "" : "s"}`;
  return { count: n, text: `${n} cambio${n === 1 ? "" : "s"}`, label: `Cambios: ${files}, abrir en el centro` };
}

/** "#42 open" (or "#42 draft"). */
export function prButton(pr: PullRequest | null): PrButton | null {
  if (!pr) return null;
  const state = pr.draft ? "draft" : "open";
  return { number: pr.number, state, text: `#${pr.number} ${state === "draft" ? "borrador" : "abierto"}`, label: `PR #${pr.number}, ${state === "draft" ? "borrador" : "abierto"}` };
}

export interface ContextModel {
  branch: string | null;
  changes: ChangesButton | null;
  pr: PrButton | null;
  /** Whether the two buttons show: a narrow desktop window shows the counts in its mode switch instead. */
  buttons: boolean;
}

export function contextModel(input: {
  changed: number | null;
  prs: readonly PullRequest[] | null;
  branch: string | null;
  narrow: boolean;
}): ContextModel {
  return {
    branch: input.branch,
    changes: changesButton(input.changed),
    pr: prButton(openPr(input.prs, input.branch)),
    buttons: !input.narrow,
  };
}

export type ModeKey = "terminal" | "files" | "changes" | "history" | "prs";

export interface ModeEntry {
  key: ModeKey;
  label: string;
  count: number | null;
}

const badge = (n: number | null | undefined): number | null => (n && n > 0 ? n : null);

/** The narrow desktop's switch (artboard 01 cases 5-6): Changes and PRs carry their counts, so the bar drops its two
 * buttons; nothing shows a zero. */
export function modeEntries(changed: number | null | undefined, prs: number | null | undefined): ModeEntry[] {
  return [
    { key: "terminal", label: "Terminal", count: null },
    { key: "files", label: "Archivos", count: null },
    { key: "changes", label: "Cambios", count: badge(changed) },
    { key: "history", label: "Historial", count: null },
    { key: "prs", label: "PRs", count: badge(prs) },
  ];
}
