<script lang="ts">
  // The centre's one tab strip (artboard 06; 08 states 15-17): consoles, then files (preview tabs italic, unsaved ones
  // with a dot that turns into the ✕), a menu per file tab, a list of every tab when they overflow, and New console.
  // Lazy: App keeps a slot of the same height while it loads. Phones get the console chips only (artboard 03 screen 3):
  // icon, title and state dot, no ✕ in the thumb zone (the project menu and a long press close a console).
  import { tick } from "svelte";
  import type { AgentInfo, Console, Space } from "./api";
  import { ask } from "./dialog";
  import { checkName, consoleLabel, dropConsole, dropIndex, moveBy, moveBounds, NAME_MAX } from "./consoleTabs";
  import { clearDraft, unsavedMessage } from "./fileEdit";
  import { fileIcon } from "./fileIcons";
  import { moveCenterFiles } from "./explorer";
  import { openCenterFile, pinCenterFile, type CenterFiles } from "./tabs";
  import { reviewTab, type CenterReview } from "./centerTabs";
  import { agentLook } from "./agentState";
  import { consoleChip } from "./sidebar";
  import { absolutePath, askReveal, closeFiles, closeQuestion, fileTabTitle, filterRows, listRows, onMoved, pathsUnder, rovingIndex, stripOrder, type StripTab } from "./tabStrip";
  import AgentIcon from "./AgentIcon.svelte";
  import Icon from "./Icon.svelte";

  let {
    space,
    phone,
    now,
    strip,
    dirty,
    activeConsoleId,
    review = null,
    reviewCount = null,
    onclosereview,
    tip,
    onpick,
    onfile,
    onclose,
    onrenamed,
    onremoved,
    onkill,
    onnew,
    onnewmenu,
    onnewlong,
    ondirty,
    onreveal,
    onrename,
    onorder,
    onerror,
    goto = false,
    ongoto,
  }: {
    space: Space;
    phone: boolean;
    now: number;
    /** The space's file tabs. */
    strip: CenterFiles;
    /** Unsaved files, keyed `<space id>\n<path>`. */
    dirty: Record<string, true>;
    activeConsoleId: string | null;
    /** The review tab open in the centre (the changed files or a pull request), after the file tabs. */
    review?: CenterReview | null;
    /** How many files are changed, for the "Changes N" label; null while it is not known. */
    reviewCount?: number | null;
    /** Closes the review tab (its ×), returning to the console. */
    onclosereview?: () => void;
    tip: (a: AgentInfo, now: number, id: string) => string;
    onpick: (id: string) => void;
    onfile: (c: CenterFiles) => void;
    /** Closes one tab with the shell's rule for the next one on screen. */
    onclose: (tab: { file: string }) => void;
    /** A rename in Files: the shell moves its unsaved marks to the new path. */
    onrenamed: (from: string, to: string) => void;
    /** Applies the tabs a confirmed delete closed (no question: the delete was already confirmed). */
    onremoved: (paths: string[]) => void;
    /** Ends a console. */
    onkill: (id: string) => void;
    onnew: (anchor?: HTMLElement) => void;
    /** Right click, Shift+F10 or the menu key on "+": the two answers, Consola or Agente (`NewMenu.svelte`). */
    onnewmenu?: (anchor: HTMLElement) => void;
    /** A long press on the phone's "+" (500 ms): the full "¿Qué consola abrir?" list (`ConsolePicker.svelte`). */
    onnewlong?: (anchor: HTMLElement) => void;
    ondirty: (path: string, dirty: boolean) => void;
    /** Shows the Files view; the tree then gets the reveal request itself. */
    onreveal: () => void;
    /** Saves a console's name (`null` back to the automatic title); the shell sends it and rolls back. */
    onrename: (id: string, name: string | null) => void;
    /** The console ids in their new order (a drag, or Ctrl+Shift+Left/Right); the shell sends it and rolls back. */
    onorder: (ids: string[]) => void;
    /** A name the daemon would refuse is said where the shell says every error (below the strip). */
    onerror: (text: string) => void;
    /** Whether quick open is showing (the Go to file box draws as pressed). */
    goto?: boolean;
    /** The Go to file box: opens or closes quick open. */
    ongoto?: () => void;
  } = $props();
  const mac = /Mac|iPhone|iPad/.test(navigator.platform);

  // A rename or delete in Files reaches the tabs of this space: a rename moves them (the open file and the preview
  // included, in the same order), a confirmed delete closes those under the path without asking.
  $effect(() =>
    onMoved((m) => {
      if (m.space !== space.id) return;
      if (m.to) {
        const moved = moveCenterFiles(strip, m.from, m.to);
        if (moved !== strip) onfile(moved);
        onrenamed(m.from, m.to);
      } else {
        const gone = pathsUnder(strip.files, m.from);
        if (gone.length) onremoved(gone);
      }
    }),
  );

  let dirtySet = $derived(new Set(strip.files.filter((p) => dirty[`${space.id}\n${p}`])));
  let order = $derived(stripOrder(space.consoles.map((c) => c.id), strip));
  const keyOf = (t: StripTab) => ("file" in t ? `f:${t.file}` : `c:${t.console}`);
  let activeKey = $derived(review ? "r:review" : strip.file !== null ? `f:${strip.file}` : `c:${activeConsoleId}`);
  /** The tab that holds the strip's one tab stop (roving tabindex): the one on screen until arrows move it. */
  let focusKey = $state<string | null>(null);
  let stop = $derived(order.some((t) => keyOf(t) === focusKey) ? focusKey : activeKey);
  const baseName = (path: string) => path.slice(path.lastIndexOf("/") + 1);
  const tabId = (t: StripTab) => ("file" in t ? `tab-f${strip.files.indexOf(t.file)}` : `tab-c${t.console}`);

  let scroller = $state<HTMLDivElement>();
  let list = $state<HTMLDivElement>();
  /** The tabs are wider than the strip: it scrolls sideways, fades at the cut and offers the list of all tabs. */
  let cut = $state(false);
  let atEnd = $state(true);
  function measure() {
    if (!scroller) return;
    cut = scroller.scrollWidth > scroller.clientWidth + 1;
    atEnd = scroller.scrollLeft + scroller.clientWidth >= scroller.scrollWidth - 1;
  }
  $effect(() => {
    if (!scroller || !list) return;
    const ro = new ResizeObserver(showActive);
    ro.observe(scroller);
    ro.observe(list);
    // A vertical wheel scrolls the strip sideways (a passive listener could not keep the page from scrolling).
    const wheel = (e: WheelEvent) => {
      if (!cut || Math.abs(e.deltaY) <= Math.abs(e.deltaX)) return;
      scroller!.scrollLeft += e.deltaY;
      e.preventDefault();
    };
    scroller.addEventListener("wheel", wheel, { passive: false });
    return () => {
      ro.disconnect();
      scroller?.removeEventListener("wheel", wheel);
    };
  });
  /** The tab on screen stays in view, ✕ included; only the strip scrolls (never the page or the title bar). */
  function showActive() {
    const el = list?.querySelector<HTMLElement>(".tab.active");
    if (el && scroller) {
      const a = el.getBoundingClientRect();
      const r = scroller.getBoundingClientRect();
      if (a.left < r.left) scroller.scrollLeft -= r.left - a.left;
      else if (a.right > r.right) scroller.scrollLeft += a.right - r.right;
    }
    measure();
  }
  $effect(() => {
    void activeKey;
    void order.length;
    tick().then(() => requestAnimationFrame(showActive));
  });

  /** The open menu: a file tab's actions, a console tab's actions, or the list of every tab. */
  type Menu =
    | { kind: "file"; path: string; x: number; y: number; from: HTMLElement | null }
    | { kind: "console"; id: string; x: number; y: number; from: HTMLElement | null }
    | { kind: "all"; x: number; y: number; from: HTMLElement | null };
  let menu = $state<Menu | null>(null);
  let query = $state("");
  let menuEl = $state<HTMLDivElement>();

  function openMenu(m: Menu) {
    query = "";
    menu = m;
    tick().then(() => (menuEl?.querySelector<HTMLElement>("input, [role='menuitem']:not([aria-disabled='true'])"))?.focus());
  }

  function closeMenu(refocus = true) {
    const from = menu?.from;
    menu = null;
    if (refocus) from?.focus();
  }

  /** Runs a menu action on the file the menu was opened for, after closing it (its markup reads `menu`). */
  function act(refocus: boolean, fn: (path: string) => void) {
    const path = menu?.kind === "file" ? menu.path : null;
    closeMenu(refocus);
    if (path !== null) fn(path);
  }

  function fileMenu(path: string, el: HTMLElement, at?: MouseEvent) {
    const r = el.getBoundingClientRect();
    openMenu({ kind: "file", path, x: at ? at.clientX : r.left, y: at ? at.clientY : r.bottom, from: el });
  }

  /** A console tab's menu (right click, Shift+F10, the menu key): Rename, the two moves and Close console. */
  function consoleMenu(id: string, el: HTMLElement, at?: MouseEvent) {
    const r = el.getBoundingClientRect();
    openMenu({ kind: "console", id, x: at ? at.clientX : r.left, y: at ? at.clientY : r.bottom, from: el });
  }

  function allMenu(el: HTMLElement) {
    const r = el.getBoundingClientRect();
    openMenu({ kind: "all", x: r.right, y: r.bottom, from: el });
  }

  // Outside the menu a press closes it.
  $effect(() => {
    if (!menu) return;
    const down = (e: PointerEvent) => {
      const t = e.target as Element;
      // The ⌄ button toggles the list itself.
      if (!menuEl?.contains(t) && !t.closest?.(".ovf")) closeMenu(false);
    };
    addEventListener("pointerdown", down, true);
    return () => removeEventListener("pointerdown", down, true);
  });

  function menuKeys(e: KeyboardEvent) {
    const items = [...(menuEl?.querySelectorAll<HTMLElement>("[role='menuitem']:not([aria-disabled='true'])") ?? [])];
    const i = items.indexOf(document.activeElement as HTMLElement);
    if (e.key === "Escape") closeMenu();
    else if ((e.target as HTMLElement).tagName === "INPUT" && e.key !== "Tab") return;
    else if (e.key === "Tab") closeMenu(false);
    else if (e.key === "ArrowDown" || e.key === "ArrowUp") items[(i + (e.key === "ArrowDown" ? 1 : -1) + items.length) % items.length]?.focus();
    else if (e.key === "Home" || e.key === "End") items[e.key === "Home" ? 0 : items.length - 1]?.focus();
    else return;
    e.preventDefault();
  }

  /** ↓ in the list's filter goes to its first row. */
  function intoList(e: KeyboardEvent) {
    if (e.key !== "ArrowDown") return;
    e.preventDefault();
    menuEl?.querySelector<HTMLElement>("[role='menuitem']")?.focus();
  }

  function pick(t: StripTab) {
    // Picking a console or a file tab shows it: the centre's review tab gives way to it.
    onclosereview?.();
    if ("file" in t) onfile(openCenterFile(strip, t.file, true));
    else onpick(t.console);
  }

  // --- Console order (S5): drag with pointer events, or Ctrl/Cmd+Shift+Left/Right on a focused console tab. The file
  // tabs keep their own place after the consoles (stripOrder), so only the console ids travel to the daemon.

  /** Where a drag would drop: the console held and the slot (0 = before the first, consoles.length = after the last). */
  let drag = $state<{ id: string; slot: number } | null>(null);
  /** A press that may become a drag; the tab only lifts after a few px, so a plain click still selects it. */
  let press: { id: string; x: number; y: number; pointerId: number; el: HTMLElement } | null = null;
  /** Whether the press that just ended was a drag: its click must not also pick the console. */
  let moved = false;
  const DRAG_MIN = 4;

  function grab(e: PointerEvent, id: string) {
    moved = false;
    if (phone || renameId !== null || e.button !== 0) return;
    // No pointer capture yet: capturing at the press makes the browser send the click (and the double-click) to this
    // wrapper instead of the tab's button, so a plain click would no longer pick the console or start a rename.
    press = { id, x: e.clientX, y: e.clientY, pointerId: e.pointerId, el: e.currentTarget as HTMLElement };
  }

  /** The middles of the console tabs, in strip order: where a drag crosses a tab. */
  function consoleCenters(): number[] {
    return [...(list?.querySelectorAll<HTMLElement>("[data-console]") ?? [])].map((el) => {
      const r = el.getBoundingClientRect();
      return r.left + r.width / 2;
    });
  }

  function dragging(e: PointerEvent) {
    if (!press || e.pointerId !== press.pointerId) return;
    // Released outside the tab before any drag (nothing captured the pointer then): hovering back is not a drag.
    if (!drag && (e.buttons & 1) === 0) {
      press = null;
      return;
    }
    if (!drag && Math.abs(e.clientX - press.x) < DRAG_MIN && Math.abs(e.clientY - press.y) < DRAG_MIN) return;
    e.preventDefault();
    // Only a real drag holds the pointer, so it keeps following the tab outside the strip.
    if (!drag) press.el.setPointerCapture?.(e.pointerId);
    drag = { id: press.id, slot: dropIndex(consoleCenters(), e.clientX) };
  }

  /** Let go: a drag sends the new order at once (the shell applies it and rolls back if the daemon refuses). */
  function release(e: PointerEvent) {
    const p = press;
    const d = drag;
    press = null;
    drag = null;
    if (!p || e.pointerId !== p.pointerId) return;
    if (p.el.hasPointerCapture?.(p.pointerId)) p.el.releasePointerCapture(p.pointerId);
    if (!d) return;
    moved = true;
    const ids = space.consoles.map((c) => c.id);
    const next = dropConsole(ids, d.id, d.slot);
    if (next !== ids) onorder(next);
  }

  /** One place left or right (the strip's keys and the console menu). */
  function move(id: string, delta: number) {
    const ids = space.consoles.map((c) => c.id);
    const next = moveBy(ids, id, delta);
    if (next === ids) return;
    onorder(next);
    // The tab moved in the DOM and lost the focus: keep it on the moved tab so the keys can move it again.
    focusTab(`c:${id}`);
  }

  // --- Console names (S5): the label becomes an input; Enter or leaving it saves, Escape cancels, empty clears.

  let renameId = $state<string | null>(null);
  let renameText = $state("");
  let renameEl = $state<HTMLInputElement>();

  function startRename(c: Console) {
    renameText = c.name ?? "";
    renameId = c.id;
    tick().then(() => {
      renameEl?.focus();
      renameEl?.select();
    });
  }

  function stopRename() {
    renameId = null;
    renameText = "";
  }

  /** Enter or a blur: the name the daemon would keep, or stay in the field with what it would refuse. */
  function commitRename() {
    const id = renameId;
    if (!id) return;
    const check = checkName(renameText);
    if (!check.ok) return onerror(check.error);
    const c = space.consoles.find((k) => k.id === id);
    stopRename();
    if (!c || (c.name?.trim() || null) === check.name) return;
    onrename(id, check.name);
  }

  function renameKeys(e: KeyboardEvent) {
    if (e.key === "Enter") {
      e.preventDefault();
      commitRename();
    } else if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      stopRename();
    }
  }

  function focusTab(key: string) {
    focusKey = key;
    tick().then(() => list?.querySelector<HTMLElement>(`[data-key="${CSS.escape(key)}"]`)?.focus());
  }

  /** Closes one file tab; the focus goes to the tab now in its place. */
  function closeFile(path: string, refocus = false) {
    const i = order.findIndex((t) => "file" in t && t.file === path);
    const next = order[i + 1] ?? order[i - 1];
    onclose({ file: path });
    if (refocus && next) focusTab(keyOf(next));
  }

  /**
   * Closing ONE file tab (its ✕, a middle click, Delete/Ctrl+W, the menu's Close): a tab with unsaved text is asked
   * about ONCE, here, before anything closes, so Cancel leaves it open, on screen, with its dot (phase 18 A1). On
   * Discard its draft goes after the editor unmounted, which writes it back while leaving.
   */
  async function closeOne(path: string, refocus = false) {
    const { dirty: unsaved, question } = closeQuestion([path], dirtySet, unsavedMessage);
    if (question && !(await ask(question))) return;
    closeFile(path, refocus);
    if (unsaved.length) {
      await tick();
      for (const p of unsaved) {
        clearDraft(sessionStorage, space.id, p);
        ondirty(p, false);
      }
    }
  }

  /** Close others / to the right: one question for the unsaved ones; their drafts go once the answer is Discard. */
  async function closeSome(scope: "others" | "right", target: string) {
    const r = closeFiles(strip, scope, target, dirtySet);
    if (!r.closing.length) return;
    const { question } = closeQuestion(r.closing, dirtySet, unsavedMessage);
    if (question && !(await ask(question))) return;
    if (r.dirty.length && strip.file !== null && r.closing.includes(strip.file)) {
      // Unmount the open editor first, so it neither asks again nor keeps the draft it writes while leaving.
      onfile({ ...strip, file: null });
      await tick();
    }
    for (const p of r.dirty) {
      clearDraft(sessionStorage, space.id, p);
      ondirty(p, false);
    }
    onfile(r.files);
  }

  function copy(text: string) {
    navigator.clipboard?.writeText(text).catch(() => {});
  }

  function reveal(path: string) {
    onreveal();
    askReveal(path, false);
  }

  function stripKeys(e: KeyboardEvent) {
    const el = (e.target as HTMLElement).closest<HTMLElement>("[role='tab']");
    if (!el) return;
    const key = el.dataset.key!;
    const i = order.findIndex((t) => keyOf(t) === key);
    const file = key.startsWith("f:") ? key.slice(2) : null;
    const consoleId = key.startsWith("c:") ? key.slice(2) : null;
    // Ctrl/Cmd+Shift+Left/Right moves the console under the focus (S5); it comes before the arrows, which rove.
    const moving = consoleId !== null && (e.ctrlKey || e.metaKey) && e.shiftKey && (e.key === "ArrowLeft" || e.key === "ArrowRight");
    if (moving) move(consoleId, e.key === "ArrowLeft" ? -1 : 1);
    else {
      const to = rovingIndex(i, e.key, order.length);
      if (to !== null) focusTab(keyOf(order[to]));
      else if (file && (e.key === "Delete" || (e.ctrlKey && e.key.toLowerCase() === "w"))) void closeOne(file, true);
      else if (file && (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10"))) fileMenu(file, el);
      else if (consoleId && (e.key === "ContextMenu" || (e.shiftKey && e.key === "F10"))) consoleMenu(consoleId, el);
      else return;
    }
    e.preventDefault();
  }

  /**
   * A phone's long press on "+" (a press without a scroll, 500 ms): the full list of consoles and agents, the same one
   * a right click opens on the PC. Touch only — a mouse keeps its left click and right click — and the click that
   * follows the press never opens a second question. Nothing here focuses a field, so no keyboard pops up.
   */
  const LONG_PRESS_MS = 500;
  let hold: { timer: ReturnType<typeof setTimeout> } | null = null;
  let held = false;

  function startPress(e: PointerEvent) {
    if (!phone || e.pointerType === "mouse") return;
    endPress();
    held = false;
    const el = e.currentTarget as HTMLElement;
    hold = {
      timer: setTimeout(() => {
        hold = null;
        held = true;
        onnewlong?.(el);
      }, LONG_PRESS_MS),
    };
  }

  function endPress() {
    if (hold) clearTimeout(hold.timer);
    hold = null;
  }
</script>

<div class="strip" class:phone>
  <div class="scroll" class:fade={cut && !atEnd} bind:this={scroller} onscroll={measure}>
    <!-- Arrows move between tabs (roving tabindex), Enter shows one; on a file tab Delete or Ctrl+W closes it and
         Shift+F10 or the menu key opens its menu. -->
    <div
      class="tabs"
      role="tablist"
      aria-label="Consolas y archivos"
      tabindex="-1"
      bind:this={list}
      onkeydown={stripKeys}
      onfocusout={(e) => !list?.contains(e.relatedTarget as Node) && (focusKey = null)}
    >
      {#each space.consoles as c, i (c.id)}
        {@const t = { console: c.id }}
        {@const on = keyOf(t) === activeKey}
        <!-- Dragging: the tab lifts after a few px (a plain click still picks it), a 2 px accent marks the slot it
             would drop in, and letting go sends the order. Double-click or the menu renames it in place. -->
        <div
          class="tab"
          class:active={on}
          class:exited={c.exited}
          class:wsl={c.wsl}
          class:held={drag?.id === c.id}
          class:drop={!!drag && drag.slot === i}
          class:dropend={!!drag && drag.slot === space.consoles.length && i === space.consoles.length - 1}
          role="presentation"
          data-console={c.id}
          onpointerdown={(e) => grab(e, c.id)}
          onpointermove={dragging}
          onpointerup={release}
          onpointercancel={release}
        >
          {#if renameId === c.id && !phone}
            <div class="edit">
              {#if c.agent}<AgentIcon kind={c.agent.kind} label={c.agent.label} state={c.agent.state} flat />{:else}<Icon name="i-terminal" size={18} />{/if}
              <input
                class="rt"
                bind:this={renameEl}
                bind:value={renameText}
                maxlength={NAME_MAX}
                aria-label="Nombre de la consola"
                placeholder={c.title}
                onkeydown={renameKeys}
                onblur={commitRename}
                onpointerdown={(e) => e.stopPropagation()}
              />
            </div>
          {:else}
            <button
              role="tab"
              id={tabId(t)}
              data-key={keyOf(t)}
              aria-selected={on}
              aria-controls="center-panel"
              aria-haspopup={phone ? undefined : "menu"}
              tabindex={keyOf(t) === stop ? 0 : -1}
              onclick={() => !moved && onpick(c.id)}
              onfocus={() => (focusKey = keyOf(t))}
              ondblclick={() => !phone && startRename(c)}
              oncontextmenu={(e) => {
                if (phone) return;
                e.preventDefault();
                consoleMenu(c.id, e.currentTarget as HTMLElement, e);
              }}
              title={c.agent ? tip(c.agent, now, c.id) : consoleLabel(c)}
              aria-label={phone ? consoleChip(c, (st) => agentLook(st).label).name : undefined}
            >
              {#if phone}
                {@const chip = consoleChip(c, (st) => agentLook(st).label)}
                {#if chip.kind}<AgentIcon kind={chip.kind} label={c.agent?.label ?? ""} size={16} flat />{:else}<Icon name="i-terminal" size={16} />{/if}<span class="t">{chip.label}</span>{#if chip.dot}<span class="dot {chip.dot}"></span>{/if}
              {:else}
                {#if c.agent}<AgentIcon kind={c.agent.kind} label={c.agent.label} state={c.agent.state} flat />{:else}<Icon name="i-terminal" size={15} />{/if}
                <!-- The console's own label, not the agent's, and nothing after it: the mockup's tab is one line. -->
                <span class="t">{consoleLabel(c)}</span>
              {/if}
            </button>
            {#if !phone}<button class="x" tabindex={keyOf(t) === stop ? 0 : -1} title="Cerrar consola" aria-label="Cerrar {consoleLabel(c)}" onclick={() => onkill(c.id)}><Icon name="i-close" size={16} /></button>{/if}
          {/if}
        </div>
      {/each}
      {#each strip.files as path, i (path)}        {@const t = { file: path }}
        {@const on = keyOf(t) === activeKey}
        {@const preview = strip.preview === path}
        {@const unsaved = dirtySet.has(path)}
        {@const name = baseName(path)}
        <div class="tab file" class:active={on} class:preview class:unsaved class:first={i === 0} role="presentation">
          <button
            role="tab"
            id={tabId(t)}
            data-key={keyOf(t)}
            aria-selected={on}
            aria-controls="center-panel"
            aria-haspopup="menu"
            tabindex={keyOf(t) === stop ? 0 : -1}
            title={fileTabTitle(path, preview, unsaved)}
            onclick={() => pick(t)}
            ondblclick={() => onfile(pinCenterFile(strip, path))}
            onfocus={() => (focusKey = keyOf(t))}
            onmousedown={(e) => e.button === 1 && e.preventDefault()}
            onauxclick={(e) => e.button === 1 && void closeOne(path)}
            oncontextmenu={(e) => {
              e.preventDefault();
              fileMenu(path, e.currentTarget, e);
            }}
          >
            <Icon name={fileIcon(path)} size={16} /><span class="t">{name}</span>
          </button>
          <button class="x" tabindex={keyOf(t) === stop ? 0 : -1} title={unsaved ? "Cambios sin guardar · Cerrar" : "Cerrar"} aria-label="Cerrar {name}{unsaved ? ' (cambios sin guardar)' : ''}" onclick={() => void closeOne(path)}>
            <span class="dd" aria-hidden="true"></span><Icon name="i-close" size={16} />
          </button>
        </div>
      {/each}
      {#if review}
        {@const rt = reviewTab(review, reviewCount)}
        <!-- The changed files or the pull request, in the centre in place of the console (sidebar-redesign S3): one at a
             time, after the file tabs; its × or Esc returns to the console. -->
        <div class="tab review" class:active={activeKey === "r:review"} role="presentation">
          <button role="tab" id="tab-review" data-key="r:review" aria-selected={activeKey === "r:review"} aria-controls="center-panel" tabindex={-1} title={rt.title}>
            <Icon name={rt.icon} size={16} /><span class="t">{rt.label}</span>
          </button>
          <button class="x" tabindex={-1} title={rt.closeLabel} aria-label={rt.closeLabel} onclick={() => onclosereview?.()}><Icon name="i-close" size={16} /></button>
        </div>
      {/if}
    </div>
  </div>
  {#if cut && !phone}
    <button class="icon-btn ovf" class:on={menu?.kind === "all"} aria-haspopup="menu" aria-expanded={menu?.kind === "all"} aria-label="Todas las {order.length} pestañas" title="Todas las pestañas ({order.length})" onclick={(e) => (menu?.kind === "all" ? closeMenu() : allMenu(e.currentTarget))}>
      <Icon name="i-chev" size={16} /><span class="n" aria-hidden="true">{order.length}</span>
    </button>
  {/if}
  <button
    class="icon-btn add"
    title={phone ? "Nueva consola o agente · mantener pulsado para elegir" : "Nueva consola o agente"}
    aria-label="Nueva consola o agente"
    aria-haspopup={phone ? undefined : "menu"}
    onpointerdown={phone ? startPress : undefined}
    onpointerup={phone ? endPress : undefined}
    onpointercancel={phone ? endPress : undefined}
    onpointerleave={phone ? endPress : undefined}
    onclick={(e) => {
      const long = held;
      held = false;
      if (!long) onnew(e.currentTarget);
    }}
    oncontextmenu={(e) => {
      e.preventDefault();
      if (phone) return;
      onnewmenu?.(e.currentTarget);
    }}
    onkeydown={(e) => {
      if (phone) return;
      if (e.key !== "ContextMenu" && !(e.shiftKey && e.key === "F10")) return;
      e.preventDefault();
      onnewmenu?.(e.currentTarget);
    }}><Icon name="i-add" /></button>
  {#if !phone && ongoto}
    <button class="goto" aria-haspopup="dialog" aria-expanded={goto} aria-keyshortcuts={mac ? "Meta+P" : "Control+P"} aria-label="Ir a un archivo en {space.name}" title="Ir a un archivo en {space.name} ({mac ? '⌘P' : 'Ctrl+P'}; Ctrl+Shift+P en una consola) · {space.cwd}" onclick={ongoto}>
      <Icon name="i-search" size={16} /><span class="grow"><b>{space.name}</b> · Ir a un archivo…</span><kbd>{mac ? "⌘P" : "Ctrl P"}</kbd>
    </button>
  {/if}
</div>

{#if menu?.kind === "file"}
  {@const path = menu.path}
  {@const right = closeFiles(strip, "right", path, dirtySet)}
  {@const others = closeFiles(strip, "others", path, dirtySet)}
  {@const preview = strip.preview === path}
  <div class="menu" role="menu" aria-label={baseName(path)} tabindex="-1" bind:this={menuEl} onkeydown={menuKeys} style:left="{Math.max(4, Math.min(menu.x, innerWidth - 276))}px" style:top="{menu.y}px">
    <button role="menuitem" tabindex="-1" onclick={() => act(true, (p) => void closeOne(p, true))}>Cerrar<kbd>Del</kbd></button>
    <button role="menuitem" tabindex="-1" aria-disabled={!others.closing.length} onclick={() => others.closing.length && act(true, (p) => closeSome("others", p))}>
      Cerrar las demás{#if others.dirty.length}<span class="r">pregunta por {others.dirty.length} sin guardar</span>{/if}
    </button>
    <button role="menuitem" tabindex="-1" aria-disabled={!right.closing.length} onclick={() => right.closing.length && act(true, (p) => closeSome("right", p))}>
      Cerrar las de la derecha<span class="r">{right.closing.length} pestaña{right.closing.length === 1 ? "" : "s"}</span>
    </button>
    <div role="separator"></div>
    <button role="menuitem" tabindex="-1" title={absolutePath(space.cwd, path)} onclick={() => act(true, (p) => copy(absolutePath(space.cwd, p)))}>Copiar ruta<span class="r path">{space.cwd}</span></button>
    <button role="menuitem" tabindex="-1" onclick={() => act(true, copy)}>Copiar ruta relativa</button>
    <button role="menuitem" tabindex="-1" onclick={() => act(false, reveal)}><Icon name="i-files" size={16} />Mostrar en Archivos</button>
    <div role="separator"></div>
    <button role="menuitem" tabindex="-1" aria-disabled={!preview} onclick={() => preview && act(true, (p) => onfile(pinCenterFile(strip, p)))}>
      Mantener abierta{#if !preview}<span class="r">ya fijada</span>{/if}
    </button>
  </div>
{:else if menu?.kind === "console"}
  {@const cid = menu.id}
  {@const c = space.consoles.find((k) => k.id === cid)}
  {@const bounds = moveBounds(space.consoles.map((k) => k.id), cid)}
  <div class="menu" role="menu" aria-label="Acciones de la consola" tabindex="-1" bind:this={menuEl} onkeydown={menuKeys} style:left="{Math.max(4, Math.min(menu.x, innerWidth - 276))}px" style:top="{menu.y}px">
    <button role="menuitem" tabindex="-1" onclick={() => { const k = c; closeMenu(false); if (k) startRename(k); }}>Renombrar<span class="r">doble clic</span></button>
    <!-- `cid` and `bounds` read `menu`, which closeMenu clears: copy them before closing. -->
    <button role="menuitem" tabindex="-1" aria-disabled={!bounds.left} onclick={() => { const id = cid, ok = bounds.left; if (!ok) return; closeMenu(false); move(id, -1); }}>
      Mover a la izquierda<kbd>Ctrl+Shift+←</kbd>
    </button>
    <button role="menuitem" tabindex="-1" aria-disabled={!bounds.right} onclick={() => { const id = cid, ok = bounds.right; if (!ok) return; closeMenu(false); move(id, 1); }}>
      Mover a la derecha<kbd>Ctrl+Shift+→</kbd>
    </button>
    <div role="separator"></div>
    <button role="menuitem" tabindex="-1" onclick={() => { const id = cid; closeMenu(false); onkill(id); }}>Cerrar consola</button>
  </div>
{:else if menu?.kind === "all"}
  {@const rows = filterRows(listRows(space.consoles, activeConsoleId, strip, dirtySet), query)}
  <div class="menu all" role="menu" aria-label="Todas las pestañas" tabindex="-1" bind:this={menuEl} onkeydown={menuKeys} style:right="{Math.max(4, innerWidth - menu.x)}px" style:top="{menu.y}px">
    <label class="find">
      <span class="sr">Filtrar pestañas</span>
      <input placeholder="Filtrar {order.length} pestañas" bind:value={query} onkeydown={intoList} />
    </label>
    {#each rows as row, i (keyOf(row.tab))}
      {@const c = "console" in row.tab ? space.consoles.find((k) => "console" in row.tab && k.id === row.tab.console) : null}
      {#if i > 0 && !c && rows[i - 1] && "console" in rows[i - 1].tab}<div role="separator"></div>{/if}
      <button role="menuitem" tabindex="-1" class:on={row.active} aria-current={row.active ? "true" : undefined} onclick={() => { const t = row.tab; closeMenu(false); pick(t); }}>
        {#if c?.agent}<AgentIcon kind={c.agent.kind} label={c.agent.label} state={c.agent.state} size={16} flat />
        {:else if c}<Icon name="i-terminal" size={16} />
        {:else if "file" in row.tab}<Icon name={fileIcon(row.tab.file)} size={16} />{/if}
        <span class="t">{row.label}</span>
        {#if row.waiting}<span class="wait"><span class="dot waiting"></span>Te necesita</span>{/if}
        <span class="r">{#if row.dirty}<span class="ddot" role="img" aria-label="cambios sin guardar" title="Cambios sin guardar"></span>{/if}{row.detail}</span>
      </button>
    {:else}
      <div class="none">Ninguna pestaña coincide.</div>
    {/each}
  </div>
{/if}

<style>
  /* The mockup's tab strip (artboard 01 `.tbar`): a transparent row of 30 px pills on --r-sm, 13 px text, the open one
     on --tab-on inside a 1 px --panel-line ring; its × waits for the hover or the active tab. It scrolls sideways and
     fades at the cut; ⌄ lists every tab. */
  /* As tall as the floating title bar (--title-h), so its hairline meets the panels below. */
  .strip { display: flex; align-items: stretch; height: var(--title-h); min-width: 0; background: transparent; flex: none; }
  .scroll { position: relative; flex: 0 1 auto; min-width: 0; overflow-x: auto; overflow-y: hidden; scrollbar-width: none; }
  .scroll.fade { -webkit-mask-image: linear-gradient(to left, transparent, var(--panel-bg) 36px); mask-image: linear-gradient(to left, transparent, var(--panel-bg) 36px); }
  .tabs { display: flex; align-items: center; gap: 2px; height: 100%; width: max-content; padding: 0 4px; }
  .tab { display: flex; align-items: center; position: relative; flex-shrink: 0; height: 30px; border-radius: var(--r-sm); }
  .tab > button[role="tab"] { display: flex; align-items: center; gap: 7px; height: 30px; max-width: 220px; padding: 0 4px 0 10px; background: transparent; color: var(--outline); font-size: 13px; font-weight: 400; border-radius: var(--r-sm); white-space: nowrap; }
  .tab > button[role="tab"] > :global(svg) { width: 15px; height: 15px; flex: none; }
  .tab :global(.agent-ring svg), .tab :global(.agent-flat svg) { width: 16px; height: 16px; }
  .t { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .file .t { max-width: 200px; }
  .tab.preview .t { font-style: italic; }
  .tab:hover { background: var(--hover); }
  .tab:hover > button[role="tab"] { color: var(--on-surface-variant); }
  .tab.active { background: var(--tab-on); box-shadow: inset 0 0 0 1px var(--panel-line); }
  .tab.active > button[role="tab"] { color: var(--on-surface); }
  .tab.exited > button[role="tab"] { text-decoration: line-through; }
  .tab.first { margin-left: 6px; }
  /* A console being dragged drops its opacity; a 2 px accent marks the slot it would land in (before that tab, or
     after the last one). */
  .tab.held { opacity: 0.45; }
  .tab.drop::before, .tab.dropend::before { content: ""; position: absolute; top: 2px; bottom: 2px; left: -1px; width: 2px; z-index: 1; background: var(--primary); pointer-events: none; }
  .tab.dropend::before { left: auto; right: -1px; }
  /* Rename in place: the agent's icon stays beside the field, which is the tab's own label. */
  .edit { display: flex; align-items: center; gap: 6px; height: 100%; padding: 0 8px 0 10px; }
  .edit > :global(svg) { width: 14px; height: 14px; flex: none; }
  .edit :global(.agent-ring svg), .edit :global(.agent-flat svg) { width: 18px; height: 18px; }
  .rt { width: 120px; height: 20px; padding: 0 4px; font-size: 14px; }
  .tab .x { width: 18px; height: 18px; padding: 0; margin-right: 4px; display: grid; place-items: center; border-radius: var(--r-xs); background: transparent; color: var(--outline); opacity: 0; }
  .tab .x :global(svg) { width: 13px; height: 13px; }
  .tab.active .x, .tab:hover .x, .tab .x:focus-visible { opacity: 1; }
  .tab .x:hover { color: var(--on-surface); }
  /* Unsaved: the ✕ is a dot until the tab is hovered or focused. */
  .dd { display: none; width: 8px; height: 8px; border-radius: 50%; background: var(--on-surface-variant); }
  .tab.active .dd { background: var(--on-surface); }
  .unsaved .dd { display: block; }
  .unsaved .x :global(svg) { display: none; }
  .unsaved:hover .dd, .unsaved:focus-within .dd { display: none; }
  .unsaved:hover .x :global(svg), .unsaved:focus-within .x :global(svg) { display: block; }
  .strip > .icon-btn { width: 24px; height: 24px; align-self: center; margin: 0 4px; border-radius: var(--r-sm); flex: none; }
  .strip > .icon-btn :global(svg) { width: 15px; height: 15px; }
  .ovf { position: relative; }
  .ovf.on { background: var(--pressed); }
  .ovf :global(svg) { transform: rotate(90deg); }
  .ovf .n { position: absolute; top: 3px; right: 1px; font: 600 9.5px/12px var(--mono); color: var(--on-surface-variant); }
  /* Go to file (artboard 06): a 22 px search box at the right end; a 28 px icon when the strip is narrow. */
  .strip { container-type: inline-size; }
  /* Wide enough for the project, "Ir a un archivo…" and the shortcut at 1920 and 1440 (S10); a narrow desktop window
     (761-999 px, hydro-floating S8) folds it into its icon. */
  .goto { display: flex; align-items: center; gap: 8px; flex: none; align-self: center; width: 260px; height: 28px; padding: 0 10px; margin: 0 6px 0 auto; border: 1px solid var(--panel-line); border-radius: var(--r-sm); background: var(--search-bg); color: var(--outline); font-size: 12.5px; font-weight: 400; white-space: nowrap; }
  .goto :global(svg) { width: 14px; height: 14px; flex: none; }
  .goto .grow { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; text-align: left; }
  .goto b { font-weight: 600; color: var(--on-surface); }
  .goto kbd { flex: none; padding: 0 4px; border: 1px solid var(--panel-line); border-radius: var(--r-xs); font: 11px/16px var(--mono); color: var(--outline); }
  .goto[aria-expanded="true"] { border-color: var(--primary); }
  @container (max-width: 760px) {
    .goto { width: 28px; padding: 0; justify-content: center; }
    .goto .grow, .goto kbd { display: none; }
  }
  /* Desktop app: the strip is the title bar's middle; its empty space drags the window. */
  :global(.titlebar) .strip { flex: 1; height: 100%; background: transparent; }
  :global(.titlebar) .tabs { padding-left: 0; }

  /* Menus (08 states 15 and 17): 24 px rows on --surface-high, the hint at the right in mono. */
  /* The menu recipe (design/hydro-sidebar 03): --surface-high, --r-sm, --shadow-pop, 32 px items, shortcut right. */
  .menu { position: fixed; z-index: 45; min-width: 240px; max-width: min(360px, calc(100vw - 8px)); max-height: min(420px, calc(100dvh - 48px)); overflow: auto; padding: 4px; background: var(--surface-high); border: var(--hair); border-radius: var(--r-sm); box-shadow: var(--shadow-pop); }
  .menu.all { width: 300px; }
  .menu [role="menuitem"] { display: flex; align-items: center; gap: 10px; width: 100%; height: 32px; padding: 0 10px; background: transparent; border-radius: var(--r-xs); text-align: left; font: var(--t-body); font-weight: 400; color: var(--on-surface); white-space: nowrap; }
  .menu [role="menuitem"] > :global(svg) { width: 16px; height: 16px; flex: none; }
  .menu [role="menuitem"]:hover, .menu [role="menuitem"]:focus-visible, .menu [role="menuitem"].on { background: var(--row-on); box-shadow: none; }
  .menu [role="menuitem"][aria-disabled="true"] { color: var(--outline); }
  .menu [role="menuitem"][aria-disabled="true"]:hover { background: transparent; }
  .menu kbd, .menu .r { margin-left: auto; font: var(--t-meta); color: var(--outline); }
  .menu .r { display: flex; align-items: center; gap: 4px; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .menu .r.path { max-width: 120px; display: block; }
  .menu [role="menuitem"]:hover :is(.r, kbd), .menu [role="menuitem"]:focus-visible :is(.r, kbd), .menu [role="menuitem"].on .r { color: var(--on-surface-variant); }
  .menu [role="separator"] { height: 1px; margin: 4px 2px; background: var(--outline-variant); }
  .menu .wait { display: flex; align-items: center; gap: 4px; font: var(--t-meta); color: var(--waiting); flex: none; }
  .ddot { width: 7px; height: 7px; border-radius: 50%; background: var(--on-surface-variant); flex: none; }
  .find { display: block; padding: 0 0 4px; }
  .find input { width: 100%; height: 24px; font-size: 12px; }
  .none { padding: 4px 10px; font: var(--t-meta); color: var(--outline); }
  .sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }

  /* Phones: console chips, 30 px in a 44 px row; each tab's hit area is the whole row. */
  .phone { height: 44px; align-items: center; padding-right: 4px; border-bottom: var(--hair); }
  .phone .scroll, .phone .tabs { height: 100%; }
  .phone .tabs { align-items: center; padding: 0 4px; }
  .phone .tab { height: 30px; margin: 0 4px; border: var(--hair); border-radius: var(--r-sm); }
  .phone .tab.active { background: var(--surface-highest); border-color: var(--outline); }
  .phone .tab.active::after { display: none; }
  .phone .tab > button[role="tab"] { position: relative; gap: 6px; padding: 0 10px; font-size: 12.5px; }
  .phone .tab > button[role="tab"] > :global(svg), .phone .tab :global(.agent-ring svg), .phone .tab :global(.agent-flat svg) { width: 16px; height: 16px; }
  .phone .t { max-width: 160px; }
  .phone .tab > button[role="tab"]::before { content: ""; position: absolute; inset: -7px 0; }
  .phone > .icon-btn { width: 40px; height: 40px; align-self: center; border-radius: var(--r-full); }
  /* A long press on the phone's "+" must not scroll or select the strip: touch-action keeps it a press (phase 13 L13). */
  .phone > .icon-btn.add { touch-action: none; -webkit-touch-callout: none; user-select: none; }
</style>
