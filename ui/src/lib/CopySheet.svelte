<!-- Copy on the phone (odd/tasks/remote-clipboard.md S2b): a long press on the console opens its text as plain text, so
     Android's own selection handles and copy menu work; "Copiar todo" copies everything. Loaded only on a long press. -->
<script lang="ts">
  import { onMount } from "svelte";
  import Sheet from "./Sheet.svelte";
  import Icon from "./Icon.svelte";

  let { text, onclose }: { text: string; onclose: () => void } = $props();
  let pre = $state<HTMLPreElement>();
  let copied = $state(false);

  // The latest output is what was just read: open at the bottom.
  onMount(() => pre?.scrollTo(0, pre.scrollHeight));

  async function copyAll() {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      // No async clipboard (an old WebView): select the text and use the legacy copy command.
      if (!pre) return;
      getSelection()?.selectAllChildren(pre);
      document.execCommand("copy");
    }
    copied = true;
  }
</script>

<Sheet title="Copiar texto" icon="i-terminal" {onclose}>
  <pre class="text" bind:this={pre}>{text}</pre>
  <div class="actions">
    <span class="hint">{copied ? "Copiado" : "Mantén pulsado el texto para elegir qué copiar."}</span>
    <button class="btn filled" onclick={copyAll}>{#if copied}<Icon name="i-check" size={16} />{/if}Copiar todo</button>
  </div>
</Sheet>

<style>
  .text { margin: 0 12px; max-height: 55dvh; overflow: auto; padding: 10px 12px; border-radius: var(--r-sm); background: #0b0e12; color: #d6dae1; font: 12px/1.45 var(--mono); white-space: pre-wrap; overflow-wrap: anywhere; user-select: text; -webkit-user-select: text; -webkit-touch-callout: default; }
  .actions { display: flex; align-items: center; gap: 12px; padding: 12px 12px 4px 18px; }
  .hint { flex: 1; min-width: 0; color: var(--on-surface-variant); font-size: 12px; }
</style>
