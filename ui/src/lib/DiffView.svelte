<script lang="ts">
  import type { Snippet } from "svelte";
  import type { DiffLine, FileDiff, Side } from "./api";
  import Skeleton from "./Skeleton.svelte";
  import { escapeHtml, HIGHLIGHT_LIMIT } from "./text";

  let {
    file,
    split,
    loading = false,
    onpick,
    hasExtra,
    extra,
  }: {
    /** The changed file, or null while its diff loads. */
    file: FileDiff | null;
    split: boolean;
    /** First load of the diff: draw its skeleton (S9) instead of an empty panel. */
    loading?: boolean;
    /** Called when a line number is clicked (to comment on that line). */
    onpick?: (line: DiffLine, side: Side) => void;
    /** Whether a line has content (comment threads, a form) to show below it. */
    hasExtra?: (line: DiffLine, side: Side) => boolean;
    extra?: Snippet<[DiffLine, Side]>;
  } = $props();

  /** Deleted lines live on the old side; context and additions are commented on the new side, as on GitHub. */
  const sideOf = (line: DiffLine): Side => (line.kind === "del" ? "LEFT" : "RIGHT");
  const showExtra = (line: DiffLine, side: Side) => !!extra && line.kind !== "no_newline" && !!hasExtra?.(line, side);

  /** HTML per line: the old side (context + deletions) and new side (context + additions), each highlighted as one text. */
  let oldHtml = $state<string[]>([]);
  let newHtml = $state<string[]>([]);

  const side = (f: FileDiff, kinds: string[]) => f.hunks.flatMap((h) => h.lines.filter((l) => kinds.includes(l.kind)));

  /** Skeleton code widths of a first-loading diff (artboard 14): some lines are blank. */
  const SKELETON_LINES = [60, 97, 134, 0, 208, 245, 282, 319, 356, 93, 0, 167, 204, 241, 278, 315, 352];

  $effect(() => {
    const target = file;
    if (!target) return;
    const oldLines = side(target, ["context", "del"]).map((l) => l.text);
    const newLines = side(target, ["context", "add"]).map((l) => l.text);
    oldHtml = oldLines.map(escapeHtml);
    newHtml = newLines.map(escapeHtml);
    const size = oldLines.join("\n").length + newLines.join("\n").length;
    if (size > HIGHLIGHT_LIMIT) return;
    import("./highlight").then(async (hl) => {
      const lang = hl.languageFor(target.path);
      const [o, n] = await Promise.all([
        hl.highlightLines(oldLines.join("\n"), lang).catch(() => null),
        hl.highlightLines(newLines.join("\n"), lang).catch(() => null),
      ]);
      if (target !== file) return;
      if (o && o.length === oldLines.length) oldHtml = o;
      if (n && n.length === newLines.length) newHtml = n;
    });
  });

  interface Row {
    line: DiffLine;
    html: string;
  }
  interface Pair {
    left: Row | null;
    right: Row | null;
  }

  /** Lines of each hunk with their highlighted HTML, in order. */
  let hunks = $derived.by(() => {
    const f = file;
    if (!f) return [];
    let o = 0;
    let n = 0;
    return f.hunks.map((h) => ({
      header: h.header,
      rows: h.lines.map((line): Row => {
        if (line.kind === "del") return { line, html: oldHtml[o++] ?? "" };
        if (line.kind === "add") return { line, html: newHtml[n++] ?? "" };
        if (line.kind === "context") {
          o++;
          return { line, html: newHtml[n++] ?? "" };
        }
        return { line, html: escapeHtml(line.text) };
      }),
    }));
  });

  /** Side-by-side rows: context on both sides; a run of deletions pairs up with the additions that follow. */
  function pairs(rows: Row[]): Pair[] {
    const out: Pair[] = [];
    let i = 0;
    while (i < rows.length) {
      const r = rows[i];
      if (r.line.kind === "del" || r.line.kind === "add") {
        const dels: Row[] = [];
        const adds: Row[] = [];
        while (i < rows.length && rows[i].line.kind === "del") dels.push(rows[i++]);
        while (i < rows.length && rows[i].line.kind === "add") adds.push(rows[i++]);
        for (let k = 0; k < Math.max(dels.length, adds.length); k++) out.push({ left: dels[k] ?? null, right: adds[k] ?? null });
      } else if (r.line.kind === "context") {
        out.push({ left: r, right: r });
        i++;
      } else {
        out.push({ left: null, right: r });
        i++;
      }
    }
    return out;
  }

  const sign = (kind: string) => (kind === "add" ? "+" : kind === "del" ? "-" : " ");
</script>

