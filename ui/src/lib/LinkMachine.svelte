<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { appLabel, deviceLabel, normalizeCode, normalizeUrl, pairWith, parsePairing, sameMachine } from "./pairing";
  import { errorMessage } from "./api";
  import { tauriInvoke } from "./events";
  import { revealInScroller } from "./viewport";
  import type { PairedEntry } from "./machines";
  import Icon from "./Icon.svelte";

  /** Phone: link a machine by its pairing QR or by typing its address and code (artboard 03, "Link a machine"). */
  let {
    url = "",
    subtitle = "Escanea el código de tu ordenador",
    app = false,
    /** The installed app with no session: the browser is on the machine that pairs it, and iOS keeps its storage apart
     *  from Safari's, so all it types is a code of its own (browser-phone L15 bug 4). */
    standalone = false,
    onlinked,
    oncancel,
  }: {
    url?: string;
    subtitle?: string;
    /** The Android app: its native scanner reads the QR, and it links as "Hydro app". */
    app?: boolean;
    standalone?: boolean;
    onlinked: (entry: PairedEntry) => void;
    oncancel: () => void;
  } = $props();

  // svelte-ignore state_referenced_locally
  const label = app ? appLabel(navigator.userAgent) : deviceLabel(navigator.userAgent);
  // svelte-ignore state_referenced_locally
  const invoke = app ? tauriInvoke(window) : null;
  // svelte-ignore state_referenced_locally
  let address = $state(url);
  let code = $state("");
  let name = $state(label.name);
  let busy = $state(false);
  let error = $state<string | null>(null);
  /** The browser is already on the machine it pairs with: the address field would only ask for what the page knows. It is
   *  decided from the address the screen opened with, so a typed one is never taken away mid-word. */
  // svelte-ignore state_referenced_locally
  const onThisMachine = sameMachine(url, location.origin);
  let form = $state<HTMLDivElement>();

  /** iOS's keyboard covers the page instead of resizing it: the form scrolls the field being typed into above it, when
   *  the field takes the focus and again as the keyboard opens and changes the visible area (browser-phone L15 bug 1). */
  function reveal(field: Element | null) {
    if (field && form) revealInScroller(form, field, 16);
  }

  function revealFocused(ev?: FocusEvent) {
    reveal((ev?.target as Element | null) ?? document.activeElement);
  }

  $effect(() => {
    const view = window.visualViewport;
    const again = () => {
      const field = document.activeElement;
      if (field && form?.contains(field)) reveal(field);
    };
    view?.addEventListener("resize", again);
    return () => view?.removeEventListener("resize", again);
  });

  type Detector = { detect(source: HTMLVideoElement): Promise<{ rawValue: string }[]> };
  const Barcode = (window as unknown as { BarcodeDetector?: new (o: { formats: string[] }) => Detector }).BarcodeDetector;
  // The camera needs BarcodeDetector and a secure page (https or localhost); otherwise the code is typed.
  const canScan = !!invoke || (typeof Barcode === "function" && !!navigator.mediaDevices?.getUserMedia);
  let scanning = $state(false);
  let video = $state<HTMLVideoElement | null>(null);
  let stream: MediaStream | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined;

  /** Fills the form from the QR text; false when it is not a pairing code. */
  function take(text: string): boolean {
    const found = parsePairing(text);
    if (!found) return false;
    address = found.url;
    code = found.code;
    return true;
  }

  function stop() {
    clearTimeout(timer);
    stream?.getTracks().forEach((t) => t.stop());
    stream = null;
    scanning = false;
  }

  /** The app's scanner draws the camera under the page, which turns transparent but for a frame and Cancel. */
  let native = $state(false);
  $effect(() => {
    document.documentElement.classList.toggle("scanning", native);
    return () => document.documentElement.classList.remove("scanning");
  });

  async function scanNative(call: NonNullable<typeof invoke>) {
    error = null;
    try {
      let p = (await call("plugin:barcode-scanner|check_permissions")) as { camera?: string } | null;
      if (p?.camera !== "granted") p = (await call("plugin:barcode-scanner|request_permissions")) as { camera?: string } | null;
      if (p?.camera !== "granted") return void (error = "Hydro no puede usar la cámara. Permítelo en los ajustes de Android, o escribe la dirección y el código.");
      native = true;
      const hit = (await call("plugin:barcode-scanner|scan", { formats: ["QR_CODE"], windowed: true })) as { content?: string } | null;
      native = false;
      if (take(hit?.content ?? "")) link();
      else error = "Ese código QR no es un código de vinculación de Hydro. Escanea el de Ajustes › Dispositivos › Vincular un teléfono.";
    } catch (e) {
      native = false;
      // Cancel (the button or leaving the screen) rejects the scan with "cancelled".
      if (!/cancel/i.test(errorMessage(e))) error = `La cámara no pudo escanear (${errorMessage(e)}). Escribe la dirección y el código.`;
    }
  }

  function cancelNative() {
    if (native) invoke?.("plugin:barcode-scanner|cancel").catch(() => {});
    native = false;
  }

  async function scan() {
    if (invoke) return scanNative(invoke);
    error = null;
    try {
      stream = await navigator.mediaDevices.getUserMedia({ video: { facingMode: "environment" } });
    } catch {
      error = "La cámara no está disponible. Escribe la dirección y el código.";
      return;
    }
    scanning = true;
    await tick();
    if (!video) return stop();
    video.srcObject = stream;
    await video.play().catch(() => {});
    const detector = new Barcode!({ formats: ["qr_code"] });
    const look = async () => {
      if (!scanning || !video) return;
      const codes = await detector.detect(video).catch(() => []);
      const hit = codes.find((c) => parsePairing(c.rawValue));
      if (hit && take(hit.rawValue)) {
        stop();
        link();
      } else {
        timer = setTimeout(look, 250);
      }
    };
    look();
  }

  onDestroy(() => {
    stop();
    cancelNative();
  });

  async function link(ev?: SubmitEvent) {
    ev?.preventDefault();
    error = null;
    // The whole QR text pasted in the code field works too.
    if (code.trim().toLowerCase().startsWith("hydro://")) take(code);
    const target = normalizeUrl(address);
    const pairing = normalizeCode(code);
    if (!target) return void (error = "Escribe la dirección del ordenador, por ejemplo 100.125.66.87:7420.");
    if (!pairing) return void (error = "Escribe el código que muestra el ordenador: HYD-XXXX-XXXX.");
    busy = true;
    try {
      onlinked(await pairWith((input, init) => fetch(input, init), target, pairing, name.trim() || label.name, label.platform));
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
    }
  }
