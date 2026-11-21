<script lang="ts">
  import { untrack } from "svelte";
  import { api, type DiffLine, type PrComment, type PullDetail, type Side, type Space } from "./api";
  import DiffView from "./DiffView.svelte";

  let {
    token,
    space,
    number,
    onback,
    compact = false,
  }: { token: string; space: Space; number: number; onback: () => void; compact?: boolean } = $props();

  /** Where the comment form is open: under a diff line, under a thread (reply), or in the conversation. */
  type Compose =
    | { key: string; mode: "line"; path: string; line: number; side: Side }
    | { key: string; mode: "reply"; replyTo: number }
    | { key: string; mode: "pr" };

  const CONVERSATION = "\u0000conversation";
  let detail = $state<PullDetail | null>(null);
  let comments = $state<PrComment[]>([]);
  let error = $state<string | null>(null);
  let selected = $state<string | null>(null);
  let compose = $state<Compose | null>(null);
  let text = $state("");
  let posting = $state(false);
  let split = $state(localStorage.getItem("hydro.split") === "1");
  let narrow = $derived(compact);

  let base = $derived(`/spaces/${space.id}/github/prs/${number}`);
  let file = $derived(detail?.diff.files.find((f) => f.path === selected) ?? null);

  async function load() {
    try {
      const [d, c] = await Promise.all([
        api<PullDetail>(token, "GET", base),
        api<PrComment[]>(token, "GET", `${base}/comments`),
      ]);
      detail = d;
      comments = c;
      error = null;
      if (selected === null && !narrow) selected = d.diff.files[0]?.path ?? CONVERSATION;
    } catch (e) {
      error = (e as Error).message;
    }
  }

  $effect(() => {
    void base;
    untrack(() => {
      detail = null;
      comments = [];
      selected = null;
      compose = null;
      load();
    });
  });

  let byId = $derived(new Map(comments.map((c) => [c.id, c])));

  /** The first comment of a thread: replies point at it (GitHub only allows replying to the root). */
  function rootOf(c: PrComment): PrComment {
    let r = c;
    for (let i = 0; i < 50 && r.in_reply_to !== null && byId.has(r.in_reply_to); i++) r = byId.get(r.in_reply_to)!;
    return r;
  }

  const threadKey = (path: string, side: Side, line: number) => `${path}|${side}|${line}`;
  const lineKey = (path: string, line: DiffLine, side: Side) =>
    threadKey(path, side, (side === "LEFT" ? line.old : line.new) ?? 0);

  /** Every (file, side, line) the diff shows, so a thread is only placed where it can be seen. */
  let anchors = $derived.by(() => {
    const s = new Set<string>();
    for (const f of detail?.diff.files ?? []) {
      for (const h of f.hunks) {
        for (const l of h.lines) {
          if (l.kind !== "add" && l.old !== null) s.add(threadKey(f.path, "LEFT", l.old));
          if (l.kind !== "del" && l.new !== null) s.add(threadKey(f.path, "RIGHT", l.new));
        }
      }
    }
    return s;
  });

  /** The diff position of a comment's thread, or null when it belongs in the conversation. */
  function anchorOf(c: PrComment): string | null {
    const root = rootOf(c);
    if (!root.path || root.outdated || root.line === null) return null;
    const k = threadKey(root.path, root.side ?? "RIGHT", root.line);
    return anchors.has(k) ? k : null;
  }

  /** Line threads; PR comments, outdated ones and those outside the shown diff go to the conversation. */
  let threads = $derived.by(() => {
    const m = new Map<string, PrComment[]>();
    for (const c of comments) {
      const k = anchorOf(c);
      if (k === null) continue;
      if (!m.has(k)) m.set(k, []);
      m.get(k)!.push(c);
    }
    return m;
  });
  let conversation = $derived(comments.filter((c) => anchorOf(c) === null));

  /** Links come from GitHub data; only github.com pages are linked. */
  const safeUrl = (u: string) => (u.startsWith("https://github.com/") ? u : null);
  let perFile = $derived.by(() => {
    const m = new Map<string, number>();
    for (const c of comments) if (c.path) m.set(c.path, (m.get(c.path) ?? 0) + 1);
    return m;
  });

  function pick(line: DiffLine, side: Side) {
    if (!file) return;
    const n = side === "LEFT" ? line.old : line.new;
    if (n === null) return;
    compose = { key: lineKey(file.path, line, side), mode: "line", path: file.path, line: n, side };
    text = "";
  }

  function hasExtra(line: DiffLine, side: Side): boolean {
    if (!file) return false;
    const k = lineKey(file.path, line, side);
    return threads.has(k) || compose?.key === k;
  }

  async function submit(ev: SubmitEvent) {
    ev.preventDefault();
    if (!compose || !text.trim() || posting) return;
    const c = compose;
    const body =
      c.mode === "line"
        ? { body: text, path: c.path, line: c.line, side: c.side }
        : c.mode === "reply"
          ? { body: text, in_reply_to: c.replyTo }
          : { body: text };
    posting = true;
    try {
      await api(token, "POST", `${base}/comments`, body);
      text = "";
      compose = null;
      comments = await api<PrComment[]>(token, "GET", `${base}/comments`);
      error = null;
    } catch (e) {
      // Keep the form and its text so a rejected comment is not lost.
      error = (e as Error).message;
    } finally {
      posting = false;
    }
  }

  function toggleSplit() {
    split = !split;
    localStorage.setItem("hydro.split", split ? "1" : "0");
  }

  const when = (iso: string) => {
    const d = new Date(iso);
    return Number.isNaN(d.getTime()) ? "" : d.toLocaleString();
  };
