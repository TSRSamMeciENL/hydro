<script lang="ts">
  import { onDestroy, onMount } from "svelte";
  import { api } from "./api";
  import { ask } from "./dialog";
  import { activeCount, deviceRows, linkedRows, type Device } from "./devices";
  import { machineState, type MachineInfo, type MachineState, type PairedEntry } from "./machines";
  import { countdown, isLoopback, pairError, pairPayload, withAddress } from "./pairing";
  import { pairLink } from "./pairLink";
  import { afterStart, fromError, fromNetwork, fromStart, httpsState, httpsUrl, networkLine, TAILSCALE_DOWNLOAD, type HttpsState, type NetState, type Network } from "./pairingNetwork";
  import { encodeQr, qrPath } from "./qr";
  import Icon from "./Icon.svelte";
  import { isTopLayer } from "./Sheet.svelte";

  /** Ajustes › Equipos y dispositivos (hydro-floating S7, artboard 13): the machines this PC opens from here, the
   *  devices that may enter this one (rename and revoke as always), and the pairing dialog with its phone/PC choice. */
  let {
    token,
    machine,
    machines = [],
    states = {},
    manage = true,
    onforget,
  }: {
    token: string;
    machine: MachineInfo | null;
    /** The machines this PC linked, as this browser keeps them. */
    machines?: PairedEntry[];
    /** What each of them answered last. */
    states?: Record<string, { state: MachineState }>;
    /** Whether this page holds the owner token of the machine in scope: a device key never lists its devices. */
    manage?: boolean;
    onforget?: (id: string) => void;
  } = $props();

  /** The two ways to pair: a phone scans the code, another PC types it (artboard 13 screen 1). */
  let kind = $state<"phone" | "pc">("phone");

  interface Pairing {
    code: string;
    expires_at: string;
    url: string;
    qr: string;
  }

  const ADDRESS_KEY = "hydro.pairAddress";
  /** How long a code lives (phase 7 S1), for the ring around the countdown. */
  const TTL_MS = 5 * 60_000;

  let devices = $state<Device[]>([]);
  let error = $state<string | null>(null);
  let now = $state(Date.now());
  let editing = $state<string | null>(null);
  let draft = $state("");
  let dialog = $state(false);
  let box = $state<HTMLDivElement>();
  let pairing = $state<Pairing | null>(null);
  let pairingError = $state<string | null>(null);
  /** The address the phone should use, as last confirmed; asked for when the daemon's own is loopback. */
  let address = $state(localStorage.getItem(ADDRESS_KEY) ?? "");
  /** What the owner is typing; it counts once confirmed with "Use". */
  let typed = $state("");
  let editAddress = $state(false);
  /** The owner picked the address in this dialog. */
  let custom = $state(false);
  /** Devices there were when the code was made; a new one means the phone linked. */
  let known = new Set<string>();
  let linked = $state<Device | null>(null);
  let timer: ReturnType<typeof setInterval> | undefined;
  /** Where the dialog is with Tailscale; "unknown" (an older daemon) keeps the typed-address flow. */
  let net = $state<NetState>({ kind: "checking" });
  /** What hydrod last said about its network, for the page's status line and the HTTPS controls. */
  let network = $state<Network | null>(null);
  /** A request to turn HTTPS on or off is on its way. */
  let httpsBusy = $state(false);
  /** The QR shows the browser link (a phone with no app store) or the `hydro://` code the Android app scans. */
  let qrFor = $state<"browser" | "app">("browser");
  /** The link was copied to the clipboard just now. */
  let copied = $state(false);

  let rows = $derived(deviceRows(devices, now));
  let opened = $derived(linkedRows(machines, states));
  /** The machine the list belongs to: a linked machine's key is not the owner of this PC, and switching machines asks again. */
  let loadedFor = "";
  $effect(() => {
    const key = `${token}\n${manage}`;
    if (key === loadedFor) return;
    loadedFor = key;
    load();
  });
  let line = $derived(networkLine(network));
  /** The code is made and shown only once the phone can reach this computer (or the daemon cannot say). */
  let codeStep = $derived(net.kind === "ready" || net.kind === "unknown");
  let loopback = $derived(net.kind === "unknown" && !!pairing && isLoopback(pairing.url));
  /** The owner's address when it is usable (not loopback). */
  let chosen = $derived.by(() => {
    const url = pairing && address.trim() ? withAddress(pairing.url, address) : null;
    return url && !isLoopback(url) ? url : null;
  });
  /** What `tailscale serve` publishes, and the `https://` address the phone opens. */
  let secure = $derived<HttpsState>(httpsState(network));
  /** Whether there is anything for Serve to publish: Tailscale installed and connected (the dialog's own rows say so). */
  let httpsAvailable = $derived(secure.kind !== "unsupported" && !!network?.tailscale.running);
  let secureUrl = $derived(httpsUrl(network));
  /** The link that pairs the phone's browser by itself: the one-time code, never the owner token. */
  let browserLink = $derived(pairing && secureUrl ? pairLink(secureUrl, pairing.code) : null);
  /** What the QR points the phone to: the daemon's address, unless it is loopback or the owner changed it. */
  let phoneUrl = $derived(!pairing ? null : secureUrl ?? (net.kind === "ready" ? net.url : loopback || custom ? chosen : pairing.url));
  let qr = $derived(
    pairing && (browserLink && qrFor === "browser" ? encodeQr(browserLink) : phoneUrl ? encodeQr(pairPayload(phoneUrl, pairing.code)) : null),
  );
  let left = $derived(pairing ? countdown(pairing.expires_at, now) : null);
  let fraction = $derived(pairing ? Math.max(0, Math.min(1, (Date.parse(pairing.expires_at) - now) / TTL_MS)) : 0);

  async function load() {
    // A device key would only get 403: the list belongs to the owner of the machine in scope.
    if (!manage) return;
    try {
      devices = await api<Device[]>(token, "GET", "/devices");
      error = null;
    } catch (e) {
      error = pairError((e as Error).message);
    }
  }

  onMount(() => {
    // The list itself comes with the machine in scope (`loadedFor` above), so a switch loads that machine's devices.
    readNetwork();
    let ticks = 0;
    timer = setInterval(() => {
      now = Date.now();
      // While a code is shown, look for the phone that uses it every 3 s.
      if (dialog && pairing && !linked && left && ++ticks % 3 === 0) watch();
    }, 1000);
  });
  onDestroy(() => clearInterval(timer));

  async function watch() {
    await load();
    linked = devices.find((d) => !known.has(d.id)) ?? null;
  }

  /** `GET /api/network`; a failure is the dialog's state too (404: an older daemon). */
  async function readNetwork(): Promise<NetState> {
    try {
      network = await api<Network>(token, "GET", "/network");
      return fromNetwork(network);
    } catch (e) {
      network = null;
      return fromError(pairError((e as Error).message));
    }
  }

  /** Checks Tailscale, turns it on when it is installed but off, and makes the code once the phone can reach it. */
  async function check() {
    pairing = null;
    pairingError = null;
    net = { kind: "checking" };
    let state = await readNetwork();
    if (state.kind === "starting") {
      net = state;
      try {
        const body = await api<unknown>(token, "POST", "/network/tailscale");
        if ((body as Network | null)?.tailscale) network = body as Network;
        state = fromStart(body) ?? (await readNetwork());
        if (state.kind === "starting" && network) state = afterStart(network);
      } catch (e) {
        state = fromError(pairError((e as Error).message));
      }
    }
    if (!dialog) return;
    net = state;
    if (codeStep) await newCode();
  }

  async function newCode() {
    pairingError = null;
    linked = null;
    known = new Set(devices.map((d) => d.id));
    try {
      pairing = await api<Pairing>(token, "POST", "/devices/pairing");
      now = Date.now();
    } catch (e) {
      pairing = null;
      pairingError = pairError((e as Error).message);
    }
  }

  /** Turns HTTPS on or off for this daemon (`tailscale serve`, owner only): exactly on this click, never on its own. */
  async function toggleHttps(on: boolean) {
    httpsBusy = true;
    pairingError = null;
    try {
      network = await api<Network>(token, on ? "POST" : "DELETE", "/network/https");
      if (!dialog) return;
      const state = fromNetwork(network);
      net = state;
      // Turning HTTPS off brings back today's flow: hydrod has to listen on the tailnet address itself.
      if (state.kind === "starting") await check();
      // The phone's address changed with HTTPS: a code from before would point the browser at the other one.
      else if (on && !linked) await newCode();
    } catch (e) {
      pairingError = pairError((e as Error).message);
    } finally {
      httpsBusy = false;
    }
  }

  /** What the HTTPS row says: the address, Tailscale's link, its failure, or that it is just off. */
  function httpsLine(state: HttpsState): string {
    switch (state.kind) {
      case "on":
        return `Activado: el teléfono abre ${state.url} con el certificado de Tailscale.`;
      case "serve-off":
        return "Tailscale tiene que habilitar Serve para tu tailnet antes de publicar HTTPS. Es un paso en Tailscale, con el enlace de abajo.";
      case "error":
        return state.message;
      case "off":
        return "Apagado: el teléfono llega por http, sin cifrar. Actívalo para abrir Hydro desde el navegador de un iPhone.";
      default:
        return "";
    }
  }

  /** Copies the pairing link, which the phone's own browser opens (a QR would need a camera app). */
  async function copyLink() {
    if (!browserLink) return;
    try {
      await navigator.clipboard.writeText(browserLink);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      pairingError = "No se pudo copiar el enlace. Mantén pulsado sobre él para copiarlo.";
    }
  }

  function openDialog() {
    dialog = true;
    editAddress = false;
    typed = address;
    check();
  }

  // Capture runs before the views' own key handlers; only the top layer answers Escape (S5).
  function onKey(ev: KeyboardEvent) {
    if (!dialog || ev.key !== "Escape" || !isTopLayer(box)) return;
    ev.preventDefault();
    ev.stopImmediatePropagation();
    closeDialog();
  }

  function closeDialog() {
    dialog = false;
    pairing = null;
    linked = null;
    load();
    readNetwork();
  }

  function useAddress(ev: SubmitEvent) {
    ev.preventDefault();
    const url = pairing && withAddress(pairing.url, typed);
    if (!url) return void (pairingError = "Escribe una dirección como fl-pc.tail1234.ts.net o 100.125.66.87.");
    if (isLoopback(url)) return void (pairingError = "Esa dirección es el loopback de este ordenador; un teléfono no puede llegar a ella.");
    pairingError = null;
    address = url.startsWith("https:") ? url : new URL(url).host;
    localStorage.setItem(ADDRESS_KEY, address);
    custom = true;
    editAddress = false;
  }

  function startRename(d: Device) {
    editing = d.id;
    draft = d.name;
  }

  async function rename(ev: SubmitEvent, id: string) {
    ev.preventDefault();
    try {
      await api(token, "PATCH", `/devices/${id}`, { name: draft.trim() });
      editing = null;
      await load();
    } catch (e) {
      error = pairError((e as Error).message);
    }
  }

  async function revoke(id: string, name: string) {
    const message = "Su clave deja de funcionar al instante y sus consolas abiertas se cierran. Sigue en la lista como revocada.";
    if (!(await ask({ title: `¿Revocar "${name}"?`, message, confirm: "Revocar", danger: true }))) return;
    let failure: string | null = null;
    try {
      await api(token, "DELETE", `/devices/${id}`);
    } catch (e) {
      failure = pairError((e as Error).message);
    }
    // The list is the truth: the request can fail after the daemon revoked the key (its connection is closed).
    await load();
    if (failure && !devices.find((d) => d.id === id)?.revoked_at) error = failure;
  }
