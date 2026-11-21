<script lang="ts">
  import Icon from "./Icon.svelte";
  import { agentIcon } from "./icons";
  /** An agent's icon with a ring that repeats its state: working (pulsing blue), waiting (amber) or done (green). */
  let {
    kind,
    label,
    state,
    size = 18,
  }: { kind: string; label: string; state?: "working" | "waiting" | "done"; size?: 16 | 18 | 20 | 24 } = $props();
  const words = { working: "working", waiting: "waiting for you", done: "done" };
</script>

<span class="agent-ring {state ?? ''}"><Icon name={agentIcon(kind)} {size} label={state ? `${label}, ${words[state]}` : label} /></span>
