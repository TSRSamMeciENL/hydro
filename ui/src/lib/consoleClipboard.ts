// The console's clipboard glue (odd/tasks/remote-clipboard.md): the phone's copy sheet (S2b) and pasted images (S1b),
// loaded only on a long press or an image paste.
import { mount, unmount } from "svelte";
import { attachImage, promptPath } from "./attach";
import { bufferText, pasted, type Buffer } from "./clipboardContent";
import CopySheet from "./CopySheet.svelte";

/** Opens the sheet over the page with the console's text; closing it removes it. */
export function openCopySheet(term: { buffer: Buffer }) {
  const sheet = mount(CopySheet, { target: document.body, props: { text: bufferText(term.buffer), onclose: () => void unmount(sheet) } });
}

/** Uploads the images among pasted files to the console's machine and types each path, like the phone's attach button. */
export async function attachPasted(files: File[], token: string, consoleId: string, origin: string, credentials: RequestCredentials, type: (data: string) => void) {
  for (const file of pasted({ getData: () => "", files }).images ?? []) type(promptPath(await attachImage(token, consoleId, file, origin, credentials)));
}