</script>

{#snippet bubble(c: PrComment, located: boolean)}
  {@const link = safeUrl(c.url)}
  <div class="comment">
    <div class="head">
      <b>{c.author}</b>
      <span>{when(c.created_at)}</span>
      {#if c.outdated}<span class="tag">outdated</span>{/if}
      {#if located && c.path}<span class="where">{c.path}{c.line === null ? "" : `:${c.line}`}</span>{/if}
      {#if link}<a href={link} target="_blank" rel="noopener noreferrer">GitHub ↗</a>{/if}
    </div>
    <div class="body">{c.body}</div>
  </div>
{/snippet}

{#snippet form(placeholder: string)}
  <form class="compose" onsubmit={submit}>
    <!-- svelte-ignore a11y_autofocus -->
    <textarea bind:value={text} {placeholder} rows="3" autofocus></textarea>
    <div class="actions">
      <button type="button" class="ghost" onclick={() => (compose = null)}>Cancel</button>
      <button type="submit" disabled={posting || !text.trim()}>{posting ? "Sending…" : "Comment"}</button>
    </div>
  </form>
{/snippet}

{#snippet extra(line: DiffLine, side: Side)}
  {@const k = file ? lineKey(file.path, line, side) : ""}
  {@const thread = threads.get(k) ?? []}
  <div class="thread">
    {#each thread as c (c.id)}{@render bubble(c, false)}{/each}
    {#if compose?.key === k}
      {@render form(compose.mode === "reply" ? "Reply…" : `Comment on line ${(side === "LEFT" ? line.old : line.new) ?? ""}…`)}
    {:else if thread.length}
      <button class="ghost reply" onclick={() => { compose = { key: k, mode: "reply", replyTo: rootOf(thread[0]).id }; text = ""; }}>Reply</button>
    {/if}
  </div>
{/snippet}

<div class="prview" class:viewing={selected !== null}>
  <header class="top">
    <button class="ghost back" onclick={() => (narrow && selected !== null ? (selected = null) : onback())} aria-label="Back">‹</button>
    {#if detail}
      <span class="title">{detail.pr.title} <span class="num">#{detail.pr.number}</span></span>
      <span class="meta">{detail.pr.author} · {detail.pr.head} → {detail.pr.base}</span>
      {#if safeUrl(detail.pr.url)}<a class="gh" href={safeUrl(detail.pr.url)} target="_blank" rel="noopener noreferrer">GitHub ↗</a>{/if}
    {:else}
      <span class="title">#{number}</span>
    {/if}
  </header>
  {#if error}<div class="error">{error}</div>{/if}
  {#if detail}
    <div class="cols">
      <div class="files">
        <button class="row" class:active={selected === CONVERSATION} onclick={() => (selected = CONVERSATION)}>
          <span class="path">Conversation</span><span class="count">{conversation.length}</span>
        </button>
        {#if detail.diff.truncated}<div class="warn">Diff too large: showing the first part only.</div>{/if}
        {#each detail.diff.files as f (f.path)}
          <button class="row" class:active={f.path === selected} onclick={() => (selected = f.path)} title={f.path}>
            <span class="path">{f.path}</span>
            {#if perFile.get(f.path)}<span class="count">💬 {perFile.get(f.path)}</span>{/if}
            <span class="plus">+{f.additions}</span><span class="minus">−{f.deletions}</span>
          </button>
        {/each}
      </div>
      <div class="view">
        {#if selected === CONVERSATION}
          <div class="conversation">
            {#if detail.pr.body.trim()}<div class="comment"><div class="head"><b>{detail.pr.author}</b></div><div class="body">{detail.pr.body}</div></div>{/if}
            {#each conversation as c (c.id)}{@render bubble(c, true)}{/each}
            {#if compose?.mode === "pr"}
              {@render form("Comment on this pull request…")}
            {:else}
              <button onclick={() => { compose = { key: CONVERSATION, mode: "pr" }; text = ""; }}>Add a comment</button>
            {/if}
          </div>
        {:else if file}
          <div class="filebar">
            <span class="path">{file.path}</span>
            <span class="hint">{narrow ? "Tap" : "Click"} a line number to comment</span>
            {#if !narrow}<button class="ghost" class:on={split} onclick={toggleSplit} title="Side by side">split</button>{/if}
          </div>
          <div class="body"><DiffView {file} split={split && !narrow} onpick={pick} {hasExtra} {extra} /></div>
        {:else}
          <div class="placeholder">Select a file.</div>
        {/if}
      </div>
    </div>
  {:else if !error}
    <div class="placeholder">Loading…</div>
  {/if}
</div>

<style>
  .prview { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  .top { display: flex; align-items: center; gap: 10px; padding: 6px 10px; border-bottom: 1px solid var(--line); min-width: 0; }
  .top .title { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .num { color: var(--muted); font-weight: 400; }
  .top .meta { color: var(--muted); font-size: 12px; white-space: nowrap; flex: 1; overflow: hidden; text-overflow: ellipsis; }
  .gh { font-size: 12px; white-space: nowrap; }
  .back { font-size: 20px; line-height: 1; }
  .cols { display: grid; grid-template-columns: minmax(220px, 300px) 1fr; flex: 1; min-height: 0; }
  .files { overflow: auto; border-right: 1px solid var(--line); }
  .row { display: flex; align-items: center; gap: 6px; width: 100%; background: transparent; border-radius: 0; padding: 7px 10px; font-size: 13px; text-align: left; }
  .row:hover { background: var(--line); }
  .row.active { background: #1f2533; }
  .row .path { flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; }
  .count { font-size: 11px; color: var(--muted); }
  .plus { color: #3fb950; font-size: 12px; font-family: var(--mono); }
  .minus { color: #f85149; font-size: 12px; font-family: var(--mono); margin-left: 4px; }
  .warn { padding: 6px 10px; font-size: 12px; color: #e3b341; }
  .view { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .filebar { display: flex; align-items: center; gap: 10px; padding: 6px 10px; border-bottom: 1px solid var(--line); }
  .filebar .path { flex: 1; font-family: var(--mono); font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hint { color: var(--muted); font-size: 12px; white-space: nowrap; }
  .on { color: var(--accent); }
  .body { flex: 1; min-height: 0; }
  .conversation { overflow: auto; padding: 12px; display: flex; flex-direction: column; gap: 10px; max-width: 900px; }
  .thread { position: sticky; left: 0; max-width: min(760px, 92vw); padding: 8px 10px; display: flex; flex-direction: column; gap: 8px; font-family: system-ui, sans-serif; font-size: 13px; }
  .comment { border: 1px solid var(--line); border-radius: 8px; background: var(--bg); overflow: hidden; }
  .comment .head { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 6px 10px; background: var(--panel); font-size: 12px; color: var(--muted); }
  .comment .head b { color: var(--text); }
  .comment .head a { margin-left: auto; }
  .comment .body { padding: 8px 10px; white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.45; }
  .tag { background: var(--line); border-radius: 8px; padding: 0 6px; }
  .where { font-family: var(--mono); }
  .reply { align-self: flex-start; }
  .compose { display: flex; flex-direction: column; gap: 6px; }
  .compose textarea { font: inherit; font-size: 14px; color: var(--text); background: var(--bg); border: 1px solid var(--line); border-radius: 6px; padding: 8px; resize: vertical; }
  .actions { display: flex; justify-content: flex-end; gap: 6px; }
  .error { background: #3a1d26; color: var(--danger); padding: 8px 12px; font-size: 13px; }
  .placeholder { display: grid; place-items: center; height: 100%; color: var(--muted); }
  @container (max-width: 700px) {
    .top .meta, .gh, .hint { display: none; }
    .cols { grid-template-columns: 1fr; }
    .files { border-right: 0; }
    .row { padding: 11px 10px; }
    .view { display: none; }
    .viewing .files { display: none; }
    .viewing .view { display: flex; }
    .compose textarea { font-size: 16px; }
  }
</style>
