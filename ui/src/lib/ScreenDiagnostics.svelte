<script lang="ts">
  // "Diagnóstico de pantalla" (odd/tasks/browser-phone.md L18): a phone-only row of Ajustes, its own lazy chunk (a phone
  // that never opens Ajustes needs none of it), that measures the window it was opened in and prints the numbers the
  // owner's next iPhone test must report — the mode, the window, the visual viewport and its scale, the page and its
  // content, the screen, the pixel ratio, the four safe-area insets and the iOS version. Nothing here is sent
  // anywhere: the values are shown and copied by the owner into the report. No token, key or URL is read.
  import Icon from "./Icon.svelte";
  import { tauriInvoke } from "./events";
  import { isStandalone } from "./pwa";
  import { displayMode, screenReport, type Measure } from "./screenInfo";

  let open = $state(false);
  /** The measurement taken when the row was opened: a page's geometry changes with the keyboard and on a resume, so the
   *  row says what it was at that moment and "Volver a medir" takes it again. */
  let measured = $state<Measure | null>(null);
  let copied = $state<"ok" | "fail" | null>(null);

  /** `env(safe-area-inset-*)` is only readable through CSS: a probe element's computed paddings are the four values. */
  function insets(): { top: number; right: number; bottom: number; left: number } {
    const probe = document.createElement("div");
    probe.style.cssText =
      "position:fixed;left:0;top:0;visibility:hidden;pointer-events:none;padding:env(safe-area-inset-top) env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left)";
    document.body.append(probe);
    const style = getComputedStyle(probe);
    const px = (v: string) => Math.round((parseFloat(v) || 0) * 100) / 100;
    const out = { top: px(style.paddingTop), right: px(style.paddingRight), bottom: px(style.paddingBottom), left: px(style.paddingLeft) };
    probe.remove();
    return out;
  }

  /** The page as it is right now; `pwa.ts` owns what "installed" means, as everywhere else. */
  function measure(): Measure {
    const root = document.documentElement;
    const v = window.visualViewport;
    return {
      mode: displayMode({ standalone: isStandalone(window), app: tauriInvoke(window) !== null }),
      userAgent: navigator.userAgent,
      inner: { width: window.innerWidth, height: window.innerHeight },
      visual: v ? { width: v.width, height: v.height, scale: v.scale } : null,
      client: { width: root.clientWidth, height: root.clientHeight },
      scroll: { width: root.scrollWidth, height: root.scrollHeight },
      screen: { width: window.screen.width, height: window.screen.height },
      dpr: window.devicePixelRatio,
      insets: insets(),
    };
  }

  function toggle() {
    open = !open;
    remeasure();
  }

  /** Takes the numbers again (the row is open): geometry moves with the keyboard and on a resume, and a "Copiado" from
   *  the previous measurement would no longer describe what is on screen. */
  function remeasure() {
    copied = null;
    measured = open ? measure() : null;
  }

  async function copy() {
    if (!measured) return;
    try {
      await navigator.clipboard.writeText(screenReport(measured));
      copied = "ok";
    } catch {
      // No async clipboard (an older WebView, or a page without the permission): the text stays selectable below.
      copied = "fail";
    }
  }
</script>

<div class="sec">Pantalla</div>
<div class="pgroup">
  <div class="prow">
    <Icon name="i-monitor" size={18} />
    <span class="pl">
      <b>Diagnóstico de pantalla</b>
      <span>Qué mide la app instalada: ventana, área visible, escala y márgenes seguros.</span>
    </span>
    <button class="btn outlined sm" aria-expanded={open} onclick={toggle}>{open ? "Cerrar" : "Ver"}</button>
  </div>
  {#if open && measured}
    <div class="prow top">
      <span class="pl">
        <span class="dump">{screenReport(measured)}</span>
        <span class="acts">
          <button class="act" onclick={copy}>Copiar</button>
          <button class="act" onclick={remeasure}>Volver a medir</button>
          {#if copied === "ok"}<span role="status">Copiado</span>{:else if copied === "fail"}<span role="alert">No se pudo copiar: selecciona el texto</span>{/if}
        </span>
      </span>
    </div>
  {/if}
</div>

<style>
  /* Ajustes' phone card, copied to the token rules (a child's elements never take the parent's scoped styles): a
     label-caps section title over a grouped card, the icon left and the action right. */
  .sec { display: flex; align-items: center; height: 28px; margin-top: 10px; padding: 0 4px; font-size: 10.5px; font-weight: 600; letter-spacing: 0.06em; text-transform: uppercase; color: var(--outline); }
  .pgroup { margin-top: 4px; background: var(--surface-container); border-radius: var(--r-md); overflow: hidden; }
  .prow { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 14px; }
  .prow + .prow { border-top: var(--hair); }
  .prow > :global(svg) { flex: none; color: var(--on-surface-variant); }
  .prow.top { align-items: flex-start; }
  .pl { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; font: var(--t-body); }
  .pl b { font-weight: 500; }
  .pl span { font: 12px/16px var(--font); color: var(--outline); }
  /* The measured block: monospace so the numbers line up, selectable so it can be copied by hand where the clipboard
     is refused. It is the only place a phone shows raw values, so it wraps rather than scrolls sideways. */
  .pl .dump { font: 12px/17px var(--mono); color: var(--on-surface-variant); white-space: pre-wrap; overflow-wrap: anywhere; }
  .pl .acts { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-top: 8px; }
  .pl .act { padding: 4px 10px; border: 1px solid var(--outline); border-radius: var(--r-sm); background: none; color: var(--on-surface); font: 12px/16px var(--font); cursor: pointer; }
</style>
