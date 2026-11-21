<script lang="ts">
  import { onMount } from "svelte";
  import { api, formatSize, type ConsoleProcess, type ProcessReport } from "./api";

  let {
    token,
    onopen,
    onchange,
  }: { token: string; onopen: (spaceId: string, consoleId: string) => void; onchange: () => void } = $props();

  let report = $state<ProcessReport | null>(null);
  let error = $state<string | null>(null);
  let expanded = $state<Record<string, boolean>>({});
  let busy = $state(false);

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

  onMount(() => {
    load();
    const timer = setInterval(load, 2000);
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

  function kill(c: ConsoleProcess) {
    const what = c.processes.length > 1 ? ` and its ${c.processes.length - 1} child process(es)` : "";
    if (!c.exited && !confirm(`Kill "${c.title}" (${c.space_name})${what}?`)) return;
    run(() => api(token, "DELETE", `/consoles/${c.console_id}`));
  }

  function closeExited() {
    run(async () => {
      for (const c of exited) await api(token, "DELETE", `/consoles/${c.console_id}`);
    });
  }

  function killOrphans() {
    if (!report?.orphans.length || !confirm(`Kill ${report.orphans.length} process(es) left by a previous run?`)) return;
    const pids = report.orphans.map((o) => o.pid);
    run(async () => {
      for (const pid of pids) await api(token, "DELETE", `/orphans/${pid}`).catch(() => {});
    });
  }

  function idle(c: ConsoleProcess): string {
    if (c.exited) return "exited";
    if (c.idle_secs === null) return "no output yet";
    const s = c.idle_secs;
    if (s < 5) return "active now";
    if (s < 60) return `quiet ${s}s`;
    if (s < 3600) return `quiet ${Math.floor(s / 60)}m`;
    return `quiet ${Math.floor(s / 3600)}h`;
  }
</script>

<div class="procs">
  <div class="toolbar">
    <b>Processes</b>
    {#if report}<span class="sum">{report.consoles.length} consoles · CPU {totals.cpu.toFixed(0)}% · {formatSize(totals.memory)}</span>{/if}
    <button onclick={closeExited} disabled={busy || exited.length === 0}>Close exited ({exited.length})</button>
  </div>
  {#if error}<div class="error">{error}</div>{/if}

  {#if report?.orphans.length}
    <div class="orphans">
      <div class="otitle">
        <span>⚠ {report.orphans.length} process(es) still running from a previous run</span>
        <button class="danger" onclick={killOrphans} disabled={busy}>Kill all</button>
      </div>
      {#each report.orphans as o (o.pid)}
        <div class="orow">
          <span class="name">{o.name}</span><span class="muted">PID {o.pid} · {o.console_title} · {o.space_name}</span>
          <button class="ghost danger" onclick={() => run(() => api(token, "DELETE", `/orphans/${o.pid}`))} disabled={busy}>Kill</button>
        </div>
      {/each}
    </div>
  {/if}

  <div class="list">
    {#each report?.consoles ?? [] as c (c.console_id)}
      <div class="card" class:exited={c.exited}>
        <div class="row">
          <button class="ghost chev" onclick={() => (expanded[c.console_id] = !expanded[c.console_id])} aria-label="Show processes">
            {expanded[c.console_id] ? "▾" : "▸"}
          </button>
          <div class="main">
            <span class="title">{c.title} <span class="muted">· {c.space_name}</span></span>
            <span class="muted">
              <span class="state" class:run={!c.exited}>{idle(c)}</span>
              · PID {c.pid ?? "?"} · {c.processes.length} proc · CPU {c.cpu.toFixed(0)}% · {formatSize(c.memory)}
            </span>
          </div>
          {#if !c.exited}<button class="ghost" onclick={() => onopen(c.space_id, c.console_id)}>Open</button>{/if}
          <button class="danger" onclick={() => kill(c)} disabled={busy}>{c.exited ? "Close" : "Kill"}</button>
        </div>
        {#if expanded[c.console_id]}
          <div class="tree">
            {#each c.processes as p, i (p.pid)}
              <div class="proc"><span class="name">{i === 0 ? "" : "└ "}{p.name}</span><span class="muted">PID {p.pid} · CPU {p.cpu.toFixed(1)}% · {formatSize(p.memory)}</span></div>
            {:else}
              <div class="muted">No live processes.</div>
            {/each}
          </div>
        {/if}
      </div>
    {:else}
      <div class="muted pad">{report ? "No consoles." : "Loading…"}</div>
    {/each}
  </div>
</div>

<style>
  .procs { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .toolbar { display: flex; align-items: center; gap: 10px; padding: 8px 12px; border-bottom: 1px solid var(--line); flex-wrap: wrap; }
  .sum { flex: 1; color: var(--muted); font-size: 12px; }
  .list { overflow: auto; flex: 1; padding: 8px; display: flex; flex-direction: column; gap: 6px; }
  .card { border: 1px solid var(--line); border-radius: 8px; background: var(--panel); }
  .card.exited { opacity: 0.6; }
  .row { display: flex; align-items: center; gap: 8px; padding: 8px 10px; }
  .main { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 2px; }
  .title { font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .muted { color: var(--muted); font-size: 12px; }
  .state.run { color: #3fb950; }
  .chev { padding: 2px 6px; }
  .tree { padding: 0 12px 8px 40px; display: flex; flex-direction: column; gap: 3px; font-family: var(--mono); font-size: 12px; }
  .proc { display: flex; gap: 10px; flex-wrap: wrap; }
  .name { font-family: var(--mono); font-size: 12px; }
  button.danger { color: var(--danger); }
  .orphans { margin: 8px; border: 1px solid #6b4a12; background: #2a2110; border-radius: 8px; padding: 8px 10px; display: flex; flex-direction: column; gap: 6px; }
  .otitle { display: flex; align-items: center; gap: 10px; color: #e3b341; }
  .otitle span { flex: 1; }
  .orow { display: flex; align-items: center; gap: 10px; flex-wrap: wrap; }
  .orow .muted { flex: 1; }
  .error { background: #3a1d26; color: var(--danger); padding: 8px 12px; }
  .pad { padding: 16px; }
</style>
