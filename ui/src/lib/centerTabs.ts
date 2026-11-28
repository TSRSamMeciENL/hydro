// The centre's review tabs (odd/tasks/sidebar-redesign.md S3 and S11, artboard design/hydro-sidebar/01 cases 3-4): the
// console's context bar and the right review panel open a diff, a pull request or a commit in the centre, as a tab next
// to the consoles, and its × or Esc returns to the console. Only ever one at a time; the right panel stays a list.
// The console and file tabs keep their own model (tabs.ts); these are the plain helpers App and TabStrip share, with no
// value imports so the node tests can load them (ui-code.md).
export type CenterReview =
  | { view: "changes"; file?: string | null }
  | { view: "pr"; number: number; file?: string | null }
  | { view: "commit"; sha: string; short: string; subject: string };

const CHANGES: CenterReview = { view: "changes" };

/** The tab the context bar's "N changes" button (no file) and the right panel's Cambios (that file) open. */
export const changesTab = (file?: string | null): CenterReview =>
  file ? { view: "changes", file } : CHANGES;

/** The tab the context bar's "#N open" button and the right panel's PRs open: that pull request, by its number, and
 * the file picked inside it, when one was. */
export const prTab = (number: number, file?: string | null): CenterReview =>
  file ? { view: "pr", number, file } : { view: "pr", number };

export interface CommitRef {
  sha: string;
  short: string;
  subject: string;
}

/** The tab the right panel's Historial opens: that commit's own diff, labelled with its short SHA. */
export const commitTab = (c: CommitRef): CenterReview => ({ view: "commit", sha: c.sha, short: c.short, subject: c.subject });

function sameFile(a: { file?: string | null }, b: { file?: string | null }): boolean {
  return (a.file ?? null) === (b.file ?? null);
}

function sameReview(a: CenterReview | null, b: CenterReview): boolean {
  if (!a || a.view !== b.view) return false;
  if (a.view === "commit") return b.view === "commit" && a.sha === b.sha;
  if (a.view === "changes") return b.view === "changes" && sameFile(a, b);
  return b.view === "pr" && a.number === b.number && sameFile(a, b);
}

/** Opens a review tab in place of the one on screen (there is never more than one); the same object when it is that
 * tab already, so nothing re-renders. */
export function openReview(current: CenterReview | null, next: CenterReview): CenterReview {
  return sameReview(current, next) ? current! : next;
}

/** Closing the tab — its ×, or Esc — shows the console again. */
export const closeReviewTab = (): null => null;

/**
 * What an Esc means: with a review tab open it closes it and is consumed (the terminal is not the focus then); with
 * none, Esc belongs to the console and this leaves it alone.
 */
export function escapeReview(current: CenterReview | null): { closed: boolean; review: CenterReview | null } {
  return { closed: current !== null, review: null };
}

export interface ReviewTab {
  label: string;
  title: string;
  icon: string;
  closeLabel: string;
}

/** The tab's label ("Cambios 7", "#42", the commit's short SHA) and its texts; the changed-file count may not be known
 * yet. */
export function reviewTab(r: CenterReview, changed: number | null): ReviewTab {
  if (r.view === "commit") {
    return { label: r.short, title: `${r.short} · ${r.subject}`, icon: "i-history", closeLabel: "Cerrar el commit" };
  }
  if (r.view === "pr") {
    return { label: `#${r.number}`, title: `PR #${r.number}`, icon: "i-pr", closeLabel: `Cerrar el PR #${r.number}` };
  }
  if (changed === null) return { label: "Cambios", title: "Cambios: archivos modificados", icon: "i-diff", closeLabel: "Cerrar cambios" };
  return {
    label: `Cambios ${changed}`,
    title: `Cambios: ${changed} archivo${changed === 1 ? "" : "s"} modificado${changed === 1 ? "" : "s"}`,
    icon: "i-diff",
    closeLabel: "Cerrar cambios",
  };
}
