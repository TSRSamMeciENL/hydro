// What a heavy review view shows while it loads (odd/tasks/hydro-floating.md S9, artboards 14-15): a first load shows a
// skeleton shaped like the real content, but only after SKELETON_DELAY_MS so a fast answer never flashes it; a reload
// with data already on screen keeps the data and shows only the 2 px bar; a failure shows its reason and "Reintentar".
//
// The component owns the state object (`$state(newLoad())`) and reads it through `loadView`; every mutation goes
// through the functions here, so a proxy passed in from a component stays reactive.

/** How long an in-flight first load waits before its skeleton replaces the empty view. */
export const SKELETON_DELAY_MS = 150;

/** The delay's timer, injectable so the timing can be tested without waiting. */
export interface LoadTimers {
  set(fn: () => void, ms: number): number;
  clear(id: number): void;
}

export interface LoadState {
  /** A request is in flight. */
  loading: boolean;
  /** Data has already rendered for this view: a reload keeps it and shows only the bar. */
  loaded: boolean;
  /** The current request has outlived SKELETON_DELAY_MS. */
  overdue: boolean;
  /** The last request's failure reason, until a new one starts. */
  error: string | null;
  /** The armed delay, or null. */
  timer: number | null;
}

/** What the view renders: the skeleton, the bar, or the failure reason with its retry button. */
export interface LoadView {
  /** A skeleton shaped like the real content; only for a first load, never over data. */
  skeleton: boolean;
  /** The 2 px bar under the panel header. */
  bar: boolean;
  /** Why the last request failed. */
  reason: string | null;
  /** Whether to offer "Reintentar". */
  retry: boolean;
}

const realTimers: LoadTimers = {
  set: (fn, ms) => setTimeout(fn, ms) as unknown as number,
  clear: (id) => clearTimeout(id),
};

const IDLE: LoadView = { skeleton: false, bar: false, reason: null, retry: false };

export function newLoad(): LoadState {
  return { loading: false, loaded: false, overdue: false, error: null, timer: null };
}

function disarm(state: LoadState, timers: LoadTimers): void {
  if (state.timer !== null) timers.clear(state.timer);
  state.timer = null;
}

/** A request starts: the bar shows at once, the skeleton only if this is a first load still empty after the delay. */
export function beginLoad(state: LoadState, timers: LoadTimers = realTimers, delay = SKELETON_DELAY_MS): void {
  disarm(state, timers);
  state.loading = true;
  state.overdue = false;
  state.error = null;
  if (state.loaded) return;
  state.timer = timers.set(() => {
    state.timer = null;
    state.overdue = true;
  }, delay);
}

/** A request ended: `reason` when it failed, nothing when it succeeded. A failure keeps whatever data is on screen. */
export function finishLoad(state: LoadState, reason: string | null = null, timers: LoadTimers = realTimers): void {
  disarm(state, timers);
  state.loading = false;
  state.overdue = false;
  if (reason === null) {
    state.loaded = true;
    state.error = null;
  } else {
    state.error = reason;
  }
}

/** The view goes away: drop the pending delay and the bar, keeping whether anything had ever loaded. */
export function abortLoad(state: LoadState, timers: LoadTimers = realTimers): void {
  disarm(state, timers);
  state.loading = false;
  state.overdue = false;
}

/** A different subject (another project): nothing of the previous one is on screen any more. */
export function resetLoad(state: LoadState, timers: LoadTimers = realTimers): void {
  abortLoad(state, timers);
  state.loaded = false;
  state.error = null;
}

export function loadView(state: LoadState): LoadView {
  if (state.error !== null) return { skeleton: false, bar: false, reason: state.error, retry: true };
  if (!state.loading) return IDLE;
  return { skeleton: !state.loaded && state.overdue, bar: true, reason: null, retry: false };
}
