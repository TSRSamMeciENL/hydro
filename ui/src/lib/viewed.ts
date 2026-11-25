// The console this page shows, reported on its machine's `/api/events` socket: the daemon keeps one entry per socket,
// answers `GET /api/consoles/viewed` with the distinct ids and streams the set whenever it changes, so another screen
// (an app such as Notch) can tell which console a person is looking at.

/** What the page shows: the console on screen, and whether its document is visible and focused. */
export interface Viewing {
  consoleId: string | null;
  visible: boolean;
  focused: boolean;
}

/** The console to report: the one on screen only while the document is visible and focused; null when it is hidden,
 *  blurred or shows no console. */
export function viewedConsole(v: Viewing): string | null {
  return v.visible && v.focused ? v.consoleId : null;
}

/** The frame a client sends on `/api/events`: `{"type":"viewed","console_id":"<id>"|null}`. */
export function viewedFrame(v: Viewing): string {
  return JSON.stringify({ type: "viewed", console_id: viewedConsole(v) });
}

/** What to send now: the frame when it differs from `sent`, the frame this socket sent last; `null` (a socket that has
 *  not reported yet) always sends, so every new socket reports once. */
export function viewedChange(sent: string | null, v: Viewing): string | null {
  const frame = viewedFrame(v);
  return frame === sent ? null : frame;
}
