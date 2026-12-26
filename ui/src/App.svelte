<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { api, clearToken, credentials, errorMessage, eventsSocketUrl, forgetOrigin, initToken, remote, saveToken, Unauthorized, useOrigin, type AgentInfo, type Console, type CreateConsole, type GitStatus, type Space } from "./lib/api";
  import type { UpdateStatus } from "./lib/updates";
  import type { RestoreTries } from "./lib/restoreConsoles";
  import { activityLine, applyAgent, connectEvents, consoleFromHash, desktopChrome, desktopClient, mobileClient, pollEvery, pushToast, refreshesSpaces, showsToast, type AgentEvent, type DaemonEvent, type Toast } from "./lib/events";
  import { bounds, clampWidth, DEFAULTS, desktopClass, dragWidth, keyResize, LEFT_RAIL, loadCollapsed, loadLeftCollapsed, loadPanelTab, loadWidths, RAIL, saveCollapsed, saveLeftCollapsed, saveWidth, tabClick, titleBarLeft, type Side, type View } from "./lib/panels";
  import { closeCenterFiles, closeCenterTab, focusOnPick, loadCenter, moveDirty, NO_FILES, openCenterFile, pickCenterConsole, pinCenterFile, pruneCenter, pruneDismissed, recallConsole, rememberConsole, saveCenter, waitingBanner, type Banner, type CenterFiles, type CenterState, type ConsoleMemory } from "./lib/tabs";
  // The console strip's names and order (consoleTabs.ts) arrive with the strip itself: the first load only holds the two
  // calls below, and a drag or the phone's move menu is the first thing that needs the rules.
  const loadConsoleTabs = () => import("./lib/consoleTabs");
  import { escapeReview, openReview, type CenterReview } from "./lib/centerTabs";
  import { viewedMessages } from "./lib/viewed";
  import { back, backTo, depth, home, loadNav, machineProjects, project, reconcile, saveNav, withTab, type Nav, type ProjectTab, type Section } from "./lib/mobile";
  import {
    CURRENT,
    currentMachine,
    homeSubtitle,
    keyForMachine,
    landedSpace,
    loadPaired,
    machineAgents,
    machineList,
    machineState,
    pairedMachine,
    savePaired,
    type AgentRef,
    type MachineInfo,
    type MachineState,
    type PairedEntry,
  } from "./lib/machines";
  import Sprite from "./lib/Sprite.svelte";
  import Icon from "./lib/Icon.svelte";
  import { agentLook } from "./lib/agentState";
  // Review modes load on first use, so opening a console only downloads the terminal.
  const loadFiles = () => import("./lib/Files.svelte");
  const loadChanges = () => import("./lib/Changes.svelte");
  const loadPulls = () => import("./lib/Pulls.svelte");
  const loadHistory = () => import("./lib/History.svelte");
  const views: [View, string, string][] = [
    ["files", "Archivos", "i-files"],
    ["changes", "Cambios", "i-diff"],
    ["history", "Historial", "i-history"],
    ["prs", "PRs", "i-pr"],
  ];
  const loaders = { files: loadFiles, changes: loadChanges, history: loadHistory, prs: loadPulls };
  const loadProcesses = () => import("./lib/Processes.svelte");
  const loadMachineMenu = () => import("./lib/MachineMenu.svelte");
  const loadNewSpace = () => import("./lib/NewSpace.svelte");
  const loadLink = () => import("./lib/LinkMachine.svelte");
  const loadSettings = () => import("./lib/Settings.svelte");
  const loadAlerts = () => import("./lib/Alerts.svelte");
  const loadAgents = () => import("./lib/AgentsList.svelte");
  // The phone's first screen with no session: the owner token in a browser tab, or a pairing code in the app installed on
  // iOS, which keeps its own storage (browser-phone L15 bug 4). Its own chunk, so a normal load never holds it.
  const loadFirstScreen = () => import("./lib/PhonePair.svelte");
  // A pairing link's screen is its own chunk: a normal first load never pairs a browser.
  const loadPairLink = () => import("./lib/PairLink.svelte");
  type Dialog = typeof import("./lib/dialog");
  const loadDialog = () => import("./lib/dialog");
  /** In-app decisions instead of `confirm()`; the dialog and its questions load on first use. */
  const ask = async (pick: (d: Dialog) => Parameters<Dialog["ask"]>[0]) => {
    const d = await loadDialog();
    return d.ask(pick(d));
  };
  const loadToasts = () => import("./lib/Toasts.svelte");
  const loadFileTab = () => import("./lib/FileTab.svelte");
  const loadTitleBar = () => import("./lib/TitleBar.svelte");
  // The left panel and the overlays' sheet load on demand: the first load keeps only the shell around them.
  const loadSidebar = () => import("./lib/Sidebar.svelte");
  const loadSheet = () => import("./lib/Sheet.svelte");
  const loadStatus = () => import("./lib/ConsoleStatus.svelte");
  const loadTabs = () => import("./lib/TabStrip.svelte");
  const loadCrumbs = () => import("./lib/Breadcrumbs.svelte");
  const loadMachines = () => import("./lib/PhoneMachines.svelte");
  const loadProjects = () => import("./lib/PhoneProjects.svelte");
  const loadProject = () => import("./lib/PhoneProject.svelte");
  const loadReview = () => import("./lib/ReviewPanel.svelte");
  const loadBanner = () => import("./lib/WaitingBanner.svelte");
  const loadQuick = () => import("./lib/QuickOpen.svelte");
  // The centre's one review tab (sidebar-redesign S3, S11) — the changed files, a pull request or a commit — is its own
  // lazy chunk, chosen by the view; the right panel's Cambios, PRs and Historial open them on a wide desktop.
  const loadCenterReview = (r: CenterReview) =>
    r.view === "changes" ? import("./lib/CenterChanges.svelte") : r.view === "pr" ? import("./lib/CenterPr.svelte") : import("./lib/CenterCommit.svelte");
  // The update notice is its own lazy chunk, fetched only once GET /api/updates says there is something to tell.
  const loadUpdateNotice = () => import("./lib/UpdateNotice.svelte");
  import Terminal from "./lib/Terminal.svelte";

  import { linkCode, withoutCode } from "./lib/pairLink";
  let token = $state<string | null>(initToken());
  /** A pairing link (`https://<name>.ts.net/?pair=HYD-…`): a browser with no session, which pairs itself and enters.
   *  The code is stripped from the address at once, so it never stays in the URL bar or the browser's history. */
  const linkPair = linkCode(location.search);
  if (linkPair) history.replaceState(null, "", withoutCode(location.href));
  /** Inside the desktop app (`?client=desktop`, kept for the session), which shows agent notifications natively. */
  const client = desktopClient(new URL(location.href), sessionStorage);
  if (client.clean) history.replaceState(null, "", client.clean);
  /** The Android app: no machine serves it, so no sign-in and only paired machines; the phone layout always. */
  const app = mobileClient(location, window, sessionStorage);
  /** The pairing-link screen shows once, while the link pairs this browser: signing in closes it for good, so a later
   *  disconnect shows the sign-in screen instead of spending the same code again. */
  // svelte-ignore state_referenced_locally
  let linkScreen = $state(Boolean(linkPair && !token && !app));
  /** Its native side (push tokens, notifications and their taps), loaded only there. */
  let native: ReturnType<typeof import("./lib/native").start> | null = null;
  /** Whether Android lets the app notify; null until it answers. */
  let push = $state<boolean | null>(null);
  /** The Alerts screen's list once something arrived this session (it reads the saved one until then). */
  let alerts = $state<import("./lib/alerts").Alert[] | null>(null);
  /** The desktop app's frameless window: the page draws its title bar, `--bar` tall (app.css). */
  const chrome = desktopChrome(client.desktop, window);
  if (chrome) document.documentElement.classList.add("chrome");
  let spaces = $state<Space[]>([]);
  let activeSpaceId = $state<string | null>(null);
  let activeConsoleId = $state<string | null>(null);
  /** The console each space was left on this session, so switching back to it restores that one, not the last. */
  let consoleMemory = $state<ConsoleMemory>({});
  /** What this session already asked each space to restore (restoreConsoles.ts): a project is asked for its saved
   * consoles once, never while the call is out and never again after it answered (restore-consoles S3). */
  let restoreTries = $state<RestoreTries>({});
  /** The restore rules, their own chunk: fetched by the first project opened with no consoles (`restoreConsoles.ts`). */
  let restoreRules: typeof import("./lib/restoreConsoles") | null = null;
  let error = $state<string | null>(null);
  let creating = $state(false);
  let terminal = $state<ReturnType<typeof Terminal> | null>(null);
  /** Phones and narrow windows: one view at a time. */
  let mode = $state<"terminal" | View>("terminal");
  /** What the center shows instead of the console. */
  let page = $state<"console" | "processes">("console");
  /** Desktop: Settings is a large modal over whatever is on screen, on the section it was opened at. */
  let settingsOpen = $state(false);
  let settingsTab = $state<"general" | "updates" | "devices">("general");
  /** Desktop: quick open (the Go to file shortcut) over the centre. */
  let quick = $state(false);
  /** Desktop: the review tab open in each space's centre (the changed files or a pull request), if any. */
  let reviews = $state<Record<string, CenterReview>>({});
  /** What the context bar knows per space (changed files, open pull requests): the review tabs' labels and counts. */
  let contexts = $state<Record<string, { changed: number | null; pr: number | null }>>({});
  /** The desktop shortcuts: their own chunk, so the first load only holds the call below (`keydown`). */
  let shortcuts: typeof import("./lib/shortcuts") | null = null;
  $effect(() => {
    if (!phone && !shortcuts) import("./lib/shortcuts").then((m) => (shortcuts = m), () => {});
  });
  /** The left panel folded to its 52 px rail (Ctrl+Shift+B), on a wide window and on a half one; a phone has none. */
  let leftRail = $state(loadLeftCollapsed(localStorage, desktopClass(window.innerWidth) ?? "wide"));

  /** What a shortcut may do here: the live state it reads and the actions it calls (the rules live in shortcuts.ts). */
  const shortcutHost: import("./lib/shortcuts").Host = {
    ids: () => activeSpace?.consoles.map((c) => c.id) ?? [],
    active: () => activeConsoleId,
    space: () => !!activeSpace,
    console: () => onConsole,
    blocked: () => settingsOpen || creating,
    newConsole: () => void newConsole(),
    files: (c) => {
      openView("files");
      shortcuts?.filesCommand(c);
    },
    quick: () => (quick = true),
    pick: pickConsole,
    panel: () => setLeftRail(!leftRail),
  };

  /** Every desktop key press: one combination, one action, and no browser default on a bound key. */
  function shortcutKey(e: KeyboardEvent) {
    // Esc on a centre review tab returns to the console; the terminal is not the focus then, so it is this handler's.
    if (!e.defaultPrevented && e.key === "Escape" && !phone && centerReview && escapeReview(centerReview).closed) {
      e.preventDefault();
      closeReview();
      return;
    }
    if (shortcuts && !phone && shortcuts.keydown(e, localStorage, document.activeElement, shortcutHost)) e.preventDefault();
  }

  /** Consoles whose "needs a decision" banner was closed; it comes back once the agent works again. */
  let dismissed = $state(new Set<string>());
  /** Which keys (this machine's token, paired machines' keys) have their `/api/events` socket up. */
  let live = $state<Record<string, boolean>>({});
  let toasts = $state<Toast[]>([]);
  let toastId = 0;
  /** Ticks so "3m ago" stays true. */
  let now = $state(Date.now());
  /** Agent events of the session that arrived while a spaces request was out; they are newer than its answer. */
  let during: AgentEvent[] = [];
  /** A console to open once its machine's spaces list it (a toast's Open, `#console=<id>`). */
  let pending: { machine: string; id: string } | null = null;

  /** Wide windows: the drawer, the console and the review panel side by side, both side panels always open. */
  const wideQuery = matchMedia("(min-width: 1000px)");
  const narrowQuery = matchMedia("(max-width: 760px)");
  let wide = $state(wideQuery.matches);
  let narrowScreen = $state(narrowQuery.matches);
  wideQuery.addEventListener("change", (e) => (wide = e.matches));
  narrowQuery.addEventListener("change", (e) => (narrowScreen = e.matches));
  let panel = $state<View>(loadPanelTab(localStorage));
  /** Desktop: the files open as center tabs in each space, saved so a reload keeps them. */
  let center = $state<CenterState>(loadCenter(localStorage));
  /** Files whose editor holds unsaved text, keyed `<space id>\n<path>`: their tab shows a dot and stays kept. */
  let dirty = $state<Record<string, true>>({});
  /** The review panel folded to its tabs, so the console takes the space; saved like its width. */
  let collapsed = $state(loadCollapsed(localStorage));

  /** Phones: machines → projects → a project with its bottom navigation (artboards 03, 07). */
  let phone = $derived(narrowScreen || app);
  let nav = $state<Nav>(loadNav(localStorage));
  let machineInfo = $state<MachineInfo | null>(null);
  /** Whether the last spaces request reached this machine. */
  let reachable = $state(true);
  /** Machines this phone linked to, each with its own key, kept only in this browser's localStorage. */
  const saved = loadPaired(localStorage);
  for (const e of saved) useOrigin(e.key, e.url);
  let paired = $state<PairedEntry[]>(saved);
  /** What each paired machine answered last, and its spaces while it is online. */
  let probes = $state<Record<string, { state: MachineState; info: MachineInfo | null; spaces: Space[] | null }>>({});
  /** The "Link a machine" screen, with the address to link again when known. */
  let linking = $state<{ url: string } | null>(null);
  /** Whether the token is the owner's: only the owner sees the Devices page. */
  let owner = $state(false);
  let machines = $derived(machineList(app ? null : currentMachine(machineInfo, location), paired.map((e) => pairedMachine(e, probes[e.device_id]?.info ?? null))));
  /** The machine the phone's screen is in, when it is one of the listed ones. */
  let navMachine = $derived.by(() => {
    const n = nav;
    return n.screen === "home" ? null : (machines.find((m) => m.id === n.machine) ?? null);
  });
  /** The machine this page works in (hydro-floating S7): the phone's screen, or the desktop's pick, this one by default. */
  let picked = $state(CURRENT);
  let activeId = $derived(phone ? (navMachine?.id ?? CURRENT) : machines.some((m) => m.id === picked) ? picked : CURRENT);
  /** The name of the machine the page works in, for the status line and the file breadcrumbs. */
  let machineName = $derived(machines.find((m) => m.id === activeId)?.name ?? location.hostname);
  /** A linked machine is reached with its own pairing key; the serving machine with the token. */
  let remoteKey = $derived(keyForMachine(paired, activeId));
  /** What that machine reports about itself: this PC's `/api/machine`, or a linked machine's last probe. */
  let activeInfo = $derived(remoteKey ? (probes[activeId]?.info ?? null) : machineInfo);
  let session = $derived(remoteKey ?? token);
  /** This page's own machine is the one its token reaches: its spaces stay at hand while a linked machine is shown. */
  let homeSpaces = $state<Space[]>([]);
  /** The key of the last machine the phone was in: its Settings screen sits at the home level, where `session` is the
   * serving daemon's token (absent in the Android app, which no machine serves). */
  let lastKey = $state<string | null>(null);
  $effect(() => {
    if (session) lastKey = session;
  });
  /** Settings changes the preference of the machine in scope (on the app, the last one or its only paired machine). */
  let settingsToken = $derived(session ?? lastKey ?? paired[0]?.key ?? null);
  /** The start notice: a newer Hydro on this PC (its owner), or a newer phone app in the Android app (S7). */
  let notice = $state<{ version: string; notesUrl: string | null; apkUrl: string | null; phone: boolean } | null>(null);
  let noticeChecked = false;
  $effect(() => {
    const t = phone ? settingsToken : token;
    const wanted = !!t && (app ? true : owner && !phone);
    if (noticeChecked || !wanted) return;
    noticeChecked = true;
    untrack(() => checkUpdates(t!));
  });

  /** Reads GET /api/updates once, and shows the notice unless this version was dismissed (hydro.updateDismissed). */
  async function checkUpdates(t: string) {
    try {
      const u = await import("./lib/updates");
      const status = await api<UpdateStatus>(t, "GET", "/updates");
      const version = status.latest?.version;
      if (!version) return;
      const notesUrl = status.latest?.notes_url ?? null;
      const apkUrl = status.latest?.apk_url ?? null;
      if (app) {
        if (u.phoneUpdate(status, await u.appVersion(window))) notice = { version, notesUrl, apkUrl, phone: true };
      } else if (u.shouldNotify(status, u.dismissedVersion(localStorage))) {
        notice = { version, notesUrl, apkUrl, phone: false };
      }
    } catch {
      // No updates here: an older daemon's 404, or a phone that cannot reach its PC. No notice, no error.
    }
  }

  /** "Not now": the PC's notice stays hidden for this version (the phone's app notice is only this session's). */
  function dismissNotice() {
    const n = notice;
    notice = null;
    if (n && !n.phone && !app) import("./lib/updates").then((u) => u.dismissUpdate(localStorage, n.version), () => {});
  }

  /** The notice's Install: hydrod downloads, checks and starts the installer (its progress shows in Settings). */
  async function installUpdate() {
    if (!token) throw new Error("Solo el propietario del PC puede instalar una actualización");
    await api(token, "POST", "/updates/install");
  }
  let branches = $state<Record<string, string | null>>({});
  /** Each space's repository (`GitStatus.repo`, null: unknown), so the drawer lists worktrees of one repo together. */
  let repos = $state<Record<string, string | null>>({});
  /** How many files each space has changed, for the project rows' ±N; absent until `git/status` answers. */
  let changed = $state<Record<string, number>>({});
  let menu = $state<"machine" | "project" | null>(null);
  let review = $state<"changes" | "prs">("changes");
  /** The phone keyboard is up while the console's keyboard field has focus; the bottom navigation steps aside. */
  let typing = $state(false);
  const sections: [Section, string, string][] = [
    ["machines", "Equipos", "i-monitor"],
    ["agents", "Agentes", "i-bot"],
    ["alerts", "Alertas", "i-bell"],
    ["settings", "Ajustes", "i-tune"],
  ];

  $effect(() => saveNav(localStorage, nav));

  /** Moves forward or sideways; every level gained is one browser history entry, so the back gesture walks up. */
  function go(next: Nav) {
    for (let d = depth(nav) + 1; d <= depth(next); d++) history.pushState({ hydroDepth: d }, "");
    nav = next;
    menu = null;
    if (next.screen === "project" && next.space !== activeSpaceId) selectSpace(next.space);
  }

  function goBack() {
    menu = null;
    if (depth(nav) > 0 && history.state?.hydroDepth === depth(nav)) history.back();
    else nav = back(nav);
  }

  function onPopState(e: PopStateEvent) {
    menu = null;
    creating = false;
    linking = null;
    nav = backTo(nav, e.state?.hydroDepth ?? 0);
  }

  function openAgent(a: AgentRef) {
    go(project(navMachine?.id ?? CURRENT, a.space.id));
    openConsole(a.space.id, a.console.id);
  }

  // Branch names for the project rows (the drawer, the phone's projects screen), fetched when they show or the list of
  // spaces changes.
  let spaceKey = $derived(spaces.map((s) => s.id).join("\n"));
  $effect(() => {
    if (!spaceKey) return;
    // An open project on the phone shows its branch in the header: fetched on entry and on each tab switch, so a
    // checkout made in its console shows up without leaving the project.
    if (phone && nav.screen === "project") {
      const id = nav.space;
      void nav.tab;
      untrack(() => loadBranches([id]));
      return;
    }
    if (phone && nav.screen !== "projects") return;
    const ids = spaceKey.split("\n");
    untrack(() => loadBranches(ids));
  });

  async function loadBranches(ids: string[]) {
    if (!session) return;
    const t = session;
    const found = await Promise.all(
      ids.map((id) => api<GitStatus>(t, "GET", `/spaces/${id}/git/status`).then((s) => ({ branch: s.branch, changed: s.files.length, repo: s.repo ?? null }), () => null)),
    );
    branches = { ...branches, ...Object.fromEntries(ids.map((id, i) => [id, found[i]?.branch ?? null])) };
    repos = { ...repos, ...Object.fromEntries(ids.map((id, i) => [id, found[i]?.repo ?? null])) };
    changed = { ...changed, ...Object.fromEntries(ids.flatMap((id, i) => (found[i] ? [[id, found[i]!.changed]] : []))) };
  }

  /** Name, OS and address of this machine from `GET /api/machine`; until it answers the card shows the page's host. */
  function loadMachine() {
    if (token) api<MachineInfo>(token, "GET", "/machine").then((m) => (machineInfo = m), () => {});
  }

  /** Only the owner may list devices; a device key gets 403 and the Devices page stays hidden. */
  function loadOwner() {
    if (token) api(token, "GET", "/devices").then(() => (owner = true), () => (owner = false));
  }

  // Switching machines starts from an empty list, so one machine's projects never show under another.
  let shownSession = untrack(() => session);
  $effect.pre(() => {
    const s = session;
    untrack(() => {
      if (s === shownSession) return;
      // Leaving this machine's own list for a linked one keeps it: the switcher and the title still count its agents.
      if (shownSession === token) homeSpaces = spaces;
      shownSession = s;
      spaces = [];
      branches = {};
      repos = {};
      changed = {};
      activeSpaceId = null;
      activeConsoleId = null;
      consoleMemory = {};
      error = null;
      reachable = true;
      if (s) refresh();
    });
  });

  async function probeAll(list: PairedEntry[]) {
    const found = await (await import("./lib/probe")).probeAll(list, (k) => api<Space[]>(k, "GET", "/spaces").catch(() => null));
    probes = { ...probes, ...Object.fromEntries(found) };
  }

  // Paired machines are asked how they are every 10 s: the machines screen, the switcher and every "Te necesita".
  let pairedIds = $derived(paired.map((e) => e.device_id).join("\n"));
  $effect(() => {
    if (!pairedIds) return;
    untrack(() => probeAll(paired));
    const timer = setInterval(() => probeAll(paired), 10_000);
    return () => clearInterval(timer);
  });

  async function linked(entry: PairedEntry) {
    const old = paired.find((e) => e.url === entry.url);
    if (old) forgetOrigin(old.key);
    useOrigin(entry.key, entry.url);
    paired = (await import("./lib/probe")).addPaired(paired, entry);
    savePaired(localStorage, paired);
    linking = null;
    probeAll([entry]);
    native?.register();
  }

  async function forget(id: string) {
    const entry = paired.find((e) => e.device_id === id);
    if (!entry) return;
    if (!(await ask((d) => d.forgetMachine(entry.name)))) return;
    await native?.forget(entry);
    forgetOrigin(entry.key);
    paired = (await import("./lib/probe")).removePaired(paired, entry.device_id);
    savePaired(localStorage, paired);
    const { [entry.device_id]: _, ...rest } = probes;
    probes = rest;
    menu = null;
    if (phone) goBack();
  }

  /** Widths as the user left them; what is shown is clamped to the current window. */
  let widths = $state(loadWidths(localStorage));
  let viewport = $state(window.innerWidth);
  // The review panel is not on screen in a narrow window, so the left panel only has to leave the console its minimum.
  let leftWidth = $derived(clampWidth("left", widths.left, viewport, wide ? bounds("right", viewport, 0).min : 0));
  /** What the left column takes: the rail's 52 px, or the panel's saved width. */
  let sidebarWidth = $derived(leftRail ? LEFT_RAIL : leftWidth);
  /** The panel class the left panel's saved state belongs to; a phone has none (panels.ts). */
  let panelClass = $derived(desktopClass(viewport));
  let classShown = untrack(() => panelClass);
  // Crossing 1000 px swaps to that class's own state: open full screen, folded at half screen, as the user left it.
  $effect(() => {
    const c = panelClass;
    if (!c || c === classShown) return;
    classShown = c;
    untrack(() => (leftRail = loadLeftCollapsed(localStorage, c)));
  });

  /** Folds or unfolds the left panel and saves the choice for this width class. */
  function setLeftRail(rail: boolean) {
    if (rail === leftRail) return;
    leftRail = rail;
    if (panelClass) saveLeftCollapsed(localStorage, panelClass, rail);
  }
  let rightWidth = $derived(clampWidth("right", widths.right, viewport, leftWidth));
  let dragging = $state<Side | null>(null);
  const shown = (side: Side) => (side === "left" ? leftWidth : rightWidth);
  const boundsOf = (side: Side) => bounds(side, viewport, side === "left" ? rightWidth : leftWidth);

  function setWidth(side: Side, width: number) {
    widths[side] = clampWidth(side, width, viewport, side === "left" ? rightWidth : leftWidth);
  }

  function startResize(side: Side, e: PointerEvent) {
    e.preventDefault();
    const startX = e.clientX;
    const startWidth = shown(side);
    dragging = side;
    const move = (ev: PointerEvent) => setWidth(side, dragWidth(side, startWidth, startX, ev.clientX));
    const up = () => {
      window.removeEventListener("pointermove", move);
      dragging = null;
      saveWidth(localStorage, side, widths[side]);
    };
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up, { once: true });
  }

  function resizeKey(side: Side, e: KeyboardEvent) {
    const next = keyResize(side, shown(side), e.key, e.shiftKey, boundsOf(side));
    if (next === null) return;
    e.preventDefault();
    setWidth(side, next);
    saveWidth(localStorage, side, widths[side]);
  }

  function resetWidths() {
    for (const side of ["left", "right"] as const) {
      widths[side] = DEFAULTS[side];
      saveWidth(localStorage, side, DEFAULTS[side]);
    }
  }

  function openView(v: View) {
    if (wide) {
      panel = v;
      localStorage.setItem("hydro.panel", v);
      setCollapsed(false);
    } else {
      mode = v;
    }
  }

  function setCollapsed(c: boolean) {
    if (c === collapsed) return;
    collapsed = c;
    saveCollapsed(localStorage, c);
  }

  /** A click on a review tab: the open one collapses the panel, any tab expands it. */
  function pickTab(v: View) {
    const next = tabClick({ panel, collapsed }, v);
    openView(next.panel);
    setCollapsed(next.collapsed);
  }

  /** Puts the cursor in the console after a click on a console tab, a space or an agent (see `focusOnPick`). */
  async function focusConsole() {
    await tick();
    if (focusOnPick(touch, phone) && !fileOn) terminal?.focus();
  }

  function openConsole(spaceId: string, consoleId: string) {
    activeSpaceId = spaceId;
    activeConsoleId = consoleId;
    closeReview(spaceId);
    if (center[spaceId]?.file) setCenter(spaceId, pickCenterConsole(center[spaceId]));
    mode = "terminal";
    page = "console";
    creating = false;
    focusConsole();
  }

  function pickConsole(id: string | null) {
    activeConsoleId = id;
    closeReview();
    if (strip.file) setCenter(activeSpaceId, pickCenterConsole(strip));
    focusConsole();
  }

  function setCenter(spaceId: string | null, c: CenterFiles) {
    if (!spaceId) return;
    center = { ...center, [spaceId]: c };
    saveCenter(localStorage, center);
  }

  /** A file picked in the explorer (desktop): a center tab next to the consoles; a single click there previews it. */
  function openFile(path: string, how?: "preview") {
    setCenter(activeSpaceId, openCenterFile(strip, path, how === "preview"));
    closeReview();
    mode = "terminal";
  }

  /** The review tab of the space on screen — the changed files, a pull request or a commit — shown instead of the console. */
  let centerReview = $derived(activeSpaceId ? (reviews[activeSpaceId] ?? null) : null);
  let reviewContext = $derived(activeSpaceId ? contexts[activeSpaceId] : undefined);
  /** The two numbers the Revisión rail badges (artboard 01): its changed files, and the open pull requests when known. */
  let reviewCounts = $derived({ changes: reviewContext?.changed ?? null, prs: reviewContext?.pr ?? null });

  /** Opens Changes or a PR in the centre (the context bar's two buttons), replacing the review tab on screen. */
  function openReviewTab(next: CenterReview) {
    const id = activeSpaceId;
    if (!id) return;
    const current = reviews[id] ?? null;
    const tab = openReview(current, next);
    if (tab === current) return;
    reviews = { ...reviews, [id]: tab };
  }

  /** Back to the console: the tab's × or Esc. */
  function closeReview(spaceId = activeSpaceId) {
    if (!spaceId || !reviews[spaceId]) return;
    const { [spaceId]: _, ...rest } = reviews;
    reviews = rest;
  }

  /** The context bar reports what it knows; the same answer is not stored twice. */
  function setContext(c: { changed: number | null; pr: number | null }) {
    const id = activeSpaceId;
    if (!id) return;
    const before = contexts[id];
    if (before && before.changed === c.changed && before.pr === c.pr) return;
    contexts = { ...contexts, [id]: c };
  }

  /** The narrow window's mode switch: a review view replaces the console, so the centre tab closes first. */
  function switchMode(m: "terminal" | View) {
    closeReview();
    if (m === "terminal") mode = "terminal";
    else openView(m);
  }

  function setDirty(path: string, on: boolean) {
    const k = `${activeSpaceId}\n${path}`;
    if (on === !!dirty[k]) return;
    const { [k]: _, ...rest } = dirty;
    dirty = on ? { ...rest, [k]: true } : rest;
    if (on) setCenter(activeSpaceId, pinCenterFile(strip, path));
  }

  /** A rename in Files: the unsaved mark of the file (or of every file under the folder) follows it. */
  function moveDirtyKeys(from: string, to: string) {
    if (!activeSpaceId) return;
    const next = moveDirty(dirty, activeSpaceId, from, to);
    if (next !== dirty) dirty = next;
  }

  /** A confirmed delete in Files: its center tabs close without a second question; the tab on screen hands over. */
  function removeTabs(paths: string[]) {
    if (!activeSpaceId || !paths.length) return;
    const next = closeCenterFiles(strip, activeSpace?.consoles.map((c) => c.id) ?? [], activeConsoleId, paths);
    activeConsoleId = next.console;
    setCenter(activeSpaceId, next.files);
    if (!next.files.file) focusConsole();
  }

  function closeTab(tab: { file: string } | { console: string }) {
    const next = closeCenterTab(strip, activeSpace?.consoles.map((c) => c.id) ?? [], activeConsoleId, tab);
    activeConsoleId = next.console;
    if (!phone) setCenter(activeSpaceId, next.files);
    if ("file" in tab && !next.files.file) focusConsole();
  }

  function closeCreating() {
    creating = false;
    focusConsole();
  }
  const touch = matchMedia("(pointer: coarse)").matches;

  let activeSpace = $derived(spaces.find((s) => s.id === activeSpaceId) ?? null);
  let onConsole = $derived(page === "console");
  /** Whether the console of the active space is on screen ("Open project" is a sheet over it). */
  let consoleShown = $derived(phone ? nav.screen === "project" && nav.tab === "consoles" : onConsole && (wide || mode === "terminal"));
  /** The active space's file tabs; phones keep files in their own Files tab. */
  let strip = $derived((!phone && activeSpaceId && center[activeSpaceId]) || NO_FILES);
  /** The file tab on screen in place of the console. */
  let fileOn = $derived(consoleShown ? strip.file : null);
  let banner = $derived(consoleShown ? waitingBanner(activeSpace, fileOn ? null : activeConsoleId, dismissed) : null);
  let activeAgent = $derived(activeSpace?.consoles.find((c) => c.id === activeConsoleId)?.agent ?? null);
  /** Hook health texts, loaded once the daemon reports it (older daemons do not). */
  let hooks = $state<typeof import("./lib/hooks") | null>(null);
  $effect(() => {
    if (!hooks && allAgents.some((a) => a.agent.hooks)) import("./lib/hooks").then((m) => (hooks = m));
  });
  /** "Claude Code: waiting for you", what its hooks said it does and how long ago, and whether its hooks report. */
  const agentTip = (a: AgentInfo, now: number, id: string) =>
    [`${a.label}: ${agentLook(a.state).words}${a.source === "hook" ? " (reported by the agent)" : ""}`, activityLine(a.activity, now), hooks?.tip(a, id, now)].filter(Boolean).join("\n");
  /** Every agent in every space, the ones waiting for you first. */
  let allAgents = $derived(machineAgents(spaces));
  /** How many agents wait for you in a list of spaces. */
  const waitingIn = (list: Space[]) => list.reduce((n, s) => n + s.consoles.filter((c) => c.agent?.state === "waiting").length, 0);
  let waitingCount = $derived(waitingIn(spaces));
  /** Agents waiting on the linked machines, as their last answer said: the one on screen is counted by `waitingCount`. */
  let pairedWaiting = $derived(paired.reduce((n, e) => (e.device_id === activeId ? n : n + waitingIn(probes[e.device_id]?.spaces ?? [])), 0));
  /** Waiting on every machine: this PC's own agents and a linked PC's say so even while another one is on screen (S7). */
  let everyWaiting = $derived((activeId === CURRENT ? 0 : waitingIn(homeSpaces)) + waitingCount + pairedWaiting);

  // Agents waiting for you, on any machine, show up in the browser tab title.
  $effect(() => {
    document.title = everyWaiting ? `(${everyWaiting}) Hydro` : "Hydro";
  });

  async function call<T>(method: string, path: string, body?: unknown): Promise<T | undefined> {
    const t = session;
    if (!t) return;
    try {
      error = null;
      return await api<T>(t, method, path, body);
    } catch (e) {
      if (e instanceof Unauthorized && t === token) {
        clearToken();
        token = null;
      } else if (e instanceof Unauthorized) {
        const m = machines.find((x) => x.id === activeId);
        if (m) probes = { ...probes, [m.id]: { state: "revoked", info: probes[m.id]?.info ?? null, spaces: null } };
        error = (await import("./lib/probe")).revokedText(m?.name);
      } else {
        // Reachability is per machine: a linked one that stops answering says so in its own row, never this one.
        if (t !== token && probes[activeId]) probes = { ...probes, [activeId]: { ...probes[activeId], state: "offline" } };
        error = errorMessage(e);
      }
    }
  }

  async function refresh() {
    const s = session;
    during = [];
    let list = await call<Space[]>("GET", "/spaces");
    if (s !== session) return;
    if (!list) {
      if (s === token) reachable = false;
      return;
    }
    for (const e of during) list = applyAgent(list, e);
    reachable = true;
    spaces = list;
    dismissed = pruneDismissed(dismissed, list);
    if (!phone && s === token) {
      const kept = pruneCenter(center, list.map((s) => s.id));
      if (kept !== center) saveCenter(localStorage, (center = kept));
    }
    if (!spaces.some((s) => s.id === activeSpaceId)) activeSpaceId = spaces[0]?.id ?? null;
    const consoles = activeSpace?.consoles ?? [];
    if (!consoles.some((c) => c.id === activeConsoleId)) activeConsoleId = activeSpaceId ? recallConsole(consoleMemory, activeSpaceId, consoles.map((c) => c.id)) : null;
    const place = reconcile(nav, machines.map((m) => m.id), list.map((s) => s.id));
    if (place !== nav) nav = place;
    if (phone && nav.screen === "project" && nav.space !== activeSpaceId) selectSpace(nav.space);
    land();
  }

  // While the session's events socket is up, the spaces only refresh as a safety net.
  let liveSession = $derived(!!session && !!live[session]);
  $effect(() => {
    const timer = setInterval(refresh, pollEvery(liveSession));
    return () => clearInterval(timer);
  });

  // One events socket per machine: this one with the token, each paired one with its own key.
  let eventKeys = $derived([token, ...paired.map((e) => e.key)].filter(Boolean).join("\n"));
  $effect(() => {
    const keys = eventKeys ? eventKeys.split("\n") : [];
    const stops = untrack(() => keys.map((k) => connectEvents(eventsSocketUrl(k), (e) => onEvent(k, e), (up) => setLive(k, up), (send) => setSender(k, send))));
    return () => stops.forEach((stop) => stop());
  });

  /** How each machine's events socket sends a frame; null while it is down. */
  let senders = $state<Record<string, ((text: string) => void) | null>>({});
  /** The machines whose events socket is up: only those can be told anything. */
  let socketsUp = $derived(Object.keys(senders).filter((k) => senders[k]));
  /** Whether this page's document is visible and focused: only then is the console it shows being viewed. */
  let pageVisible = $state(document.visibilityState === "visible");
  let pageFocused = $state(document.hasFocus());
  /** The frame each machine's socket last reported as viewed, so a change goes out once and every new socket reports. */
  const reported: Record<string, string | null> = {};

  function setSender(k: string, send: ((text: string) => void) | null) {
    // A socket that just came up has reported nothing yet.
    if (send) reported[k] = null;
    senders = { ...senders, [k]: send };
  }

  // The console this page shows goes over its machine's events socket, so other screens (an outside app) know which
  // one a person is looking at; hidden, blurred and console-less pages report null, and every machine this page is not
  // on reports that it shows none, so switching machines or a socket reconnecting never leaves a stale console reported
  // as viewed by a machine this page left.
  $effect(() => {
    const up = socketsUp;
    const shown = consoleShown && !fileOn ? activeConsoleId : null;
    for (const { machine, frame } of viewedMessages(up, reported, { machine: session, consoleId: shown, visible: pageVisible, focused: pageFocused })) {
      const send = senders[machine];
      if (!send) continue;
      send(frame);
      reported[machine] = frame;
    }
  });

  function setLive(k: string, up: boolean) {
    if (!!live[k] === up) return;
    live = { ...live, [k]: up };
    // Whatever changed while the socket was down.
    if (up && k === session) refresh();
  }

  function onEvent(k: string, e: DaemonEvent) {
    const machine = k === token ? CURRENT : paired.find((p) => p.key === k)?.device_id;
    if (!machine) return;
    // The spaces or their consoles changed on that machine (a console opened on the phone, a rename, an exit): read
    // the list again at once. The 30 s poll stays as the safety net (desktop-ux-batch S7).
    if (refreshesSpaces(e)) {
      if (k === session) refresh();
      else probeAll(paired.filter((p) => p.key === k));
      // This machine's own list, while another machine is on screen: the switcher and the title count its agents.
      if (k === token) api<Space[]>(token, "GET", "/spaces").then((list) => (homeSpaces = list), () => {});
      return;
    }
    if (e.type === "notify") {
      import("./lib/alerts").then((a) => (alerts = a.recordAlert(localStorage, { ...e, machine, at: Date.now() })));
      if (showsToast({ desktop: client.desktop, visible: document.visibilityState === "visible", phone, current: machine === activeId })) showToast({ ...e, id: ++toastId, machine });
      return;
    }
    const probe = probes[machine];
    if (probe?.spaces) probes = { ...probes, [machine]: { ...probe, spaces: applyAgent(probe.spaces, e) } };
    if (k === token) homeSpaces = applyAgent(homeSpaces, e);
    if (k !== session) return;
    during.push(e);
    const next = applyAgent(spaces, e);
    if (next === spaces) return void refresh();
    spaces = next;
    dismissed = pruneDismissed(dismissed, next);
  }

  function showToast(t: Toast) {
    toasts = pushToast(toasts, t);
    setTimeout(() => dropToast(t.id), 10_000);
  }

  const dropToast = (id: number) => (toasts = toasts.filter((t) => t.id !== id));

  function reveal(machine: string, id: string) {
    pending = { machine, id };
    if (phone && (nav.screen === "home" || nav.machine !== machine)) go(machineProjects(machine));
    else if (!phone) picked = machine;
    land();
  }

  /** Opens the pending console once the spaces on screen belong to its machine and list it. */
  function land() {
    const s = landedSpace(pending, activeId, spaces);
    if (!pending || !s) return;
    const p = pending;
    pending = null;
    if (phone) go(project(p.machine, s.id));
    openConsole(s.id, p.id);
  }

  /** `#console=<id>`: the desktop app opens a notification's console this way. */
  function openFromHash() {
    const id = consoleFromHash(location.hash);
    if (!id) return;
    history.replaceState(history.state, "", location.pathname + location.search);
    reveal(CURRENT, id);
  }

  function selectSpace(id: string) {
    page = "console";
    creating = false;
    const leaving = activeSpaceId;
    const leavingConsole = activeConsoleId;
    if (leaving && leaving !== id && leavingConsole) consoleMemory = rememberConsole(consoleMemory, leaving, leavingConsole);
    activeSpaceId = id;
    activeConsoleId = recallConsole(consoleMemory, id, spaces.find((s) => s.id === id)?.consoles.map((c) => c.id) ?? []);
    focusConsole();
    // Opening a project with no consoles asks hydrod for the ones it saved for it (restore-consoles S3).
    restoreOnOpen(id);
  }

  /**
   * Brings back a project's saved consoles when the user opens it with none (odd/tasks/restore-consoles.md S2, S3): the
   * route answers the space's consoles in the daemon's order, they show at once and the first restored one becomes the
   * console on screen. With nothing saved — an older paired daemon answering 404/405 for a route it does not have, a
   * failed call or an `[]` — the project keeps today's empty look (its "Abrir una consola" button) and no error shows.
   */
  async function restoreOnOpen(id: string | null) {
    const space = spaces.find((s) => s.id === id);
    const t = session;
    if (!space || !t) return;
    // Only a project the user is looking at: a phone shows one at a time, a desktop keeps the selected one.
    if (phone && !(nav.screen === "project" && nav.space === space.id)) return;
    const rules = restoreRules ?? (await import("./lib/restoreConsoles").then((m) => (restoreRules = m), () => null));
    if (!rules || session !== t || !rules.shouldRestore(space, restoreTries)) return;
    restoreTries = rules.markRestoring(restoreTries, space.id);
    let answer: Console[] = [];
    try {
      answer = rules.restoredConsoles(await api<Console[]>(t, "POST", `/spaces/${space.id}/consoles/restore`));
    } catch {
      // Nothing restored: an older daemon has no such route, and a failure is no answer either.
    }
    restoreTries = rules.markAsked(restoreTries, space.id);
    if (session !== t || !answer.length) return;
    // The answer is the space's console list, restored or already there (it is idempotent): show it at once; the
    // `spaces` event hydrod streams confirms it through `refresh` (onEvent → refreshesSpaces).
    patchSpace(space.id, (s) => ({ ...s, consoles: answer }));
    if (activeSpaceId === space.id && !answer.some((c) => c.id === activeConsoleId)) {
      activeConsoleId = rules.firstRestored(answer);
      focusConsole();
    }
  }

  function openPage(p: "processes") {
    page = page === p ? "console" : p;
    creating = false;
  }

  function openSettings(tab: "general" | "updates" | "devices" = "general") {
    settingsTab = tab;
    settingsOpen = true;
    creating = false;
  }

  function closeSettings() {
    settingsOpen = false;
    focusConsole();
  }

  async function spaceCreated(space: Space) {
    creating = false;
    await refresh();
    selectSpace(space.id);
    if (phone) go(project(navMachine?.id ?? CURRENT, space.id));
  }

  async function deleteSpace(space: Space) {
    if (!(await ask((d) => d.deleteSpace(space.name, space.consoles.length)))) return;
    menu = null;
    await call("DELETE", `/spaces/${space.id}`);
    await refresh();
  }

  /** This device's key for a machine's settings: the paired machine this token reaches, or the one serving the UI. */
  const machineKey = () => remote(session!) || location.origin;

  /** Starts a console with `body` and shows it; null is a choice the user cancelled. */
  async function startConsole(space: Space, body: CreateConsole | null) {
    if (!body) return;
    const c = await call<{ id: string }>("POST", `/spaces/${space.id}/consoles`, body);
    await refresh();
    if (c) activeConsoleId = c.id;
  }

  /**
   * The strip's "+" (phone too). Ajustes → "Al hacer clic en +" decides (S6): the two-item question — Consola or
   * Agente — or that kind's default at once. A right click on the PC (Shift+F10, the menu key) and a long press on the
   * phone ask the full "¿Qué consola abrir?" list instead. A space inside WSL always gets a WSL console. The questions
   * and the command they start live in the dialog's lazy chunk, so nothing of them is in the first load.
   */
  async function newConsole(anchor?: HTMLElement, rightClick = false, longPress = false) {
    const s = activeSpace;
    if (!s) return;
    if (s.wsl) return startConsole(s, {});
    const at = anchor ?? (document.activeElement instanceof HTMLElement ? document.activeElement : document.body);
    const started = await (await import("./lib/consoleKind")).newConsoleBody(at, { rightClick, longPress, phone }, session!, api, machineKey(), localStorage);
    if (started && "error" in started) error = started.error;
    return startConsole(s, started && "body" in started ? started.body : null);
  }

  async function closeConsole(id: string) {
    closeTab({ console: id });
    await call("DELETE", `/consoles/${id}`);
    await refresh();
  }

  /** Replaces one space in the list without refetching: the console names and order show at once (S5, S6). */
  function patchSpace(id: string, fn: (s: Space) => Space) {
    spaces = spaces.map((s) => (s.id === id ? fn(s) : s));
  }

  /**
   * PATCH /api/consoles/{id}: the name shows at once (`null` clears it back to the automatic title) and a refusal
   * puts the old label back; the daemon's answer is the truth. The console stays the one on screen.
   */
  async function renameConsole(id: string, name: string | null) {
    const s = activeSpace;
    const before = s?.consoles.find((c) => c.id === id);
    if (!s || !before) return;
    const named = (n: string | null) => (sp: Space): Space => ({
      ...sp,
      consoles: sp.consoles.map((c) => (c.id === id ? (n === null ? { ...c, name: undefined } : { ...c, name: n }) : c)),
    });
    patchSpace(s.id, named(name));
    const after = await call<Console>("PATCH", `/consoles/${id}`, { name });
    if (after) patchSpace(s.id, (sp) => ({ ...sp, consoles: sp.consoles.map((c) => (c.id === id ? after : c)) }));
    else patchSpace(s.id, named(before.name ?? null));
  }

  /**
   * PUT /api/spaces/{id}/consoles/order: the strip's order shows at once and a refusal brings the old one back (S5).
   * Only consoles move; the file tabs keep their own place after them, and the active console is still the same id.
   */
  async function reorderConsoles(ids: string[]) {
    const s = activeSpace;
    if (!s) return;
    const { orderConsoles } = await loadConsoleTabs();
    const before = s.consoles.map((c) => c.id);
    patchSpace(s.id, (sp) => ({ ...sp, consoles: orderConsoles(sp.consoles, ids) }));
    const after = await call<Space>("PUT", `/spaces/${s.id}/consoles/order`, { order: ids });
    if (after) patchSpace(s.id, () => after);
    else patchSpace(s.id, (sp) => ({ ...sp, consoles: orderConsoles(sp.consoles, before) }));
  }

  /** The phone's "Move left"/"Move right": one step, through the same order route (S6). */
  async function moveConsole(id: string, delta: number) {
    const s = activeSpace;
    if (!s) return;
    const { moveBy } = await loadConsoleTabs();
    const ids = s.consoles.map((c) => c.id);
    const next = moveBy(ids, id, delta);
    if (next !== ids) void reorderConsoles(next);
  }

  function dismissBanner(id: string) {
    dismissed = new Set([...dismissed, id]);
  }

  /** A token from the sign-in screen: typed, or the key of a pairing with the machine serving the UI. */
  function signIn(t: string) {
    saveToken(t);
    token = t;
    linkScreen = false;
    refresh();
    loadMachine();
    loadOwner();
  }

  async function disconnect() {
    if (!(await ask((d) => d.disconnect))) return;
    clearToken();
    token = null;
    page = "console";
    settingsOpen = false;
    menu = null;
  }

  // Arrows and Enter first: TUI menus need them, and narrow phones (≈384 px) only show the first keys.
  const keys: [string, string][] = [
    ["↑", "\x1b[A"],
    ["↓", "\x1b[B"],
    ["←", "\x1b[D"],
    ["→", "\x1b[C"],
    ["↵", "\r"],
    ["Esc", "\x1b"],
    ["Tab", "\t"],
    ["^C", "\x03"],
    ["^D", "\x04"],
    ["⌫", "\x7f"],
  ];

  /** Key bar 📎: an image from the phone goes to the PC and its path into the console's input line. */
  let attachPicker = $state<HTMLInputElement>();
  let attaching = $state(false);
  let attachNote = $state<string | null>(null);

  async function onAttach() {
    const file = attachPicker?.files?.[0];
    const id = activeConsoleId;
    if (!file || !id || !session) return;
    attaching = true;
    attachNote = null;
    try {
      const { attachImage, promptPath } = await import("./lib/attach");
      const path = await attachImage(session, id, file, remote(session), credentials(session));
      // A slow upload may finish after the user moved to another console: never type into that one.
      if (activeConsoleId === id) terminal?.sendKey(promptPath(path));
      else attachNote = "Imagen enviada; su consola ya no está abierta";
    } catch (e) {
      attachNote = errorMessage(e);
    } finally {
      attaching = false;
      if (attachNote) setTimeout(() => (attachNote = null), 6000);
      if (attachPicker) attachPicker.value = "";
    }
  }

  onMount(() => {
    // The project landed on at start-up counts as opened: a reload (or the app coming back) brings back what hydrod
    // saved for it, and a phone that reopens its project screen lands here too (restore-consoles S3).
    refresh().then(() => restoreOnOpen(activeSpaceId), () => {});
    loadMachine();
    loadOwner();
    openFromHash();
    // Sprite symbols only lazy views use (public/sprite-lazy.svg), kept out of the first load like fileIcons.ts.
    fetch("sprite-lazy.svg").then((r) => (r.ok ? r.text() : "")).then((svg) => svg && document.body.insertAdjacentHTML("beforeend", svg), () => {});
    // The phone's screens and the waiting banner are lazy chunks: fetched now, so the first tap into a machine or a
    // project, or the first agent that needs you, never waits for them.
    for (const load of phone ? [loadMachines, loadProjects, loadProject, loadBanner] : [loadBanner]) load().catch(() => {});
    // The shell follows what the phone keyboard leaves visible.
    if (touch || app) import("./lib/keyboard").then((k) => k.followViewport(window, document.documentElement));
    if (app) {
      import("./lib/native").then((n) => (native = n.start(window, localStorage, { paired: () => paired, open: reveal, push: (on) => (push = on), api })));
      // A link that leaves Hydro (the new APK, GitHub) opens in the system browser instead of replacing the app's own
      // view (S7, L13). Nothing is installed anywhere else: a browser and the desktop app have no `hydroOpen` bridge.
      import("./lib/externalLinks").then((m) => m.watchExternalLinks(window), () => {});
    }
    // Files dropped on the console (desktop app): the Tauri shell hands their paths here and they are typed into its
    // input line, like Windows Terminal. A drop anywhere else, or over a file tab covering the console, does nothing.
    const w = window as unknown as { __hydroDrop?: (paths: string[], x: number, y: number) => void };
    if (chrome) {
      w.__hydroDrop = (paths, x, y) => {
        const id = activeConsoleId;
        if (!id || !paths.length || !document.elementFromPoint(x, y)?.closest(".term")) return;
        const wsl = !!(activeSpace?.consoles.find((c) => c.id === id)?.wsl ?? activeSpace?.wsl);
        import("./lib/attach").then(({ dropText }) => {
          if (activeConsoleId === id) terminal?.sendKey(dropText(paths, wsl));
        }, () => {});
      };
    }
    const clock = setInterval(() => (now = Date.now()), 15_000);
    const onResize = () => (viewport = window.innerWidth);
    // A console is only viewed while the page is visible and focused; both changes are reported at once.
    const onVisibility = () => (pageVisible = document.visibilityState === "visible");
    const onFocus = () => (pageFocused = true);
    const onBlur = () => (pageFocused = false);
    // A file dropped anywhere but a console (which uploads it, Terminal.svelte) must not make the browser open it in
    // place of Hydro (drop-files S2). The desktop app's shell takes file drops itself.
    const keepPage = (e: DragEvent) => {
      if (e.dataTransfer?.types.includes("Files")) e.preventDefault();
    };
    window.addEventListener("resize", onResize);
    window.addEventListener("dragover", keepPage);
    window.addEventListener("drop", keepPage);
    window.addEventListener("popstate", onPopState);
    window.addEventListener("hashchange", openFromHash);
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("focus", onFocus);
    window.addEventListener("blur", onBlur);
    return () => {
      delete w.__hydroDrop;
      clearInterval(clock);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("dragover", keepPage);
      window.removeEventListener("drop", keepPage);
      window.removeEventListener("popstate", onPopState);
      window.removeEventListener("hashchange", openFromHash);
      document.removeEventListener("visibilitychange", onVisibility);
      window.removeEventListener("focus", onFocus);
      window.removeEventListener("blur", onBlur);
    };
  });