{#snippet num(line: DiffLine, value: number | null)}
  {#if onpick && value != null && line.kind !== "no_newline"}
    <button class="lnbtn" title="Comentar esta línea" onclick={() => onpick(line, sideOf(line))}>{value}</button>
  {:else}{value ?? ""}{/if}
{/snippet}

{#if loading}
  <div class="skdiff" aria-busy="true">
    {#each SKELETON_LINES as w, i (i)}
      <div class="skline"><span class="skn">{i + 1}</span>{#if w}<Skeleton width={w} height={9} />{/if}</div>
    {/each}
  </div>
{:else if !file}
  <div class="notice">Selecciona un archivo.</div>
{:else if file.binary}
  <div class="notice">El archivo binario cambió.</div>
{:else if file.hunks.length === 0}
  <div class="notice">Sin cambios de contenido{file.old_path ? ` (renombrado desde ${file.old_path})` : ""}.</div>
{:else}
  <div class="diff">
    <table class:split>
      {#if split}
        <!-- Fixed layout takes widths from the first row, which is a full-width hunk header. -->
        <colgroup><col class="lncol" /><col /><col class="lncol" /><col /></colgroup>
      {/if}
      <tbody>
        {#each hunks as hunk}
          <tr class="hunk"><td colspan="4">{hunk.header}</td></tr>
          {#if split}
            {#each pairs(hunk.rows) as p}
              <tr>
                <td class="ln {p.left?.line.kind}">{#if p.left}{@render num(p.left.line, p.left.line.old)}{/if}</td>
                <td class="code {p.left ? p.left.line.kind : 'empty'}">{@html p.left ? p.left.html : ""}</td>
                <td class="ln {p.right?.line.kind}">{#if p.right}{@render num(p.right.line, p.right.line.new)}{/if}</td>
                <td class="code {p.right ? p.right.line.kind : 'empty'}">{@html p.right ? p.right.html : ""}</td>
              </tr>
              {#if p.left && (p.left.line.kind === "del" || p.left.line.kind === "context") && showExtra(p.left.line, "LEFT")}
                <tr class="extra"><td colspan="4">{@render extra?.(p.left.line, "LEFT")}</td></tr>
              {/if}
              {#if p.right && p.right.line.kind !== "del" && showExtra(p.right.line, "RIGHT")}
                <tr class="extra"><td colspan="4">{@render extra?.(p.right.line, "RIGHT")}</td></tr>
              {/if}
            {/each}
          {:else}
            {#each hunk.rows as r}
              <tr>
                <td class="ln {r.line.kind}">{@render num(r.line, r.line.old)}</td>
                <td class="ln {r.line.kind}">{@render num(r.line, r.line.new)}</td>
                <td class="sign {r.line.kind}">{sign(r.line.kind)}</td>
                <td class="code {r.line.kind}">{@html r.html}</td>
              </tr>
              <!-- Context lines exist on both sides; GitHub lets reviewers comment on either. -->
              {#if r.line.kind === "context" && showExtra(r.line, "LEFT")}
                <tr class="extra"><td colspan="4">{@render extra?.(r.line, "LEFT")}</td></tr>
              {/if}
              {#if showExtra(r.line, sideOf(r.line))}
                <tr class="extra"><td colspan="4">{@render extra?.(r.line, sideOf(r.line))}</td></tr>
              {/if}
            {/each}
          {/if}
        {/each}
      </tbody>
    </table>
  </div>
{/if}

<style>
  .notice { padding: 20px; color: var(--on-surface-variant); }
  /* First-load skeleton: the line number column and the code line, as the diff draws them. */
  .skdiff { padding: 10px 0; overflow: hidden; }
  .skline { display: flex; align-items: center; gap: 14px; height: 20px; padding: 0 14px; }
  .skn { width: 32px; flex: none; text-align: right; color: var(--outline-variant); font: 12px var(--mono); }
  .diff { overflow: auto; height: 100%; font: 13px/20px var(--mono); tab-size: 4; -moz-tab-size: 4; }
  table { border-collapse: collapse; min-width: 100%; }
  table.split { table-layout: fixed; width: 100%; }
  table.split .lncol { width: 4.5em; }
  table.split .code { white-space: pre-wrap; word-break: break-all; }
  td { padding: 0 8px; vertical-align: top; }
  /* Hunk header as artboard 08: a 24 px mono strip on the panel surface between hairlines. */
  .hunk td { height: 24px; background: var(--surface-low); border-block: var(--hair); color: var(--on-surface-variant); font: var(--t-meta); padding: 2px 12px; position: sticky; left: 0; }
  .ln { color: var(--outline); text-align: right; user-select: none; min-width: 3.5ch; padding: 0 6px; }
  .sign { user-select: none; width: 1ch; padding: 0 4px; color: var(--outline); }
  .code { white-space: pre; color: var(--on-surface); width: 100%; }
  .add { background: var(--add-bg); }
  .del { background: var(--del-bg); }
  .sign.add, .ln.add { color: var(--add-fg); }
  .sign.del, .ln.del { color: var(--del-fg); }
  .no_newline { color: var(--on-surface-variant); font-style: italic; }
  /* The side of a split row with no line: hatched, so it never reads as an empty line. */
  .empty { background: repeating-linear-gradient(-45deg, var(--diff-fill) 0 5px, transparent 5px 10px); }
  .lnbtn { background: transparent; color: inherit; padding: 0; border-radius: var(--r-xs); font: inherit; min-width: 3ch; text-align: right; }
  .lnbtn:hover { background: var(--primary); color: var(--on-primary); box-shadow: none; }
  .extra td { padding: 0; background: var(--surface-low); white-space: normal; font-family: var(--font); }
  @container (max-width: 760px) { .diff { font-size: 12px; } }
</style>
