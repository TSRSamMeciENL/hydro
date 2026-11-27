<script lang="ts">
  // Naming a console from the phone (spec odd/tasks/console-tabs.md S6): the chip's long-press menu opens this sheet
  // with the field, Save, Cancel and "Use automatic name". The field checks what hydrod checks (consoleTabs.ts
  // `checkName`) before anything is sent; the daemon's own 400 text shows as the shell's error.
  import { onMount, tick, untrack } from "svelte";
  import { checkName, NAME_MAX } from "./consoleTabs";
  import type { Console } from "./api";
  import Sheet from "./Sheet.svelte";

  let {
    console: c,
    onsave,
    onclose,
  }: {
    console: Console;
    /** The name to keep, `null` for the automatic title. */
    onsave: (name: string | null) => void;
    onclose: () => void;
  } = $props();

  // The field starts on the console's current name; the sheet is mounted per opening, so it never follows the prop.
  let text = $state(untrack(() => c.name ?? ""));
  let error = $state<string | null>(null);
  let field = $state<HTMLInputElement>();

  // After the sheet mounted (it focuses its own box first), the field takes the focus so typing renames the console.
  onMount(() => {
    tick().then(() => field?.focus({ preventScroll: true }));
  });

  function save() {
    const check = checkName(text);
    if (!check.ok) {
      error = check.error;
      return;
    }
    onsave(check.name);
  }
</script>

<Sheet title="Renombrar consola" onclose={onclose}>
  <div class="rn">
    <label class="fld">
      <span>Nombre</span>
      <input
        bind:this={field}
        bind:value={text}
        maxlength={NAME_MAX}
        placeholder={c.title}
        aria-invalid={error ? "true" : undefined}
        aria-describedby={error ? "rn-error" : "rn-hint"}
        onkeydown={(e) => {
          if (e.key === "Enter") {
            e.preventDefault();
            save();
          }
        }}
      />
    </label>
    {#if error}<p class="err" id="rn-error" role="alert">{error}</p>{/if}
    <p class="hint" id="rn-hint">Déjalo vacío para mantener el nombre automático ({c.title}).</p>
    <div class="row">
      <button class="btn text" onclick={() => onsave(null)}>Usar el nombre automático</button>
      <span class="grow"></span>
      <button class="btn text" onclick={onclose}>Cancelar</button>
      <button class="btn filled" onclick={save}>Guardar</button>
    </div>
  </div>
</Sheet>

<style>
  .rn { padding: 4px 20px calc(8px + env(safe-area-inset-bottom)); }
  .fld { display: block; }
  .fld > span { display: block; padding-bottom: 4px; font: 11px/16px var(--mono); letter-spacing: 0.06em; color: var(--on-surface-variant); text-transform: uppercase; }
  .fld input { height: 40px; font-size: 14px; }
  .fld input[aria-invalid="true"] { border-color: var(--error); }
  .hint { margin: 6px 0 0; font-size: 12px; line-height: 17px; color: var(--on-surface-variant); }
  .err { margin: 6px 0 0; font-size: 12px; line-height: 17px; color: var(--error); }
  .row { display: flex; align-items: center; gap: 4px; flex-wrap: wrap; padding-top: 12px; }
  .grow { flex: 1; }
</style>
