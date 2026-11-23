// Images handed to the agent of a console from the phone; loaded only when the key bar's attach button is used.

/**
 * Uploads one image for a console; hydrod keeps it outside the project and answers with its path on the PC, plus its
 * `/mnt/<drive>/…` path when the console runs WSL, which is the one to type there. `origin` and `credentials` are the
 * machine's (api.ts `remote`/`credentials`): this module imports nothing, so it loads alone.
 */
export async function attachImage(token: string, consoleId: string, file: File, origin = "", credentials: RequestCredentials = "same-origin"): Promise<string> {
  const form = new FormData();
  form.append("file", file, file.name);
  const res = await fetch(`${origin}/api/consoles/${consoleId}/attachments`, {
    method: "POST",
    headers: { Authorization: `Bearer ${token}` },
    body: form,
    credentials,
  });
  const body = await res.json().catch(() => ({ error: res.statusText }));
  if (!res.ok) throw new Error(body.error || `HTTP ${res.status}`);
  return (body.wsl_path ?? body.path) as string;
}

/** The path as one prompt argument, followed by a space so the user can keep typing; never Enter. */
export function promptPath(path: string): string {
  return /\s/.test(path) ? `"${path}" ` : `${path} `;
}
