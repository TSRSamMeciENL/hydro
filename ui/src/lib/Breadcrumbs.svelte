<script lang="ts">
  // The path of the file tab on screen, under the strip (artboard 06): machine › project › folders › file. The project
  // shows its console, a folder reveals itself in Files, the file copies its full path. Lazy, in a 24 px slot.
  import type { Space } from "./api";
  import { fileIcon } from "./fileIcons";
  import { absolutePath, askReveal, crumbParts } from "./tabStrip";
  import Icon from "./Icon.svelte";

  let { machine, space, path, onconsole, onreveal }: { machine?: string; space: Space; path: string; onconsole: () => void; onreveal: () => void } = $props();

  let parts = $derived(crumbParts(machine, space.name, path));
  let copied = $state(false);

  function reveal(folder: string) {
    onreveal();
    askReveal(folder, true);
  }

  function copy() {
    navigator.clipboard?.writeText(absolutePath(space.cwd, path)).then(() => {
      copied = true;
      setTimeout(() => (copied = false), 1500);
    }, () => {});
  }
</script>

<nav class="crumbs" aria-label="Ruta del archivo">
  <ol>
    {#each parts as p}
      <li>
        {#if p.kind === "machine"}
          <span class="m" title="Este equipo">{p.label}</span>
        {:else if p.kind === "project"}
          <button title="Mostrar la consola de {p.label}" onclick={onconsole}>{p.label}</button>
        {:else if p.kind === "folder"}
          <button title="Mostrar {p.path} en Archivos" onclick={() => reveal(p.path!)}>{p.label}</button>
        {:else}
          <button aria-current="page" title="Copiar la ruta {absolutePath(space.cwd, path)}" onclick={copy}><Icon name={fileIcon(path)} size={16} />{p.label}</button>
          {#if copied}<span class="ok" role="status">Copiada</span>{/if}
        {/if}
      </li>
    {/each}
  </ol>
</nav>

<style>
  .crumbs { display: flex; align-items: center; height: var(--status); padding: 0 8px; min-width: 0; border-bottom: var(--hair); background: var(--surface-lowest); overflow: hidden; }
  ol { display: flex; align-items: center; min-width: 0; margin: 0; padding: 0; list-style: none; white-space: nowrap; }
  li { display: flex; align-items: center; min-width: 0; flex: none; }
  /* The file name gives way last: the folders keep their names, a long file name ellipsizes. */
  li:last-child { flex: 0 1 auto; }
  li + li::before { content: "›"; padding: 0 3px; color: var(--outline); }
  button, .m { display: inline-flex; align-items: center; gap: 4px; height: 20px; min-width: 0; padding: 0 3px; border-radius: var(--r-xs); background: transparent; color: var(--on-surface-variant); font-size: 12px; font-weight: 400; overflow: hidden; text-overflow: ellipsis; }
  .m { color: var(--outline); }
  button:hover { color: var(--on-surface); }
  [aria-current] { color: var(--on-surface); font-weight: 500; }
  button :global(svg) { width: 13px; height: 13px; flex: none; }
  .ok { margin-left: 6px; font: 11px var(--mono); color: var(--done); }
</style>
