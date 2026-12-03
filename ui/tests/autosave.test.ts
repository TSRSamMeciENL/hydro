// Autosave (desktop-ux-batch S1): 1 s after the last edit of a dirty file the editor writes it through the same save
// path Ctrl+S uses. A file changed on disk (409) always stops autosave and asks; it never overwrites. The scheduler
// takes its timer as a parameter, so these tests drive it instead of waiting a second.
import { test } from "node:test";
import assert from "node:assert/strict";
import {
  AUTOSAVE_DELAY,
  createAutosave,
  loadAutosave,
  saveAutosave,
  type AutosaveState,
  type SaveResult,
  type Timer,
} from "../src/lib/autosave.ts";

/** A clock the test moves: `advance` fires everything due, in order, letting promises settle between timers. */
class FakeTime implements Timer {
  private next = 1;
  private live = new Map<number, { at: number; fn: () => void }>();
  now = 0;
  after(ms: number, fn: () => void): number {
    const handle = this.next++;
    this.live.set(handle, { at: this.now + ms, fn });
    return handle;
  }
  cancel(handle: number): void {
    this.live.delete(handle);
  }
  get waiting(): number {
    return this.live.size;
  }
  async advance(ms: number): Promise<void> {
    this.now += ms;
    for (;;) {
      const due = [...this.live].filter(([, t]) => t.at <= this.now).sort((a, b) => a[1].at - b[1].at)[0];
      if (!due) return;
      this.live.delete(due[0]);
      due[1].fn();
      await settle();
    }
  }
}

/** Lets a save's promise continuations run. */
const settle = () => new Promise<void>((resolve) => setTimeout(resolve, 0));

/** Saves the test answers by hand, so a write can be held open while another edit arrives. */
function saves() {
  const started: { done: (result: SaveResult) => void }[] = [];
  const save = () =>
    new Promise<SaveResult>((resolve) => {
      started.push({ done: (result) => resolve(result) });
    });
  return { started, save };
}

function put(key: string, value: string) {
  const items = new Map<string, string>([[key, value]]);
  return { getItem: (k: string) => items.get(k) ?? null, setItem: (k: string, v: string) => void items.set(k, v) };
}

test("autosave is on by default and the switch is kept per device", () => {
  assert.equal(AUTOSAVE_DELAY, 1000, "1 s without typing (S1)");
  const store = new Map<string, string>();
  const local = { getItem: (k: string) => store.get(k) ?? null, setItem: (k: string, v: string) => void store.set(k, v) };
  assert.equal(loadAutosave(local), true, "a device that never chose saves automatically");
  assert.equal(loadAutosave(local), loadAutosave(put("hydro.somethingElse", "1")), "another setting does not switch it off");
  saveAutosave(local, false);
  assert.equal(loadAutosave(local), false);
  saveAutosave(local, true);
  assert.equal(loadAutosave(local), true);
});

test("a refused localStorage leaves autosave on and forgets the choice", () => {
  const denied = {
    getItem(): string | null {
      throw new Error("denied");
    },
    setItem() {
      throw new Error("denied");
    },
  };
  assert.equal(loadAutosave(denied), true);
  assert.doesNotThrow(() => saveAutosave(denied, false));
});

test("a save starts 1 s after the last edit, never before", async () => {
  const time = new FakeTime();
  const { started, save } = saves();
  const auto = createAutosave({ save, timer: time });
  assert.equal(auto.state, "idle");
  auto.edit();
  auto.edit();
  await time.advance(999);
  assert.equal(started.length, 0, "typing again pushes the save back");
  await time.advance(1);
  assert.equal(started.length, 1);
  assert.equal(auto.state, "saving");
  started[0].done("saved");
  await settle();
  assert.equal(auto.state, "idle");
  assert.equal(time.waiting, 0, "a finished save leaves no timer behind");
});

test("the state machine goes idle, pending, saving, idle", async () => {
  const time = new FakeTime();
  const { started, save } = saves();
  const seen: AutosaveState[] = [];
  const auto = createAutosave({ save, timer: time, onstate: (s) => seen.push(s) });
  auto.edit();
  await time.advance(1000);
  started[0].done("saved");
  await settle();
  assert.deepEqual(seen, ["pending", "saving", "idle"]);
});

