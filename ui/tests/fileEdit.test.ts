import { test } from "node:test";
import assert from "node:assert/strict";
import {
  baseName,
  clearDraft,
  deleteMessage,
  draftIsStale,
  draftKey,
  dropDrafts,
  forEdit,
  forSave,
  isDirty,
  joinPath,
  loadDraft,
  moveDrafts,
  parentPath,
  saveDraft,
  unsavedMessage,
  validName,
  type DraftStorage,
} from "../src/lib/fileEdit.ts";

/** sessionStorage without a browser: the same four members a draft uses. */
class FakeStorage implements DraftStorage {
  private items = new Map<string, string>();
  get length() {
    return this.items.size;
  }
  key(index: number): string | null {
    return [...this.items.keys()][index] ?? null;
  }
  getItem(key: string): string | null {
    return this.items.get(key) ?? null;
  }
  setItem(key: string, value: string): void {
    this.items.set(key, value);
  }
  removeItem(key: string): void {
    this.items.delete(key);
  }
}

// The editor works on LF text (a textarea normalizes everything to LF) and puts back the newlines the file had, so a
// Windows file is never rewritten just because it was opened.

test("a file's CRLF newlines come back on save, and a file without them keeps LF", () => {
  assert.equal(forEdit("a\r\nb\r\n"), "a\nb\n");
  assert.equal(forEdit("a\nb\n"), "a\nb\n");
  assert.equal(forSave("a\r\nb\r\n", "a\nc\n"), "a\r\nc\r\n");
  assert.equal(forSave("a\nb\n", "a\nc\n"), "a\nc\n");
  assert.equal(forSave("", "x\n"), "x\n", "a new file is written as the editor holds it");
  assert.equal(forSave("a\r\nb", "a\r\nb"), "a\r\nb", "text that already has CRLF is not doubled");
});

test("a mixed file keeps the newlines most of its lines had, so one stray CRLF never rewrites the rest", () => {
  assert.equal(forSave("a\r\nb\nc\n", "x\ny\n"), "x\ny\n", "mostly LF: a lone CRLF does not convert the whole file");
  assert.equal(forSave("a\r\nb\r\nc\n", "x\ny\n"), "x\r\ny\r\n", "mostly CRLF: the LF exception joins them");
});

test("LF-only and CRLF-only files round-trip unchanged, and a tie keeps LF", () => {
  assert.equal(forSave("a\nb\n", forEdit("a\nb\n")), "a\nb\n");
  assert.equal(forSave("a\r\nb\r\n", forEdit("a\r\nb\r\n")), "a\r\nb\r\n");
  assert.equal(forSave("a\r\nb\n", "x\ny\n"), "x\ny\n", "one CRLF and one LF: no reason to rewrite to CRLF");
});

test("the majority newline decides the whole save, and a tie keeps LF (phase 17 rule)", () => {
  // Two CRLF and two LF in the file: a tie, so the saved text stays LF even though it replaces every line.
  assert.equal(forSave("a\r\nb\nc\r\nd\n", "a\nb\nc\nd\ne"), "a\nb\nc\nd\ne");
  // One more CRLF than LF: every saved line comes back as CRLF, the added line too.
  assert.equal(forSave("a\r\nb\r\nc\n", "a\nb\nc\nx"), "a\r\nb\r\nc\r\nx");
});

test("leaving with unsaved changes asks first, naming the file", () => {
  assert.deepEqual(unsavedMessage("notes.md"), {
    title: "¿Descartar los cambios?",
    message: "notes.md tiene cambios sin guardar. Se pierden si sales ahora.",
    confirm: "Descartar",
    danger: true,
  });
});

test("dirty means the edited text differs from what was read, newlines aside", () => {
  assert.equal(isDirty("a\r\nb", "a\nb"), false);
  assert.equal(isDirty("a\nb\n", "a\nb"), true, "a dropped trailing newline is a change");
  assert.equal(isDirty("a", "a "), true);
});

test("paths join and split the way the daemon expects: no leading slash, / separators", () => {
  assert.equal(joinPath("", "a.txt"), "a.txt");
  assert.equal(joinPath("src", "a.txt"), "src/a.txt");
  assert.equal(joinPath("src/", "a.txt"), "src/a.txt");
  assert.equal(joinPath("src/lib", "a.txt"), "src/lib/a.txt");
  assert.equal(parentPath("src/main.rs"), "src");
  assert.equal(parentPath("src/lib/a.rs"), "src/lib");
  assert.equal(parentPath("a.txt"), "");
  assert.equal(baseName("src/main.rs"), "main.rs");
  assert.equal(baseName("a.txt"), "a.txt");
});

