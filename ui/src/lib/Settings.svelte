<script lang="ts">
  import type { MachineInfo, MachineState, PairedEntry } from "./machines";
  import { api, errorMessage, type Space } from "./api";
  import { getPreferences, onPreferences, setPreferences } from "./prefs";
  import { hookHealth, hookTip, hookWords } from "./hooks";
  import { loadAutosave, saveAutosave } from "./autosave";
  import Shortcuts from "./Shortcuts.svelte";
  import AgentIcon from "./AgentIcon.svelte";
  import Icon from "./Icon.svelte";
  // The accent colors (odd/tasks/accent-color.md S1, S2, S7) are this device's own, so the picker is not lazy like
  // the remote sections: it is part of Ajustes' own chunk and shown on desktop General and on the phone's page.
  import AccentPicker from "./AccentPicker.svelte";

  /** General (panels, connection) and, for the owner on desktop, Devices; a large modal on desktop, a page on phones
   * (artboard design/hydro-compact/03 screen 9: this phone, then the machine the preference is saved on). */
  let {
    token,
    owner,
    phone,
    machine,
    spaces = [],
    panels,
    app = false,
    push = null,
    linked = [],
    linkStates = {},
    initialTab = "general",
    onforget,
    onreset,
    ondisconnect,
  }: {
    token: string;
    owner: boolean;
    phone: boolean;
    machine: MachineInfo | null;
    /** The live spaces, for the agents' hook health. */
    spaces?: Space[];
    /** "Spaces 272 px · review 816 px": the side panel widths, desktop only. */
    panels: string;
    /** The Android app: no machine serves it, so there is no connection to drop; push notifications instead. */
    app?: boolean;
    /** Whether Android lets the app notify; null until it answers. */
    push?: boolean | null;
    /** The machines this PC opens from here, and what each answered last (hydro-floating S7). */
    linked?: PairedEntry[];
    linkStates?: Record<string, { state: MachineState }>;
    /** The page opened on this section (the left panel's "Vincular un teléfono o PC…"). */
    initialTab?: "general" | "commands" | "updates" | "devices";
    onforget?: (id: string) => void;
    onreset: () => void;
    ondisconnect: () => void;
  } = $props();
  const loadDevices = () => import("./Devices.svelte");
  // "Consolas y agentes" (S6) is its own lazy chunk: the lists, the commands and their dialog are not needed to show
  // the rest of Ajustes.
  const loadCommands = () => import("./ConsolesSettings.svelte");
  // The updates UI is its own lazy chunk: Settings opens it only when the user asks for it (or on a phone, below).
  const loadUpdates = () => import("./UpdatesSection.svelte");
  // "Notificaciones en este navegador" (browser-phone T4) is its own lazy chunk too: a phone that never opens Ajustes
  // needs none of the subscription code.
  const loadWebPush = () => import("./WebPushSetting.svelte");
  // "Diagnóstico de pantalla" (browser-phone L18) is its own lazy chunk: the numbers an installed iPhone app reports
  // are only needed when the owner goes looking for them.
  const loadDiagnostics = () => import("./ScreenDiagnostics.svelte");
  // svelte-ignore state_referenced_locally
  let tab = $state<"general" | "commands" | "updates" | "devices">(initialTab);
  let devices = $derived(!phone && tab === "devices");
  let commands = $derived(!phone && tab === "commands");
  let updates = $derived(!phone && tab === "updates");
  /** Only the PC's owner signs in, asks for access or installs; a device key (the phone) sees that PC's state read-only. */
  let role = $derived<"owner" | "device">(owner ? "owner" : "device");
  let agents = $derived(spaces.flatMap((s) => s.consoles.filter((c) => c.agent && !c.exited).map((c) => ({ space: s, console: c, agent: c.agent! }))));
  /** This machine's `show_ignored` preference: the Files tree follows it, here and in an open panel. */
  let showIgnored = $state(false);
  let prefError = $state<string | null>(null);
  /** Phone: the name of the machine `token` belongs to (a linked one, maybe), since that machine stores the choice. */
  let savedOn = $state<string | null>(null);

  $effect(() => {
    const t = token;
    if (!phone || !t) return;
    let live = true;
    api<MachineInfo>(t, "GET", "/machine").then((m) => live && (savedOn = m.name), () => {});
    return () => {
      live = false;
    };
  });

  $effect(() => {
    const t = token;
    if (!t) return;
    let live = true;
    getPreferences(api, t).then((p) => live && (showIgnored = p.show_ignored), () => {});
    const off = onPreferences((p) => (showIgnored = p.show_ignored));
    return () => {
      live = false;
      off();
    };
  });

  /** This device's autosave switch (on unless turned off), kept in localStorage like the panel widths. */
  let autosave = $state(loadAutosave(localStorage));

  function toggleAutosave() {
    autosave = !autosave;
    saveAutosave(localStorage, autosave);
  }

  /** Stores the choice on the machine in scope (on the phone, the one whose files are shown). */
  async function toggleIgnored() {
    const next = !showIgnored;
    showIgnored = next;
    try {
      await setPreferences(api, token, { show_ignored: next });
      prefError = null;
    } catch (e) {
      showIgnored = !next;
      prefError = (e as Error).message;
    }
  }
