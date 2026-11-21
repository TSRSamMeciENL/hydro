<script lang="ts">
  import { api, downloadUrl, formatSize, type FileView } from "./api";
  import { escapeHtml, HIGHLIGHT_LIMIT } from "./text";

  let { token, spaceId, path, onback }: { token: string; spaceId: string; path: string; onback: () => void } =
    $props();

  let view = $state<FileView | null>(null);
  let lines = $state<string[]>([]);
  let error = $state<string | null>(null);
  let wrap = $state(localStorage.getItem("hydro.wrap") === "1");
  let lang = $state("text");

  $effect(() => {
    const target = path;
    view = null;
    lines = [];
    error = null;
    api<FileView>(token, "GET", `/spaces/${spaceId}/file/view?${new URLSearchParams({ path: target })}`)
      .then(async (v) => {
        if (target !== path) return;
        view = v;
        if (v.content.kind !== "text") return;
        const text = v.content.text.replace(/\r\n/g, "\n").replace(/\n$/, "");
        lines = text.split("\n").map(escapeHtml);
        const hl = await import("./highlight");
        if (target !== path) return;
        lang = hl.languageFor(target);
        if (text.length <= HIGHLIGHT_LIMIT) {
          const colored = await hl.highlightLines(text, lang).catch(() => null);
          if (colored && target === path) lines = colored;
        }
      })
      .catch((e) => (error = e.message));
  });

  function toggleWrap() {
    wrap = !wrap;
    localStorage.setItem("hydro.wrap", wrap ? "1" : "0");
  }
</script>

<div class="viewer">
  <header>
    <button class="ghost back" onclick={onback} aria-label="Back to files">‹</button>
    <span class="path" title={path}>{path}</span>
    {#if view}<span class="meta">{lang} · {formatSize(view.size)}{#if lines.length} · {lines.length} lines{/if}</span>{/if}
    <button class="ghost" class:on={wrap} onclick={toggleWrap} title="Wrap long lines">wrap</button>
    <a class="button" href={downloadUrl(token, spaceId, path)} download>Download</a>
  </header>
  {#if error}
    <div class="notice error">{error}</div>
  {:else if !view}
    <div class="notice">Loading…</div>
  {:else if view.content.kind === "binary"}
    <div class="notice">Binary file. <a href={downloadUrl(token, spaceId, path)} download>Download it</a>.</div>
  {:else if view.content.kind === "too_large"}
    <div class="notice">Too large to display ({formatSize(view.size)}). <a href={downloadUrl(token, spaceId, path)} download>Download it</a>.</div>
  {:else}
    <div class="code" class:wrap>
      <table>
        <tbody>
          {#each lines as line, i}
            <tr><td class="ln">{i + 1}</td><td class="src">{@html line}{"\n"}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {/if}
</div>

<style>
  .viewer { display: flex; flex-direction: column; height: 100%; min-width: 0; }
  header { display: flex; align-items: center; gap: 8px; padding: 6px 10px; border-bottom: 1px solid var(--line); min-width: 0; }
  .back { display: none; font-size: 20px; line-height: 1; }
  .path { font-family: var(--mono); font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; flex: 1; min-width: 0; }
  .meta { color: var(--muted); font-size: 12px; white-space: nowrap; }
  .on { color: var(--accent); }
  .notice { padding: 24px; color: var(--muted); }
  .notice.error { color: var(--danger); }
  .code { flex: 1; overflow: auto; font-family: var(--mono); font-size: 13px; line-height: 1.5; tab-size: 4; -moz-tab-size: 4; }
  table { border-collapse: collapse; min-width: 100%; }
  td { padding: 0; vertical-align: top; }
  .ln { color: #4b5263; text-align: right; padding: 0 12px 0 10px; user-select: none; position: sticky; left: 0; background: var(--bg); min-width: 3ch; }
  .src { white-space: pre; padding-right: 24px; color: #e6edf3; }
  .wrap .src { white-space: pre-wrap; word-break: break-all; }
  tr:hover .src, tr:hover .ln { background: #161b22; }
  @container (max-width: 700px) {
    .back { display: inline-block; }
    .meta { display: none; }
    .code { font-size: 12px; }
  }
</style>
