<script lang="ts">
  // The centre's PR tab (sidebar-redesign S3, artboard design/hydro-sidebar/01 case 4): the pull request of the branch on
  // screen — title, state, head → base, the Markdown body, the comments and the files — reusing PrView. Its back button
  // and the tab's × or Esc return to the console.
  import type { Space } from "./api";
  import PrView from "./PrView.svelte";

  let { token, space, number, onclose }: { token: string; space: Space; number: number; onclose: () => void } = $props();
</script>

<div class="center-pr">
  <PrView {token} {space} {number} onback={onclose} />
</div>

<style>
  .center-pr { height: 100%; min-height: 0; }
</style>
