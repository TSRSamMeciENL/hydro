<script lang="ts">
  import type { Snippet } from "svelte";
  import { api, type ChangeKind, type GitStatus } from "./api";
  import Viewer from "./Viewer.svelte";

  /** A file tab of the center strip (desktop): the viewer, with changed-line marks when git reports the file changed. */
  let {
    token,
    spaceId,
    path,
    onback,
    onopen,
    ondirty,
    header,
  }: {
    token: string;
    spaceId: string;
    path: string;
    onback: () => void;
    /** Opens a file a Markdown link points to as its own tab; without it the file shows in this tab. */
    onopen?: (path: string) => void;
    /** The editor's text differs from disk (or no longer does), so the strip shows its dot and keeps the tab. */
    ondirty?: (path: string, dirty: boolean) => void;
    /** The shell's breadcrumbs, drawn on the editor's own header row beside its actions (artboard 05). */
    header?: Snippet;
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

  /** The viewer says which file its unsaved text belongs to (it follows a rename), so the shell's dot is never put on
   * another tab's path. */
  function editDirty(dirty: boolean, p: string) {
    ondirty?.(p, dirty);
  }

  function open(to: string) {
    if (onopen) onopen(to);
    else jumped = { from: path, to };
  }
</script>

<!-- The shell hands the breadcrumbs in, so they share the editor's header row with its actions (artboard 05). A centre tab switches
     without asking (phase 18 A1): the strip's unsaved dot and the draft keep the text, and only closing asks. -->
<Viewer {token} spaceId={id} path={shown} {change} {onback} onopen={open} oneditdirty={editDirty} {header} showCrumbs={false} guardSwitch={false} />
