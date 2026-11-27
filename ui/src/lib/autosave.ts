// Autosave for the file editor (desktop-ux-batch S1): 1 s after the last edit of a dirty file the editor saves it,
// through the same save path Ctrl+S uses (the PUT with `modified`). A file changed on disk (409) always stops it and
// asks; it never overwrites. The scheduling lives here, away from the component, so the timer is injectable and the
// state machine is testable in `ui/tests`.
//
// No runtime imports: `ui/tests` imports this module directly and Node cannot resolve the extensionless imports Vite
// allows between lib modules.

/** "After 1 s without typing" (S1): the same idea as VS Code's `files.autoSave: "afterDelay"`. */
export const AUTOSAVE_DELAY = 1000;

/** How many writes a flush may chain while the editor closes (each one only exists if an edit beat it). */
const FLUSH_TRIES = 3;

/** The switch is kept per device, like the panel widths. */
const KEY = "hydro.autosave";

/**
 * idle: nothing to write; pending: a save waits for the delay; saving: the write is in flight; conflict: the file
 * changed on disk after it was opened, and only the user's Reload or Keep mine moves it on.
 */
export type AutosaveState = "idle" | "pending" | "saving" | "conflict";

/** What a write did. "failed" (or a rejection) is shown by the caller and retried only after the next edit. */
export type SaveResult = "saved" | "conflict" | "failed";

/** The one timer the scheduler needs, so tests drive it instead of waiting a second. */
export interface Timer {
  after(ms: number, fn: () => void): number;
  cancel(handle: number): void;
}

export const realTimer: Timer = {
  after: (ms, fn) => setTimeout(fn, ms) as unknown as number,
  cancel: (handle) => clearTimeout(handle as unknown as ReturnType<typeof setTimeout>),
};

export interface AutosaveOptions {
  /** Writes the text as it is now, through the editor's own save path. */
  save: () => Promise<SaveResult>;
  /** How long after the last edit the file is written. */
  delay?: number;
  timer?: Timer;
  /** Every state change, for a view that shows it. */
  onstate?: (state: AutosaveState) => void;
}

export interface Autosave {
  /** The current state, also readable without a subscription. */
  readonly state: AutosaveState;
  /** An edit landed: write it 1 s after the last one. */
  edit(): void;
  /** The editor is leaving: write what waits now, then whatever an in-flight write left behind. */
  flush(): Promise<void>;
  /** A write answered 409: stop autosaving this file until `resume`. */
  conflict(): void;
  /** The user answered the conflict (reload or keep mine): the next edit autosaves again. */
  resume(): void;
  /** A save outside this scheduler finished (Ctrl+S, the Save button): a pending autosave has nothing left. */
  settled(): void;
  /** The editor is gone: no more writes, ever. */
  stop(): void;
}

/** Autosave is on unless this device turned it off. */
export function loadAutosave(store: Pick<Storage, "getItem">): boolean {
  try {
    return store.getItem(KEY) !== "0";
  } catch {
    return true;
  }
}

/** Remembers the switch on this device; a refused localStorage only forgets the choice. */
export function saveAutosave(store: Pick<Storage, "setItem">, on: boolean): void {
  try {
    store.setItem(KEY, on ? "1" : "0");
  } catch {
    // A refused localStorage only forgets the choice.
  }
}

export function createAutosave(options: AutosaveOptions): Autosave {
  const timer = options.timer ?? realTimer;
  const delay = options.delay ?? AUTOSAVE_DELAY;
  let state: AutosaveState = "idle";
  let handle: number | null = null;
  /** The write in flight: at most one, so a slow save can never be overtaken by the next one. */
  let running: Promise<void> | null = null;
  /** An edit landed while a write was in flight: the next write follows that one, never runs beside it. */
  let again = false;
  let stopped = false;

  function move(next: AutosaveState) {
    if (state === next) return;
    state = next;
    options.onstate?.(next);
  }

  function cancel() {
    if (handle !== null) timer.cancel(handle);
    handle = null;
  }

  function schedule() {
    cancel();
    move("pending");
    handle = timer.after(delay, () => {
      handle = null;
      void start();
    });
  }

  function start(): Promise<void> {
    if (stopped || running || state !== "pending") return Promise.resolve();
    cancel();
    move("saving");
    again = false;
    const write = (async (): Promise<SaveResult> => {
      try {
        return await options.save();
      } catch {
        return "failed";
      }
    })().then((result) => {
      running = null;
      if (result === "conflict") {
        again = false;
        move("conflict");
        return;
      }
      if (result === "failed" || stopped) {
        again = false;
        if (!stopped) move("idle");
        return;
      }
      if (again) schedule();
      else move("idle");
    });
    running = write;
    return write;
  }

  return {
    get state() {
      return state;
    },
    edit() {
      if (stopped || state === "conflict") return;
      if (running) {
        again = true;
        return;
      }
      schedule();
    },
    async flush() {
      // Bounded: each round waits for a write, and a round only repeats when an edit landed during it.
      for (let i = 0; i < FLUSH_TRIES; i++) {
        if (stopped || state === "conflict") return;
        if (running) {
          await running;
          continue;
        }
        if (state !== "pending") return;
        await start();
      }
    },
    conflict() {
      if (stopped) return;
      cancel();
      again = false;
      move("conflict");
    },
    resume() {
      if (stopped || state !== "conflict") return;
      move("idle");
    },
    settled() {
      if (stopped || state === "conflict" || running) return;
      cancel();
      move("idle");
    },
    stop() {
      stopped = true;
      cancel();
      again = false;
    },
  };
}
