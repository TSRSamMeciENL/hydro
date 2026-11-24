<script lang="ts">
  // The plain-text editor over the viewer: a textarea holding exactly the file's text (newlines put back on save),
  // Save/Cancel, an unsaved-changes guard and the "changed on disk" conflict the daemon answers with a 409.
  import { untrack } from "svelte";
  import { api, HttpError, type FileView } from "./api";
  import { forEdit, forSave, isDirty } from "./fileEdit";
  import { writeFile } from "./fileOps";
  import { ask } from "./dialog";

  let {
    token,
    spaceId,
    path,
    raw,
    modified,
    onclose,
    onsaved,
    ondirty,
  }: {
    token: string;
    spaceId: string;
    path: string;
    /** The file's text as the viewer read it, newlines included. */
    raw: string;
    /** The mtime the viewer was given: the daemon refuses the save if the file changed since. */
    modified?: number;
    onclose: () => void;
    /** The save landed; the parent reloads and leaves the editor. */
    onsaved: () => void;
    /** Whether the text differs from what was read, so the viewer never drops it silently. */
    ondirty?: (dirty: boolean) => void;
  } = $props();

  function call<T>(method: string, p: string, body?: unknown): Promise<T> {
    return api<T>(token, method, p, body);
  }

  // Read once: what was opened, and the mtime it had. A reload after a conflict replaces all three.
  let original = $state(untrack(() => raw));
  let text = $state(untrack(() => forEdit(raw)));
  let seen = $state(untrack(() => modified));
  let busy = $state(false);
  let error = $state<string | null>(null);
  let conflict = $state(false);
  let area: HTMLTextAreaElement;
  let dirty = $derived(isDirty(original, text));

  $effect(() => {
    ondirty?.(dirty);
  });

  async function save() {
    if (busy) return;
    busy = true;
    error = null;
    conflict = false;
    try {
      await writeFile(call, spaceId, path, forSave(original, text), seen);
      onsaved();
    } catch (e) {
      if (e instanceof HttpError && e.status === 409) conflict = true;
      else error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  async function cancel() {
    if (!dirty || (await ask({ title: "Discard changes?", message: `${name} keeps what is on disk.`, confirm: "Discard", danger: true }))) {
      onclose();
    }
  }

  /** Reads the file again after a conflict, dropping what was typed here. */
  async function reload() {
    busy = true;
    try {
      const q = new URLSearchParams({ path });
      const v = await api<FileView>(token, "GET", `/spaces/${spaceId}/file/view?${q}`);
      if (v.content.kind !== "text") {
        error = "The file is no longer text.";
        return;
      }
      original = v.content.text;
      text = forEdit(v.content.text);
      seen = v.modified;
      conflict = false;
      error = null;
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }

  /** Tab indents instead of leaving the field; Ctrl/Cmd+S saves. */
  function onkeydown(e: KeyboardEvent) {
    if (e.key === "Tab") {
      e.preventDefault();
      const el = area;
      if (!el) return;
      const start = el.selectionStart;
      const end = el.selectionEnd;
      text = `${text.slice(0, start)}\t${text.slice(end)}`;
      void Promise.resolve().then(() => {
        el.selectionStart = el.selectionEnd = start + 1;
      });
    } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "s") {
      e.preventDefault();
      void save();
    }
  }

  let name = $derived(path.slice(path.lastIndexOf("/") + 1));
</script>

<div class="editor">
  <header class="bar">
    <span class="what" title={path}>Editing <b>{name}</b></span>
    {#if dirty}<span class="chip waiting unsaved">Unsaved changes</span>{/if}
    <span class="grow"></span>
    <button class="btn sm text" onclick={cancel} disabled={busy}>Cancel</button>
    <button class="btn sm filled" onclick={save} disabled={busy || !dirty}>{busy ? "Saving…" : "Save"}</button>
  </header>
  {#if conflict}
    <div class="notice conflict" role="alert">
      This file changed on disk since it was opened. Nothing was saved.
      <button class="btn sm text" onclick={reload} disabled={busy}>Reload</button>
    </div>
  {:else if error}
    <div class="notice error" role="alert">{error}</div>
  {/if}
  <textarea
    bind:this={area}
    bind:value={text}
    onkeydown={onkeydown}
    aria-label="Text of {path}"
    autocapitalize="off"
    autocomplete="off"
    spellcheck="false"
  ></textarea>
</div>

<style>
  .editor { display: flex; flex-direction: column; height: 100%; min-height: 0; background: var(--surface-lowest); }
  .bar { display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 8px 0 14px; border-bottom: 1px solid var(--outline-variant); font-size: 12px; color: var(--on-surface-variant); flex: none; min-width: 0; }
  .what { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .what b { color: var(--on-surface); font-weight: 500; }
  .grow { flex: 1; }
  .unsaved { flex: none; }
  .notice { display: flex; align-items: center; gap: 10px; padding: 8px 14px; font-size: 13px; flex: none; }
  .notice.conflict { background: var(--surface-high); color: var(--on-surface); }
  .notice.error { background: #3a1d26; color: var(--error); }
  textarea { flex: 1; min-height: 0; width: 100%; margin: 0; padding: 10px 14px; border: 0; border-radius: 0; resize: none; background: var(--surface-lowest); color: var(--on-surface); font: 13px/21px var(--mono); tab-size: 4; white-space: pre; overflow: auto; outline: none; }
  textarea:focus-visible { box-shadow: none; }
  @container (max-width: 760px) {
    /* Touch targets of at least 40 px on the phone. */
    .btn.sm { height: 40px; padding: 0 16px; font-size: 13px; }
    .bar { height: 48px; }
    textarea { font-size: 13px; line-height: 20px; }
  }
</style>