</script>

{#snippet deviceIcon(kind: "phone" | "tablet" | "browser" | "pc")}
  <svg class="dicon" width="24" height="24" viewBox="0 0 24 24" aria-hidden="true">
    {#if kind === "phone"}
      <rect x="6.5" y="2.5" width="11" height="19" rx="2.5" fill="none" stroke="currentColor" stroke-width="2" /><path d="M10.5 18.5h3" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
    {:else if kind === "tablet"}
      <rect x="3.5" y="3.5" width="17" height="17" rx="2.5" fill="none" stroke="currentColor" stroke-width="2" /><path d="M10.5 17.5h3" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
    {:else if kind === "pc"}
      <rect x="2.5" y="4.5" width="19" height="12.5" rx="2" fill="none" stroke="currentColor" stroke-width="2" /><path d="M8 20.5h8M12 17v3.5" stroke="currentColor" stroke-width="2" stroke-linecap="round" />
    {:else}
      <circle cx="12" cy="12" r="9" fill="none" stroke="currentColor" stroke-width="2" /><path d="M3 12h18M12 3c3 3.5 3 14.5 0 18M12 3c-3 3.5-3 14.5 0 18" fill="none" stroke="currentColor" stroke-width="1.6" />
    {/if}
  </svg>
{/snippet}

<div class="devices">
  <div class="sec first"><h2>Equipos y dispositivos</h2></div>
  {#if manage}
    <!-- This PC's own card: only the machine this page holds the owner token of is this one. -->
    <div class="thispc">
      <Icon name="i-terminal" size={24} />
      <span class="tx">
        <b>{machine?.name ?? location.hostname} (este ordenador)</b>
        <span>{[machine?.version && `Hydro ${machine.version}`, machine?.os, `escuchando en ${machine?.url ?? location.origin}`].filter(Boolean).join(" · ")}</span>
        {#if line && network}<span class="tsline"><span class="dot {network.tailscale.listening ? 'done' : 'off'}"></span>{line}</span>{/if}
      </span>
      <span class="dstate active"><span class="dot done"></span>En línea</span>
    </div>
  {/if}
  <div class="sec">
    <h2>Equipos que abro desde aquí</h2>
  </div>
  {#if opened.length}
    <ul class="linked">
      {#each opened as row (row.id)}
        {@const look = machineState(row.state)}
        <li>
          <Icon name="i-terminal" size={16} />
          <span class="tx"><b>{row.name}</b><span>{row.detail}</span></span>
          <span class="dstate"><span class="dot {look.dot}"></span>{look.text}</span>
          <button class="btn text sm danger" title="Quitar" aria-label="Quitar {row.name}" onclick={() => onforget?.(row.id)}>Quitar</button>
        </li>
      {/each}
    </ul>
  {:else}
    <p class="empty">Aún no abres ningún otro equipo. Usa el nombre del equipo arriba a la izquierda → <b>Conectar a otro equipo</b>.</p>
  {/if}
  <div class="sec">
    <h2>Pueden entrar a este equipo{manage ? ` · ${activeCount(devices)} activo${activeCount(devices) === 1 ? "" : "s"}` : ""}</h2>
    {#if manage}<button class="btn filled" onclick={openDialog}><Icon name="i-add" size={18} />Vincular un teléfono o PC</button>{/if}
  </div>
  {#if error}<div class="err" role="alert">{error}</div>{/if}
  {#if !manage}
    <p class="empty">Solo el propietario de este equipo puede ver y revocar sus dispositivos. Aquí sí puedes quitar los equipos que abres desde este navegador.</p>
  {/if}
  <div class="tablewrap" class:off={!manage}>
    <table>
      <thead><tr><th>Dispositivo</th><th>Vinculado</th><th>Primer inicio</th><th>Última vez</th><th>Dirección</th><th>Estado</th><th></th></tr></thead>
      <tbody>
        {#each rows as r (r.id)}
          <tr class:revoked={r.revoked}>
            <td>
              <span class="dev">
                {@render deviceIcon(r.icon)}
                {#if editing === r.id}
                  <form class="rename" onsubmit={(e) => rename(e, r.id)}>
                    <!-- svelte-ignore a11y_autofocus -->
                    <input bind:value={draft} maxlength="64" aria-label="Nombre del dispositivo" autofocus onkeydown={(e) => e.key === "Escape" && (editing = null)} />
                    <button class="btn text sm" type="submit">Guardar</button>
                  </form>
                {:else}
                  <span class="tx"><b>{r.name}</b><span>{r.platform}</span></span>
                {/if}
              </span>
            </td>
            <td data-label="Vinculado">{r.paired}</td>
            <td data-label="Primer inicio">{r.firstSeen}</td>
            <td data-label="Última vez">{r.lastSeen}</td>
            <td data-label="Dirección" class="ip">{r.ip}</td>
            <td><span class="dstate {r.tone}">{#if !r.revoked}<span class="dot {r.tone === 'active' ? 'done' : 'off'}"></span>{/if}{r.status}</span></td>
            <td class="acts">
              {#if !r.revoked && editing !== r.id}
                <button class="btn text sm" onclick={() => startRename(devices.find((d) => d.id === r.id)!)}>Renombrar</button>
                <button class="btn text sm danger" onclick={() => revoke(r.id, r.name)}>Revocar</button>
              {/if}
            </td>
          </tr>
        {:else}
          <tr><td colspan="7" class="empty">Aún no hay teléfonos vinculados. Usa “Vincular un teléfono o PC” y escanea el código con el teléfono.</td></tr>
        {/each}
      </tbody>
    </table>
  </div>
  <div class="note">
    <Icon name="i-check" size={18} />
    <span>Cada dispositivo tiene su propia clave: revocarla cierra sus sesiones al instante y las demás siguen funcionando. Los códigos de vinculación sirven una vez y caducan a los 5 minutos. Cada vinculación, cambio de nombre y revocación queda en el registro de auditoría.</span>
  </div>
</div>

<svelte:window onkeydowncapture={onKey} />
{#if dialog}
  <button class="scrim" aria-label="Cerrar" onclick={closeDialog}></button>
  <div class="dialog" role="dialog" aria-modal="true" aria-labelledby="pair-title" data-layer bind:this={box}>
    <div class="dhead">
      <Icon name="i-phone" size={18} />
      <h3 id="pair-title">Vincular un teléfono o PC</h3>
      <button class="icon-btn sm" aria-label="Cerrar" title="Cerrar · Esc" onclick={closeDialog}><Icon name="i-close" size={18} /></button>
    </div>
    <div class="dbody" class:pc={kind === "pc"}>
    {#if linked}
      <div class="linkedbox">
        <Icon name="i-check" size={24} />
        <span><b>{linked.name}</b> está vinculado. Ya puede abrir los proyectos de este ordenador con su propia clave.</span>
      </div>
      <div class="dactions"><button class="btn filled" onclick={closeDialog}>Hecho</button></div>
    {:else}
      <div class="seg" role="group" aria-label="Qué quieres vincular">
        <button class:on={kind === "phone"} aria-pressed={kind === "phone"} onclick={() => (kind = "phone")}><Icon name="i-keyboard" size={16} />Teléfono</button>
        <button class:on={kind === "pc"} aria-pressed={kind === "pc"} onclick={() => (kind = "pc")}><Icon name="i-terminal" size={16} />PC</button>
      </div>
      <div class="qrbox" class:blank={!qr || kind === "pc"}>
        {#if !codeStep}
          {#if net.kind === "checking"}<span>Comprobando Tailscale…</span>
          {:else if net.kind === "starting"}<span class="busy"><span class="spinner" aria-hidden="true"></span>Activando Tailscale…</span>
          {:else if net.kind === "not-installed"}<span>Instala Tailscale primero</span>
          {:else if net.kind === "needs-login"}<span>Inicia sesión en Tailscale primero</span>
          {:else}<span>Sin código</span>{/if}
        {:else if kind === "pc" && pairing && left}
          <span class="pcwait"><Icon name="i-terminal" size={26} />Escribe este código en el otro PC</span>
        {:else if qr && left}
          <svg viewBox="0 0 {qr.size + 8} {qr.size + 8}" role="img" aria-label="Código QR de vinculación" shape-rendering="crispEdges">
            <rect width={qr.size + 8} height={qr.size + 8} fill="#fff" />
            <path d={qrPath(qr)} fill="#000" />
          </svg>
        {:else if pairing && !left}
          <span>El código caducó</span>
        {:else if pairing}
          <span>Elige antes la dirección del teléfono</span>
        {:else}
          <span>{pairingError ? "Sin código" : "Creando un código…"}</span>
        {/if}
      </div>
      <div class="side">
        {#if httpsAvailable}
          <div class="https">
            <span class="dot {secure.kind === "on" ? "done" : "off"}"></span>
            <span class="tx"><b>HTTPS con Tailscale</b><span>{httpsLine(secure)}</span></span>
            {#if httpsBusy}
              <span class="label-s">{secure.kind === "on" ? "Apagando…" : "Activando…"}</span>
            {:else if secure.kind === "on"}
              <button class="btn tonal sm" onclick={() => toggleHttps(false)}>Apagar HTTPS</button>
            {:else if secure.kind === "off"}
              <button class="btn tonal sm" onclick={() => toggleHttps(true)}>Habilitar HTTPS</button>
            {/if}
          </div>
          {#if secure.kind === "serve-off"}
            <div class="httpsgo">
              <a class="btn tonal sm" href={secure.link} target="_blank" rel="noopener noreferrer">Habilitar Serve en Tailscale</a>
              <button class="btn text sm" onclick={check}>Ya está — comprobar de nuevo</button>
            </div>
          {:else if secure.kind === "error"}
            <div><button class="btn tonal sm" onclick={check}>Comprobar de nuevo</button></div>
          {/if}
        {/if}
        {#if net.kind === "not-installed"}
          <p class="lead">Instala Tailscale para vincular un teléfono. Permite que el teléfono llegue a este ordenador de forma segura desde cualquier sitio.</p>
          <ol class="steps">
            <li><a href={TAILSCALE_DOWNLOAD} target="_blank" rel="noopener noreferrer">Descarga Tailscale para Windows</a>, instálalo e inicia sesión.</li>
            <li>Instala Tailscale también en el teléfono, con la misma cuenta.</li>
            <li>Vuelve aquí y comprueba de nuevo.</li>
          </ol>
          <div><button class="btn filled" onclick={check}>Ya lo instalé — comprobar de nuevo</button></div>
        {:else if net.kind === "needs-login"}
          <p class="lead">Tailscale está instalado, pero tienes que iniciar sesión para que el teléfono pueda llegar a este ordenador.</p>
          {#if net.url}
            <a class="btn tonal signin" href={net.url} target="_blank" rel="noopener noreferrer">Iniciar sesión en Tailscale</a>
          {:else}
            <p class="lead">Abre Tailscale desde la barra de tareas e inicia sesión.</p>
          {/if}
          <div><button class="btn filled" onclick={check}>Ya inicié sesión — comprobar de nuevo</button></div>
        {:else if net.kind === "error"}
          <div class="err" role="alert">{net.message}</div>
          <div><button class="btn tonal" onclick={check}>Comprobar de nuevo</button></div>
        {:else if net.kind === "checking" || net.kind === "starting"}
          <p class="lead">{net.kind === "starting" ? "Tailscale está instalado; Hydro lo está activando para que el teléfono llegue a este ordenador." : "Comprobando que el teléfono puede llegar a este ordenador…"}</p>
        {:else if kind === "pc"}
          <p class="lead">En el otro PC abre Hydro, pulsa el nombre del equipo arriba a la izquierda → <b>Conectar a otro equipo</b> y escribe la dirección y el código.</p>
        {:else if secureUrl}
          <ol class="steps">
            <li>Con la cámara del teléfono, apunta al código: se abre Hydro en el navegador y se vincula solo.</li>
            <li>El código sirve una vez y caduca en 5 minutos. Después, ese navegador entra con su propia clave, que puedes revocar aquí.</li>
            <li>Para verlo como una app: <b>Compartir</b> → <b>Agregar a pantalla de inicio</b>.</li>
          </ol>
        {:else}
          <ol class="steps">
            <li>Abre Hydro en el teléfono ({net.kind === "ready" ? "con sesión iniciada en Tailscale con la misma cuenta" : "tiene que llegar a este ordenador, por ejemplo en tu tailnet"}).</li>
            <li>Toca <b>Vincular un equipo</b>.</li>
            <li>Escanea este código, o escribe la dirección y el código:</li>
          </ol>
        {/if}
        {#if pairing && codeStep}
          <div class="given">
            {#if kind === "pc"}
              <div class="field">Equipo<span class="addrline"><code>{machine?.name ?? location.hostname}</code></span></div>
            {/if}
            <div class="code">{pairing.code}</div>
            {#if left}
              <span class="expires"><span class="ring" style:--f="{fraction * 100}%" aria-hidden="true"></span>Caduca en {left} · un solo uso</span>
            {:else}
              <span class="expires gone">Caducado · crea un código nuevo</span>
            {/if}
          </div>
          {#if loopback && (!phoneUrl || editAddress)}
            <div class="warn" role="alert">
              Este código apunta a <code>{new URL(pairing.url).host}</code>, al que solo llega este ordenador. Escribe la dirección que usa el teléfono,
              por ejemplo el nombre de Tailscale de este ordenador o su IP.
            </div>
          {/if}
          {#if browserLink && left}
            <div class="field">Enlace para el navegador del teléfono
              <span class="addrline">
                <code class="plink">{browserLink}</code>
                <button class="btn text sm" onclick={copyLink}>{copied ? "Copiado" : "Copiar"}</button>
              </span>
            </div>
            <button class="btn text sm qrswap" onclick={() => (qrFor = qrFor === "browser" ? "app" : "browser")}>
              {qrFor === "browser" ? "Ver el código QR de la app de Android" : "Ver el enlace para el navegador"}
            </button>
          {/if}
          {#if secureUrl}
            <div class="field">Dirección para el teléfono (HTTPS)
              <span class="addrline"><code>{secureUrl}</code></span>
            </div>
          {:else if net.kind === "ready"}
            <div class="field">Dirección para el teléfono (Tailscale)
              <span class="addrline"><code>{phoneUrl}</code></span>
            </div>
          {:else if !phoneUrl || editAddress}
            <form class="addr" onsubmit={useAddress}>
              <label class="field">Dirección para el teléfono
                <input bind:value={typed} placeholder="fl-pc.tail1234.ts.net" autocomplete="off" spellcheck="false" />
              </label>
              <button class="btn tonal sm" type="submit">Usar</button>
            </form>
          {:else}
            <div class="field">Dirección para el teléfono
              <span class="addrline"><code>{phoneUrl}</code><button class="btn text sm" onclick={() => { typed = address; editAddress = true; }}>Cambiar</button></span>
            </div>
          {/if}
        {/if}
        {#if pairingError}<div class="err" role="alert">{pairingError}</div>{/if}
      </div>
      <div class="dactions">
        <button class="btn text" onclick={closeDialog}>Cancelar</button>
        {#if codeStep}<button class="btn tonal" onclick={newCode}>Código nuevo</button>{/if}
      </div>
    {/if}
    </div>
  </div>
{/if}

<style>
  .devices { display: flex; flex-direction: column; gap: 18px; padding-bottom: 24px; container: devices / inline-size; }
  .thispc { display: flex; align-items: center; gap: 14px; padding: 14px 16px; border-radius: var(--r-lg); background: var(--surface-container); }
  .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .tx b { font-weight: 500; }
  .tx span { font: var(--t-meta); color: var(--on-surface-variant); }
  .sec { display: flex; align-items: center; gap: 12px; }
  .sec.first { margin-top: -4px; }
  /* "Equipos que abro desde aquí": one 44 px row per linked machine, as artboard 13 draws it. */
  .linked { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  .linked li { display: flex; align-items: center; gap: 12px; min-height: 44px; padding: 4px 2px; border-bottom: 1px solid var(--outline-variant); }
  .linked li > :global(svg) { flex: none; color: var(--on-surface-variant); }
  .linked .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .linked .tx b { font-weight: 500; }
  .linked .tx span { font: var(--t-meta); color: var(--outline); }
  .empty { margin: 0; padding: 4px 2px 10px; font: var(--t-body); color: var(--on-surface-variant); }
  .tablewrap.off { display: none; }
  /* The phone/PC choice over the pairing dialog (artboard 13 screen 1). */
  .seg { grid-column: 1 / -1; display: inline-flex; align-self: flex-start; padding: 2px; border: 1px solid var(--panel-line); border-radius: var(--r-sm); background: var(--surface-low); }
  .seg button { height: 24px; padding: 0 10px; border-radius: 6px; display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--outline); background: transparent; }
  .seg button.on { background: var(--surface-high); color: var(--on-surface); }
  .dbody.pc { grid-template-columns: 1fr; }
  .pcwait { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 16px; text-align: center; font: var(--t-meta); color: var(--on-surface-variant); }
  .given { display: flex; flex-direction: column; gap: 8px; }
  .sec h2 { margin: 0; font: var(--t-title); flex: 1; }
  .tablewrap { overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; font: var(--t-body); }
  th { text-align: left; font: var(--t-meta); font-weight: 500; color: var(--on-surface-variant); padding: 8px 10px; border-bottom: 1px solid var(--outline-variant); white-space: nowrap; }
  td { padding: 10px; border-bottom: 1px solid var(--outline-variant); vertical-align: middle; white-space: nowrap; }
  td.empty { color: var(--on-surface-variant); white-space: normal; }
  .dev { display: flex; align-items: center; gap: 12px; }
  .dicon { flex: none; color: var(--on-surface-variant); }
  .ip { font: var(--t-meta); color: var(--on-surface-variant); }
  tr.revoked td { color: var(--on-surface-variant); }
  tr.revoked .tx b { text-decoration: line-through; }
  .acts { text-align: right; }
  .rename { display: flex; gap: 6px; align-items: center; }
  .rename input { width: 200px; }
  .dstate { display: inline-flex; align-items: center; gap: 6px; font: var(--t-meta); font-weight: 500; flex: none; white-space: nowrap; }
  .dstate.active { color: var(--done); }
  .dstate.idle { color: var(--on-surface-variant); }
  .dstate.revoked { color: var(--error); }
  .dot.off { background: var(--outline); }
  .btn.danger:hover { color: var(--error); }
  .note { display: flex; gap: 10px; align-items: flex-start; padding: 12px 14px; border-radius: var(--r-md); background: color-mix(in srgb, var(--primary) 8%, transparent); font: var(--t-body); color: var(--on-surface-variant); }
  .note :global(svg) { color: var(--primary); margin-top: 1px; }
  .err { background: var(--closed-bg); color: var(--error); padding: 8px 12px; border-radius: var(--r-sm); font: var(--t-body); }
  /* The dialog recipe (design/hydro-sidebar 03): --surface-container, --r-md, --shadow-dialog, 48 px header with ×. */
  .scrim { position: fixed; inset: 0; z-index: 40; padding: 0; border-radius: 0; background: var(--scrim); }
  .scrim:hover, .scrim:active { box-shadow: none; }
  .dialog { position: fixed; left: 50%; top: 50%; transform: translate(-50%, -50%); z-index: 41; width: min(640px, calc(100vw - 32px)); max-height: calc(100dvh - 32px); overflow: auto; border: 1px solid var(--panel-line); border-radius: var(--r-md); background: var(--surface-container); box-shadow: var(--shadow-dialog); display: flex; flex-direction: column; }
  .dhead { position: sticky; top: 0; z-index: 1; flex: none; display: flex; align-items: center; gap: 10px; height: 48px; padding: 0 8px 0 20px; border-bottom: var(--hair); background: var(--surface-container); }
  .dhead h3 { flex: 1; min-width: 0; margin: 0; font: var(--t-title); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dbody { display: grid; grid-template-columns: 220px 1fr; gap: 16px 24px; padding: 20px 24px 24px; }
  .qrbox { width: 220px; height: 220px; padding: 4px; border-radius: var(--r-md); background: #fff; display: grid; place-items: center; }
  .qrbox svg { width: 100%; height: 100%; }
  .qrbox.blank { background: var(--surface-highest); color: var(--on-surface-variant); text-align: center; padding: 16px; font: var(--t-body); }
  .side { display: flex; flex-direction: column; gap: 14px; min-width: 0; }
  .steps { margin: 0; padding-left: 18px; display: flex; flex-direction: column; gap: 8px; font: var(--t-body); }
  .code { font: 600 20px var(--mono); letter-spacing: 0.08em; color: var(--on-surface); margin-top: 4px; user-select: all; }
  .expires { display: inline-flex; align-items: center; gap: 8px; font: var(--t-meta); color: var(--on-surface-variant); }
  .expires.gone { color: var(--error); }
  .ring { width: 18px; height: 18px; border-radius: 50%; background: conic-gradient(var(--primary) 0 var(--f), var(--outline-variant) var(--f) 100%); }
  .tsline { display: inline-flex; align-items: center; gap: 6px; }
  /* HTTPS with Tailscale (browser-phone T1): the state, its one button, and Tailscale's own link when Serve is off. */
  .https { display: flex; align-items: center; gap: 10px; padding: 10px 12px; border-radius: var(--r-sm); background: var(--surface-high); }
  .https .tx { flex: 1; min-width: 0; }
  .https .tx b { font-size: 13px; font-weight: 500; }
  .https .tx span { font: var(--t-meta); color: var(--on-surface-variant); }
  .https .dot { width: 8px; height: 8px; border-radius: 50%; flex: none; }
  .https .dot.done { background: var(--done); }
  .https .dot.off { background: var(--outline); }
  .httpsgo { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
  .httpsgo a { text-decoration: none; }
  .plink { max-width: 320px; }
  .qrswap { align-self: flex-start; }
  .lead { margin: 0; font: var(--t-body); }
  .steps a { color: var(--primary); }
  .signin { align-self: flex-start; text-decoration: none; }
  .busy { display: inline-flex; flex-direction: column; align-items: center; gap: 12px; }
  .spinner { width: 28px; height: 28px; border-radius: 50%; border: 3px solid var(--outline-variant); border-top-color: var(--primary); animation: spin 0.9s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .warn { padding: 10px 12px; border-radius: var(--r-sm); background: var(--waiting-container); color: var(--on-waiting-container); font: var(--t-body); }
  .warn code { color: inherit; font-weight: 600; }
  .addr { display: flex; align-items: flex-end; gap: 8px; }
  .addr .field { flex: 1; }
  .field { display: flex; flex-direction: column; gap: 4px; font: var(--t-meta); color: var(--on-surface-variant); }
  .field input { height: 40px; border-color: var(--outline); }
  .addrline { display: flex; align-items: center; gap: 8px; min-width: 0; }
  .addrline code { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font: var(--t-meta); }
  .linkedbox { grid-column: 1 / -1; display: flex; gap: 12px; align-items: center; padding: 12px 14px; border-radius: var(--r-md); background: var(--done-container); color: var(--done); }
  .dactions { grid-column: 1 / -1; display: flex; justify-content: flex-end; gap: 8px; }
  /* A narrow center column: each device becomes a small card with labelled values. */
  @container devices (max-width: 720px) {
    thead { display: none; }
    table, tbody, td { display: block; }
    tr { display: grid; grid-template-columns: 1fr 1fr; gap: 4px 12px; padding: 12px 0; border-bottom: 1px solid var(--outline-variant); }
    td { border: 0; padding: 0; white-space: normal; font: var(--t-meta); }
    td:first-child, td.acts, td.empty { grid-column: 1 / -1; }
    td:first-child { font: var(--t-body); margin-bottom: 4px; }
    td[data-label]::before { content: attr(data-label) " "; color: var(--on-surface-variant); font: var(--t-meta); }
    td.acts { text-align: left; }
    td.acts:empty { display: none; }
  }
  @media (max-width: 760px) {
    .dbody { grid-template-columns: 1fr; padding: 16px; }
    .qrbox { margin: 0 auto; }
  }
</style>