test("a new name is refused with the same rules the daemon applies", () => {
  assert.equal(validName("notes.md"), null);
  assert.equal(validName("a b.txt"), null, "spaces inside a name are fine");
  assert.equal(validName("ñandú.txt"), null);
  assert.equal(validName(""), "El nombre no puede estar vacío.");
  assert.equal(validName("a/b.txt"), "El nombre no puede contener / ni \\.");
  assert.equal(validName("a\\b.txt"), "El nombre no puede contener / ni \\.");
  assert.equal(validName("a:b"), "El nombre no puede contener :.");
  assert.equal(validName("a?.txt"), "El nombre no puede contener < > \" | ? *.");
  assert.equal(validName("a*b"), "El nombre no puede contener < > \" | ? *.");
  assert.equal(validName("a\u0000b"), "El nombre no puede tener caracteres de control.");
  assert.equal(validName("a."), "El nombre no puede acabar en punto ni en espacio.");
  assert.equal(validName("a "), "El nombre no puede acabar en punto ni en espacio.");
  assert.equal(validName("CON"), "Ese nombre está reservado en Windows.");
  assert.equal(validName("nul.txt"), "Ese nombre está reservado en Windows.");
  assert.equal(validName("console.txt"), null, "a name that only contains a reserved word is fine");
  assert.equal(validName("a".repeat(256)), "El nombre es demasiado largo.");
});

test("deleting a folder says how many entries go with it", () => {
  assert.deepEqual(deleteMessage("notes.md", null), {
    title: "¿Eliminar notes.md?",
    message: "Esto no se puede deshacer.",
    confirm: "Eliminar",
    danger: true,
  });
  assert.deepEqual(deleteMessage("src", 1), {
    title: "¿Eliminar src?",
    message: "Se elimina también 1 elemento de dentro. Esto no se puede deshacer.",
    confirm: "Eliminar",
    danger: true,
  });
  assert.deepEqual(deleteMessage("src", 7).message, "Se eliminan también 7 elementos de dentro. Esto no se puede deshacer.");
  assert.deepEqual(deleteMessage("src", 0).message, "La carpeta está vacía. Esto no se puede deshacer.");
  assert.deepEqual(deleteMessage("src", 500).message, "Se eliminan también al menos 500 elementos de dentro. Esto no se puede deshacer.");
});

// Unsaved text outlives the component that held it: the draft lives in sessionStorage, keyed by the space, the path
// and the mtime the file had when editing started, so a tab switch, a space switch or a closed tab never drops it.

test("a draft is keyed by its space, path and base mtime, and comes back with both", () => {
  const storage = new FakeStorage();
  assert.equal(draftKey("sp-1", "src/main.rs"), 'hydro.draft:["sp-1","src/main.rs"]');
  assert.equal(loadDraft(storage, "sp-1", "src/main.rs"), null, "nothing is stored yet");

  saveDraft(storage, "sp-1", "src/main.rs", 1700000000000, "fn main() {}\n");
  assert.deepEqual(loadDraft(storage, "sp-1", "src/main.rs"), { text: "fn main() {}\n", modified: 1700000000000 });
  assert.equal(loadDraft(storage, "sp-2", "src/main.rs"), null, "another space has its own draft");
  assert.equal(loadDraft(storage, "sp-1", "src/lib.rs"), null, "another file has its own draft");
});

test("storing a draft again replaces the one of that file, whatever mtime it was based on", () => {
  const storage = new FakeStorage();
  saveDraft(storage, "sp-1", "a.txt", 1, "first");
  saveDraft(storage, "sp-1", "a.txt", 2, "second");
  assert.deepEqual(loadDraft(storage, "sp-1", "a.txt"), { text: "second", modified: 2 });
  assert.equal(storage.length, 1, "one draft per file, not one per mtime");
});

test("clearing a draft leaves nothing to restore", () => {
  const storage = new FakeStorage();
  saveDraft(storage, "sp-1", "a.txt", 1, "draft");
  clearDraft(storage, "sp-1", "a.txt");
  assert.equal(loadDraft(storage, "sp-1", "a.txt"), null);
  assert.equal(storage.length, 0);
  clearDraft(storage, "sp-1", "a.txt");
  assert.equal(storage.length, 0, "clearing twice is harmless");
});

