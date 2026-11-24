import { test } from "node:test";
import assert from "node:assert/strict";
import {
  baseName,
  deleteMessage,
  forEdit,
  forSave,
  isDirty,
  joinPath,
  parentPath,
  unsavedMessage,
  validName,
} from "../src/lib/fileEdit.ts";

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

test("leaving with unsaved changes asks first, naming the file", () => {
  assert.deepEqual(unsavedMessage("notes.md"), {
    title: "Discard changes?",
    message: "notes.md has unsaved changes. They are lost if you leave now.",
    confirm: "Discard",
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
  assert.equal(validName(""), "Name cannot be empty.");
  assert.equal(validName("a/b.txt"), "Name cannot contain / or \\.");
  assert.equal(validName("a\\b.txt"), "Name cannot contain / or \\.");
  assert.equal(validName("a:b"), "Name cannot contain :.");
  assert.equal(validName("a?.txt"), "Name cannot contain < > \" | ? *.");
  assert.equal(validName("a*b"), "Name cannot contain < > \" | ? *.");
  assert.equal(validName("a\u0000b"), "Name cannot contain control characters.");
  assert.equal(validName("a."), "Name cannot end with a dot or a space.");
  assert.equal(validName("a "), "Name cannot end with a dot or a space.");
  assert.equal(validName("CON"), "That name is reserved on Windows.");
  assert.equal(validName("nul.txt"), "That name is reserved on Windows.");
  assert.equal(validName("console.txt"), null, "a name that only contains a reserved word is fine");
  assert.equal(validName("a".repeat(256)), "Name is too long.");
});

test("deleting a folder says how many entries go with it", () => {
  assert.deepEqual(deleteMessage("notes.md", null), {
    title: "Delete notes.md?",
    message: "This cannot be undone.",
    confirm: "Delete",
    danger: true,
  });
  assert.deepEqual(deleteMessage("src", 1), {
    title: "Delete src?",
    message: "Its 1 entry inside is deleted too. This cannot be undone.",
    confirm: "Delete",
    danger: true,
  });
  assert.deepEqual(deleteMessage("src", 7).message, "Its 7 entries inside are deleted too. This cannot be undone.");
  assert.deepEqual(deleteMessage("src", 0).message, "The folder is empty. This cannot be undone.");
  assert.deepEqual(deleteMessage("src", 500).message, "At least 500 entries inside are deleted too. This cannot be undone.");
});
