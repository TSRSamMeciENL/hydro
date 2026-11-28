// The centre's review tabs (odd/tasks/sidebar-redesign.md S3, artboard design/hydro-sidebar/01 cases 3-4): the console's
// context bar opens the changed files and the branch's pull request in the centre, as tabs next to the consoles, and
// their × or Esc returns to the console. The console and file tabs keep their own model (tabs.ts); these are the plain
// helpers App and TabStrip share, with no value imports so the node tests can load them (ui-code.md).
export type CenterReview = { view: "changes" } | { view: "pr"; number: number };

const CHANGES: CenterReview = { view: "changes" };

/** The tab the context bar's "N changes" button opens. */
export const changesTab = (): CenterReview => CHANGES;

/** The tab the context bar's "#N open" button opens: that pull request, by its number. */
export const prTab = (number: number): CenterReview => ({ view: "pr", number });

function sameReview(a: CenterReview | null, b: CenterReview): boolean {
  if (!a || a.view !== b.view) return false;
  if (a.view === "changes") return true;
  return b.view === "pr" && a.number === b.number;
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

/** The tab's label ("Changes 7", "#42") and its texts; the changed-file count may not be known yet. */
export function reviewTab(r: CenterReview, changed: number | null): ReviewTab {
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
