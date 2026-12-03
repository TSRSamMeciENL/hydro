<script lang="ts">
  /** One symbol of the inline sprite (Sprite.svelte): a 24 viewBox line glyph on the mockup's sizes (12-17 for the
   * chrome, 18-26 for a tile). Without a label the icon is decorative. Its stroke recipe is app.css `.ic`, which every
   * symbol inherits, so no sprite repeats it. */
  let { name, size = 16, label }: { name: string; size?: 12 | 13 | 14 | 15 | 16 | 17 | 18 | 20 | 24 | 26; label?: string } = $props();
</script>

<svg class="ic" width={size} height={size} role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : "true"}>
  <use href="#{name}" />
</svg>
