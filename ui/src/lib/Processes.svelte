<script lang="ts">
  import { onMount } from "svelte";
  import { formatSize } from "./transfer";
  import { api, type ConsoleProcess, type ProcessReport, type Space } from "./api";
  import { ask } from "./dialog";
  import AgentIcon from "./AgentIcon.svelte";
  import Icon from "./Icon.svelte";
  import { consoleLabel, consoleStatus } from "./review";
  import { hookHealth, hookTip, hookWords } from "./hooks";

  let {
    token,
    onopen,
    onchange,
    spaces = [],
    live = false,
  }: {
    token: string;
    onopen: (spaceId: string, consoleId: string) => void;
    onchange: () => void;
    /** The spaces as events keep them, so agent states here change as fast as everywhere else. */
    spaces?: Space[];
    /** Whether events arrive live; CPU and memory are not pushed, so they still poll, only slower. */
    live?: boolean;
  } = $props();

  let report = $state<ProcessReport | null>(null);
  let error = $state<string | null>(null);
  let expanded = $state<Record<string, boolean>>({});
  let busy = $state(false);

  let agents = $derived(new Map(spaces.flatMap((s) => s.consoles.map((c) => [c.id, c.agent] as const))));
  let rows = $derived((report?.consoles ?? []).map((c) => (agents.has(c.console_id) ? { ...c, agent: agents.get(c.console_id)! } : c)));
  let exited = $derived(report?.consoles.filter((c) => c.exited) ?? []);
  let totals = $derived(
    (report?.consoles ?? []).reduce((t, c) => ({ cpu: t.cpu + c.cpu, memory: t.memory + c.memory }), { cpu: 0, memory: 0 }),
  );

  async function load() {
    try {
      report = await api<ProcessReport>(token, "GET", "/processes");
      error = null;
    } catch (e) {
      error = (e as Error).message;
    }
  }

  onMount(load);
  $effect(() => {
    const timer = setInterval(load, live ? 10_000 : 2000);
    return () => clearInterval(timer);
  });

  async function run(task: () => Promise<unknown>) {
    busy = true;
    try {
      await task();
    } catch (e) {
      error = (e as Error).message;
    } finally {
      busy = false;
      await load();
      onchange();
    }
  }

  async function kill(c: ConsoleProcess) {
    const what = c.processes.length > 1 ? ` y sus ${c.processes.length - 1} proceso${c.processes.length - 1 === 1 ? "" : "s"} hijo${c.processes.length - 1 === 1 ? "" : "s"}` : "";
    if (!c.exited && !(await ask({ title: `¿Terminar "${c.title}"?`, message: `Termina la consola de ${c.space_name}${what}.`, confirm: "Terminar", danger: true }))) return;
    run(() => api(token, "DELETE", `/consoles/${c.console_id}`));
  }

  function closeExited() {
    run(async () => {
      for (const c of exited) await api(token, "DELETE", `/consoles/${c.console_id}`);
    });
  }

  async function killOrphans() {
    const pids = report?.orphans.map((o) => o.pid) ?? [];
    if (!pids.length || !(await ask({ title: `¿Terminar ${pids.length} proceso${pids.length === 1 ? "" : "s"}?`, message: "Los dejó una ejecución anterior de hydrod.", confirm: "Terminar", danger: true }))) return;
    run(async () => {
      for (const pid of pids) await api(token, "DELETE", `/orphans/${pid}`).catch(() => {});
    });
  }

  const chip = { working: "working", waiting: "waiting", starting: "starting", error: "error", idle: "", exited: "" };
</script>

