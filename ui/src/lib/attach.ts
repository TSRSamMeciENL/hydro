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

/**
 * Files dropped on a console (desktop app): their full paths typed as one argument each, like Windows Terminal does.
 * A WSL console gets the path the distro sees (`/mnt/<drive>/…`, or the Linux path of a `\\wsl.localhost\<distro>\…`
 * file); a path WSL has no name for (a network share) is typed as it is.
 */
export function dropText(paths: readonly string[], wsl = false): string {
  return paths.map((p) => promptPath(wsl ? wslPath(p) : p)).join("");
}

function wslPath(path: string): string {
  const p = path.replace(/^\\\\\?\\/, "");
  const drive = /^([a-zA-Z]):(?:\\(.*))?$/.exec(p);
  if (drive) return `/mnt/${drive[1].toLowerCase()}/${(drive[2] ?? "").replace(/\\/g, "/")}`.replace(/\/$/, "") || "/";
  const share = /^\\\\(?:wsl\.localhost|wsl\$)\\[^\\]+(\\.*)?$/i.exec(p);
  if (share) return (share[1] ?? "").replace(/\\/g, "/") || "/";
  return path;
}
