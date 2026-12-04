<script lang="ts">
  import Icon from "./Icon.svelte";
  import { agentIcon } from "./icons";
  import { agentLook } from "./agentState";
  import type { AgentState } from "./api";
  /** An agent's icon with a ring that repeats its state: working (pulsing blue), waiting (amber), starting (subtle grey),
   * idle (none) or done (green). `flat` draws the mockup's square tile with no ring: there the state chip carries it. */
  let {
    kind,
    label,
    state,
    size = 18,
    flat = false,
  }: { kind: string; label: string; state?: AgentState | "done"; size?: 16 | 18 | 20 | 24 | 26; flat?: boolean } = $props();
</script>

<span class={flat ? "agent-flat" : `agent-ring ${state ?? ""}`}><Icon name={agentIcon(kind)} {size} label={state ? `${label}, ${state === "done" ? "done" : agentLook(state).words}` : label} /></span>

<style>
  .agent-flat { display: inline-grid; place-items: center; flex: none; }
</style>
