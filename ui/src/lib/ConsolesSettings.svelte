<script lang="ts">
  // Ajustes → "Consolas y agentes" (S6, artboard design/hydro-floating/11): what a click on "+" does, the consoles and
  // agents this device can start, each command editable as text, a mark choosing the default of each kind, and the
  // user's own commands. Everything here is the device's own (`localStorage`), like the "Consola predeterminada" it
  // replaces: the daemon only receives the command of the console the person opens.
  import { mount } from "svelte";
  import Icon from "./Icon.svelte";
  import CustomCommand from "./CustomCommand.svelte";
  import { api, errorMessage, remote } from "./api";
  import { ask } from "./dialog";
  import type { CustomDraft, Entry, PlusMode } from "./consoleCommands";

  /** `token` reaches the machine serving the UI: its console kinds and its WSL distros are what a console may start. */
  let { token }: { token: string } = $props();

  /** One device, one machine: the key of the machine this token reaches — a linked machine's own address, else this
   *  page's origin (the same key the "+" of the tab strip uses). */
  let machine = $derived(remote(token) || location.origin);

  /** The settings module, in its own chunk (shared with the tab strip's "+"). */
  let m = $state<typeof import("./consoleCommands") | null>(null);
  let consoles = $state<Entry[]>([]);
  let agents = $state<Entry[]>([]);
  let mode = $state<PlusMode>("ask");
  let consoleDefault = $state<string | null>(null);
  let agentDefault = $state<string | null>(null);
  let note = $state<string | null>(null);
  /** The "Comando personalizado" dialog, mounted on the first use and kept, like the rest of the overlays. */
  let dialog: { open: (draft?: CustomDraft) => Promise<CustomDraft | null> } | null = null;

  /** Reads the lists and the choices from the settings; the edits below call it again. */
  async function reload() {
    const settings = m ?? (await import("./consoleCommands"));
    m = settings;
    const [w, c] = await Promise.all([import("./wslConsole"), import("./consoleMenu")]);
    const shells = await c.machineShells(token, api);
    const distroList = await w.distros(token, api);
    consoles = settings.consoleEntries(shells, distroList, localStorage, machine);
    agents = settings.agentEntries(localStorage, machine);
    mode = settings.plusMode(localStorage, machine);
    consoleDefault = settings.consoleDefault(localStorage, machine);
    agentDefault = settings.agentDefault(localStorage, machine);
  }

  $effect(() => {
    const t = token;
    let live = true;
    reload().catch((e) => live && (note = errorMessage(e)));
    return () => {
      live = false;
    };
    void t;
  });

  /** Any edit: it is saved first, then the lists show it. */
  function settled() {
    reload().catch((e) => (note = errorMessage(e)));
  }

  function chooseMode(next: PlusMode) {
    if (!m) return;
    m.setPlusMode(localStorage, machine, next);
    mode = next;
  }

  function saveCommand(entry: Entry, text: string) {
    if (!m) return;
    m.setCommand(localStorage, machine, entry, text);
    settled();
  }

  function chooseDefault(entry: Entry) {
    if (!m) return;
    if (entry.kind === "agent") {
      m.setAgentDefault(localStorage, machine, entry.id);
      agentDefault = entry.id;
    } else {
      m.setConsoleDefault(localStorage, machine, entry.id);
      consoleDefault = entry.id;
    }
    settled();
  }

  /** Opens the "Comando personalizado" dialog on `draft`; `null` when it was cancelled. Mounted on the first use and
   * kept, like the rest of the overlays. It ships in this chunk: the settings are lazy, so nothing of it reaches the
   * first load (a dynamic `import("svelte")` here made the bundler split the runtime out of the entry, +1.9 KiB). */
  function editCustom(draft?: CustomDraft): Promise<CustomDraft | null> {
    dialog ??= mount(CustomCommand, { target: document.body });
    return dialog.open(draft);
  }

  async function addCustom() {
    const draft = await editCustom();
    if (!draft || !m) return;
    try {
      const id = m.addCustom(localStorage, machine, draft);
      if (draft.makeDefault) useDefault(draft.kind, id);
      note = null;
    } catch (e) {
      note = (e as Error).message;
    }
    settled();
  }

  async function changeCustom(entry: Entry) {
    const draft = await editCustom({ name: entry.label, command: entry.command, kind: entry.kind });
    if (!draft || !m) return;
    try {
      m.updateCustom(localStorage, machine, entry.id, draft);
      if (draft.makeDefault) useDefault(draft.kind, entry.id);
      note = null;
    } catch (e) {
      note = (e as Error).message;
    }
    settled();
  }

  function useDefault(kind: Entry["kind"], id: string) {
    if (!m) return;
    if (kind === "agent") m.setAgentDefault(localStorage, machine, id);
    else m.setConsoleDefault(localStorage, machine, id);
  }

  async function removeCustom(entry: Entry) {
    if (!m) return;
    if (!(await ask({ title: "Quitar el comando", message: `«${entry.label}» dejará de aparecer en Ajustes y en el menú +.`, confirm: "Quitar", danger: true }))) return;
    m.removeCustom(localStorage, machine, entry.id);
    settled();
  }

  /** The checked mark of a kind: the chosen default while the list still has it, the row the "+" opens otherwise. */
  function checked(entries: Entry[], saved: string | null): string | null {
    return m ? m.defaultEntry(entries, saved).id : null;
  }
