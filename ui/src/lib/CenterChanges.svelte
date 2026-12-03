<script lang="ts">
  // The centre's Changes tab (sidebar-redesign S3, S11, artboard design/hydro-sidebar/01 case 3): the changed files and
  // the diff at the full width of the centre, reusing the right panel's view and DiffView. The right panel hands it the
  // file it clicked. With that panel open on Cambios the centre keeps only the diff: no second list (hydro-floating
  // item 5). Its own lazy chunk; its tab's × or Esc returns to the console.
  import type { Space } from "./api";
  import { type CenterReview } from "./centerTabs";
  import Changes from "./Changes.svelte";

  let {
    token,
    space,
    review,
    onlyDiff = false,
    onopen,
  }: { token: string; space: Space; review: CenterReview; onlyDiff?: boolean; onopen?: (path: string) => void } = $props();
</script>

<div class="center-changes">
  <Changes {token} {space} file={review.view === "changes" ? (review.file ?? null) : null} {onlyDiff} {onopen} />
</div>

<style>
  .center-changes { height: 100%; min-height: 0; }
</style>
