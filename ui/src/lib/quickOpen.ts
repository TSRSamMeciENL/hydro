// Quick open (Ctrl+P, artboard 08 state 14): a fuzzy search over the project's file list (`GET /spaces/{id}/files`).
// Lazy: App loads this module on the desktop for the shortcut decision; QuickOpen.svelte uses the rest.

/** A matched stretch of a path, `[start, end)`. */
export type Range = [number, number];
export interface Match { score: number; ranges: Range[] }
export interface Row { path: string; ranges: Range[]; recent: boolean }
/** A project's file list as the daemon gave it, kept per space (`fresh`). */
export interface Listing { space: string; all: boolean; at: number; files: string[]; truncated: boolean }

/** Rows drawn at once: typing narrows the list, scrolling 20 000 rows would not help. */
export const MAX_ROWS = 60;
/** How long a fetched list is reused in the same space. */
export const MAX_AGE = 30_000;

// Scores as in fzy: a char after a separator or a camelCase hump counts more, gaps cost a little.
const CONSECUTIVE = 1;
const SLASH = 0.9;
const WORD = 0.8;
const CAPITAL = 0.7;
const DOT = 0.6;
const GAP_LEADING = -0.005;
const GAP_TRAILING = -0.005;
const GAP_INNER = -0.01;
/** A match inside the file name ranks over any match that needs the folders. */
const IN_NAME = 1000;

function bonus(prev: string, ch: string): number {
  if (prev === "/" || prev === "\\") return SLASH;
  if (prev === "-" || prev === "_" || prev === " ") return WORD;
  if (prev === ".") return DOT;
  if (prev >= "a" && prev <= "z" && ch >= "A" && ch <= "Z") return CAPITAL;
  return 0;
}

/** Rows reused while scoring a whole list: bonuses, then two D/M row pairs. */
let pool = new Float64Array(0);

/**
 * The best alignment of `q` in `text` (already case-folded when the search ignores case); null if none. Only `keep`
 * keeps every row, to walk back to the positions: scoring the whole list reuses two rows.
 */
function align(q: string, text: string, orig: string, keep: boolean): { score: number; at: number[] } | null {
  const m = q.length;
  const n = text.length;
  let j = 0;
  for (let i = 0; i < m; i++, j++) {
    j = text.indexOf(q[i], j);
    if (j < 0) return null;
  }
  if (pool.length < 5 * n) pool = new Float64Array(5 * n);
  const bonuses = pool.subarray(0, n);
  for (let k = 0; k < n; k++) bonuses[k] = bonus(k ? orig[k - 1] : "/", orig[k]);
  // D: best score ending with q[i] matched at text[j]; M: best score of q[0..i] within text[0..j].
  const D: Float64Array[] = [];
  const M: Float64Array[] = [];
  for (let i = 0; i < m; i++) {
    const slot = (1 + (i % 2) * 2) * n;
    const d = keep ? new Float64Array(n) : pool.subarray(slot, slot + n);
    const row = keep ? new Float64Array(n) : pool.subarray(slot + n, slot + 2 * n);
    const gap = i === m - 1 ? GAP_TRAILING : GAP_INNER;
    let prev = -Infinity;
    for (let k = 0; k < n; k++) {
      if (q[i] === text[k]) {
        let s = -Infinity;
        if (i === 0) s = k * GAP_LEADING + bonuses[k];
        else if (k > 0) s = Math.max(M[i - 1][k - 1] + bonuses[k], D[i - 1][k - 1] + CONSECUTIVE);
        d[k] = s;
        prev = row[k] = Math.max(s, prev + gap);
      } else {
        d[k] = -Infinity;
        prev = row[k] = prev + gap;
      }
    }
    D.push(d);
    M.push(row);
  }
  if (!keep) return { score: M[m - 1][n - 1], at: [] };
  // Walk back through the matrices for the positions of the best score.
  const at = new Array<number>(m);
  let required = false;
  j = n - 1;
  for (let i = m - 1; i >= 0; i--) {
    for (; j >= 0; j--) {
      if (D[i][j] !== -Infinity && (required || D[i][j] === M[i][j])) {
        required = i > 0 && j > 0 && M[i][j] === D[i - 1][j - 1] + CONSECUTIVE;
        at[i] = j--;
        break;
      }
    }
  }
  return { score: M[m - 1][n - 1], at };
}

/** Consecutive positions merged into ranges. */
function toRanges(at: number[], offset: number): Range[] {
  const out: Range[] = [];
  for (const p of at) {
    const last = out.at(-1);
    if (last && last[1] === p + offset) last[1]++;
    else out.push([p + offset, p + offset + 1]);
  }
  return out;
}

