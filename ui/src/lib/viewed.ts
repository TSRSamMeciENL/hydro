// The console this page shows, reported on its machine's `/api/events` socket: the daemon keeps one entry per socket,
// answers `GET /api/consoles/viewed` with the distinct ids and streams the set whenever it changes, so an outside app
// can tell which console a person is looking at.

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

/** The frame each machine's events socket last sent; `null` is a socket that has reported nothing yet. */
export type Sent = Record<string, string | null>;

/** One frame to send, on one machine's events socket. */
export interface ViewedMessage {
  machine: string;
  frame: string;
}

/** The page reports on one machine: the one it is on. */
export interface ViewState extends Viewing {
  machine: string | null;
}

/** What the page shows on a machine it is not on: nothing. */
const NO_CONSOLE: Viewing = { consoleId: null, visible: true, focused: true };

/** What to send on each machine's socket now. Only the machine on screen can be showing a console; every other machine
 *  this page holds a socket to reports that it shows none, so switching machines (or hiding, blurring, or a socket
 *  reconnecting) never leaves a stale console reported as viewed. Only what changed since `sent` goes out, and a
 *  socket that has reported nothing yet (`null`) always reports once.
 *
 *  `machines` is the set of machines whose events socket is up: nothing is sent on a socket that is down. */
export function viewedMessages(machines: string[], sent: Sent, state: ViewState): ViewedMessage[] {
  const out: ViewedMessage[] = [];
  for (const machine of machines) {
    const frame = machine === state.machine ? viewedFrame(state) : viewedFrame(NO_CONSOLE);
    if (frame !== (sent[machine] ?? null)) out.push({ machine, frame });
  }
  return out;
}