</script>

<div class="settings" class:full={devices || updates} class:phone>
  <!-- General and the updates always; Equipos y dispositivos too, where the linked machines can be removed even when
       this page holds a device key (the owner's own machine lists its devices as well). -->
  {#if !phone}
    <!-- The mockup's Ajustes (artboard 01 `.dlg` + `.sec`): a left column of icon rows, each with its subtitle, and the
         section on the right. -->
    <nav class="subtabs" aria-label="Secciones de Ajustes">
      <button class:on={tab === "general"} aria-current={tab === "general" ? "page" : undefined} onclick={() => (tab = "general")}>
        <Icon name="i-tune" size={15} /><span>General<small>Paneles, atajos y archivos</small></span>
      </button>
      <button class:on={commands} aria-current={commands ? "page" : undefined} onclick={() => (tab = "commands")}>
        <Icon name="i-terminal" size={15} /><span>Consolas y agentes<small>El "+" y los comandos de este equipo</small></span>
      </button>
      <button class:on={devices} aria-current={devices ? "page" : undefined} onclick={() => (tab = "devices")}>
        <Icon name="i-monitor" size={15} /><span>Equipos y dispositivos<small>Los que abres desde aquí y los que entran</small></span>
      </button>
      <button class:on={updates} aria-current={updates ? "page" : undefined} onclick={() => (tab = "updates")}>
        <Icon name="i-dl" size={15} /><span>Actualizaciones<small>Versión de Hydro y GitHub</small></span>
      </button>
    </nav>
  {/if}
  {#if updates}
    <div class="sbody">
      {#await loadUpdates() then view}
        <view.default {token} {role} />
      {:catch e}<div class="alert" role="alert">{errorMessage(e)}</div>{/await}
    </div>
  {:else if devices}
    <div class="sbody">
      {#await loadDevices() then view}
        <view.default {token} {machine} machines={linked} states={linkStates} manage={owner} {onforget} />
      {/await}
    </div>
  {:else if commands}
    <div class="sbody">
      <!-- S6: what the "+" asks, the console and agent commands of this device, and their defaults. -->
      {#await loadCommands() then view}
        <view.default {token} />
      {:catch e}<div class="alert" role="alert">{errorMessage(e)}</div>{/await}
    </div>
  {:else}
    {#if phone}
      <!-- Phone: grouped cards with a label-caps section title (artboard 08 screen 7): the section, then 48 px rows
           with their icon, their name and the switch or value at the right. -->
      <div class="sec">{app ? "Este teléfono" : "Este navegador"}</div>
      <div class="pgroup">
        <div class="prow">
          <Icon name="i-keyboard" size={18} />
          <span class="pl"><b>Guardado automático</b><span>{autosave ? "Un segundo después de dejar de escribir" : "Desactivado: Ctrl + S o el botón Guardar"}</span></span>
          <button class="switch" role="switch" aria-checked={autosave} aria-label="Guardar los archivos automáticamente" onclick={toggleAutosave}></button>
        </div>
        {#if app}
          <div class="prow">
            <Icon name="i-bell" size={18} />
            <span class="pl" class:off={push === false}><b>Notificaciones</b><span>{push === false ? "Desactivadas — permítelas en los ajustes de Android" : push ? "Los agentes que te esperan o terminan avisan acá" : "Comprobando…"}</span></span>
          </div>
        {:else}
          <div class="prow">
            <Icon name="i-cpu" size={18} />
            <span class="pl"><b>Conexión</b><span>{location.host}</span></span>
            <button class="btn outlined sm" onclick={ondisconnect}>Desconectar</button>
          </div>
        {/if}
        <div class="prow">
          <Icon name="i-files" size={18} />
          <span class="pl"><b>Archivos ignorados</b><span>{showIgnored ? "Se muestran en el árbol de Archivos" : "Ocultos, como dice .gitignore"}{prefError ? ` — ${prefError}` : ""}</span></span>
          <button class="switch" role="switch" aria-checked={showIgnored} aria-label="Mostrar los archivos ignorados" disabled={!token} onclick={toggleIgnored}></button>
        </div>
        <AccentPicker role="primary" />
        <AccentPicker role="secondary" />
      </div>
      <!-- A paired device's browser can subscribe to the notifications hydrod already pushes (browser-phone T4); the
           owner token cannot, and the section says so instead of failing. Never inside either Tauri app. -->
      {#if !app && token}
        {#await loadWebPush() then view}
          <view.default {token} {owner} />
        {:catch e}<div class="alert" role="alert">{errorMessage(e)}</div>{/await}
      {/if}
      <div class="sec">{savedOn ?? "Este equipo"}</div>
      <div class="pgroup">
        <!-- The hooks are the serving machine's agents (its live spaces), which may not be the one above. -->
        {#if machine && savedOn && machine.name !== savedOn}<div class="pmeta">{machine.name}</div>{/if}
        <div class="prow top">
          <Icon name="i-agent" size={18} />
          <span class="pl"><b>Hooks de los agentes</b><span>Si un agente se queda «sin informar», reinícialo para que cargue los hooks de Hydro.</span></span>
        </div>
        {#each agents as a (a.console.id)}
          {@const h = hookHealth(a.agent, a.console.id, Date.now())}
          <div class="prow hook" title={hookTip(h)}>
            <AgentIcon kind={a.agent.kind} label={a.agent.label} size={20} />
            <span class="pl"><b>{a.agent.label}</b><span>{a.space.name} / {a.console.name?.trim() || a.console.title}</span></span>
            <span class="hw" class:silent={h === "silent"}>{hookWords(h)}</span>
          </div>
        {:else}
          <div class="prow hook"><span class="pl">No hay agentes en marcha.</span></div>
        {/each}
      </div>
      <p class="note">Vincular, olvidar y Procesos siguen en el menú ⋮ de cada equipo.</p>
      <!-- What the installed app's window actually is (browser-phone L18): the owner's next iPhone test reports these
           numbers instead of a screenshot. Its own lazy chunk, like the notifications above. -->
      {#await loadDiagnostics() then view}
        <view.default />
      {:catch e}<div class="alert" role="alert">{errorMessage(e)}</div>{/await}
      <!-- The phone shows the paired PC's update state here, read-only (S7); no tab strip on a page. -->
      {#if token}
        {#await loadUpdates() then view}
          <view.default {token} {role} phone />
        {:catch e}<div class="alert" role="alert">{errorMessage(e)}</div>{/await}
      {/if}
    {:else}
      <div class="sbody">
      <AccentPicker role="primary" />
      <AccentPicker role="secondary" />
      <div class="setting">
        <span class="text"><b>Paneles laterales</b><span>{panels}, guardados en este dispositivo</span></span>
        <button class="btn outlined sm" onclick={onreset}>Restablecer tamaños</button>
      </div>
      <!-- The desktop's keymap (desktop-ux-batch S6): one row per action, recorded here and kept on this device. -->
      <div class="lbl">Atajos</div>
      <Shortcuts />
      <div class="setting">
        <span class="text">
          <b>Guardado automático</b>
          <span>{autosave ? "Un archivo se guarda un segundo después de dejar de escribir" : "Desactivado: guarda con Ctrl + S o el botón Guardar"} · se guarda en este dispositivo</span>
        </span>
        <button class="switch" role="switch" aria-checked={autosave} aria-label="Guardar los archivos automáticamente" onclick={toggleAutosave}></button>
      </div>
      <div class="setting">
        <span class="text"><b>Conexión</b><span>{location.host}</span></span>
        <button class="btn outlined sm" onclick={ondisconnect}>Desconectar</button>
      </div>
      <div class="setting">
        <span class="text">
          <b>Archivos ignorados</b>
          <span>{showIgnored ? "Se muestran en el árbol de Archivos" : "Ocultos, como dice .gitignore"}{prefError ? ` — ${prefError}` : ""}</span>
        </span>
        <button class="switch" role="switch" aria-checked={showIgnored} aria-label="Mostrar los archivos ignorados" disabled={!token} onclick={toggleIgnored}></button>
      </div>
      <div class="setting hooks">
        <span class="text">
          <b>Hooks de los agentes</b>
          <span>Si un agente se queda «sin informar», reinícialo para que cargue los hooks de Hydro.</span>
          {#each agents as a (a.console.id)}
            {@const h = hookHealth(a.agent, a.console.id, Date.now())}
            <span class="agent" class:silent={h === "silent"} title={hookTip(h)}><b>{a.agent.label}</b> · {a.space.name} / {a.console.name?.trim() || a.console.title} — {hookWords(h)}</span>
          {:else}
            <span class="agent">No hay agentes en marcha.</span>
          {/each}
        </span>
      </div>
      </div>
    {/if}
  {/if}
</div>

<style>
  /* Ajustes (artboard 01): a left navigation column of icon rows and the open section beside it, both inside the
     dialog's own surface. The phone keeps its single scrolling page. */
  .settings { display: grid; grid-template-columns: 196px minmax(0, 1fr); column-gap: 8px; height: 100%; overflow: hidden; box-sizing: border-box; padding: 8px 16px 16px 8px; }
  .settings.phone { display: block; max-width: 640px; padding: 0 12px 16px; height: auto; overflow: visible; }
  .sbody { min-height: 0; min-width: 0; overflow: auto; padding: 4px 4px 8px; }
  .settings.phone .sbody { overflow: visible; padding: 0; }
  /* The sections as rows in the left column: 13 px label, a 12 px subtitle on --outline, the open one on --row-on. */
  .subtabs { display: flex; flex-direction: column; gap: 2px; flex: none; min-height: 0; overflow: auto; padding: 4px 0; }
  .subtabs button { display: flex; align-items: center; justify-content: flex-start; gap: 10px; min-height: 40px; padding: 6px 10px; background: transparent; border-radius: var(--r-sm); color: var(--on-surface-variant); font-size: 13px; font-weight: 400; text-align: left; }
  .subtabs button > :global(svg) { width: 15px; height: 15px; flex: none; color: var(--outline); }
  .subtabs button:hover { box-shadow: none; background: var(--hover); color: var(--on-surface); }
  .subtabs .on { background: var(--row-on); color: var(--on-surface); }
  .subtabs .on > :global(svg) { color: var(--primary); }
  .subtabs button span { display: flex; flex-direction: column; min-width: 0; }
  .subtabs button span small { font-size: 12px; line-height: 16px; color: var(--outline); font-weight: 400; }
  /* One row per setting over a hairline, no tonal cards. */
  .setting { display: flex; align-items: center; gap: 16px; padding: 10px 4px; border-bottom: var(--hair); flex: none; }
  .settings.phone .setting { padding: 12px 12px 12px 16px; border-bottom: 1px solid var(--surface-container); }
  .setting .text { flex: 1; display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .setting .text b { font-weight: 500; }
  .settings.phone .setting .text b { font-size: 14px; line-height: 19px; }
  .setting .text span { font: 12px/16px var(--font); color: var(--outline); }
  .setting.hooks .text { gap: 4px; }
  /* Phone: label-caps section titles, agent hook rows with their word at the right (ok in green, silent in amber). */
  .lbl { display: flex; align-items: center; height: 32px; padding: 0 16px; font: var(--t-label); letter-spacing: 0.08em; color: var(--outline); text-transform: uppercase; overflow: hidden; white-space: nowrap; flex: none; }
  /* A hook row's word: green while its agent reports, amber when it went silent (the phone's grouped card). */
  .hw { flex: none; font: var(--t-meta); color: var(--done); }
  .hw.silent { color: var(--waiting); }
  .note { margin: 16px 4px 0; padding: 0; font: 12px/16px var(--font); color: var(--outline); }
  /* Phone (artboard 08 screen 7): the section title, then a grouped card whose rows are 48 px high and split by
     hairlines, each with its icon, its name and the switch or value at the right. */
  .sec { display: flex; align-items: center; height: 28px; margin-top: 10px; padding: 0 4px; font-size: 10.5px; font-weight: 600; letter-spacing: 0.06em; text-transform: uppercase; color: var(--outline); }
  .sec:first-child { margin-top: 4px; }
  .pgroup { margin-top: 4px; background: var(--surface-container); border-radius: var(--r-md); overflow: hidden; }
  .prow { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 8px 14px; border-bottom: var(--hair); }
  .prow:last-child { border-bottom: 0; }
  .prow > :global(svg) { flex: none; color: var(--on-surface-variant); }
  .prow.top { align-items: flex-start; }
  .prow .pl { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; font: var(--t-body); }
  .prow .pl b { font-weight: 500; }
  .prow .pl span { font: 12px/16px var(--font); color: var(--outline); }
  .prow .pl.off span { color: var(--waiting); }
  .pmeta { padding: 8px 14px 0; font: 12px/16px var(--font); color: var(--outline); }
  .prow .hw { flex: none; }
  .prow.hook .pl { font-size: 13.5px; }
  .setting .agent b { color: var(--on-surface); }
  .setting .agent.silent { color: var(--waiting); }
</style>
