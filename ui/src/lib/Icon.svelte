<script lang="ts">
  /** One symbol of the inline sprite (Sprite.svelte). Without a label the icon is decorative. */
  let { name, size = 16, label }: { name: string; size?: 16 | 18 | 20 | 24 | 26; label?: string } = $props();
</script>

<svg class="ic" width={size} height={size} role={label ? "img" : undefined} aria-label={label} aria-hidden={label ? undefined : "true"}>
  <use href="#{name}" />
</svg>

<style>
  .ic { flex: none; }
</style>
