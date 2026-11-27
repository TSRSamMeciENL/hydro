<script lang="ts">
  // Settings → Shortcuts (desktop-ux-batch S6): every desktop action with the key this device runs it on. Click a
  // combination and press the new one; Escape cancels. A combination another action already runs is refused (one key
  // never runs two actions), and one a console would swallow is allowed with a note saying it will not work there.
  // Only the overrides are stored, in localStorage (`hydro.shortcuts`); the rules and the storage live in shortcuts.ts.
  import { ACTIONS, assign, clear, clearAll, comboOf, current, DEFAULTS, label, swallowed, type Action } from "./shortcuts";

  let keymap = $state(current(localStorage));
  /** The action whose combination is being recorded. */
  let recording = $state<Action | null>(null);
  let error = $state<string | null>(null);

  function record(action: Action) {
    error = null;
    recording = recording === action ? null : action;
  }

  // While recording, the next combination is the answer: it is taken before anything else sees the key (the app's own
  // dispatcher and the browser's defaults), and a bare modifier only waits for the rest of a combination.
  $effect(() => {
    const action = recording;
    if (!action) return;
    const onKey = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") {
        recording = null;
        error = null;
        return;
      }
      const combo = comboOf(e);
      if (!combo) return;
      const r = assign(localStorage, action, combo);
      keymap = r.map;
      error = r.error;
      if (!r.error) recording = null;
    };
    addEventListener("keydown", onKey, true);
    return () => removeEventListener("keydown", onKey, true);
  });

  function reset(action: Action) {
    error = null;
    keymap = clear(localStorage, action);
  }

  function resetAll() {
    error = null;
    recording = null;
    keymap = clearAll(localStorage);
  }
</script>

<div class="sc">
  {#if error}<p class="err" role="alert">{error}</p>{/if}
  {#each ACTIONS as a (a.id)}
    {@const changed = keymap[a.id] !== DEFAULTS[a.id]}
    <div class="row" class:on={recording === a.id}>
      <span class="act">{a.label}</span>
      <button
        class="key"
        class:on={recording === a.id}
        aria-label="Change the shortcut for {a.label}"
        title="Click, then press the new combination; Escape cancels"
        onclick={() => record(a.id)}
      >
        {recording === a.id ? "Press keys…" : label(keymap[a.id])}
      </button>
      <button class="btn outlined sm" disabled={!changed} title="Back to {label(DEFAULTS[a.id])}" onclick={() => reset(a.id)}>Reset</button>
    </div>
    {#if swallowed(keymap[a.id])}<p class="warn">Inside a console this one goes to the shell: a plain Ctrl + letter is the shell's own key.</p>{/if}
  {/each}
  <div class="row end"><button class="btn outlined sm" onclick={resetAll}>Reset all</button></div>
</div>

<style>
  .sc { display: flex; flex-direction: column; border-bottom: var(--hair); }
  .row { display: flex; align-items: center; gap: 8px; padding: 6px 4px; border-bottom: var(--hair); }
  .row.on .act { color: var(--primary); }
  .row.end { border-bottom: 0; justify-content: flex-end; }
  .act { flex: 1; min-width: 0; font-size: 12.5px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* The combination reads as chrome: monospace, like every key hint in the app. */
  .key { flex: none; min-width: 132px; height: 26px; padding: 0 10px; border: var(--hair); border-radius: var(--r-xs); background: var(--surface-high); color: var(--on-surface); font: 11px/1 var(--mono); }
  .key:hover { box-shadow: none; border-color: var(--outline); }
  .key.on { border-color: var(--primary); color: var(--primary); }
  .warn { margin: 0 4px 6px; font-size: 11.5px; line-height: 15px; color: var(--waiting); }
  .err { margin: 6px 4px; font-size: 12px; line-height: 16px; color: var(--error); }
</style>