test("never two saves in flight: an edit during a save schedules the next one after it", async () => {
  const time = new FakeTime();
  const { started, save } = saves();
  const auto = createAutosave({ save, timer: time });
  auto.edit();
  await time.advance(1000);
  assert.equal(started.length, 1);
  auto.edit();
  auto.edit();
  await time.advance(5000);
  assert.equal(started.length, 1, "a second write waits for the one in flight");
  started[0].done("saved");
  await settle();
  assert.equal(auto.state, "pending");
  await time.advance(1000);
  assert.equal(started.length, 2, "the text typed during the save is written once, after it");
  started[1].done("saved");
  await settle();
  assert.equal(auto.state, "idle");
});

test("a 409 stops autosave for that file and only the user's answer resumes it", async () => {
  const time = new FakeTime();
  const { started, save } = saves();
  const auto = createAutosave({ save, timer: time });
  auto.edit();
  await time.advance(1000);
  started[0].done("conflict");
  await settle();
  assert.equal(auto.state, "conflict");
  auto.edit();
  await time.advance(5000);
  assert.equal(started.length, 1, "nothing is written over a file that changed on disk");
  assert.equal(time.waiting, 0);
  auto.resume();
  assert.equal(auto.state, "idle", "reload or keep mine answers the conflict");
  auto.edit();
  await time.advance(1000);
  assert.equal(started.length, 2, "after the answer, autosave works again");
});

test("an error other than a conflict waits for the next edit before retrying", async () => {
  const time = new FakeTime();
  const { started, save } = saves();
  const auto = createAutosave({ save, timer: time });
  auto.edit();
  await time.advance(1000);
  started[0].done("failed");
  await settle();
  assert.equal(auto.state, "idle");
  assert.equal(time.waiting, 0, "a failed save does not retry by itself");
  await time.advance(10_000);
  assert.equal(started.length, 1);
  auto.edit();
  await time.advance(1000);
  assert.equal(started.length, 2);
});

test("a rejected save is treated like any other error", async () => {
  const time = new FakeTime();
  let calls = 0;
  const auto = createAutosave({
    timer: time,
    save: () => {
      calls++;
      return Promise.reject(new Error("network down"));
    },
  });
  auto.edit();
  await time.advance(1000);
  assert.equal(calls, 1);
  assert.equal(auto.state, "idle");
  await time.advance(5000);
  assert.equal(calls, 1);
});

test("flush writes a pending autosave at once, without waiting the delay", async () => {
  const time = new FakeTime();
  const { started, save } = saves();
  const auto = createAutosave({ save, timer: time });
  auto.edit();
  const flushed = auto.flush();
  await settle();
  assert.equal(started.length, 1, "leaving the editor does not wait the second");
  assert.equal(time.waiting, 0);
  started[0].done("saved");
  await flushed;
  assert.equal(auto.state, "idle");
});

test("flush waits for the write in flight and then writes the newer text", async () => {
  const time = new FakeTime();
  const { started, save } = saves();
  const auto = createAutosave({ save, timer: time });
  auto.edit();
  await time.advance(1000);
  auto.edit();
  const flushed = auto.flush();
  await settle();
  assert.equal(started.length, 1, "the write in flight is not doubled");
  started[0].done("saved");
  await settle();
  assert.equal(started.length, 2, "the edit made during the save goes out before the editor closes");
  started[1].done("saved");
  await flushed;
  assert.equal(auto.state, "idle");
});

test("flush writes nothing when idle, in conflict, or after stop", async () => {
  const time = new FakeTime();
  const { started, save } = saves();
  const auto = createAutosave({ save, timer: time });
  await auto.flush();
  assert.equal(started.length, 0, "nothing to save");
  auto.edit();
  await time.advance(1000);
  started[0].done("conflict");
  await settle();
  await auto.flush();
  assert.equal(started.length, 1, "a conflict is never flushed over the file");
  auto.edit();
  auto.stop();
  await auto.flush();
  await time.advance(5000);
  assert.equal(started.length, 1, "a closed editor saves nothing more");
});

test("stop cancels a pending autosave and ignores later edits", async () => {
  const time = new FakeTime();
  const { started, save } = saves();
  const auto = createAutosave({ save, timer: time });
  auto.edit();
  auto.stop();
  assert.equal(time.waiting, 0);
  auto.edit();
  await time.advance(5000);
  assert.equal(started.length, 0);
});

test("settled drops a pending autosave that another save already wrote (Ctrl+S)", async () => {
  const time = new FakeTime();
  const { started, save } = saves();
  const auto = createAutosave({ save, timer: time });
  auto.edit();
  auto.settled();
  assert.equal(auto.state, "idle");
  assert.equal(time.waiting, 0);
  await time.advance(5000);
  assert.equal(started.length, 0, "Ctrl+S saved it; the timer has nothing left to write");
});
