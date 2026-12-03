<script lang="ts">
  // The 2 px progress bar under a panel header while its view loads (odd/tasks/hydro-floating.md S9, artboards 14-15).
  // A reload with data on screen shows only this, so the content is never replaced for work already on screen.
  let { label = "Cargando" }: { label?: string } = $props();
</script>

<div class="loadbar" role="progressbar" aria-label={label}></div>

<style>
  .loadbar {
    position: relative;
    flex: none;
    height: 2px;
    overflow: hidden;
    background: color-mix(in srgb, var(--primary) 12%, transparent);
  }
  .loadbar::after {
    content: "";
    position: absolute;
    top: 0;
    bottom: 0;
    width: 30%;
    border-radius: 2px;
    background: var(--primary);
    animation: sweep 1.3s ease-in-out infinite;
  }
  @keyframes sweep {
    0% { left: -30%; }
    100% { left: 100%; }
  }
  @media (prefers-reduced-motion: reduce) {
    .loadbar::after { left: 35%; animation: none; }
  }
</style>