test("a draft based on another version of the file is stale, so a save must not overwrite it", () => {
  const draft = { text: "mine", modified: 10 };
  assert.equal(draftIsStale(draft, 10), false);
  assert.equal(draftIsStale(draft, 11), true, "the file changed on disk after the draft was based on it");
  assert.equal(draftIsStale(draft, undefined), true, "no mtime to base a save on");
  assert.equal(draftIsStale({ text: "mine" }, 10), true, "a draft without a base mtime is stale");
});

test("a damaged draft is no draft instead of a crash", () => {
  const storage = new FakeStorage();
  storage.setItem(draftKey("sp-1", "a.txt"), "{not json");
  assert.equal(loadDraft(storage, "sp-1", "a.txt"), null);
  storage.setItem(draftKey("sp-1", "a.txt"), JSON.stringify({ modified: 1 }));
  assert.equal(loadDraft(storage, "sp-1", "a.txt"), null, "a draft without text is not restorable");
});

test("a draft of `notes@old.md` is never the draft of `notes`", () => {
  const s = new FakeStorage();
  saveDraft(s, "sp", "notes@old.md", 5, "B text");
  assert.equal(loadDraft(s, "sp", "notes"), null);
  clearDraft(s, "sp", "notes");
  saveDraft(s, "sp", "notes", 7, "A text");
  assert.deepEqual(loadDraft(s, "sp", "notes@old.md"), { text: "B text", modified: 5 });
  assert.deepEqual(loadDraft(s, "sp", "notes"), { text: "A text", modified: 7 });
});

test("a full storage keeps the previous draft of the file", () => {
  const s = new FakeStorage();
  saveDraft(s, "sp", "a.txt", 1, "older");
  s.setItem = () => {
    throw new DOMException("quota", "QuotaExceededError");
  };
  saveDraft(s, "sp", "a.txt", 1, "newer");
  assert.deepEqual(loadDraft(s, "sp", "a.txt"), { text: "older", modified: 1 });
});

test("a rename moves the drafts of the file, or of everything in a renamed folder, to the new paths", () => {
  const s = new FakeStorage();
  saveDraft(s, "sp", "src/a.ts", 4, "A");
  saveDraft(s, "sp", "src/lib/x.ts", 5, "X");
  saveDraft(s, "sp", "srcs/b.ts", 6, "B");
  saveDraft(s, "other", "src/a.ts", 7, "O");
  s.setItem("hydro.draft:sp:src/old.ts", "old format");
  s.setItem("hydro.panelTab", "files");
  assert.equal(moveDrafts(s, "sp", "src", "core"), 2);
  assert.deepEqual(loadDraft(s, "sp", "core/a.ts"), { text: "A", modified: 4 }, "the text and the mtime it was based on travel together");
  assert.deepEqual(loadDraft(s, "sp", "core/lib/x.ts"), { text: "X", modified: 5 });
  assert.equal(loadDraft(s, "sp", "src/a.ts"), null);
  assert.equal(loadDraft(s, "sp", "src/lib/x.ts"), null);
  assert.deepEqual(loadDraft(s, "sp", "srcs/b.ts"), { text: "B", modified: 6 }, "srcs is not inside src");
  assert.deepEqual(loadDraft(s, "other", "src/a.ts"), { text: "O", modified: 7 }, "another space keeps its draft");
  assert.equal(s.getItem("hydro.draft:sp:src/old.ts"), "old format");
  assert.equal(s.getItem("hydro.panelTab"), "files");
  assert.equal(moveDrafts(s, "sp", "core/a.ts", "core/b.ts"), 1);
  assert.deepEqual(loadDraft(s, "sp", "core/b.ts"), { text: "A", modified: 4 });
  assert.equal(moveDrafts(s, "sp", "nothing", "else"), 0);
});

test("a delete drops the drafts of the file or of everything in the folder, and nothing else", () => {
  const s = new FakeStorage();
  saveDraft(s, "sp", "a", 1, "file a");
  saveDraft(s, "sp", "a/x.ts", 1, "X");
  saveDraft(s, "sp", "ab.ts", 1, "AB");
  saveDraft(s, "q", "a/x.ts", 1, "Q");
  assert.equal(dropDrafts(s, "sp", "a"), 2);
  assert.equal(loadDraft(s, "sp", "a"), null);
  assert.equal(loadDraft(s, "sp", "a/x.ts"), null);
  assert.deepEqual(loadDraft(s, "sp", "ab.ts"), { text: "AB", modified: 1 });
  assert.deepEqual(loadDraft(s, "q", "a/x.ts"), { text: "Q", modified: 1 });
});