</script>

<Sprite />
<svelte:window onkeydown={shortcutKey} />
{#snippet chunkFail(e: unknown)}
  <div class="alert chunk-fail" role="alert">{errorMessage(e)} <button class="btn tonal sm" onclick={() => location.reload()}>Recargar</button></div>
{/snippet}
{#if chrome}
{#await loadTitleBar() then bar}
    <bar.default left={titleBarLeft({ phone, rail: leftRail, width: sidebarWidth })}>{#if token && !phone && activeSpace && consoleShown}{@render consoleTabs(activeSpace)}{/if}</bar.default>
  {/await}
{/if}
{#if !token && !app && linkScreen && linkPair}
  {#await loadPairLink() then view}
    <view.default code={linkPair} onsignin={signIn} />
  {:catch e}
    {chunkFail(e)}
  {/await}
{:else if !token && !app}
  {#await loadFirstScreen() then view}<view.default onsignin={signIn} />{:catch e}{@render chunkFail(e)}{/await}
{:else if phone}
  <div class="phone">
    {#if linking}
      {#await loadLink() then view}
        <view.default url={linking.url} {app} onlinked={linked} oncancel={() => (linking = null)} />
      {/await}
    {:else if nav.screen === "project" && activeSpace}
      {#await loadProject() then view}
        <view.default
          tab={nav.tab}
          here={activeSpace}
          branch={branches[activeSpace.id]}
          agent={nav.tab === "consoles" ? activeAgent : null}
          machineName={navMachine?.name}
          {now}
          {error}
          {banner}
          counts={reviewCounts}
          {activeConsoleId}
          {review}
          {menu}
          {typing}
          {touch}
          session={session!}
          {machines}
          {spaces}
          {probes}
          {loaders}
          {consoleTabs}
          {bannerBar}
          {terminalView}
          {keyBar}
          onback={goBack}
          onfocus={() => terminal?.focus()}
          onreview={(r: "changes" | "prs") => (review = r)}
          onmenu={(m: "project" | null) => (menu = m)}
          ontyping={(on: boolean) => (typing = on)}
          ontab={(t: ProjectTab) => go(withTab(nav, t))}
          onnewconsole={() => newConsole()}
          ondelete={deleteSpace}
          onkill={closeConsole}
          onreveal={reveal}
          onrename={renameConsole}
          onmove={moveConsole}
          machineId={navMachine?.id}
        />
      {:catch e}{@render chunkFail(e)}{/await}
    {:else if nav.screen === "projects" && navMachine}
      {@const m = navMachine}
      {@const look = machineState(!m.current && probes[m.id]?.state === "revoked" ? "revoked" : reachable ? "online" : "offline")}
      <header class="ptop">
        <button class="icon-btn" aria-label="Volver a equipos" onclick={goBack}><Icon name="i-back" /></button>
        <span class="t"><b>{m.name}</b><span><span class="dot {look.dot}"></span> {look.text}{m.os ? ` · ${m.os}` : ""}</span></span>
        <button class="icon-btn" aria-label="Menú del equipo" title="Menú del equipo" onclick={() => (menu = "machine")}><Icon name="i-more-v" size={20} /></button>
      </header>
      {#if error}<div class="error">{error}</div>{/if}
      <div class="pbody">
        {#await loadProjects() then view}
          <view.default {spaces} {branches} agents={allAgents} {now} onpick={(id: string) => go(project(m.id, id))} onreply={openAgent} oncreate={() => (creating = true)} />
        {:catch e}{@render chunkFail(e)}{/await}
      </div>
      {@render homeNav("machines")}
      {#if menu === "machine"}
        {#await loadMachineMenu() then view}
          <view.default
            machine={m}
            token={session!}
            {spaces}
            live={liveSession}
            onclose={() => (menu = null)}
            onsettings={() => go(home("settings"))}
            ondisconnect={disconnect}
            onlink={() => { menu = null; linking = { url: m.url }; }}
            onforget={() => forget(m.id)}
            onopen={(s: string, c: string) => { go(project(m.id, s)); openConsole(s, c); }}
            onchange={refresh}
          />
        {/await}
      {/if}
    {:else}
      {@const section = nav.screen === "home" ? nav.section : "machines"}
      <header class="ptop">
        <span class="logo"><Icon name="i-hydro" size={18} /></span>
        <span class="t gap"><b>{section === "machines" ? "Hydro" : sections.find((x) => x[0] === section)?.[1]}</b><span>{homeSubtitle(machines.length, everyWaiting)}</span></span>
        {#if section === "machines"}<button class="icon-btn" aria-label="Vincular un equipo" title="Vincular un equipo" onclick={() => (linking = { url: "" })}><Icon name="i-add" /></button>{/if}
      </header>
      {#if error && section !== "settings"}<div class="error">{error}</div>{/if}
      <div class="pbody">
        {#if section === "machines"}
          {#await loadMachines() then view}
            <view.default {machines} {probes} {spaces} {reachable} {now} onpick={(id: string) => go(machineProjects(id))} onlink={() => (linking = { url: "" })} onopen={reveal} onmore={() => go(home("agents"))} />
          {:catch e}{@render chunkFail(e)}{/await}
        {:else if section === "agents"}
          <div class="viewport">
            {#await loadAgents() then view}
              <view.default {machines} {spaces} {probes} {now} onopen={reveal} />
            {/await}
          </div>
        {:else if section === "alerts"}
          <div class="viewport">
            {#await loadAlerts() then view}
              <view.default {alerts} {machines} {now} onopen={reveal} oncleared={() => (alerts = [])} />
            {/await}
          </div>
        {:else}
          <div class="viewport scroll">{@render settings()}</div>
        {/if}
      </div>
      {@render homeNav(section)}
    {/if}
    {#if creating && !linking}{@render openProject(navMachine?.name ?? machines[0].name)}{/if}
  </div>
{:else}
  <div class="shell" class:wide class:dragging={dragging !== null}>
    <!-- The frame, its width and its background stay here; the panel itself arrives in its own chunk. -->
    <nav class="drawer" class:rail={leftRail} aria-label="Proyectos y agentes" style:width="{sidebarWidth}px">
      {#await loadSidebar() then view}
        <view.default
          rail={leftRail}
          ontoggle={() => setLeftRail(!leftRail)}
          {spaces}
          {branches}
          {repos}
          {changed}
          agents={allAgents}
          {activeSpaceId}
          {activeConsoleId}
          {page}
          {settingsOpen}
          {error}
          {now}
          {hooks}
          tip={agentTip}
          oncreate={() => (creating = true)}
          onselect={selectSpace}
          ondelete={deleteSpace}
          onopen={(s: string, c: string) => openConsole(s, c)}
          onprocesses={() => openPage("processes")}
          onsettings={openSettings}
          {machines}
          {probes}
          {activeId}
          {reachable}
          homeSpaces={session === token ? spaces : homeSpaces}
          onpick={(id: string) => (picked = id)}
          onlinked={linked}
          onlink={() => { picked = CURRENT; openSettings("devices"); }}
        />
      {:catch e}{@render chunkFail(e)}{/await}
    </nav>
    {#if wide && !leftRail}
      {@render handle("left", "Redimensionar el panel de proyectos")}
    {/if}

    <section class="main">
      {#if activeSpace && consoleShown && !chrome}{@render consoleTabs(activeSpace)}{/if}
      <!-- Narrow desktop (761-999 px): the context bar sits UNDER the tab strip, as artboard 01 cases 5-6 draw it, and
           carries branch, the mode switch and the counts (sidebar-redesign S3), since there is no review panel there. -->
      {#if activeSpace && !wide && onConsole}
        <div class="ctxbar">
          {#await loadStatus() then view}
            <view.default
              token={session!}
              space={activeSpace}
              consoleId={activeConsoleId}
              machine={machineName}
              {now}
              {hooks}
              narrow
              tight={!leftRail}
              {mode}
              onmode={switchMode}
              oncontext={setContext}
            />
          {:catch e}{@render chunkFail(e)}{/await}
        </div>
      {/if}
      {#if error}<div class="error">{error}</div>{/if}
      {#if banner}{@render bannerBar(banner)}{/if}
      <div class="viewport" id="center-panel" role="tabpanel" aria-labelledby={fileOn ? `tab-f${strip.files.indexOf(fileOn)}` : `tab-c${activeConsoleId}`}>
        {#if page === "processes"}
          {#await loadProcesses() then view}
            <view.default token={session!} onopen={openConsole} onchange={refresh} {spaces} live={!!session && !!live[session]} />
          {/await}
        {:else if activeSpace && !wide && mode !== "terminal"}
          {#await loaders[mode]()}
            <div class="placeholder">Cargando…</div>
          {:then view}
            <view.default token={session!} space={activeSpace} compact={narrowScreen} onopen={openFile} opened={strip} />
          {:catch e}
            <div class="alert">{errorMessage(e)}</div>
          {/await}
        {:else if activeConsoleId}
          <!-- The status line keeps its height while it loads, so the terminal never resizes for it. -->
          <div class="cstatus">
            {#await loadStatus() then view}
              <view.default
                token={session!}
                space={activeSpace}
                consoleId={activeConsoleId}
                machine={machineName}
                {now}
                {hooks}
                oncontext={setContext}
                onredraw={() => terminal?.redraw()}
              />
            {:catch e}{@render chunkFail(e)}{/await}
          </div>
          <!-- Kept running under a file or review tab; inert so typing never reaches the hidden console. -->
          <div class="layer con" inert={!!fileOn || !!centerReview}>{@render terminalView()}</div>
        {:else if activeSpace}
          <div class="placeholder"><button class="btn tonal" onclick={() => newConsole()}><Icon name="i-add" size={18} />Abrir una consola en {activeSpace.name}</button></div>
        {:else}
          <div class="placeholder"><button class="btn tonal" onclick={() => (creating = true)}><Icon name="i-add" size={18} />Abrir una carpeta de proyecto</button></div>
        {/if}
        {#if fileOn && activeSpace}
          <div class="layer fileon">
            <div class="fbody">
              {#await loadFileTab() then view}
                <view.default token={session!} spaceId={activeSpace.id} path={fileOn} header={fileCrumbs} onopen={openFile} onback={() => pickConsole(activeConsoleId)} ondirty={setDirty} />
              {/await}
            </div>
          </div>
        {/if}
        {#if activeSpace && centerReview}
          <div class="layer reviewon">
            {#await loadCenterReview(centerReview) then view}
              <view.default token={session!} space={activeSpace} review={centerReview} onlyDiff={wide && !collapsed && panel === "changes"} onopen={openFile} onclose={() => closeReview()} />
            {:catch e}{@render chunkFail(e)}{/await}
          </div>
        {/if}
        {#if quick && activeSpace}
          {#await loadQuick() then view}
            <view.default token={session!} space={activeSpace} {strip} onopen={openFile} onclose={() => (quick = false)} />
          {:catch e}{@render chunkFail(e)}{/await}
        {/if}
      </div>
      {#if activeConsoleId && consoleShown && !fileOn}{@render keyBar(false)}{/if}
    </section>

    {#if wide}
      <!-- The panel opens to the left of the always-visible 44 px Revisión rail (hydro-floating S1); folded, only the
           rail is drawn. -->
      {#if !collapsed}
        {@render handle("right", "Redimensionar el panel de revisión")}
        <aside class="panel" aria-label="Revisión" style:width="{rightWidth}px">
          {@render reviewPanel(false)}
        </aside>
      {/if}
      <aside class="rrail" style:--rail="{RAIL}px">
        {@render reviewPanel(true)}
      </aside>
    {/if}
    {#if creating}{@render openProject(machineName)}{/if}
    {#if settingsOpen}
      {#await loadSheet() then view}
        <view.default title="Ajustes" icon="i-tune" dialog large onclose={closeSettings}>{@render settings()}</view.default>
      {:catch e}{@render chunkFail(e)}{/await}
    {/if}
  </div>
{/if}

{#if notice}
  {#await loadUpdateNotice() then view}
    <view.default
      version={notice.version}
      notesUrl={notice.notesUrl}
      apkUrl={notice.apkUrl}
      phone={notice.phone}
      oninstall={notice.phone ? null : installUpdate}
      ondismiss={dismissNotice}
      onclose={() => (notice = null)}
    />
  {:catch e}{@render chunkFail(e)}{/await}
{/if}

{#if token && toasts.length}
  {#await loadToasts() then view}
    <view.default {toasts} {phone} onopen={(t: Toast) => { dropToast(t.id); reveal(t.machine, t.console_id); }} ondismiss={dropToast} />
  {/await}
{/if}

{#snippet openProject(machine: string)}
  {#await loadSheet() then sheet}
    <sheet.default title="Abrir proyecto" icon="i-folder-add" dialog onclose={closeCreating}>
      {#await loadNewSpace() then view}
        <view.default token={session!} {machine} oncreated={spaceCreated} oncancel={closeCreating} />
      {/await}
    </sheet.default>
  {:catch e}{@render chunkFail(e)}{/await}
{/snippet}

{#snippet reviewPanel(rail: boolean)}
  {#await loadReview() then view}
    <view.default {views} {panel} {collapsed} {rail} space={activeSpace} token={session!} width={rightWidth} opened={strip} {loaders} counts={reviewCounts} onrailtoggle={() => setCollapsed(!collapsed)} onpick={pickTab} onopen={openFile} onreview={openReviewTab} />
  {:catch e}{@render chunkFail(e)}{/await}
{/snippet}

{#snippet fileCrumbs()}
  {#if activeSpace && fileOn}
    {#await loadCrumbs() then view}
      <view.default machine={machineName} space={activeSpace} path={fileOn} onconsole={() => pickConsole(activeConsoleId)} onreveal={() => openView("files")} />
    {:catch e}{@render chunkFail(e)}{/await}
  {/if}
{/snippet}

{#snippet consoleTabs(space: Space)}
  <!-- The strip keeps its height while it loads, so the console below never moves. -->
  {#await loadTabs()}<div class="strip-wait"></div>{:then view}
    <view.default {space} {phone} {now} {strip} {dirty} {activeConsoleId} review={centerReview} reviewCount={reviewContext?.changed ?? null} onclosereview={() => closeReview()} tip={agentTip} onpick={pickConsole} onfile={(c: CenterFiles) => setCenter(activeSpaceId, c)} onclose={closeTab} onrenamed={moveDirtyKeys} onremoved={removeTabs} onkill={closeConsole} onnew={(a?: HTMLElement) => newConsole(a)} onnewmenu={(a: HTMLElement) => newConsole(a, true)} onnewlong={(a: HTMLElement) => newConsole(a, false, true)} ondirty={setDirty} onreveal={() => openView("files")} onrename={renameConsole} onorder={reorderConsoles} onerror={(t: string) => (error = t)} goto={quick} ongoto={() => (quick = !quick)} />
  {:catch e}{@render chunkFail(e)}{/await}
{/snippet}

{#snippet bannerBar(b: Banner)}
  {#await loadBanner() then view}
    <view.default {b} project={activeSpace?.name ?? ""} {now} tip={agentTip} onpick={pickConsole} ondismiss={dismissBanner} />
  {:catch e}{@render chunkFail(e)}{/await}
{/snippet}

{#snippet terminalView()}
  {#key activeConsoleId}
    <Terminal bind:this={terminal} token={session!} consoleId={activeConsoleId!} boundkey={(e: KeyboardEvent) => !!shortcuts?.terminalKey(e, localStorage)} />
  {/key}
{/snippet}

{#snippet keyBar(aboveNav: boolean)}
  <div class="keys" class:above-nav={aboveNav}>
    <!-- pointerdown default would move focus off the keyboard field and close the keyboard. -->
    {#if touch}<button class="kbd" class:on={typing} aria-pressed={typing} onpointerdown={(e) => e.preventDefault()} onclick={() => terminal?.toggleKeyboard()} title="Teclado" aria-label="Teclado"><Icon name="i-keyboard" size={18} /></button>{/if}
    {#each keys as [label, seq]}
      <button onpointerdown={(e) => e.preventDefault()} onclick={() => terminal?.sendKey(seq)}>{label}</button>
    {/each}
    <button onpointerdown={(e) => e.preventDefault()} onclick={() => attachPicker?.click()} disabled={attaching} title={attaching ? "Enviando la imagen…" : "Enviar una imagen al agente"} aria-label="Enviar una imagen al agente"><Icon name="i-attach" size={18} /></button>
    <input type="file" accept="image/*" hidden bind:this={attachPicker} onchange={onAttach} />
    {#if attachNote}<span class="attach-note" role="alert">{attachNote}</span>{/if}
  </div>
{/snippet}

{#snippet settings()}
  {#await loadSettings() then view}
    <view.default token={settingsToken!} owner={owner && !remoteKey} {phone} {app} {push} {spaces} machine={activeInfo} linked={paired} linkStates={probes} initialTab={settingsTab} onforget={forget} panels="Proyectos {leftWidth} px · revisión {rightWidth} px" onreset={resetWidths} ondisconnect={disconnect} />
  {/await}
{/snippet}

{#snippet homeNav(on: Section)}
  <nav class="pnav" aria-label="Principal">
    {#each sections as [s, label, icon]}
      <button class:on={on === s} aria-current={on === s ? "page" : undefined} onclick={() => go(home(s))}>
        <span class="pill"><Icon name={icon} size={20} />{#if s === "agents" && everyWaiting}<span class="app-badge waiting">{everyWaiting}</span>{/if}</span>{label}
      </button>
    {/each}
  </nav>
{/snippet}

{#snippet handle(side: Side, label: string)}
  {@const b = boundsOf(side)}
  <!-- A focusable separator with a value is a widget (WAI-ARIA window splitter), so it takes keys and the pointer. -->
  <!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
  <div
    class="handle"
    class:hot={dragging === side}
    role="separator"
    aria-orientation="vertical"
    aria-label={label}
    aria-valuenow={shown(side)}
    aria-valuemin={b.min}
    aria-valuemax={b.max}
    tabindex="0"
    onpointerdown={(e) => startResize(side, e)}
    onkeydown={(e) => resizeKey(side, e)}
  >
    {#if dragging === side}<span class="tip {side}">↔ {shown(side)} px · se guarda al soltar</span>{/if}
  </div>
{/snippet}

<style>
  /* The pairing-link screen (browser-phone T1): one card, no form, while the browser pairs itself. */

  /* A floating shell (hydro-floating S1): rounded panels on a glowing backdrop, an 8 px gutter between them, at the
     window's left and bottom edges, and under the left panel's top row (artboard 01); in the desktop app the panel
     climbs to the top edge instead (S14). */
  .shell { display: flex; height: calc(100dvh - var(--bar, 0px)); padding: 0 var(--gutter) var(--gutter) var(--gutter); background:
    radial-gradient(900px 600px at 12% 108%, color-mix(in srgb, var(--primary-container) 38%, transparent), transparent 70%),
    radial-gradient(800px 520px at 92% -8%, color-mix(in srgb, var(--secondary-container) 42%, transparent), transparent 70%),
    radial-gradient(700px 500px at 55% 55%, color-mix(in srgb, var(--on-primary) 18%, transparent), transparent 70%),
    var(--surface-lowest); }
  .shell.dragging { cursor: col-resize; user-select: none; }
  /* The brand tile (artboard 01 `.logo`): an 18 px gradient square with the mark on it, here and in the drawer. */
  .logo { width: 18px; height: 18px; border-radius: 5px; background: linear-gradient(135deg, var(--primary-container), var(--on-primary)); color: var(--on-primary-container); display: grid; place-items: center; flex: none; }
  .logo :global(svg) { width: 12px; height: 12px; }

  /* Every column is a floating panel with the thin panel edge; each leaves the gutter to its right, and the rail closes
     the row. */
  .drawer, .main, .panel, .rrail { background: var(--panel-bg); border: 1px solid var(--panel-line); border-radius: var(--r-sm); overflow: hidden; }
  .drawer, .main, .panel { margin-right: var(--gutter); }
  .main, .panel, .rrail { height: 100%; }
  /* The review panel is a column: its header, its scrolling list and its footer (Files) meet the panel's edges. */
  .panel { display: flex; flex-direction: column; min-height: 0; }
  /* The left column (Sidebar.svelte, lazy): the open panel or its 52 px rail, one gutter below the window's top edge
     as artboard 01 draws it; the panels to its right start at the top of their own row. */
  .drawer { flex-shrink: 0; display: flex; flex-direction: column; min-height: 0; margin-top: var(--gutter); }
  /* The desktop app's window is frameless: its title bar floats above the page (app.css pads #app for it) and the panel
     climbs over that row, so the brand row IS the bar's left end and no empty row is left at the top of the panel
     (sidebar-redesign S10, hydro-floating S14). */
  :global(.chrome) .drawer { margin-top: calc(-1 * var(--bar)); }

  /* Resize handles live inside the gutter: a 0 px flex item whose 8 px hit area covers the gap, so the panels stay a
     clean 8 px apart. The grip shows on hover, focus and drag. */
  .handle { position: relative; width: 0; flex: none; cursor: col-resize; touch-action: none; }
  .handle::before { content: ""; position: absolute; top: 0; bottom: 0; left: -4px; width: var(--gutter); }
  .handle::after { content: ""; position: absolute; top: 50%; left: -1px; width: 2px; height: 32px; margin-top: -16px; border-radius: 2px; background: var(--primary); opacity: 0; }
  .handle:hover::before, .handle.hot::before, .handle:focus-visible::before { background: color-mix(in srgb, var(--primary) 22%, transparent); }
  .handle:hover::after, .handle.hot::after, .handle:focus-visible::after { opacity: 1; }
  .handle:focus-visible { outline: none; }
  .tip { position: absolute; top: 50%; left: 12px; margin-top: -14px; white-space: nowrap; padding: 4px 8px; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface); font: 11.5px/18px var(--mono); box-shadow: 0 2px 6px rgba(0, 0, 0, 0.4); z-index: 5; pointer-events: none; }
  .tip.right { left: auto; right: 12px; }

  /* Center */
  .main { display: flex; flex-direction: column; min-width: 0; min-height: 0; flex: 1; }
  /* The narrow window's context bar over the centre; the console frame below it has no status line of its own. */
  .ctxbar { flex: none; }
  /* The tab strip (lazy TabStrip.svelte) and the file tab's breadcrumbs keep their height while they load. */
  .strip-wait { height: var(--title-h); flex: none; background: transparent; }
  :global(.titlebar) .strip-wait { flex: 1; height: 100%; background: transparent; border-bottom: 0; }
  .phone .strip-wait { height: 44px; }
  div.error { background: var(--closed-bg); color: var(--error); padding: 4px 10px; margin: 6px 6px 0; border-radius: var(--r-xs); font-size: 12px; }
  .viewport { position: relative; flex: 1; min-height: 0; container-type: inline-size; }
  .layer { position: absolute; inset: 0; }
  .fileon { display: flex; flex-direction: column; }
  .fbody { position: relative; flex: 1; min-height: 0; }
  .cstatus { position: absolute; inset: 0 0 auto; height: var(--row); }
  /* The 32 px context bar sits inside the console frame on a wide window only; under it is the terminal, then a file
     or review tab over both. */
  .shell.wide .layer.con { top: var(--row); }
  .layer.reviewon { display: flex; flex-direction: column; background: var(--surface-lowest); }
  .shell.wide .layer.reviewon { top: var(--row); }
  /* Key bar (artboard 03): 40×36 keys, 4 px gaps, essential keys first. */
  .keys { display: none; align-items: center; gap: 4px; min-height: var(--p-keys); padding: 4px 4px calc(4px + env(safe-area-inset-bottom)); background: var(--surface-container); border-top: var(--hair); overflow-x: auto; scrollbar-width: none; flex: none; }
  /* Over the project's bottom navigation the nav owns the safe area, so the key bar does not pad it a second time. */
  .keys.above-nav { padding-bottom: 4px; }
  .keys button { flex: none; height: 36px; min-width: 40px; padding: 0 8px; border-radius: var(--r-sm); background: var(--surface-highest); display: grid; place-items: center; font: 500 13px var(--mono); }
  .keys .kbd { background: var(--primary-container); color: var(--on-primary-container); }
  .keys .kbd.on { background: var(--primary); color: var(--on-primary); }
  .keys button:disabled { opacity: 0.5; }
  .keys .attach-note { flex: none; align-self: center; font-size: 12px; color: var(--error); white-space: nowrap; }

  /* The right column: the Revisión rail at the far right, its panel to the left. */
  .rrail { width: var(--rail); flex: none; display: flex; flex-direction: column; min-height: 0; }

  /* Windows narrower than the three columns: same panel and rail, review views replace the console. */
  @media (pointer: coarse) { .keys { display: flex; } }

  /* Phones: machines → projects → project, each screen with a top bar and a bottom navigation (artboard 03); nothing in
     it scrolls the page. The phone screens sit on the same glowing backdrop as the desktop shell (artboard 08), never on
     a flat tone. */
  /* The phone shell is the window the browser reports and pads itself with the four safe areas: a long-press notch
     in landscape, and the home indicator at the bottom. It used to draw under the status bar too
     (`black-translucent`, browser-phone L15), which iOS 26+ answers with its own blur over the page and a layout box
     short of the screen (L18), so index.html no longer asks for it. Its height is the keyboard's (`--vh`,
     keyboard.ts) or, with no keyboard, the window's own `100dvh`: an installed app's `innerHeight` is short of what
     its screen shows, and a shell measured from it left a strip at the bottom. */
  .phone { display: flex; flex-direction: column; height: calc(var(--vh, 100dvh) - var(--bar, 0px)); padding-left: env(safe-area-inset-left); padding-right: env(safe-area-inset-right); overflow: hidden; background:
    radial-gradient(600px 420px at 12% 108%, color-mix(in srgb, var(--primary-container) 38%, transparent), transparent 70%),
    radial-gradient(520px 380px at 92% -8%, color-mix(in srgb, var(--secondary-container) 42%, transparent), transparent 70%),
    var(--surface-lowest); }
  /* The installed app is the window the page measured (`--win`, keyboard.ts): an iPhone home-screen app measured a
     402 × 812 window under a 402 × 874 screen (browser-phone L21), where `100vh` is the screen and put the bottom nav
     62 px off it (L22), and `dvh` may still arrive unsettled on a cold start (L18). */
  /* iOS 26+ blurs the top edge of an installed web app on its own: on the owner's iPhone the band reached ~80 pt from
     the screen's top, ~18 pt into the window, and blurred the header's title while its subtitle stayed sharp (L22). The
     installed app's top bar starts 24 px lower, so nothing to read sits under that band. */
  @media (display-mode: standalone), (display-mode: fullscreen) {
    .phone { height: calc(var(--vh, var(--win, 100dvh)) - var(--bar, 0px)); }
    .ptop { padding-top: calc(env(safe-area-inset-top) + 24px); min-height: calc(var(--p-top-compact) + env(safe-area-inset-top) + 24px); }
  }
  /* The compact phone header (hydro-floating S13): 44 px, a 15 px one-line title with ellipsis, an 11.5 px subtitle
     and 34 px back/menu buttons. */
  .ptop { display: flex; align-items: center; gap: 2px; min-height: calc(var(--p-top-compact) + env(safe-area-inset-top)); padding: env(safe-area-inset-top) 6px 0 2px; border-bottom: var(--hair); flex: none; min-width: 0; }
  .ptop > .logo { margin: 0 2px 0 4px; }
  .ptop .t { flex: 1; min-width: 0; display: flex; flex-direction: column; padding-left: 4px; }
  .ptop .t.gap { margin-left: 4px; }
  .ptop .t b { font-size: 15px; font-weight: 600; line-height: 19px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ptop .t > span { font-size: 11.5px; line-height: 15px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ptop .icon-btn { width: 34px; height: 34px; border-radius: var(--r-xs); }
  .dot.off { background: var(--outline); }
  .pbody { flex: 1; min-height: 0; position: relative; display: flex; flex-direction: column; }
  .pbody > .viewport { flex: 1; }
  .viewport.scroll { overflow: auto; }
  /* The floating phone bar (artboard 08 `.pnav`): 64 px of a translucent tone, an 11.5 px label under the icon and a
     52x28 pill behind the section on screen. */
  .pnav { display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; min-height: calc(var(--p-nav-h) + env(safe-area-inset-bottom)); padding: 0 0 env(safe-area-inset-bottom); background: var(--p-nav-bg); border-top: var(--hair); flex: none; }
  .pnav button { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px; padding: 0; background: transparent; border-radius: 0; font-size: 11.5px; line-height: 15px; font-weight: 400; color: var(--outline); }
  .pnav button:hover, .pnav button:active { box-shadow: none; }
  .pnav .pill { position: relative; width: 52px; height: 28px; border-radius: var(--r-full); display: grid; place-items: center; }
  .pnav .app-badge { top: -4px; right: 2px; }
  .pnav .on { color: var(--on-surface); }
  .pnav .on .pill { background: var(--row-on); color: var(--primary); }
  .phone .keys { display: flex; }
</style>
