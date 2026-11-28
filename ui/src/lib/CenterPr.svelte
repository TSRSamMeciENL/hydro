<script lang="ts">
  // The centre's PR tab (sidebar-redesign S3, S11, artboard design/hydro-sidebar/01 case 4): the pull request opened from
  // the context bar or from the right panel's PRs — title, state, head → base, the Markdown body, the comments and the
  // files, on the file the panel picked — reusing PrView. Its back button and the tab's × or Esc return to the console.
  import type { Space } from "./api";
  import { type CenterReview } from "./centerTabs";
  import PrView from "./PrView.svelte";

  let { token, space, review, onclose }: { token: string; space: Space; review: CenterReview; onclose: () => void } = $props();
</script>

<div class="center-pr">
  <PrView {token} {space} number={review.view === "pr" ? review.number : 0} file={review.view === "pr" ? (review.file ?? null) : null} onback={onclose} />
</div>

<style>
  .center-pr { height: 100%; min-height: 0; }
</style>
