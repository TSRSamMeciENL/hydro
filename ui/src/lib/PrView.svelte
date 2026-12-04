<script lang="ts">
  import { untrack } from "svelte";
  import { api, errorMessage, type DiffLine, type PrComment, type PullDetail, type Side, type Space } from "./api";
  import DiffView from "./DiffView.svelte";
  import Icon from "./Icon.svelte";
  import LoadBar from "./LoadBar.svelte";
  import Skeleton from "./Skeleton.svelte";
  import { gitMark } from "./explorer";
  import { fileIcon } from "./fileIcons";
  import { beginLoad, finishLoad, loadView, newLoad, resetLoad } from "./loading";
  import { splitPath } from "./review";

  let {
    token,
    space,
    number,
    onback,
    compact = false,
    file: pickedFile = null,
  }: {
    token: string;
    space: Space;
    number: number;
    onback: () => void;
    compact?: boolean;
    /** The file the centre's "#N" tab opens on, when the PR was opened from one of its files. */
    file?: string | null;
  } = $props();

  /** Where the comment form is open: under a diff line, under a thread (reply), or in the conversation. */
  type Compose =
    | { key: string; mode: "line"; path: string; line: number; side: Side }
    | { key: string; mode: "reply"; replyTo: number }
    | { key: string; mode: "pr" };

  const CONVERSATION = "\u0000conversation";
  let detail = $state<PullDetail | null>(null);
  let comments = $state<PrComment[]>([]);
  let selected = $state<string | null>(null);
  let compose = $state<Compose | null>(null);
  let text = $state("");
  let posting = $state(false);
  /** A rejected comment: shown in the form, so the text is never lost. */
  let postError = $state<string | null>(null);
  let split = $state(localStorage.getItem("hydro.split") === "1");
  let narrow = $derived(compact);
  let seq = 0;
  /** S9: the pull request's first load draws a skeleton; a reload keeps it and shows only the bar. */
  let busy = $state(newLoad());
  let view = $derived(loadView(busy));

  /** Skeleton body blocks of a first-loading PR view (artboard 15): a title, prose, then the diff cards. */
  const SKELETON_PROSE = ["92%", "85%", "60%"];

  let base = $derived(`/spaces/${space.id}/github/prs/${number}`);
  let shown = $derived(detail?.diff.files.find((f) => f.path === selected) ?? null);

  async function load() {
    const mine = ++seq;
    beginLoad(busy);
    try {
      const [d, c] = await Promise.all([
        api<PullDetail>(token, "GET", base),
        api<PrComment[]>(token, "GET", `${base}/comments`),
      ]);
      if (mine !== seq) return;
      detail = d;
      comments = c;
      const first = pickedFile && d.diff.files.some((f) => f.path === pickedFile) ? pickedFile : (d.diff.files[0]?.path ?? CONVERSATION);
      if (selected === null && !narrow) selected = first;
      finishLoad(busy);
    } catch (e) {
      if (mine === seq) finishLoad(busy, errorMessage(e));
    }
  }

  $effect(() => {
    void base;
    untrack(() => {
      detail = null;
      comments = [];
      selected = null;
      compose = null;
      resetLoad(busy);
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
    if (!shown) return;
    const n = side === "LEFT" ? line.old : line.new;
    if (n === null) return;
    compose = { key: lineKey(shown.path, line, side), mode: "line", path: shown.path, line: n, side };
    text = "";
  }

  function hasExtra(line: DiffLine, side: Side): boolean {
    if (!shown) return false;
    const k = lineKey(shown.path, line, side);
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
      postError = null;
      comments = await api<PrComment[]>(token, "GET", `${base}/comments`);
    } catch (e) {
      // Keep the form and its text so a rejected comment is not lost.
      postError = errorMessage(e);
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
      {#if c.outdated}<span class="tag">desfasado</span>{/if}
      {#if located && c.path}<span class="where">{c.path}{c.line === null ? "" : `:${c.line}`}</span>{/if}
      {#if link}<a href={link} target="_blank" rel="noopener noreferrer"><Icon name="i-link" size={16} />GitHub</a>{/if}
    </div>
    <div class="body">{c.body}</div>
  </div>
{/snippet}

{#snippet form(placeholder: string)}
  <form class="compose" onsubmit={submit}>
    <!-- svelte-ignore a11y_autofocus -->
    <textarea bind:value={text} {placeholder} rows="3" autofocus></textarea>
    {#if postError}<p class="formerror" role="alert">{postError}</p>{/if}
    <div class="actions">
      <button type="button" class="btn text sm" onclick={() => (compose = null)}>Cancelar</button>
      <button type="submit" class="btn filled sm" disabled={posting || !text.trim()}>{posting ? "Enviando…" : "Comentar"}</button>
    </div>
  </form>
{/snippet}

{#snippet extra(line: DiffLine, side: Side)}
  {@const k = shown ? lineKey(shown.path, line, side) : ""}
  {@const thread = threads.get(k) ?? []}
  <div class="thread">
    {#each thread as c (c.id)}{@render bubble(c, false)}{/each}
    {#if compose?.key === k}
      {@render form(compose.mode === "reply" ? "Responder…" : `Comentar la línea ${(side === "LEFT" ? line.old : line.new) ?? ""}…`)}
    {:else if thread.length}
      <button class="btn text sm reply" onclick={() => { compose = { key: k, mode: "reply", replyTo: rootOf(thread[0]).id }; text = ""; }}>Responder</button>
    {/if}
  </div>
{/snippet}

<div class="prview" class:viewing={selected !== null}>
  <header class="top">
    <button class="icon-btn sm back" onclick={() => (narrow && selected !== null ? (selected = null) : onback())} aria-label="Volver"><Icon name="i-back" size={18} /></button>
    {#if detail}
      <span class="title">{detail.pr.title} <span class="num">#{detail.pr.number}</span></span>
      <span class="meta"><span class="chip"><Icon name="i-branch" size={16} />{detail.pr.head} → {detail.pr.base}</span>{detail.pr.author}</span>
      {#if safeUrl(detail.pr.url)}<a class="btn text sm gh" href={safeUrl(detail.pr.url)} target="_blank" rel="noopener noreferrer"><Icon name="i-link" size={16} />GitHub</a>{/if}
    {:else}
      <span class="title">#{number}</span>
    {/if}
  </header>
  {#if view.bar}<LoadBar label="Cargando pull request" />{/if}
  {#if view.reason}
    <div class="loaderror" role="alert">
      <Icon name="i-close" size={20} />
      <div class="what">No se pudo cargar el PR</div>
      <p class="why">{view.reason}</p>
      <button class="btn tonal sm" onclick={load}><Icon name="i-refresh" size={15} /> Reintentar</button>
    </div>
  {:else if view.skeleton}
    <div class="prskeleton" aria-busy="true">
      <div class="skhead"><Skeleton width={300} height={14} /><div class="skrow"><Skeleton width={56} height={18} /><Skeleton width={220} height={9} /></div></div>
      <div class="skbody">
        <Skeleton width={90} height={11} />
        {#each SKELETON_PROSE as w, i (i)}<Skeleton width={w} height={10} />{/each}
        <Skeleton width={110} height={11} />
        <Skeleton width="100%" height={48} />
        <Skeleton width="100%" height={70} />
      </div>
    </div>
  {/if}
  {#if detail}
    <div class="cols">
      <div class="files">
        <div class="list-card">
          <button class="row" class:active={selected === CONVERSATION} onclick={() => (selected = CONVERSATION)}>
            <Icon name="i-comment" size={18} /><span class="path">Conversación</span><span class="count">{conversation.length}</span>
          </button>
        </div>
        {#if detail.diff.truncated}<div class="note">Diff demasiado grande: se muestra solo la primera parte.</div>{/if}
        <div class="list-card">
          {#each detail.diff.files as f (f.path)}
            {@const mark = gitMark(f.kind)}
            {@const p = splitPath(f.path)}
            <button class="row" class:active={f.path === selected} onclick={() => (selected = f.path)} title={f.path}>
              <Icon name={fileIcon(f.path)} size={18} />
              <span class="path"><span class="dir">{p.dir}</span>{p.name}</span>
              {#if perFile.get(f.path)}<span class="count" title="Comentarios"><Icon name="i-comment" size={16} />{perFile.get(f.path)}</span>{/if}
              <span class="st {mark.tone}">{mark.letter}</span>
              <span class="plus">+{f.additions}</span><span class="minus">−{f.deletions}</span>
            </button>
          {/each}
        </div>
      </div>
      <div class="view">
        {#if selected === CONVERSATION}
          <div class="conversation">
            {#if detail.pr.body.trim()}<div class="comment"><div class="head"><b>{detail.pr.author}</b></div><div class="body">{detail.pr.body}</div></div>{/if}
            {#each conversation as c (c.id)}{@render bubble(c, true)}{/each}
            {#if compose?.mode === "pr"}
              {@render form("Comenta este PR…")}
            {:else}
              <button class="btn tonal sm add" onclick={() => { compose = { key: CONVERSATION, mode: "pr" }; text = ""; }}><Icon name="i-comment" size={16} />Añadir un comentario</button>
            {/if}
          </div>
        {:else if shown}
          <div class="filebar">
            <Icon name={fileIcon(shown.path)} size={18} />
            <span class="path label-l" title={shown.path}>{shown.path}</span>
            <span class="hint">{narrow ? "Toca" : "Haz clic en"} un número de línea para comentar</span>
            {#if !narrow}
              <div class="segmented" role="group" aria-label="Diseño del diff">
                <button class:on={!split} aria-pressed={!split} onclick={() => split && toggleSplit()}>Unificado</button>
                <button class:on={split} aria-pressed={split} onclick={() => !split && toggleSplit()} title="Lado a lado" aria-label="Lado a lado"><Icon name="i-split" size={16} /></button>
              </div>
            {/if}
          </div>
          <div class="body"><DiffView file={shown} split={split && !narrow} onpick={pick} {hasExtra} {extra} /></div>
        {:else}
          <div class="placeholder">Selecciona un archivo.</div>
        {/if}
      </div>
    </div>
  {:else if !view.bar && !view.reason}
    <div class="placeholder">Cargando…</div>
  {/if}
</div>

<style>
  .prview { display: flex; flex-direction: column; height: 100%; min-height: 0; }
  /* Compact head (artboard 07's PR tab): back, title + number, branches chip and author, GitHub link. */
  .top { display: flex; align-items: center; gap: 8px; padding: 4px 8px 4px 6px; border-bottom: var(--hair); min-width: 0; min-height: 36px; flex: none; }
  .top .title { font: var(--t-body); font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; min-width: 0; }
  .num { color: var(--outline); font: var(--t-meta); font-weight: 400; }
  .top .meta { display: flex; align-items: center; gap: 6px; color: var(--on-surface-variant); font: var(--t-meta); white-space: nowrap; flex: 1; min-width: 0; overflow: hidden; }
  .top .meta .chip { height: 20px; padding: 0 6px; font: 11px var(--mono); overflow: hidden; flex-shrink: 1; }
  .top .meta .chip :global(svg) { width: 14px; height: 14px; flex: none; }
  .gh { white-space: nowrap; text-decoration: none; }
  .cols { display: grid; grid-template-columns: minmax(220px, 300px) 1fr; flex: 1; min-height: 0; }
  .files { overflow: auto; border-right: var(--hair); padding: 4px 0; display: flex; flex-direction: column; }
  .list-card { padding: 0; flex: none; border: 0; border-radius: 0; background: transparent; }
  .list-card + .list-card { border-top: var(--hair); margin-top: 4px; padding-top: 4px; }
  .row { position: relative; display: flex; align-items: center; gap: 6px; width: 100%; height: var(--row); background: transparent; border-radius: 0; padding: 0 8px 0 10px; font: var(--t-body); text-align: left; white-space: nowrap; }
  .row :global(svg) { width: 14px; height: 14px; flex: none; }
  .row.active { background: var(--row-on); }
  .row.active::before { content: ""; position: absolute; left: 0; top: 0; bottom: 0; width: 2px; background: var(--primary); }
  .row .path { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .dir { color: var(--outline); }
  .row:hover .dir, .row.active .dir { color: var(--on-surface-variant); }
  .count { display: inline-flex; align-items: center; gap: 3px; font: var(--t-meta); color: var(--on-surface-variant); }
  .view { display: flex; flex-direction: column; min-width: 0; min-height: 0; }
  .filebar { display: flex; align-items: center; gap: 8px; min-height: 32px; padding: 3px 6px 3px 10px; min-width: 0; flex: none; }
  .filebar .path { flex: 1; min-width: 0; font: 500 12px/20px var(--mono); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .hint { color: var(--outline); font: var(--t-meta); white-space: nowrap; }
  .body { flex: 1; min-height: 0; margin: 0 6px 6px; border: var(--hair); border-radius: var(--r-sm); background: var(--surface-lowest); overflow: hidden; }
  .conversation { overflow: auto; padding: 8px 10px; display: flex; flex-direction: column; gap: 8px; max-width: 900px; }
  .add { align-self: flex-start; }
  .thread { position: sticky; left: 0; max-width: min(760px, 92vw); padding: 6px 8px; display: flex; flex-direction: column; gap: 6px; font: var(--t-body); }
  .comment { border: var(--hair); border-radius: var(--r-sm); background: var(--surface-container); overflow: hidden; }
  .comment .head { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 10px 12px 0; font: var(--t-meta); color: var(--on-surface-variant); }
  .comment .head b { color: var(--on-surface); font-weight: 500; }
  .comment .head a { margin-left: auto; display: inline-flex; align-items: center; gap: 4px; text-decoration: none; }
  .comment .body { margin: 0; padding: 6px 12px 10px; background: transparent; border-radius: 0; white-space: pre-wrap; overflow-wrap: anywhere; line-height: 1.45; }
  .tag { background: var(--surface-highest); border-radius: var(--r-xs); padding: 0 4px; font: 600 10px/14px var(--mono); }
  .where { font-family: var(--mono); }
  .reply { align-self: flex-start; }
  .compose { display: flex; flex-direction: column; gap: 6px; }
  .compose textarea { font: inherit; font-size: 14px; color: var(--on-surface); background: var(--surface); border: 1px solid var(--outline-variant); border-radius: var(--r-sm); padding: 8px 10px; resize: vertical; }
  .compose textarea:focus { border-color: var(--primary); outline: none; }
  .actions { display: flex; justify-content: flex-end; gap: 6px; }
  .placeholder { display: grid; place-items: center; height: 100%; color: var(--on-surface-variant); }
  /* First-load skeleton of the whole view (artboard 15): the title head, then the prose and the diff cards. */
  .prskeleton { display: flex; flex-direction: column; min-height: 0; }
  .skhead { display: flex; flex-direction: column; gap: 10px; padding: 14px 16px; border-bottom: var(--hair); }
  .skrow { display: flex; gap: 8px; }
  .skbody { display: flex; flex-direction: column; gap: 10px; padding: 16px; }
  .formerror { margin: 0; color: var(--error); font: var(--t-meta); }
  /* Failure: the reason and "Reintentar", centred. */
  .loaderror { display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 24px 20px; text-align: center; }
  .loaderror :global(svg) { color: var(--error); }
  .loaderror .what { font: var(--t-body); }
  .loaderror .why { margin: 0; color: var(--on-surface-variant); font: var(--t-meta); overflow-wrap: anywhere; }
  .loaderror .btn { margin-top: 2px; }
  @media (max-width: 760px), (pointer: coarse) {
    .top { min-height: 48px; }
    .row { height: 44px; }
    .icon-btn.sm { width: 40px; height: 40px; }
  }
  @container (max-width: 760px) {
    .top .meta, .gh, .hint { display: none; }
    .cols { grid-template-columns: 1fr; }
    .files { border-right: 0; }
    .view { display: none; }
    .viewing .files { display: none; }
    .viewing .view { display: flex; }
    .compose textarea { font-size: 16px; }
  }
</style>
