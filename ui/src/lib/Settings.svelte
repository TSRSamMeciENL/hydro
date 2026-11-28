<script lang="ts">
  import type { MachineInfo } from "./machines";
  import { api, errorMessage, getPreferences, onPreferences, setPreferences, type Shell, type Space } from "./api";
  import { hookHealth, hookTip, hookWords } from "./hooks";
  import { loadAutosave, saveAutosave } from "./autosave";
  import Shortcuts from "./Shortcuts.svelte";
  import AgentIcon from "./AgentIcon.svelte";
  import type { DefaultChoice } from "./consoleMenu";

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
    onreset: () => void;
    ondisconnect: () => void;
  } = $props();
  const loadDevices = () => import("./Devices.svelte");
  // The updates UI is its own lazy chunk: Settings opens it only when the user asks for it (or on a phone, below).
  const loadUpdates = () => import("./UpdatesSection.svelte");
  let tab = $state<"general" | "updates" | "devices">("general");
  let devices = $derived(owner && !phone && tab === "devices");
  let updates = $derived(owner && !phone && tab === "updates");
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
    getPreferences(t).then((p) => live && (showIgnored = p.show_ignored), () => {});
    const off = onPreferences((p) => (showIgnored = p.show_ignored));
    return () => {
      live = false;
      off();
    };
  });

  /** This device's autosave switch (on unless turned off), kept in localStorage like the panel widths. */
  let autosave = $state(loadAutosave(localStorage));

  /** S8: the console kinds the machine serving the UI can start, `null` while they load. */
  let consoleKinds = $state<Shell[] | null>(null);
  /** The id this device saved for that machine, or `null` for its Windows default console (S6). */
  let savedConsole = $state<string | null>(null);
  /** consoleMenu's helpers, in their own chunk (they are shared with the "+" menu and its dialog chunk). */
  let menu = $state<typeof import("./consoleMenu") | null>(null);

  /** The same per-device key the new-console "+" menu uses: on desktop the machine serving the UI is the origin. */
  const defaultConsoleKey = () => location.origin;

  $effect(() => {
    const t = token;
    // Desktop only: the phone asks Windows/WSL when it starts a console, and its kind is the machine's own.
    if (phone || !t) return;
    let live = true;
    (async () => {
      const m = await import("./consoleMenu");
      const w = await import("./wslConsole");
      if (!live) return;
      menu = m;
      savedConsole = m.savedDefault(localStorage, defaultConsoleKey());
      // `GET /api/shells`, and today's two kinds on a daemon without that route (`shellsOrToday`).
      consoleKinds = await m.shellsOrToday(t, api, w.distros);
    })();
    return () => {
      live = false;
    };
  });

  let consoleChoice = $derived<{ items: DefaultChoice[]; selected: string | null } | null>(
    menu && consoleKinds ? menu.defaultConsoleChoices(consoleKinds, savedConsole) : null,
  );

  /** Stores this device's default console for this machine, the key the "+" menu reads back. */
  async function chooseConsole(id: string | null) {
    const m = menu ?? (await import("./consoleMenu"));
    m.chooseDefault(localStorage, defaultConsoleKey(), id);
    savedConsole = m.savedDefault(localStorage, defaultConsoleKey());
  }

  function toggleAutosave() {
    autosave = !autosave;
    saveAutosave(localStorage, autosave);
  }

  /** Stores the choice on the machine in scope (on the phone, the one whose files are shown). */
  async function toggleIgnored() {
    const next = !showIgnored;
    showIgnored = next;
    try {
      await setPreferences(token, { show_ignored: next });
      prefError = null;
    } catch (e) {
      showIgnored = !next;
      prefError = (e as Error).message;
    }
  }
</script>

