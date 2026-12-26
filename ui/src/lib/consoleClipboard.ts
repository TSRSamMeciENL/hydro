// The console's clipboard glue (odd/tasks/remote-clipboard.md): the phone's copy sheet (S2b), pasted images (S1b) and
// files dropped in a browser (drop-files S1), loaded only on a long press, an image paste or a drop.
import { mount, unmount } from "svelte";
import { attachImage, promptPath, typeDropped } from "./attach";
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

/** Uploads files dropped on the console, whatever their type, and types each copy's path (drop-files S1). */
export async function attachDropped(files: File[], token: string, consoleId: string, origin: string, credentials: RequestCredentials, type: (data: string) => void) {
  await typeDropped(files, (file) => attachImage(token, consoleId, file, origin, credentials), type);
}
