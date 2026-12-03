// The desktop drawer's compact standard (S3, odd/tasks/desktop-ux-batch.md): a lone "This computer" needs no heading
// row, and every agent sits on one line with the most useful short detail while the full text stays in its tooltip.
// Pure helpers, so the lazy Drawer chunk only wires them up. No value imports: the node tests import this file
// directly (ui-code.md).
import type { AgentActivity } from "./api";

/** Whether one projects-list heading row is drawn. The compact standard drops a lone "This computer" (it names the
 * only machine there is); a WSL distro keeps its heading because it names the distro, and every group beside another
 * machine keeps its own. */
export function showGroupHeading(groupCount: number, distro: string | null): boolean {
  if (groupCount <= 0) return false;
  return !(groupCount === 1 && distro === null);
}

/** The agents section's label: "AGENTS" while the drawer lists a single machine, and "AGENTS · THIS COMPUTER" once
 * there is more than one machine group to tell it apart from. */
export function agentsHeading(machineGroups: number): string {
  return machineGroups > 1 ? "AGENTES · ESTE EQUIPO" : "AGENTES";
}

/** An agent row's one-line detail: what it is doing and how long ago it said so (`ago` is empty without a time), else
 * the console's label. `title` repeats the whole text for the row's tooltip, since the row truncates it with an
 * ellipsis. */
export function agentRowDetail(
  activity: AgentActivity | null | undefined,
  fallback: string,
  ago: string,
): { detail: string; title: string } {
  const text = activity?.text?.trim() || fallback;
  const detail = ago ? `${text} · ${ago}` : text;
  return { detail, title: detail };
}
