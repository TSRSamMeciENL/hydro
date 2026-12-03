<script lang="ts">
  import Icon from "./Icon.svelte";
  import { agentIcon } from "./icons";
  import { agentLook } from "./agentState";
  import type { AgentState } from "./api";
  /** An agent's icon with a ring that repeats its state: working (pulsing blue), waiting (amber), starting (subtle grey),
   * idle (none) or done (green). */
  let {
    kind,
    label,
    state,
    size = 18,
  }: { kind: string; label: string; state?: AgentState | "done"; size?: 16 | 18 | 20 | 24 | 26 } = $props();
</script>

<span class="agent-ring {state ?? ''}"><Icon name={agentIcon(kind)} {size} label={state ? `${label}, ${state === "done" ? "done" : agentLook(state).words}` : label} /></span>
