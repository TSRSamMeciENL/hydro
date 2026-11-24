<script lang="ts">
  import Icon from "./Icon.svelte";

  /** Windows or WSL for a new console in a Windows space; mounted once by consoleKind.ts, which calls `open`. */
  type Kind = "windows" | "wsl" | null;
  let shown = $state<{ name: string; cwd: string; distro: string; resolve: (kind: Kind) => void } | null>(null);
  let box = $state<HTMLDivElement>();
  let before: HTMLElement | null = null;

  /** Shows the choice; Escape, the scrim or Cancel answer null. A newer question cancels the one still open. */
  export function open(name: string, cwd: string, distro: string): Promise<Kind> {
    shown?.resolve(null);
    if (!shown) before = document.activeElement as HTMLElement | null;
    return new Promise((resolve) => {
      shown = { name, cwd, distro, resolve };
      queueMicrotask(() => box?.focus({ preventScroll: true }));
    });
  }

  function pick(kind: Kind) {
    const s = shown;
    if (!s) return;
    shown = null;
    before?.focus?.({ preventScroll: true });
    s.resolve(kind);
  }

  // Capture runs before the sheets' and the console's own key handlers, so Escape closes only this dialog.
  function onKey(e: KeyboardEvent) {
    if (!shown || e.key !== "Escape") return;
    e.preventDefault();
    e.stopImmediatePropagation();
    pick(null);
  }
</script>

<svelte:window onkeydowncapture={onKey} />
{#if shown}
  <button class="scrim" aria-label="Cancel" onclick={() => pick(null)}></button>
  <div class="kind" role="dialog" aria-modal="true" aria-labelledby="kind-title" tabindex="-1" bind:this={box}>
    <h2 id="kind-title">Open a console in {shown.name}</h2>
    <button class="opt" onclick={() => pick("windows")}>
      <Icon name="i-terminal" />
      <span class="tx"><b>Windows console</b><span title={shown.cwd}>PowerShell in {shown.cwd}</span></span>
    </button>
    <button class="opt" onclick={() => pick("wsl")}>
      <Icon name="i-terminal" />
      <span class="tx"><b>WSL console <span class="badge">WSL</span></b><span>{shown.distro}, in this project's folder</span></span>
    </button>
    <div class="actions"><button class="btn text" onclick={() => pick(null)}>Cancel</button></div>
  </div>
{/if}

<style>
  .scrim { position: fixed; inset: 0; z-index: 40; padding: 0; border-radius: 0; background: rgba(0, 0, 0, 0.5); }
  .scrim:hover, .scrim:active { box-shadow: none; }
  .kind { position: fixed; left: 50%; top: 50%; translate: -50% -50%; z-index: 41; width: min(420px, calc(100vw - 48px)); max-height: calc(100dvh - 48px); overflow: auto; padding: 24px 0 16px; border-radius: var(--r-xl); background: var(--surface-high); box-shadow: 0 8px 24px rgba(0, 0, 0, 0.5); outline: none; }
  h2 { margin: 0 24px 12px; font-size: 22px; line-height: 28px; font-weight: 500; overflow-wrap: anywhere; }
  .opt { width: 100%; display: flex; align-items: center; gap: 14px; min-height: 64px; padding: 12px 24px; border-radius: 0; background: transparent; text-align: left; }
  .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .tx b { font-weight: 500; }
  .tx > span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .badge { margin-left: 6px; padding: 0 5px; border-radius: var(--r-sm); background: var(--surface-highest); color: var(--on-surface-variant); font-size: 10px; font-weight: 600; line-height: 16px; letter-spacing: 0.04em; vertical-align: 1px; }
  .actions { display: flex; justify-content: flex-end; padding: 8px 24px 0; }
</style>