<div class="procs">
  <header class="head">
    <h2 class="title-l">Procesos</h2>
    {#if report}<span class="sum on-variant">{report.consoles.length} consolas · CPU {totals.cpu.toFixed(0)}% · {formatSize(totals.memory)}</span>{/if}
    <span class="grow"></span>
    <button class="btn outlined sm" onclick={closeExited} disabled={busy || exited.length === 0}>Cerrar las finalizadas ({exited.length})</button>
  </header>
  {#if error}<div class="alert">{error}</div>{/if}

  {#if report?.orphans.length}
    <div class="orphans" role="status">
      <div class="otitle">
        <span class="label-l">{report.orphans.length} proceso{report.orphans.length === 1 ? "" : "s"} sigue{report.orphans.length === 1 ? "" : "n"} en marcha de una ejecución anterior</span>
        <button class="btn filled sm kill-all" onclick={killOrphans} disabled={busy}>Terminar todos</button>
      </div>
      {#each report.orphans as o (o.pid)}
        <div class="orow">
          <span class="name">{o.name}</span><span class="muted">PID {o.pid} · {o.console_title} · {o.space_name}</span>
          <button class="btn text sm" onclick={() => run(() => api(token, "DELETE", `/orphans/${o.pid}`))} disabled={busy}>Terminar</button>
        </div>
      {/each}
    </div>
  {/if}

  <div class="list">
    {#each rows as c (c.console_id)}
      {@const status = consoleStatus(c)}
      {@const hooks = c.exited ? null : hookHealth(c.agent, c.console_id, Date.now())}
      <div class="card list-card" class:exited={c.exited}>
        <div class="row">
          <button class="icon-btn sm chev" class:open={expanded[c.console_id]} onclick={() => (expanded[c.console_id] = !expanded[c.console_id])} aria-label="Ver procesos" aria-expanded={!!expanded[c.console_id]}>
            <Icon name="i-chev" size={18} />
          </button>
          {#if c.agent}
            <AgentIcon kind={c.agent.kind} label={c.agent.label} state={c.exited ? undefined : c.agent.state} size={24} />
          {:else}
            <Icon name="i-terminal" size={24} />
          {/if}
          <div class="main">
            <span class="title">{c.agent ? `${c.agent.label} · ${c.title}` : c.title} <span class="muted">· {c.space_name}</span></span>
            <span class="muted">PID {c.pid ?? "?"} · {c.processes.length + (c.linux_processes?.length ?? 0)} proc · CPU {c.cpu.toFixed(0)}% · {formatSize(c.memory)}</span>
          </div>
          {#if hooks}<span class="chip hooks" class:silent={hooks === "silent"} title={hookTip(hooks)}>hooks: {hookWords(hooks)}</span>{/if}
          <span class="chip status {chip[status]}">{#if chip[status]}<span class="dot {chip[status]}"></span>{/if}{consoleLabel(c)}</span>
          {#if !c.exited}<button class="btn text sm" onclick={() => onopen(c.space_id, c.console_id)}>Abrir</button>{/if}
          <button class="btn outlined sm danger" onclick={() => kill(c)} disabled={busy}>{c.exited ? "Cerrar" : "Terminar"}</button>
        </div>
        {#if expanded[c.console_id]}
          <div class="tree">
            {#each c.processes as p, i (p.pid)}
              <div class="proc"><span class="name">{i === 0 ? "" : "└ "}{p.name}</span><span class="muted">PID {p.pid} · CPU {p.cpu.toFixed(1)}% · {formatSize(p.memory)}</span></div>
            {/each}
            {#if c.linux_processes?.length}
              <div class="muted">Dentro de su distro</div>
              {#each c.linux_processes as name, i (i)}
                <div class="proc"><span class="name">{i === 0 ? "" : "└ "}{name}</span></div>
              {/each}
            {:else if !c.processes.length}
              <div class="muted">Sin procesos vivos.</div>
            {/if}
          </div>
        {/if}
      </div>
    {:else}
      <div class="muted pad">{report ? "Sin consolas." : "Cargando…"}</div>
    {/each}
  </div>
</div>

<style>
  .procs { display: flex; flex-direction: column; height: 100%; min-height: 0; max-width: 1040px; }
  .head { display: flex; align-items: center; gap: 12px; padding: 20px 24px 12px; flex-wrap: wrap; }
  .head h2 { margin: 0; }
  .sum { font: var(--t-meta); }
  .grow { flex: 1; }
  .list { overflow: auto; flex: 1; padding: 0 16px 16px; display: flex; flex-direction: column; gap: 8px; }
  .card.exited { opacity: 0.6; }
  .row { display: flex; align-items: center; gap: 12px; min-height: 56px; padding: 8px 12px 8px 6px; flex-wrap: wrap; }
  .main { flex: 1; min-width: 160px; display: flex; flex-direction: column; }
  .title { font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .muted { color: var(--on-surface-variant); font: var(--t-meta); }
  .chip.status:not(.working):not(.waiting):not(.error) { background: var(--surface-highest); }
  .chip.hooks { background: var(--surface-highest); color: var(--on-surface-variant); }
  .chip.hooks.silent { color: var(--waiting); }
  .chev :global(svg) { transition: rotate 0.15s; }
  .chev.open :global(svg) { rotate: 90deg; }
  .tree { margin: 0 12px 0 52px; padding: 8px 0 12px; border-top: 1px solid var(--outline-variant); display: flex; flex-direction: column; gap: 4px; font: var(--t-meta); }
  .proc { display: flex; gap: 10px; flex-wrap: wrap; }
  .name { font: var(--t-meta); }
  .btn.danger { color: var(--error); border-color: var(--outline-variant); }
  .orphans { margin: 0 16px 12px; border-radius: var(--r-md); background: var(--waiting-container); color: var(--on-waiting-container); padding: 10px 12px 10px 16px; display: flex; flex-direction: column; gap: 6px; }
  .otitle { display: flex; align-items: center; gap: 10px; }
  .otitle span { flex: 1; }
  .kill-all { background: var(--waiting); color: var(--on-waiting); }
  .orphans .btn.text { color: var(--waiting); }
  .orow { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .orow .muted { flex: 1; color: var(--on-waiting-container); }
  .pad { padding: 16px; }
  @media (max-width: 760px) {
    .head { padding: 12px 12px 8px; }
    .list { padding: 0 8px 8px; }
    .orphans { margin: 0 8px 8px; }
    .tree { margin-left: 12px; }
  }
</style>
