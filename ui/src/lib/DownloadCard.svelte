<!-- The phone's download card (odd/tasks/hydro-floating.md S11, artboard 17 screens 1-3): it floats above the bottom
     of the file list with the name, the running line ("31,1 de 48,6 MB · 4,2 MB/s"), the percentage, a progressbar and
     a cancel ✕; when done it says "Guardado en Descargas" and offers "Ver en Descargas" and "Abrir". Loaded with the
     lazy Files panel, never in the first load. -->
<script lang="ts">
  import Icon from "./Icon.svelte";
  import { downloadPercent, folderLabel, progressLabel } from "./transfer";

  let {
    name,
    done,
    total,
    bps,
    phase,
    folder = null,
    error = null,
    /** Whether the Android app can open the saved file (a phone browser can only save it). */
    canopen = true,
    oncancel,
    onclose,
    onopen,
    ondownloads,
  }: {
    name: string;
    done: number;
    total: number | null;
    bps: number | null;
    /** Running, saved, or the failure the machine answered with. */
    phase: "running" | "done" | "failed";
    /** Where the Android app saved it (its MediaStore folder is still "Downloads"). */
    folder?: string | null;
    error?: string | null;
    canopen?: boolean;
    oncancel: () => void;
    onclose: () => void;
    /** Opens the saved file with the app Android has for its type. */
    onopen: () => void;
    /** Opens the system downloads app. */
    ondownloads: () => void;
  } = $props();

  let value = $derived(downloadPercent(done, total));
</script>

<div class="dlc" role="status" aria-live="polite">
  <div class="head">
    {#if phase === "done"}
      <span class="ok" aria-hidden="true"><Icon name="i-check" size={20} /></span>
    {:else if phase === "failed"}
      <span class="bad" aria-hidden="true"><Icon name="i-close" size={20} /></span>
    {:else}
      <span class="dl" aria-hidden="true"><Icon name="i-download" size={20} /></span>
    {/if}
    <div class="tx">
      <div class="nm" title={name}>{name}</div>
      {#if phase === "done"}
        <div class="sub">Guardado en {folderLabel(folder ?? "Descargas")}</div>
      {:else if phase === "failed"}
        <div class="sub err">{error ?? "No se pudo descargar el archivo"}</div>
      {:else}
        <div class="sub">{progressLabel(done, total, bps)}</div>
      {/if}
    </div>
    {#if phase === "running"}<b class="pct">{value}%</b>{/if}
    <button class="icon-btn close" aria-label={phase === "running" ? "Cancelar descarga" : "Cerrar"} title={phase === "running" ? "Cancelar descarga" : "Cerrar"} onclick={phase === "running" ? oncancel : onclose}>
      <Icon name="i-close" size={18} />
    </button>
  </div>
  {#if phase === "running"}
    <div class="prog" role="progressbar" aria-label="Descargando {name}" aria-valuenow={value} aria-valuemin="0" aria-valuemax="100">
      <span style:width="{value}%"></span>
    </div>
  {:else if phase === "done"}
    <div class="acts">
      {#if canopen}
        <button class="btn outlined" onclick={ondownloads}><Icon name="i-folder-open" size={16} />Ver en Descargas</button>
        <button class="btn filled" onclick={onopen}><Icon name="i-external" size={16} />Abrir</button>
      {:else}
        <button class="btn outlined" onclick={onclose}>Cerrar</button>
      {/if}
    </div>
  {:else}
    <div class="acts">
      <button class="btn outlined" onclick={onclose}>Cerrar</button>
    </div>
  {/if}
</div>

<style>
  /* The artboard's floating card: over the list, inset 12 px and above the bottom bar. */
  .dlc { position: fixed; left: 12px; right: 12px; bottom: 20px; z-index: 60; padding: 14px; background: var(--surface-high); border: 1px solid var(--panel-line); border-radius: var(--r-lg); box-shadow: var(--shadow-pop); }
  .head { display: flex; align-items: center; gap: 12px; min-width: 0; }
  .head > :global(svg) { flex: none; }
  .ok { display: grid; place-items: center; flex: none; color: var(--done); }
  .bad { display: grid; place-items: center; flex: none; color: var(--error); }
  .dl { display: grid; place-items: center; flex: none; color: var(--on-surface-variant); }
  .tx { flex: 1; min-width: 0; }
  .nm { font: var(--t-body); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub { font: var(--t-meta); color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .sub.err { color: var(--error); white-space: normal; overflow-wrap: anywhere; }
  .pct { flex: none; font: 600 16px/22px var(--mono); color: var(--primary); }
  .close { width: 28px; height: 28px; flex: none; }
  .prog { height: 6px; margin-top: 12px; border-radius: var(--r-full); background: var(--surface-highest); overflow: hidden; }
  .prog span { display: block; height: 100%; border-radius: var(--r-full); background: var(--primary); transition: width 0.15s linear; }
  .acts { display: flex; gap: 8px; margin-top: 12px; }
  .acts .btn { flex: 1; justify-content: center; height: 38px; }
  @media (prefers-reduced-motion: reduce) {
    .prog span { transition: none; }
  }
</style>
