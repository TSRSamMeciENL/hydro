<script lang="ts">
  import { renderMarkdown } from "./markdown";

  /** A Markdown file rendered (phase 13, S7); the renderer escapes all of the file's text, so `{@html}` only gets its own markup. */
  let { source, path, onopen }: { source: string; path: string; onopen: (path: string) => void } = $props();

  let html = $derived(renderMarkdown(source, path));
  let root: HTMLElement;

  // Project links open their file in the viewer, `#` links scroll to the heading; web links open outside.
  function click(e: MouseEvent) {
    const a = e.target instanceof Element ? e.target.closest("a") : null;
    if (!a || !root.contains(a)) return;
    const file = a.getAttribute("data-path");
    const anchor = a.getAttribute("data-anchor");
    if (file !== null) {
      e.preventDefault();
      onopen(file);
    } else if (anchor !== null) {
      e.preventDefault();
      root.querySelector(`[id="${CSS.escape(anchor)}"]`)?.scrollIntoView({ block: "start" });
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<article class="md" bind:this={root} onclick={click}>{@html html}</article>

<style>
  .md { padding: 16px 20px 32px; max-width: 920px; font-size: 14px; line-height: 1.6; color: var(--on-surface); overflow-wrap: anywhere; }
  .md :global(:is(h1, h2, h3, h4, h5, h6)) { margin: 1.4em 0 0.5em; line-height: 1.3; font-weight: 600; }
  .md :global(:first-child) { margin-top: 0; }
  .md :global(h1) { font-size: 1.7em; padding-bottom: 0.3em; border-bottom: 1px solid var(--outline-variant); }
  .md :global(h2) { font-size: 1.35em; padding-bottom: 0.3em; border-bottom: 1px solid var(--outline-variant); }
  .md :global(h3) { font-size: 1.15em; }
  .md :global(:is(h4, h5, h6)) { font-size: 1em; }
  .md :global(h6) { color: var(--on-surface-variant); }
  .md :global(:is(p, ul, ol, blockquote, pre, .table, hr)) { margin: 0 0 1em; }
  .md :global(a) { color: var(--primary); text-decoration: underline; text-underline-offset: 2px; }
  .md :global(code) { font: 0.9em var(--mono); padding: 0.15em 0.35em; border-radius: var(--r-xs); background: var(--surface-container); }
  .md :global(pre) { overflow-x: auto; padding: 12px 14px; border-radius: var(--r-sm); background: var(--surface-container); line-height: 1.5; overflow-wrap: normal; }
  .md :global(pre code) { padding: 0; background: transparent; font-size: 12.5px; white-space: pre; }
  .md :global(blockquote) { padding: 0 0 0 14px; border-left: 3px solid var(--outline-variant); color: var(--on-surface-variant); }
  .md :global(:is(ul, ol)) { padding-left: 1.6em; }
  .md :global(li + li) { margin-top: 0.25em; }
  .md :global(li > :is(ul, ol)) { margin: 0.25em 0 0; }
  .md :global(li.task) { list-style: none; margin-left: -1.4em; }
  .md :global(li.task input) { width: auto; margin: 0 0.35em 0 0; padding: 0; vertical-align: -1px; accent-color: var(--primary); }
  .md :global(hr) { height: 1px; border: 0; background: var(--outline-variant); }
  .md :global(img) { max-width: 100%; height: auto; vertical-align: middle; }
  .md :global(.img-alt) { color: var(--on-surface-variant); font-style: italic; }
  .md :global(.table) { overflow-x: auto; }
  .md :global(table) { border-collapse: collapse; overflow-wrap: normal; }
  .md :global(:is(th, td)) { padding: 6px 12px; border: 1px solid var(--outline-variant); text-align: left; }
  .md :global(th) { font-weight: 600; background: var(--surface-container); }
  .md :global(.al-c) { text-align: center; }
  .md :global(.al-r) { text-align: right; }
  @container (max-width: 760px) {
    .md { padding: 12px 14px 28px; font-size: 14px; }
  }
</style>
