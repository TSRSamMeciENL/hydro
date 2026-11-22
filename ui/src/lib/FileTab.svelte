<script lang="ts">
  import { api, type ChangeKind, type GitStatus } from "./api";
  import Viewer from "./Viewer.svelte";

  /** A file tab of the center strip (desktop): the viewer, with changed-line marks when git reports the file changed. */
  let {
    token,
    spaceId,
    path,
    onback,
    onopen,
  }: {
    token: string;
    spaceId: string;
    path: string;
    onback: () => void;
    /** Opens a file a Markdown link points to as its own tab; without it the file shows in this tab. */
    onopen?: (path: string) => void;
  } = $props();

  let change = $state<ChangeKind | null>(null);
  /** A file reached through a Markdown link, shown in place of this tab's file. */
  let jumped = $state<{ from: string; to: string } | null>(null);
  let shown = $derived(jumped?.from === path ? jumped.to : path);
  // The parent passes a new space object on every refresh; only its id matters here.
  let id = $derived(spaceId);

  // Git status is polled like the explorer does, so the marks follow edits.
  $effect(() => {
    const target = shown;
    const sid = id;
    change = null;
    const tick = () =>
      document.hidden ||
      api<GitStatus>(token, "GET", `/spaces/${sid}/git/status`)
        .then((s) => {
          if (target === shown) change = s.files.find((f) => f.path === target)?.kind ?? null;
        })
        .catch(() => {});
    tick();
    const timer = setInterval(tick, 5000);
    return () => clearInterval(timer);
  });

  function open(to: string) {
    if (onopen) onopen(to);
    else jumped = { from: path, to };
  }
</script>

<Viewer {token} spaceId={id} path={shown} {change} {onback} onopen={open} />
