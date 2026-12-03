<script lang="ts">
  // A skeleton block shaped like the content it stands in for (odd/tasks/hydro-floating.md S9, artboards 14-15). The
  // views decide when it shows (ui/src/lib/loading.ts: a first load only, after 150 ms); it is always decorative, so
  // screen readers get the view's own busy state instead. The shimmer stops with prefers-reduced-motion (app.css kills
  // every animation there; this keeps the static gradient too).
  let {
    width = 120,
    height = 10,
    shape = "rect",
  }: {
    /** A CSS length or a number of px. */
    width?: number | string;
    /** Height in px. */
    height?: number;
    /** `circle` for avatars and state dots, `rect` (4 px radius) for text and blocks. */
    shape?: "rect" | "circle";
  } = $props();

  const length = (v: number | string) => (typeof v === "number" ? `${v}px` : v);
</script>

<span class="skl" class:circle={shape === "circle"} style:width={length(width)} style:height="{height}px" aria-hidden="true"></span>

<style>
  .skl {
    display: block;
    flex: none;
    border-radius: var(--r-xs);
    background: linear-gradient(
      90deg,
      color-mix(in srgb, var(--on-surface) 6%, transparent) 30%,
      color-mix(in srgb, var(--on-surface) 11%, transparent) 50%,
      color-mix(in srgb, var(--on-surface) 6%, transparent) 70%
    );
    background-size: 300% 100%;
    animation: shimmer 1.6s ease-in-out infinite;
  }
  .skl.circle { border-radius: 50%; }
  @keyframes shimmer {
    0% { background-position: 100% 0; }
    100% { background-position: 0 0; }
  }
  @media (prefers-reduced-motion: reduce) {
    .skl { animation: none; }
  }
</style>
