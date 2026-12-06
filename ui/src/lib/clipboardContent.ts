// What a console paste carries and the text a phone copies (odd/tasks/remote-clipboard.md S1b, S2b); loaded only
// when an image is pasted or a long press opens the copy sheet, so it stays out of the first load.

type Clip = { getData(type: string): string; files: ArrayLike<File> };

/**
 * What a paste carries: its text, or else its images (a screenshot) to attach like the phone's attach button. Text
 * wins, since a spreadsheet's cells come with a picture of themselves.
 */
export function pasted(data: Clip | null): { text?: string; images?: File[] } {
  if (!data) return {};
  const text = data.getData("text/plain");
  if (text) return { text };
  const images = Array.from(data.files).filter((f) => f.type.startsWith("image/"));
  return images.length ? { images } : {};
}

export type Buffer = { active: { length: number; getLine(i: number): { isWrapped: boolean; translateToString(trim: boolean): string } | undefined } };

/**
 * The console's text for the phone's copy sheet (S2b): rows the terminal wrapped join their line, the empty rows under
 * the last output go, and only the last `max` lines are kept.
 */
export function bufferText(buffer: Buffer, max = 2000): string {
  const lines: string[] = [];
  for (let i = 0; i < buffer.active.length; i++) {
    const line = buffer.active.getLine(i);
    if (!line) continue;
    const text = line.translateToString(true);
    if (line.isWrapped && lines.length) lines[lines.length - 1] += text;
    else lines.push(text);
  }
  while (lines.length && !lines[lines.length - 1].trim()) lines.pop();
  return lines.slice(-max).join("\n");
}
