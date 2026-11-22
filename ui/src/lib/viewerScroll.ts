// What the file viewer shows (phase 13, S7). The spaces list and git status refresh every few seconds and hand the
// viewer a new space object each time; only another file may reload it, since a reload replaces the code and resets
// its scroll to the top.

/** The file on screen: its space id and path, which never contains a newline. */
export const viewKey = (spaceId: string, path: string) => `${spaceId}\n${path}`;

/** Whether the viewer keeps what it shows (and its scroll) instead of loading `next`. */
export const keepsScroll = (shown: string | null, next: string) => shown === next;