/**
 * Whether `query` is a subsequence of `path`, and how well it fits: consecutive characters, word and folder starts and
 * camelCase humps score; a match inside the file name beats any that needs the folders. Smart case: a query with an
 * uppercase letter matches case exactly, else case is ignored. Spaces in the query are ignored.
 */
export function fuzzyMatch(query: string, path: string): Match | null {
  return matchWith(prepare(query), path, true);
}

interface Query { q: string; exact: boolean }

function prepare(query: string): Query {
  const raw = query.replace(/\s+/g, "");
  const exact = raw !== raw.toLowerCase();
  return { q: exact ? raw : raw.toLowerCase(), exact };
}

function matchWith({ q, exact }: Query, path: string, keep: boolean): Match | null {
  if (!q) return { score: 0, ranges: [] };
  const text = exact ? path : path.toLowerCase();
  const start = path.lastIndexOf("/") + 1;
  if (!q.includes("/")) {
    const inName = align(q, text.slice(start), path.slice(start), keep);
    if (inName) return { score: inName.score + IN_NAME, ranges: toRanges(inName.at, start) };
  }
  const whole = align(q, text, path, keep);
  return whole && { score: whole.score, ranges: toRanges(whole.at, 0) };
}

/**
 * The rows for `query`: best match first, the shorter path on equal scores, then the list's order. An empty query lists
 * `recent` (the open files, newest first) and then the rest of the list. `matches` counts every row before the cap.
 */
export function search(files: string[], query: string, recent: string[], limit = MAX_ROWS): { rows: Row[]; matches: number } {
  if (!query.trim()) {
    const seen = new Set(recent);
    const rows = [...recent.map((path) => ({ path, ranges: [], recent: true })), ...files.filter((p) => !seen.has(p)).map((path) => ({ path, ranges: [], recent: false }))];
    return { rows: rows.slice(0, limit), matches: rows.length };
  }
  const hits: { path: string; m: Match; i: number }[] = [];
  const q = prepare(query);
  files.forEach((path, i) => {
    const m = matchWith(q, path, false);
    if (m) hits.push({ path, m, i });
  });
  hits.sort((a, b) => b.m.score - a.m.score || a.path.length - b.path.length || a.i - b.i);
  const open = new Set(recent);
  // Positions only for the rows drawn.
  const rows = hits.slice(0, limit).map((h) => ({ path: h.path, ranges: matchWith(q, h.path, true)!.ranges, recent: open.has(h.path) }));
  return { rows, matches: hits.length };
}

/** The file name, its folder ("" at the project root) and where the name starts in the path. */
export function splitPath(path: string): { name: string; folder: string; start: number } {
  const i = path.lastIndexOf("/");
  return { name: path.slice(i + 1), folder: i > 0 ? path.slice(0, i) : "", start: i + 1 };
}

/** `text` (which starts at `offset` in the path) cut into matched and unmatched pieces for the highlight. */
export function pieces(text: string, ranges: Range[], offset: number): { text: string; hit: boolean }[] {
  const out: { text: string; hit: boolean }[] = [];
  const push = (from: number, to: number, hit: boolean) => {
    if (to > from) out.push({ text: text.slice(from, to), hit });
  };
  let at = 0;
  for (const [s, e] of ranges) {
    const from = Math.max(s - offset, at);
    const to = Math.min(e - offset, text.length);
    if (to <= from) continue;
    push(at, from, false);
    push(from, to, true);
    at = to;
  }
  push(at, text.length, false);
  return out;
}

/** The centre's file tabs as recent files: the one on screen, then the others from the newest tab. */
export function recentFiles(c: { files: string[]; file: string | null }): string[] {
  const rest = [...c.files].reverse();
  return c.file === null ? rest : [c.file, ...rest.filter((p) => p !== c.file)];
}

/** Lists fetched this session, per space. */
export const listings = new Map<string, Listing>();

/** Whether a fetched list still answers: same space and ignored-files setting, younger than `MAX_AGE`. */
export function fresh(l: Listing | undefined, space: string, all: boolean, now: number): boolean {
  return !!l && l.space === space && l.all === all && now - l.at < MAX_AGE;
}

/** The answer of `GET /spaces/{id}/files` for one space: the whole listing, or the matches of a name search (`?q=`). */
export interface FileList { files: string[]; truncated?: boolean; ignored?: string[] }

/** Shortest typed text worth asking the daemon for: one letter would match half the project. */
export const SEARCH_MIN = 2;
/** How long typing waits before the daemon's name search is asked. */
export const SEARCH_WAIT = 150;