</script>

{#if native}
  <div class="native">
    <span class="frame"></span>
    <span class="hint">Apunta la cámara al código QR de tu ordenador</span>
    <button class="btn filled stopcam" onclick={cancelNative}>Cancelar</button>
  </div>
{:else}
<header class="ptop">
  <button class="icon-btn" aria-label="Volver" onclick={oncancel}><Icon name="i-back" size={20} /></button>
  <span class="t"><b>Vincular un equipo</b><span class="ps">{subtitle}</span></span>
</header>
<div class="body" bind:this={form} onfocusin={revealFocused}>
  {#if scanning}
    <div class="cam">
      <!-- svelte-ignore a11y_media_has_caption -->
      <video bind:this={video} playsinline muted></video>
      <span class="frame"></span>
      <span class="scanline"></span>
      <button class="btn tonal stopcam" onclick={stop}>Escribir el código</button>
    </div>
  {:else if canScan}
    <div class="cam idle">
      <button class="btn filled" onclick={scan}><Icon name="i-search" size={18} />Escanear el código QR</button>
    </div>
  {:else}
    <div class="cam idle">
      <p class="noscan"><Icon name="i-keyboard" size={24} /><span>Este navegador no puede escanear aquí (la cámara necesita una página segura y soporte de QR). Escribe la dirección y el código que muestra el ordenador, o pega el texto completo <code>hydro://pair…</code> en el campo del código.</span></p>
    </div>
  {/if}
  <form class="pairsheet" onsubmit={link}>
    {#if standalone}
      <span class="note">Hydro está instalado como app: iOS guarda su sesión aparte de la del navegador. En el ordenador, Ajustes › Dispositivos › <b>Vincular un teléfono</b>: escribe aquí el código nuevo. Sirve una vez y caduca en 5 minutos.</span>
    {:else}
      <span class="label-l">En el ordenador: Ajustes › Dispositivos › Vincular un teléfono</span>
    {/if}
    <span class="muted">O escribe el código que muestra. Sirve una vez y caduca en 5 minutos; este teléfono recibe su propia clave, que puedes revocar desde el ordenador.</span>
    {#if onThisMachine}
      <span class="muted">Este navegador ya está en <b>{location.host}</b>: solo hace falta el código.</span>
    {:else}
      <label class="field">Dirección del ordenador
        <input bind:value={address} placeholder="100.125.66.87:7420" autocomplete="off" autocapitalize="off" spellcheck="false" inputmode="url" />
      </label>
    {/if}
    <label class="field">Código
      <input class="code" bind:value={code} placeholder="HYD-XXXX-XXXX" autocomplete="off" autocapitalize="characters" spellcheck="false" />
    </label>
    <label class="field">Nombre de este teléfono
      <input bind:value={name} maxlength="64" autocomplete="off" />
    </label>
    {#if error}<div class="err" role="alert">{error}</div>{/if}
    <button class="btn filled" type="submit" disabled={busy}>{busy ? "Vinculando…" : "Vincular"}</button>
  </form>
</div>
{/if}

<style>
  /* The compact phone header (S13, artboard 08 `.ptop`): 44 px, a 15 px one-line title, an 11.5 px second line. */
  .ptop { display: flex; align-items: center; gap: 4px; min-height: calc(var(--p-top-compact) + env(safe-area-inset-top)); padding: env(safe-area-inset-top) 4px 0 6px; flex: none; }
  .ptop .icon-btn { width: 34px; height: 34px; flex: none; display: grid; place-items: center; border-radius: var(--r-xs); background: transparent; color: var(--on-surface-variant); }
  .ptop .t { flex: 1; min-width: 0; display: flex; flex-direction: column; padding-left: 4px; }
  .ptop .t b { font-size: 15px; font-weight: 600; line-height: 19px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ptop .ps { font-size: 11.5px; line-height: 14px; color: var(--outline); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; overflow: auto; scroll-padding-bottom: calc(16px + env(safe-area-inset-bottom)); }
  .cam { flex: 1; min-height: 260px; position: relative; display: grid; place-items: center; overflow: hidden; background: linear-gradient(160deg, var(--surface-high), var(--surface-lowest)); }
  .cam video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .cam.idle { min-height: 160px; }
  .frame { position: relative; width: 236px; height: 236px; border: 3px solid var(--primary); border-radius: 20px; clip-path: polygon(0 0, 28% 0, 28% 6%, 6% 6%, 6% 28%, 0 28%, 0 72%, 6% 72%, 6% 94%, 28% 94%, 28% 100%, 72% 100%, 72% 94%, 94% 94%, 94% 72%, 100% 72%, 100% 28%, 94% 28%, 94% 6%, 72% 6%, 72% 0, 100% 0, 100% 100%, 0 100%); }
  .scanline { position: absolute; left: 50%; width: 208px; margin-left: -104px; top: 50%; height: 2px; background: var(--primary); box-shadow: 0 0 12px var(--primary); animation: scan 2.4s ease-in-out infinite; }
  @keyframes scan { 0%, 100% { transform: translateY(-100px); } 50% { transform: translateY(100px); } }
  .stopcam { position: absolute; bottom: 16px; }
  :global(html.scanning), :global(html.scanning body), :global(html.scanning #app), :global(html.scanning .phone) { background: transparent !important; }
  .native { position: fixed; inset: 0; display: grid; place-items: center; }
  .native .stopcam { bottom: calc(32px + env(safe-area-inset-bottom)); left: 50%; translate: -50% 0; }
  .native .hint { position: absolute; top: calc(48px + env(safe-area-inset-top)); left: 24px; right: 24px; text-align: center; padding: 8px 12px; border-radius: var(--r-sm); background: rgba(0, 0, 0, 0.55); color: var(--on-surface); font-size: 13px; }
  .noscan { max-width: 340px; margin: 24px; display: flex; flex-direction: column; align-items: center; gap: 12px; text-align: center; font-size: 13px; line-height: 19px; color: var(--on-surface-variant); }
  .pairsheet { background: var(--surface-low); border-radius: 28px 28px 0 0; padding: 16px 20px calc(16px + env(safe-area-inset-bottom)); display: flex; flex-direction: column; gap: 10px; margin-top: auto; }
  .muted { font-size: 12px; line-height: 17px; color: var(--on-surface-variant); }
  .note { font-size: 12px; line-height: 17px; color: var(--on-surface); background: var(--surface-high); border-radius: var(--r-sm); padding: 10px 12px; }
  .note b, .muted b { font-weight: 600; color: var(--on-surface); }
  .field { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--on-surface-variant); }
  .field input { height: 48px; padding: 0 14px; border-color: var(--outline); font-size: 15px; }
  .field .code { font: 16px var(--mono); letter-spacing: 0.08em; text-transform: uppercase; }
  .err { background: var(--closed-bg); color: var(--error); padding: 8px 12px; border-radius: var(--r-sm); font-size: 13px; line-height: 18px; }
</style>
