<script lang="ts">
  import { onDestroy, tick } from "svelte";
  import { appLabel, deviceLabel, normalizeCode, normalizeUrl, pairWith, parsePairing } from "./pairing";
  import { errorMessage } from "./api";
  import { tauriInvoke } from "./events";
  import type { PairedEntry } from "./machines";
  import Icon from "./Icon.svelte";

  /** Phone: link a machine by its pairing QR or by typing its address and code (artboard 03, "Link a machine"). */
  let {
    url = "",
    subtitle = "Scan the code on your computer",
    app = false,
    onlinked,
    oncancel,
  }: {
    url?: string;
    subtitle?: string;
    /** The Android app: its native scanner reads the QR, and it links as "Hydro app". */
    app?: boolean;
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
      if (p?.camera !== "granted") return void (error = "Hydro may not use the camera. Allow it in Android settings, or type the address and code.");
      native = true;
      const hit = (await call("plugin:barcode-scanner|scan", { formats: ["QR_CODE"], windowed: true })) as { content?: string } | null;
      native = false;
      if (take(hit?.content ?? "")) link();
      else error = "That QR code is not a Hydro pairing code. Scan the one in Settings › Devices › Link a phone.";
    } catch (e) {
      native = false;
      // Cancel (the button or leaving the screen) rejects the scan with "cancelled".
      if (!/cancel/i.test(errorMessage(e))) error = `The camera could not scan (${errorMessage(e)}). Type the address and code instead.`;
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
      error = "The camera is not available. Type the address and code instead.";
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
    if (!target) return void (error = "Enter the computer's address, for example 100.125.66.87:7420.");
    if (!pairing) return void (error = "Enter the code the computer shows: HYD-XXXX-XXXX.");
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
    <span class="hint">Point the camera at the QR code on your computer</span>
    <button class="btn filled stopcam" onclick={cancelNative}>Cancel</button>
  </div>
{:else}
<header class="ptop">
  <button class="icon-btn" aria-label="Back" onclick={oncancel}><Icon name="i-back" /></button>
  <span class="t"><b>Link a machine</b><span>{subtitle}</span></span>
</header>
<div class="body">
  {#if scanning}
    <div class="cam">
      <!-- svelte-ignore a11y_media_has_caption -->
      <video bind:this={video} playsinline muted></video>
      <span class="frame"></span>
      <span class="scanline"></span>
      <button class="btn tonal stopcam" onclick={stop}>Type the code</button>
    </div>
  {:else if canScan}
    <div class="cam idle">
      <button class="btn filled" onclick={scan}><Icon name="i-search" size={18} />Scan the QR code</button>
    </div>
  {:else}
    <div class="cam idle">
      <p class="noscan"><Icon name="i-keyboard" size={24} /><span>This browser cannot scan here (the camera needs a secure page and QR support). Type the address and code the computer shows, or paste the whole <code>hydro://pair…</code> text in the code field.</span></p>
    </div>
  {/if}
  <form class="pairsheet" onsubmit={link}>
    <span class="label-l">On the computer: Settings › Devices › Link a phone</span>
    <span class="muted">Or type the code it shows. It works once and expires in 5 minutes; this phone gets its own key, which you can revoke from the computer.</span>
    <label class="field">Computer address
      <input bind:value={address} placeholder="100.125.66.87:7420" autocomplete="off" autocapitalize="off" spellcheck="false" inputmode="url" />
    </label>
    <label class="field">Code
      <input class="code" bind:value={code} placeholder="HYD-XXXX-XXXX" autocomplete="off" autocapitalize="characters" spellcheck="false" />
    </label>
    <label class="field">This phone's name
      <input bind:value={name} maxlength="64" autocomplete="off" />
    </label>
    {#if error}<div class="err" role="alert">{error}</div>{/if}
    <button class="btn filled" type="submit" disabled={busy}>{busy ? "Linking…" : "Link"}</button>
  </form>
</div>
{/if}

<style>
  .ptop { display: flex; align-items: center; gap: 6px; min-height: 56px; padding: env(safe-area-inset-top) 4px 0 8px; flex: none; }
  .ptop .t { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .ptop .t b { font-size: 16px; font-weight: 600; line-height: 22px; }
  .ptop .t span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); }
  .body { flex: 1; min-height: 0; display: flex; flex-direction: column; overflow: auto; }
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
  .field { display: flex; flex-direction: column; gap: 4px; font-size: 12px; color: var(--on-surface-variant); }
  .field input { height: 48px; padding: 0 14px; border-color: var(--outline); font-size: 15px; }
  .field .code { font: 16px var(--mono); letter-spacing: 0.08em; text-transform: uppercase; }
  .err { background: var(--closed-bg); color: var(--error); padding: 8px 12px; border-radius: var(--r-sm); font-size: 13px; line-height: 18px; }
</style>