<div class="settings" class:full={devices || updates} class:phone>
  <!-- Devices is the owner's page; a device key never sees it (it would only get 403 "owner only"). -->
  {#if owner && !phone}
    <nav class="subtabs" aria-label="Secciones de Ajustes">
      <button class:on={tab === "general"} aria-current={tab === "general" ? "page" : undefined} onclick={() => (tab = "general")}>General</button>
      <button class:on={updates} aria-current={updates ? "page" : undefined} onclick={() => (tab = "updates")}>Actualizaciones</button>
      <button class:on={devices} aria-current={devices ? "page" : undefined} onclick={() => (tab = "devices")}>Dispositivos</button>
    </nav>
  {/if}
  {#if updates}
    {#await loadUpdates() then view}
      <view.default {token} {role} />
    {:catch e}<div class="alert" role="alert">{errorMessage(e)}</div>{/await}
  {:else if devices}
    {#await loadDevices() then view}
      <view.default {token} {machine} />
    {/await}
  {:else}
    {#if !phone}
      <div class="setting">
        <span class="text"><b>Paneles laterales</b><span>{panels}, guardados en este dispositivo</span></span>
        <button class="btn outlined sm" onclick={onreset}>Restablecer tamaños</button>
      </div>
      <!-- S8: this device's default console, the key the new-console "+" menu reads and writes, so both stay in sync. -->
      <div class="lbl">Consola predeterminada</div>
      {#if consoleChoice}
        <div class="kinds" role="radiogroup" aria-label="Consola predeterminada">
          {#each consoleChoice.items as item (item.id ?? "none")}
            <button class="kind" role="radio" aria-checked={consoleChoice.selected === item.id} onclick={() => chooseConsole(item.id)}>
              <span class="mark" aria-hidden="true"></span>
              <span class="t">{item.label}</span>
              {#if consoleChoice.selected === item.id}<span class="default">predeterminada</span>{/if}
            </button>
          {/each}
        </div>
        <p class="note">El botón + abre esta consola en este dispositivo, y el menú de nueva consola la muestra marcada.</p>
      {:else}
        <p class="note">Leyendo las consolas de este equipo…</p>
      {/if}
      <!-- The desktop's keymap (desktop-ux-batch S6): one row per action, recorded here and kept on this device. -->
      <div class="lbl">Atajos</div>
      <Shortcuts />
    {/if}
    {#if phone}<div class="lbl">{app ? "Este teléfono" : "Este navegador"}</div>{/if}
    <div class="setting">
      <span class="text">
        <b>Guardado automático</b>
        <span>{autosave ? "Un archivo se guarda un segundo después de dejar de escribir" : "Desactivado: guarda con Ctrl + S o el botón Guardar"} · se guarda en este dispositivo</span>
      </span>
      <button class="switch" role="switch" aria-checked={autosave} aria-label="Guardar los archivos automáticamente" onclick={toggleAutosave}></button>
    </div>
    {#if app}
      <div class="setting">
        <span class="text">
          <b>Notificaciones</b>
          <span class:off={push === false}>{push === false ? "Notificaciones desactivadas — permítelas en los ajustes de Android" : push ? "Activadas: los agentes que te esperan o terminan avisan a este teléfono" : "Comprobando…"}</span>
        </span>
      </div>
    {:else}
      <div class="setting">
        <span class="text"><b>Conexión</b><span>{location.host}</span></span>
        <button class="btn outlined sm" onclick={ondisconnect}>Desconectar</button>
      </div>
    {/if}
    {#if phone}<div class="lbl">{savedOn ?? "Este equipo"}</div>{/if}
    <div class="setting">
      <span class="text">
        <b>Archivos ignorados</b>
        <span>{showIgnored ? "Se muestran en el árbol de Archivos" : "Ocultos, como dice .gitignore"}{phone && savedOn ? ` · guardado en ${savedOn}` : ""}{prefError ? ` — ${prefError}` : ""}</span>
      </span>
      <button class="switch" role="switch" aria-checked={showIgnored} aria-label="Mostrar los archivos ignorados" disabled={!token} onclick={toggleIgnored}></button>
    </div>
    {#if phone}
      <!-- The hooks are the serving machine's agents (its live spaces), which may not be the one above. -->
      {#if machine && savedOn && machine.name !== savedOn}<div class="lbl">{machine.name}</div>{/if}
      <div class="setting top"><span class="text"><b>Hooks de los agentes</b><span>Si un agente se queda "sin informar", reinícialo para que cargue los hooks de Hydro.</span></span></div>
      {#each agents as a (a.console.id)}
        {@const h = hookHealth(a.agent, a.console.id, Date.now())}
        <div class="hook" title={hookTip(h)}>
          <AgentIcon kind={a.agent.kind} label={a.agent.label} size={18} />
          <span class="grow">{a.agent.label} · {a.space.name} / {a.console.name?.trim() || a.console.title}</span>
          <span class="hw" class:silent={h === "silent"}>{hookWords(h)}</span>
        </div>
      {:else}
        <div class="hook"><span class="grow">No hay agentes en marcha.</span></div>
      {/each}
      <p class="note">Vincular, olvidar y Procesos siguen en el menú ⋮ de cada equipo.</p>
      <!-- The phone shows the paired PC's update state here, read-only (S7); no tab strip on a page. -->
      {#if token}
        {#await loadUpdates() then view}
          <view.default {token} {role} phone />
        {:catch e}<div class="alert" role="alert">{errorMessage(e)}</div>{/await}
      {/if}
    {:else}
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
    {/if}
  {/if}
</div>

<style>
  .settings { padding: 0 16px 16px; display: flex; flex-direction: column; height: 100%; overflow: auto; box-sizing: border-box; }
  .settings.phone { max-width: 640px; padding: 0 0 16px; height: auto; overflow: visible; }
  /* Sections as a 30 px tab strip over a hairline, the open one with a 2 px accent (as the review panel's). */
  .subtabs { display: flex; height: var(--strip); border-bottom: var(--hair); margin-bottom: 4px; flex: none; }
  .subtabs button { height: 100%; padding: 0 12px; background: transparent; border-radius: 0; color: var(--on-surface-variant); font: var(--t-body); position: relative; }
  .subtabs button:hover { box-shadow: none; color: var(--on-surface); }
  .subtabs .on { color: var(--on-surface); }
  .subtabs .on::after { content: ""; position: absolute; left: 6px; right: 6px; bottom: -1px; height: 2px; border-radius: 2px; background: var(--primary); }
  /* One row per setting over a hairline, no tonal cards. */
  .setting { display: flex; align-items: center; gap: 16px; padding: 10px 4px; border-bottom: var(--hair); flex: none; }
  .settings.phone .setting { padding: 12px 12px 12px 16px; border-bottom: 1px solid var(--surface-container); }
  .setting .text { flex: 1; display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .setting .text b { font-weight: 500; }
  .settings.phone .setting .text b { font-size: 14px; line-height: 19px; }
  .setting .text span { font: var(--t-meta); color: var(--on-surface-variant); }
  .setting.hooks .text { gap: 4px; }
  /* Phone: label-caps section titles, agent hook rows with their word at the right (ok in green, silent in amber). */
  .lbl { display: flex; align-items: center; height: 32px; padding: 0 16px; font: var(--t-label); letter-spacing: 0.08em; color: var(--outline); text-transform: uppercase; overflow: hidden; white-space: nowrap; flex: none; }
  .settings.phone .setting.top { align-items: flex-start; border-bottom: 0; }
  .hook { display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 4px 16px; font: var(--t-body); }
  .hook .grow { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hw { flex: none; font: var(--t-meta); color: var(--done); }
  .hw.silent { color: var(--waiting); }
  .note { margin: 16px 16px 0; padding: 0; font: var(--t-meta); color: var(--outline); }
  /* S8: the default console choice, one 32 px radio row per kind over "None" (the Windows default of S6). */
  .kinds { display: flex; flex-direction: column; gap: 2px; padding: 4px 0 2px; flex: none; }
  .kinds + .note { margin-top: 6px; }
  .kind { display: flex; align-items: center; gap: 10px; height: var(--row); padding: 0 10px; background: transparent; border-radius: var(--r-xs); text-align: left; font: var(--t-body); font-weight: 400; color: var(--on-surface-variant); }
  .kind:hover, .kind:focus-visible { background: var(--row-on); box-shadow: none; color: var(--on-surface); }
  .kind .t { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .kind[aria-checked="true"] { color: var(--on-surface); }
  .kind .mark { flex: none; width: 16px; height: 16px; border-radius: 50%; border: 1.5px solid var(--outline); box-sizing: border-box; }
  .kind[aria-checked="true"] .mark { border-color: var(--primary); background: radial-gradient(circle, var(--primary) 0 3.5px, transparent 3.5px); }
  .kind .default { flex: none; font: var(--t-meta); color: var(--outline); }
  .setting .agent b { color: var(--on-surface); }
  .setting .agent.silent, .setting .off { color: var(--waiting); }
</style>
