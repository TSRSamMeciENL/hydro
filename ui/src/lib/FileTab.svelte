<script lang="ts">
  import { api, type ChangeKind, type GitStatus } from "./api";
  import Viewer from "./Viewer.svelte";

  /** A file tab of the center strip (desktop): the viewer, with changed-line marks when git reports the file changed. */
  let { token, spaceId, path, onback }: { token: string; spaceId: string; path: string; onback: () => void } = $props();

  let change = $state<ChangeKind | null>(null);

  $effect(() => {
    const target = path;
    change = null;
    api<GitStatus>(token, "GET", `/spaces/${spaceId}/git/status`)
      .then((s) => {
        if (target === path) change = s.files.find((f) => f.path === target)?.kind ?? null;
      })
      .catch(() => {});
  });
</script>

<Viewer {token} {spaceId} {path} {change} {onback} />
