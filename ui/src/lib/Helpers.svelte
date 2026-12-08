<script lang="ts">
  // A console's helpers (agent-state-precision S11): the subagents and background jobs of its main Pi agent, each in its
  // own state, with a Detener button for the ones a stop can still change. It lists only what the daemon reported —
  // kind, label, state — never a command, a prompt or output. Loaded on demand from the console's status line, so it
  // costs nothing in the first load, and read again every 2 s while it is open: the daemon wakes the agent's own poll on
  // every read, so what is shown is the report this view just asked for.
  import { onMount } from "svelte";
  import { api, errorMessage, type Helper } from "./api";
  import { canStop, helperKindLabel, helperStateDot, helperStateLabel, helpersSummary, sortHelpers, stopQuestion } from "./helpers";
  import { ask } from "./dialog";
  import Icon from "./Icon.svelte";
  import Sheet from "./Sheet.svelte";

  let {
    token,
    consoleId,
    dialog = false,
    onclose,
  }: { token: string; consoleId: string; dialog?: boolean; onclose: () => void } = $props();

  let helpers = $state<Helper[]>([]);
  let error = $state<string | null>(null);
  /** The helper a stop was asked for, while the daemon takes it: its own button shows it and no other is pressed twice. */
  let stopping = $state<string | null>(null);

  async function load() {
    try {
      helpers = await api<Helper[]>(token, "GET", `/consoles/${consoleId}/helpers`);
      error = null;
    } catch (e) {
      error = errorMessage(e);
    }
  }

  async function stop(helper: Helper) {
    const key = `${helper.kind}:${helper.id}`;
    if (stopping) return;
    if (!(await ask({ title: "Detener", message: stopQuestion(helper), confirm: "Detener", danger: true }))) return;
    stopping = key;
    try {
      await api(token, "POST", `/consoles/${consoleId}/helpers/cancel`, { kind: helper.kind, id: helper.id });
      await load();
    } catch (e) {
      error = errorMessage(e);
    } finally {
      stopping = null;
    }
  }

  onMount(() => {
    void load();
    const timer = setInterval(() => {
      if (document.visibilityState === "hidden") return;
      void load();
    }, 2000);
    return () => clearInterval(timer);
  });
</script>

<Sheet title={helpersSummary(helpers)} icon="i-zap" {dialog} {onclose}>
  <div class="helpers">
    {#if error}<div class="load-error" role="alert">{error}</div>{/if}
    {#if helpers.length === 0}
      <p class="empty">Este agente no tiene subagentes ni tareas en marcha.</p>
    {/if}
    <ul>
      {#each sortHelpers(helpers) as h (h.kind + h.id)}
        <li>
          <span class="dot {helperStateDot(h.state)}"></span>
          <span class="what">
            <span class="label" title={h.label}>{h.label}</span>
            <span class="meta">{helperKindLabel(h)} · {helperStateLabel(h.state)}</span>
          </span>
          {#if canStop(h)}
            <button class="btn text sm" disabled={stopping === `${h.kind}:${h.id}`} onclick={() => stop(h)}>
              {stopping === `${h.kind}:${h.id}` ? "Deteniendo…" : "Detener"}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
  </div>
</Sheet>

<style>
  .helpers { padding: 4px 0 8px; }
  ul { list-style: none; margin: 0; padding: 0; }
  li { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 6px 16px; border-bottom: var(--hair); }
  li:last-child { border-bottom: 0; }
  /* Only a running helper pulses (app.css .dot.working); the rest keep a still dot. */
  .what { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .label { font: var(--t-body); color: var(--on-surface); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { font: var(--t-label); color: var(--outline); text-transform: none; }
  .empty { margin: 0; padding: 14px 16px; font: var(--t-body); color: var(--on-surface-variant); }
  /* Not `.error`: that is also a state dot's class (`dot error`), which it would stretch into a pill. */
  .load-error { margin: 0 0 6px; padding: 8px 16px; font: var(--t-body); color: var(--error); }
</style>