/** The files a search box sees: the listing this client already holds plus the matches the daemon found past the
 * listing cap, each path once. The ranking stays local (`search`). */
export function mergeFiles(listing: string[], found: string[] = []): string[] {
  if (!found.length) return listing;
  const held = new Set(listing);
  return [...listing, ...found.filter((path) => !held.has(path))];
}

/** The daemon's name search over the whole space: the same route and ignored-files switch as the listing, `q=` instead
 * of the capped list. */
export function searchUrl(space: string, q: string, all: boolean): string {
  return `/spaces/${space}/files?q=${encodeURIComponent(q)}${all ? "&all=1" : ""}`;
}

/** What the daemon answered for the text in a search box, and whether it is still on its way. */
export interface Remote {
  /** The typed text (trimmed) this answer belongs to; "" when there is none. */
  q: string;
  files: string[];
  /** The matches git ignores, to mark them as the tree does ("ignorado"). */
  ignored: Set<string>;
  truncated: boolean;
  loading: boolean;
  /** The failure, as the API client threw it: the caller formats it (`errorMessage`). */
  error: unknown;
}

export function idleRemote(): Remote {
  return { q: "", files: [], ignored: new Set(), truncated: false, loading: false, error: null };
}

/**
 * The `?q=` name search as a search box types: waits `SEARCH_WAIT` after the last keystroke, asks once, and drops an
 * answer that is not the newest (a slower earlier request never lands on later text). Fewer than `SEARCH_MIN`
 * characters ask nothing and drop the answer: the local filter over the listing is what answers then.
 */
export function remoteSearch(opts: {
  ask: (q: string) => Promise<FileList>;
  onchange: (r: Remote) => void;
  /** The debounce; returns its cancel. Tests replace it to time their own typing. */
  wait?: (run: () => void) => () => void;
}): { update(text: string): void; stop(): void } {
  const wait = opts.wait ?? ((run: () => void) => {
    const timer = setTimeout(run, SEARCH_WAIT);
    return () => clearTimeout(timer);
  });
  let cancel: (() => void) | null = null;
  let seq = 0;
  return {
    update(text: string) {
      const q = text.trim();
      cancel?.();
      cancel = null;
      const mine = ++seq;
      if (q.length < SEARCH_MIN) {
        opts.onchange(idleRemote());
        return;
      }
      opts.onchange({ ...idleRemote(), q, loading: true });
      cancel = wait(() => {
        cancel = null;
        opts.ask(q).then(
          (r) => mine === seq && opts.onchange({ q, files: r.files, ignored: new Set(r.ignored ?? []), truncated: r.truncated === true, loading: false, error: null }),
          (error) => mine === seq && opts.onchange({ ...idleRemote(), q, error }),
        );
      });
    },
    stop() {
      cancel?.();
      cancel = null;
      seq++;
    },
  };
}

/**
 * The project's file list for `space`, with ignored files too while `all`: the one quick open searches, and the one the
 * Files panel's filter searches, so both see the same files and share the cache. A list younger than `MAX_AGE` with the
 * same setting answers without a request; `ask` is the API call (`GET /spaces/{id}/files[?all=1]`).
 */
export async function loadListing(
  ask: (path: string) => Promise<FileList>,
  space: string,
  all: boolean,
): Promise<Listing> {
  const cached = listings.get(space);
  if (fresh(cached, space, all, Date.now())) return cached!;
  const r = await ask(`/spaces/${space}/files${all ? "?all=1" : ""}`);
  const l: Listing = { space, all, at: Date.now(), files: r.files, truncated: r.truncated === true };
  listings.set(space, l);
  return l;
}

export function footer(count: number, truncated: boolean): string {
  const files = `${count} archivo${count === 1 ? "" : "s"}`;
  return truncated ? `${files}, lista truncada en ${count}` : files;
}

// Which key opens quick open, and the terminal rule, live in shortcuts.ts (`actionFor`): Go to file is one of the
// configurable shortcuts (desktop-ux-batch S6), and App asks that module instead of keeping a key rule of its own.

/** The selected row after a key: arrows wrap, PageUp/PageDown move 10 rows, Home/End go to the ends. */
export function moveIndex(i: number, key: string, count: number): number | null {
  if (!count) return null;
  const clamp = (k: number) => Math.max(0, Math.min(count - 1, k));
  switch (key) {
    case "ArrowDown":
      return (i + 1) % count;
    case "ArrowUp":
      return (i - 1 + count) % count;
    case "PageDown":
      return clamp(i + 10);
    case "PageUp":
      return clamp(i - 10);
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}