</script>

<section class="commands" aria-label="Consolas y agentes">
  <div class="row">
    <span class="text">
      <b>Al hacer clic en +</b>
      <span>«Preguntar» muestra Consola o Agente · clic derecho siempre pregunta</span>
    </span>
    <div class="segmented" role="radiogroup" aria-label="Al hacer clic en +">
      {#each [["ask", "Preguntar"], ["agent", "Agente"], ["console", "Consola"]] as [value, label] (value)}
        <button role="radio" aria-checked={mode === value} class:on={mode === value} onclick={() => chooseMode(value as PlusMode)}>{label}</button>
      {/each}
    </div>
  </div>
  {#if note}<div class="alert" role="alert">{note}</div>{/if}

  <h3>Consolas</h3>
  <p class="hint">La marca elige la que abre «Consola»; el texto es el comando que se ejecuta en la carpeta del proyecto.</p>
  <ul class="list" aria-label="Consolas">
    {#each consoles as entry (entry.id)}
      <li class="item">
        <button class="mark" role="radio" aria-checked={checked(consoles, consoleDefault) === entry.id} aria-label={`Abrir ${entry.label} al pulsar +`} onclick={() => chooseDefault(entry)}></button>
        <span class="nm"><Icon name="i-terminal" size={16} /><span class="t">{entry.label}</span></span>
        <input class="inp" value={entry.command} aria-label={`Comando de ${entry.label}`} spellcheck="false" autocapitalize="off" onchange={(e) => saveCommand(entry, e.currentTarget.value)} />
        {#if entry.custom}
          <button class="icon-btn sm" title="Editar {entry.label}" aria-label="Editar {entry.label}" onclick={() => changeCustom(entry)}><Icon name="i-more" size={16} /></button>
          <button class="icon-btn sm" title="Quitar {entry.label}" aria-label="Quitar {entry.label}" onclick={() => removeCustom(entry)}><Icon name="i-close" size={16} /></button>
        {/if}
      </li>
    {:else}
      <li class="item muted">Leyendo las consolas de este equipo…</li>
    {/each}
  </ul>

  <h3>Agentes</h3>
  <p class="hint">La marca elige el que abre «Agente». Su estado lo dicen los procesos y los hooks de Hydro, no la interfaz.</p>
  <ul class="list" aria-label="Agentes">
    {#each agents as entry (entry.id)}
      <li class="item">
        <button class="mark" role="radio" aria-checked={checked(agents, agentDefault) === entry.id} aria-label={`Abrir ${entry.label} al pulsar +`} onclick={() => chooseDefault(entry)}></button>
        <span class="nm"><Icon name="i-agent" size={16} /><span class="t">{entry.label}</span></span>
        <input class="inp" value={entry.command} aria-label={`Comando de ${entry.label}`} spellcheck="false" autocapitalize="off" onchange={(e) => saveCommand(entry, e.currentTarget.value)} />
        {#if entry.custom}
          <button class="icon-btn sm" title="Editar {entry.label}" aria-label="Editar {entry.label}" onclick={() => changeCustom(entry)}><Icon name="i-more" size={16} /></button>
          <button class="icon-btn sm" title="Quitar {entry.label}" aria-label="Quitar {entry.label}" onclick={() => removeCustom(entry)}><Icon name="i-close" size={16} /></button>
        {/if}
      </li>
    {/each}
  </ul>

  <button class="btn outlined sm add" onclick={addCustom}><Icon name="i-add" size={16} />Agregar comando personalizado</button>
</section>

<style>
  .commands { display: flex; flex-direction: column; padding: 4px 0 8px; }
  .row { display: flex; align-items: center; gap: 16px; padding: 8px 4px; border-bottom: var(--hair); }
  .row .text { flex: 1; display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .row .text b { font-weight: 500; }
  .row .text span { font: 12px/16px var(--font); color: var(--outline); }
  h3 { margin: 14px 4px 2px; font: var(--t-body); font-weight: 500; }
  .hint { margin: 0 4px 6px; font: 12px/16px var(--font); color: var(--outline); }
  .list { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; }
  /* One 32 px row per kind over a hairline, as artboard 11's table: mark, label, the command text, its own actions. */
  .item { display: flex; align-items: center; gap: 8px; min-height: var(--row); padding: 2px 4px; border-bottom: var(--hair); }
  .mark { flex: none; width: 16px; height: 16px; padding: 0; border-radius: 50%; border: 1.5px solid var(--outline); background: transparent; box-sizing: border-box; }
  .mark:hover { box-shadow: none; border-color: var(--on-surface); }
  .mark[aria-checked="true"] { border-color: var(--primary); background: radial-gradient(circle, var(--primary) 0 3.5px, transparent 3.5px); }
  .nm { flex: none; display: flex; align-items: center; gap: 8px; width: 168px; min-width: 0; }
  .nm > :global(svg) { color: var(--on-surface-variant); flex: none; }
  .nm .t { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .inp { flex: 1; min-width: 0; height: 26px; padding: 0 8px; background: var(--surface-low); border: var(--hair); border-radius: var(--r-xs); color: var(--on-surface); font: 12px/18px var(--mono); }
  .inp:focus-visible { outline: none; border-color: var(--primary); }
  .item.muted { font: 12px/16px var(--font); color: var(--outline); }
  .add { align-self: flex-start; margin: 12px 4px 0; }
</style>
