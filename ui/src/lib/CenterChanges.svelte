<script lang="ts">
  // The centre's Changes tab (sidebar-redesign S3, artboard design/hydro-sidebar/01 case 3): the changed files and the
  // diff at the full width of the centre, reusing the right panel's view and DiffView. Its own lazy chunk; its tab's × or
  // Esc returns to the console.
  import type { Space } from "./api";
  import Changes from "./Changes.svelte";

  let { token, space }: { token: string; space: Space } = $props();
</script>

<div class="center-changes">
  <Changes {token} {space} />
</div>

<style>
  .center-changes { height: 100%; min-height: 0; }
</style>
