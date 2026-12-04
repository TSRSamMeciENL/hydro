<script lang="ts">
  // The "Comando personalizado" dialog of artboard design/hydro-floating/11: a name, a command (text), its type and
  // "Usar como predeterminado". Mounted once by ConsolesSettings.svelte, in the settings' own lazy chunk.
  import { isTopLayer } from "./Sheet.svelte";
  import Icon from "./Icon.svelte";
  import type { CustomDraft } from "./consoleCommands";

  let shown = $state<{ draft: CustomDraft; error: string | null; resolve: (d: CustomDraft | null) => void } | null>(null);
  let box = $state<HTMLDivElement>();
  let nameInput = $state<HTMLInputElement>();
  let commandInput = $state<HTMLInputElement>();
  let before: HTMLElement | null = null;

  /** The values the fields show (the dialog edits a copy of `draft`). */
  let name = $state("");
  let command = $state("");
  let kind = $state<CustomDraft["kind"]>("agent");
  let makeDefault = $state(false);

  /** Asks for a command; an existing one is edited in place. `null` when cancelled. */
  export function open(draft?: CustomDraft): Promise<CustomDraft | null> {
    shown?.resolve(null);
    if (!shown) before = document.activeElement as HTMLElement | null;
    name = draft?.name ?? "";
    command = draft?.command ?? "";
    kind = draft?.kind ?? "agent";
    makeDefault = draft?.makeDefault ?? false;
    return new Promise((resolve) => {
      shown = { draft: draft ?? { name: "", command: "", kind: "agent" }, error: null, resolve };
      queueMicrotask(() => (name.trim() ? commandInput : nameInput)?.focus({ preventScroll: true }));
    });
  }

  function close(value: CustomDraft | null) {
    const s = shown;
    if (!s) return;
    shown = null;
    before?.focus?.({ preventScroll: true });
    s.resolve(value);
  }

  /** Cancelar, the ×, Escape and a click on the scrim all answer `null`; the fields know nothing was kept. */
  function cancel() {
    close(null);
  }

  /** Guardar: the Spanish reason stays in the dialog until the fields are usable. */
  function save(e?: SubmitEvent) {
    e?.preventDefault();
    if (!shown) return;
    if (!name.trim()) {
      shown.error = "El nombre no puede estar vacío";
      nameInput?.focus();
      return;
    }
    if (!command.trim()) {
      shown.error = "El comando no puede estar vacío";
      commandInput?.focus();
      return;
    }
    close({ name: name.trim(), command: command.trim(), kind, makeDefault });
  }

  // Capture runs before the settings' own key handlers; only the top layer answers Escape.
  function onKey(e: KeyboardEvent) {
    if (!shown || e.key !== "Escape" || !isTopLayer(box)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    cancel();
  }
</script>

<svelte:window onkeydowncapture={onKey} />
{#if shown}
  <button class="scrim" aria-label="Cancelar" onclick={cancel}></button>
  <div class="dlg" role="dialog" aria-modal="true" aria-labelledby="custom-command-title" data-layer bind:this={box} tabindex="-1">
    <div class="head">
      <Icon name="i-terminal" size={18} />
      <h2 id="custom-command-title">Comando personalizado</h2>
      <button class="icon-btn" title="Cancelar · Esc" aria-label="Cancelar" onclick={cancel}><Icon name="i-close" size={16} /></button>
    </div>
    <form class="body" onsubmit={save}>
      <label class="field">
        <span>Nombre</span>
        <input bind:this={nameInput} bind:value={name} placeholder="Revisor" spellcheck="false" autocomplete="off" />
      </label>
      <label class="field">
        <span>Comando</span>
        <input class="mono" bind:this={commandInput} bind:value={command} placeholder="claude --permission-mode plan" spellcheck="false" autocomplete="off" autocapitalize="off" aria-describedby="custom-command-hint" />
        <span class="hint" id="custom-command-hint">Se ejecuta en la carpeta del proyecto, tal como lo escribes.</span>
      </label>
      <div class="field">
        <span>Tipo</span>
        <div class="segmented" role="radiogroup" aria-label="Tipo">
          {#each [["agent", "Agente", "i-agent"], ["console", "Consola", "i-terminal"]] as [value, label, icon] (value)}
            <button type="button" role="radio" aria-checked={kind === value} class:on={kind === value} onclick={() => (kind = value as CustomDraft["kind"])}>
              <Icon name={icon} size={16} />{label}
            </button>
          {/each}
        </div>
      </div>
      <label class="check">
        <input type="checkbox" bind:checked={makeDefault} />
        <span>Usar como predeterminado</span>
      </label>
      {#if shown.error}<p class="error" role="alert">{shown.error}</p>{/if}
      <div class="actions">
        <button type="button" class="btn text" onclick={cancel}>Cancelar</button>
        <button type="submit" class="btn filled">Guardar</button>
      </div>
    </form>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 46; padding: 0; border-radius: 0; background: var(--scrim); }
  .scrim:hover, .scrim:active { box-shadow: none; }
  /* The dialog recipe: --surface-container, --r-md, --shadow-dialog, a 48 px title row. */
  .dlg { position: fixed; z-index: 47; left: 50%; top: 50%; transform: translate(-50%, -50%); width: min(460px, calc(100vw - 24px)); background: var(--surface-container); border-radius: var(--r-md); box-shadow: var(--shadow-dialog); outline: none; }
  .head { display: flex; align-items: center; gap: 10px; height: 48px; padding: 0 8px 0 16px; border-bottom: var(--hair); }
  .head h2 { flex: 1; margin: 0; font: var(--t-title); }
  .head > :global(svg) { color: var(--on-surface-variant); }
  .body { display: flex; flex-direction: column; gap: 14px; padding: 16px; }
  .field { display: flex; flex-direction: column; gap: 4px; }
  .field > span { font: var(--t-label); letter-spacing: 0.06em; color: var(--outline); text-transform: uppercase; }
  .field .hint { font: var(--t-meta); color: var(--outline); text-transform: none; letter-spacing: 0; }
  .field input { height: 30px; padding: 0 8px; background: var(--surface-low); border: var(--hair); border-radius: var(--r-xs); color: var(--on-surface); font: var(--t-body); }
  .field input.mono { font: 12.5px/18px var(--mono); }
  .field input:focus-visible { outline: none; border-color: var(--primary); }
  .segmented button { display: inline-flex; align-items: center; gap: 6px; height: 26px; }
  .check { display: flex; align-items: center; gap: 10px; font: var(--t-body); }
  .check input { width: 16px; height: 16px; accent-color: var(--primary); }
  .error { margin: 0; font: var(--t-meta); color: var(--error); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
</style>
