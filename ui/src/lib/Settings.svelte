<script lang="ts">
  import type { MachineInfo } from "./machines";
  import { api, errorMessage, getPreferences, onPreferences, setPreferences, type Space } from "./api";
  import { hookHealth, hookTip, hookWords } from "./hooks";
  import { loadAutosave, saveAutosave } from "./autosave";
  import Shortcuts from "./Shortcuts.svelte";
  import AgentIcon from "./AgentIcon.svelte";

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
    <nav class="subtabs" aria-label="Settings sections">
      <button class:on={tab === "general"} aria-current={tab === "general" ? "page" : undefined} onclick={() => (tab = "general")}>General</button>
      <button class:on={updates} aria-current={updates ? "page" : undefined} onclick={() => (tab = "updates")}>Updates</button>
      <button class:on={devices} aria-current={devices ? "page" : undefined} onclick={() => (tab = "devices")}>Devices</button>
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
        <span class="text"><b>Side panels</b><span>{panels}, saved on this device</span></span>
        <button class="btn outlined sm" onclick={onreset}>Reset sizes</button>
      </div>
      <!-- The desktop's keymap (desktop-ux-batch S6): one row per action, recorded here and kept on this device. -->
      <div class="lbl">Shortcuts</div>
      <Shortcuts />
    {/if}
    {#if phone}<div class="lbl">{app ? "This phone" : "This browser"}</div>{/if}
    <div class="setting">
      <span class="text">
        <b>Autosave</b>
        <span>{autosave ? "A file saves one second after you stop typing" : "Off: save with Ctrl + S or the Save button"} · saved on this device</span>
      </span>
      <button class="switch" role="switch" aria-checked={autosave} aria-label="Autosave files" onclick={toggleAutosave}></button>
    </div>
    {#if app}
      <div class="setting">
        <span class="text">
          <b>Notifications</b>
          <span class:off={push === false}>{push === false ? "Notifications off — allow them in Android settings" : push ? "On: agents that wait for you or finish notify this phone" : "Checking…"}</span>
        </span>
      </div>
    {:else}
      <div class="setting">
        <span class="text"><b>Connection</b><span>{location.host}</span></span>
        <button class="btn outlined sm" onclick={ondisconnect}>Disconnect</button>
      </div>
    {/if}
    {#if phone}<div class="lbl">{savedOn ?? "This machine"}</div>{/if}
    <div class="setting">
      <span class="text">
        <b>Ignored files</b>
        <span>{showIgnored ? "Shown in the Files tree" : "Hidden, as .gitignore says"}{phone && savedOn ? ` · saved on ${savedOn}` : ""}{prefError ? ` — ${prefError}` : ""}</span>
      </span>
      <button class="switch" role="switch" aria-checked={showIgnored} aria-label="Show ignored files" disabled={!token} onclick={toggleIgnored}></button>
    </div>
    {#if phone}
      <!-- The hooks are the serving machine's agents (its live spaces), which may not be the one above. -->
      {#if machine && savedOn && machine.name !== savedOn}<div class="lbl">{machine.name}</div>{/if}
      <div class="setting top"><span class="text"><b>Agent hooks</b><span>If an agent stays "not reporting", restart it so it loads Hydro's hooks.</span></span></div>
      {#each agents as a (a.console.id)}
        {@const h = hookHealth(a.agent, a.console.id, Date.now())}
        <div class="hook" title={hookTip(h)}>
          <AgentIcon kind={a.agent.kind} label={a.agent.label} size={18} />
          <span class="grow">{a.agent.label} · {a.space.name} / {a.console.name?.trim() || a.console.title}</span>
          <span class="hw" class:silent={h === "silent"}>{hookWords(h)}</span>
        </div>
      {:else}
        <div class="hook"><span class="grow">No agents running.</span></div>
      {/each}
      <p class="note">Linking, forgetting and Processes stay in each machine's ⋮ menu.</p>
      <!-- The phone shows the paired PC's update state here, read-only (S7); no tab strip on a page. -->
      {#if token}
        {#await loadUpdates() then view}
          <view.default {token} {role} phone />
        {:catch e}<div class="alert" role="alert">{errorMessage(e)}</div>{/await}
      {/if}
    {:else}
    <div class="setting hooks">
      <span class="text">
        <b>Agent hooks</b>
        <span>If an agent stays "not reporting", restart it so it loads Hydro's hooks.</span>
        {#each agents as a (a.console.id)}
          {@const h = hookHealth(a.agent, a.console.id, Date.now())}
          <span class="agent" class:silent={h === "silent"} title={hookTip(h)}><b>{a.agent.label}</b> · {a.space.name} / {a.console.name?.trim() || a.console.title} — {hookWords(h)}</span>
        {:else}
          <span class="agent">No agents running.</span>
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
  .subtabs { display: flex; height: 30px; border-bottom: var(--hair); margin-bottom: 4px; flex: none; }
  .subtabs button { height: 100%; padding: 0 12px; background: transparent; border-radius: 0; color: var(--on-surface-variant); font-size: 12.5px; position: relative; }
  .subtabs button:hover { box-shadow: none; color: var(--on-surface); }
  .subtabs .on { color: var(--on-surface); }
  .subtabs .on::after { content: ""; position: absolute; left: 6px; right: 6px; bottom: -1px; height: 2px; border-radius: 2px; background: var(--primary); }
  /* One row per setting over a hairline, no tonal cards. */
  .setting { display: flex; align-items: center; gap: 16px; padding: 10px 4px; border-bottom: var(--hair); flex: none; }
  .settings.phone .setting { padding: 12px 12px 12px 16px; border-bottom: 1px solid var(--surface-container); }
  .setting .text { flex: 1; display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .setting .text b { font-weight: 500; }
  .settings.phone .setting .text b { font-size: 14px; line-height: 19px; }
  .setting .text span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); }
  .setting.hooks .text { gap: 4px; }
  /* Phone: label-caps section titles, agent hook rows with their word at the right (ok in green, silent in amber). */
  .lbl { display: flex; align-items: center; height: 32px; padding: 0 16px; font: 600 11px/14px var(--mono); letter-spacing: 0.08em; color: var(--outline); text-transform: uppercase; overflow: hidden; white-space: nowrap; }
  .settings.phone .setting.top { align-items: flex-start; border-bottom: 0; }
  .hook { display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 4px 16px; font-size: 12.5px; }
  .hook .grow { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hw { flex: none; font: 11px/14px var(--mono); color: var(--done); }
  .hw.silent { color: var(--waiting); }
  .note { margin: 16px 16px 0; padding: 0; font-size: 11.5px; line-height: 16px; color: var(--outline); }
  .setting .agent b { color: var(--on-surface); }
  .setting .agent.silent, .setting .off { color: var(--waiting); }
</style>
