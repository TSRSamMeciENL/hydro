<script lang="ts">
  // The full "¿Qué consola abrir?" question: a right click (Shift+F10, the menu key) on the tab strip's "+" on the PC,
  // and a long press on the phone's "+". It lists every entry of Ajustes → "Consolas y agentes", Consolas first and
  // Agentes after, each row with its icon and its name only — no command, like the two-item menu — and the default of
  // each kind marked. Mounted once by consoleKind.ts, in the dialog's lazy chunk, so nothing of it is in the first load.
  //
  // On the PC it is the two-item menu's own popover under the "+" (artboard 10): role menu, arrows, Escape, focus back.
  // On the phone it is the shared bottom Sheet with 48 px rows, the list being too long for a thumb-sized popover.
  import Icon from "./Icon.svelte";
  import Sheet, { isTopLayer } from "./Sheet.svelte";
  import { entryIcon, type Entry, type PickerGroup } from "./consoleCommands";

  /** The question on screen: its groups, whether it draws as a sheet, where, and who waits for the answer. */
  type Asked = { groups: PickerGroup[]; sheet: boolean; x: number; y: number; resolve: (entry: Entry | null) => void };
  let shown = $state<Asked | null>(null);
  let box = $state<HTMLDivElement>();
  let before: HTMLElement | null = null;

  /**
   * Asks under `anchor` (a sheet when `sheet`, which has no anchor) which entry to open. A newer question cancels the
   * one still open; a closed question answers null and hands the focus back to the "+".
   */
  export function open(groups: PickerGroup[], { anchor, sheet = false }: { anchor?: HTMLElement | null; sheet?: boolean } = {}): Promise<Entry | null> {
    shown?.resolve(null);
    if (!shown) before = document.activeElement as HTMLElement | null;
    const at = anchor?.getBoundingClientRect();
    return new Promise((resolve) => {
      shown = {
        groups,
        sheet,
        x: at ? Math.max(4, Math.min(at.left, innerWidth - 248)) : 4,
        y: at ? Math.max(4, Math.min(at.bottom + 4, innerHeight - 40)) : 4,
        resolve,
      };
      if (!sheet) queueMicrotask(() => box?.focus({ preventScroll: true }));
    });
  }

  /** An answer: it closes, hands the focus back to the "+" and says which entry to open. */
  function pick(entry: Entry) {
    const s = shown;
    if (!s) return;
    shown = null;
    before?.focus?.({ preventScroll: true });
    s.resolve(entry);
  }

  function close() {
    shown?.resolve(null);
    shown = null;
    before?.focus?.({ preventScroll: true });
  }

  // Capture runs before the console's own key handlers; only the top layer answers Escape. The sheet has the rule of
  // its own (Sheet.svelte), so this one stays out of its way.
  function onKey(e: KeyboardEvent) {
    if (!shown || shown.sheet || e.key !== "Escape" || !isTopLayer(box)) return;
    e.preventDefault();
    e.stopImmediatePropagation();
    close();
  }

  /** Down and Up walk every row of the menu, both groups included, like any menu. */
  function arrows(e: KeyboardEvent) {
    if (!shown || shown.sheet || (e.key !== "ArrowDown" && e.key !== "ArrowUp")) return;
    const items = [...(box?.querySelectorAll<HTMLElement>('[role="menuitemradio"]') ?? [])];
    if (!items.length) return;
    e.preventDefault();
    const at = items.indexOf(document.activeElement as HTMLElement);
    const next = e.key === "ArrowDown" ? (at + 1) % items.length : at <= 0 ? items.length - 1 : at - 1;
    items[next].focus();
  }
</script>

<svelte:window onkeydowncapture={onKey} />
{#if shown?.sheet}
  <Sheet title="¿Qué consola abrir?" onclose={close}>
    {#each shown.groups as group (group.kind)}
      <div class="group" role="group" aria-label={group.title}>
        <div class="gh">{group.title}</div>
        {#each group.entries as entry (entry.id)}
          <button class="srow" onclick={() => pick(entry)}>
            <Icon name={entryIcon(entry)} size={20} />
            <span class="t">{entry.label}</span>
            {#if group.defaultId === entry.id}<span class="mk"><Icon name="i-check" size={18} label="Predeterminada" /></span>{/if}
          </button>
        {/each}
      </div>
    {/each}
  </Sheet>
{:else if shown}
  <button class="scrim" aria-label="Cerrar el menú" onclick={close}></button>
  <div
    class="menu"
    role="menu"
    aria-label="¿Qué consola abrir?"
    tabindex="-1"
    data-layer
    bind:this={box}
    onkeydown={arrows}
    style:left="{shown.x}px"
    style:top="{shown.y}px"
  >
    {#each shown.groups as group (group.kind)}
      <div class="group" role="group" aria-label={group.title}>
        <div class="gh" aria-hidden="true">{group.title}</div>
        {#each group.entries as entry (entry.id)}
          <button role="menuitemradio" tabindex="-1" aria-checked={group.defaultId === entry.id} onclick={() => pick(entry)}>
            <Icon name={entryIcon(entry)} size={16} />
            <span class="t">{entry.label}</span>
            {#if group.defaultId === entry.id}<span class="mk"><Icon name="i-check" size={16} label="Predeterminada" /></span>{/if}
          </button>
        {/each}
      </div>
    {/each}
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 44; padding: 0; border-radius: 0; background: transparent; }
  .scrim:hover, .scrim:active { box-shadow: none; }
  /* The two-item menu's own recipe (artboard 01/10): the dialog's surface, a --panel-line edge, --r-md and
     --shadow-dialog, 5 px of padding, 32 px rows on --r-sm and the 8 % --hover layer. Wider, since the names are longer,
     and capped so a long list (every distro, every agent) scrolls instead of leaving the window. */
  .menu { position: fixed; z-index: 45; width: 240px; max-height: calc(100dvh - 8px); overflow: auto; padding: 5px; background: var(--surface-container); border: 1px solid var(--panel-line); border-radius: var(--r-md); box-shadow: var(--shadow-dialog); outline: none; }
  /* The group heading is the app's small label over its rows; the group after it starts over a hairline. */
  .gh { padding: 4px 10px 2px; color: var(--on-surface-variant); font: var(--t-label); letter-spacing: 0.04em; text-transform: uppercase; }
  .group + .group { margin-top: 4px; padding-top: 4px; border-top: var(--hair); }
  .menu [role="menuitemradio"] { display: flex; align-items: center; gap: 10px; width: 100%; height: 32px; padding: 0 10px; background: transparent; border-radius: var(--r-sm); text-align: left; font-size: 13px; font-weight: 400; color: var(--on-surface); }
  .menu [role="menuitemradio"] > :global(svg) { width: 15px; height: 15px; flex: none; color: var(--on-surface-variant); }
  .menu [role="menuitemradio"] .t { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .menu [role="menuitemradio"]:hover, .menu [role="menuitemradio"]:focus-visible { background: var(--hover); box-shadow: none; }
  /* The mark of the kind's default: the primary check, after the name. */
  .mk { display: inline-flex; flex: none; color: var(--primary); }
  /* Phones: the sheet's rows, 48 px in the thumb zone, over the same hairline between groups. */
  .srow { display: flex; align-items: center; gap: 12px; width: 100%; height: 48px; padding: 0 18px; border-radius: 0; background: transparent; text-align: left; font: var(--t-body); color: var(--on-surface); }
  .srow:hover, .srow:focus-visible { background: var(--hover); box-shadow: none; }
  .srow > :global(svg) { flex: none; color: var(--on-surface-variant); }
  .srow .t { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }

</style>
