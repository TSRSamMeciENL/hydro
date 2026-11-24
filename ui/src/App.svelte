<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { api, clearToken, credentials, errorMessage, eventsSocketUrl, forgetOrigin, initToken, remote, saveToken, Unauthorized, useOrigin, type AgentInfo, type GitStatus, type Space } from "./lib/api";
  import { activityLine, applyAgent, connectEvents, consoleFromHash, desktopChrome, desktopClient, mobileClient, pollEvery, pushToast, showsToast, type AgentEvent, type DaemonEvent, type Toast } from "./lib/events";
  import { bounds, clampWidth, DEFAULTS, dragWidth, keyResize, loadCollapsed, loadPanelTab, loadWidths, RAIL, RAIL_ICON, saveCollapsed, saveWidth, tabClick, type Side, type View } from "./lib/panels";
  import { closeCenterTab, focusOnPick, loadCenter, NO_FILES, openCenterFile, pickCenterConsole, pruneCenter, pruneDismissed, saveCenter, waitingBanner, type Banner, type CenterFiles, type CenterState } from "./lib/tabs";
  import { byProject } from "./lib/agents";
  import { back, backTo, depth, home, leadAgent, loadNav, machineProjects, project, projectDetail, projectLine, reconcile, saveNav, withTab, type Nav, type ProjectTab, type Section } from "./lib/mobile";
  import {
    CURRENT,
    currentMachine,
    homeSubtitle,
    loadPaired,
    machineAgents,
    machineDetail,
    machineIcon,
    machineList,
    machineState,
    machineStatus,
    pairedMachine,
    savePaired,
    type AgentRef,
    type Machine,
    type MachineInfo,
    type MachineState,
    type PairedEntry,
  } from "./lib/machines";
  import Sheet from "./lib/Sheet.svelte";
  import Sprite from "./lib/Sprite.svelte";
  import Icon from "./lib/Icon.svelte";
  import AgentIcon from "./lib/AgentIcon.svelte";
  import { agentLook, waitingText } from "./lib/agentState";
  // Review modes load on first use, so opening a console only downloads the terminal.
  const loadFiles = () => import("./lib/Files.svelte");
  const loadChanges = () => import("./lib/Changes.svelte");
  const loadPulls = () => import("./lib/Pulls.svelte");
  const loadHistory = () => import("./lib/History.svelte");
  const views: [View, string, string][] = [
    ["files", "Files", "i-files"],
    ["changes", "Changes", "i-diff"],
    ["history", "History", "i-history"],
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
  const loadSignIn = () => import("./lib/SignIn.svelte");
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
  import Terminal from "./lib/Terminal.svelte";

  let token = $state<string | null>(initToken());
  /** Inside the desktop app (`?client=desktop`, kept for the session), which shows agent notifications natively. */
  const client = desktopClient(new URL(location.href), sessionStorage);
  if (client.clean) history.replaceState(null, "", client.clean);
  /** The Android app: no machine serves it, so no sign-in and only paired machines; the phone layout always. */
  const app = mobileClient(location, window, sessionStorage);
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
  let error = $state<string | null>(null);
  let drawerOpen = $state(false);
  let creating = $state(false);
  let terminal = $state<ReturnType<typeof Terminal> | null>(null);
  /** Phones and narrow windows: one view at a time. */
  let mode = $state<"terminal" | View>("terminal");
  /** What the center shows instead of the console. */
  let page = $state<"console" | "processes">("console");
  /** Desktop: Settings is a large modal over whatever is on screen. */
  let settingsOpen = $state(false);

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
  /** File-type icons for those tabs, loaded with the first one; the plain file icon until then. */
  let fileIcon = $state<(path: string) => string>(() => "f-file");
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
  let navMachine = $derived.by(() => {
    const n = nav;
    return n.screen === "home" ? null : (machines.find((m) => m.id === n.machine) ?? null);
  });
  /** On a paired machine's screens the phone talks to that machine with its key; everywhere else, to this one. */
  let remoteKey = $derived.by(() => {
    const n = nav;
    if (!phone || n.screen === "home") return null;
    for (const e of paired) if (e.device_id === n.machine) return e.key;
    return null;
  });
  let session = $derived(remoteKey ?? token);
  /** The key of the last machine the phone was in: its Settings screen sits at the home level, where `session` is the
   * serving daemon's token (absent in the Android app, which no machine serves). */
  let lastKey = $state<string | null>(null);
  $effect(() => {
    if (session) lastKey = session;
  });
  /** Settings changes the preference of the machine in scope (on the app, the last one or its only paired machine). */
  let settingsToken = $derived(session ?? lastKey ?? paired[0]?.key ?? null);
  let branches = $state<Record<string, string | null>>({});
  let menu = $state<"machine" | "project" | null>(null);
  let review = $state<"changes" | "prs">("changes");
  /** The phone keyboard is up while the console's keyboard field has focus; the bottom navigation steps aside. */
  let typing = $state(false);
  const sections: [Section, string, string][] = [
    ["machines", "Machines", "i-home"],
    ["agents", "Agents", "i-agent"],
    ["alerts", "Alerts", "i-bell"],
    ["settings", "Settings", "i-tune"],
  ];
  const projectTabs: [ProjectTab, string, string][] = [
    ["consoles", "Consoles", "i-terminal"],
    ["agents", "Agents", "i-agent"],
    ["review", "Review", "i-diff"],
    ["files", "Files", "i-files"],
    ["history", "History", "i-history"],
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

  // Branch names for the project rows, fetched when the projects screen shows or the list of spaces changes.
  let spaceKey = $derived(spaces.map((s) => s.id).join("\n"));
  $effect(() => {
    if (!phone || nav.screen !== "projects" || !spaceKey) return;
    const ids = spaceKey.split("\n");
    untrack(() => loadBranches(ids));
  });

  async function loadBranches(ids: string[]) {
    if (!session) return;
    const t = session;
    const found = await Promise.all(ids.map((id) => api<GitStatus>(t, "GET", `/spaces/${id}/git/status`).then((s) => s.branch, () => null)));
    branches = { ...branches, ...Object.fromEntries(ids.map((id, i) => [id, found[i]])) };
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
      shownSession = s;
      spaces = [];
      branches = {};
      activeSpaceId = null;
      activeConsoleId = null;
      error = null;
      reachable = true;
      if (s) refresh();
    });
  });

  async function probeAll(list: PairedEntry[]) {
    const found = await (await import("./lib/probe")).probeAll(list, (k) => api<Space[]>(k, "GET", "/spaces").catch(() => null));
    probes = { ...probes, ...Object.fromEntries(found) };
  }

  // Paired machines are asked how they are while the machines screen shows, every 10 s.
  let pairedIds = $derived(paired.map((e) => e.device_id).join("\n"));
  $effect(() => {
    if (!phone || nav.screen !== "home" || !pairedIds) return;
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

  async function forget(m: Machine) {
    const entry = paired.find((e) => e.device_id === m.id);
    if (!entry) return;
    if (!(await ask((d) => d.forgetMachine(m.name)))) return;
    await native?.forget(entry);
    forgetOrigin(entry.key);
    paired = (await import("./lib/probe")).removePaired(paired, entry.device_id);
    savePaired(localStorage, paired);
    const { [entry.device_id]: _, ...rest } = probes;
    probes = rest;
    menu = null;
    goBack();
  }

  /** Widths as the user left them; what is shown is clamped to the current window. */
  let widths = $state(loadWidths(localStorage));
  let viewport = $state(window.innerWidth);
  let leftWidth = $derived(clampWidth("left", widths.left, viewport, bounds("right", viewport, 0).min));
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
    if (center[spaceId]?.file) setCenter(spaceId, pickCenterConsole(center[spaceId]));
    mode = "terminal";
    page = "console";
    creating = false;
    focusConsole();
  }

  function pickConsole(id: string | null) {
    activeConsoleId = id;
    if (strip.file) setCenter(activeSpaceId, pickCenterConsole(strip));
    focusConsole();
  }

  function setCenter(spaceId: string | null, c: CenterFiles) {
    if (!spaceId) return;
    center = { ...center, [spaceId]: c };
    saveCenter(localStorage, center);
  }

  /** A file picked in the explorer (desktop): a center tab next to the consoles. */
  function openFile(path: string) {
    setCenter(activeSpaceId, openCenterFile(strip, path));
    mode = "terminal";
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
  $effect(() => {
    if (strip.files.length) import("./lib/fileIcons").then((m) => (fileIcon = m.fileIcon));
  });
  let banner = $derived(consoleShown ? waitingBanner(activeSpace, fileOn ? null : activeConsoleId, dismissed) : null);
  let activeAgent = $derived(activeSpace?.consoles.find((c) => c.id === activeConsoleId)?.agent ?? null);
  const agentsOf = (s: Space) => s.consoles.filter((c) => c.agent);
  /** Hook health texts, loaded once the daemon reports it (older daemons do not). */
  let hooks = $state<typeof import("./lib/hooks") | null>(null);
  $effect(() => {
    if (!hooks && allAgents.some((a) => a.agent.hooks)) import("./lib/hooks").then((m) => (hooks = m));
  });
  /** "Claude Code: waiting for you", what its hooks said it does and how long ago, and whether its hooks report. */
  const agentTip = (a: AgentInfo, now: number, id: string) =>
    [`${a.label}: ${agentLook(a.state).words}${a.source === "hook" ? " (reported by the agent)" : ""}`, activityLine(a.activity, now), hooks?.tip(a, id, now)].filter(Boolean).join("\n");
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  /** Every agent in every space, the ones waiting for you first. */
  let allAgents = $derived(machineAgents(spaces));
  let waitingCount = $derived(spaces.reduce((n, s) => n + s.consoles.filter((c) => c.agent?.state === "waiting").length, 0));
  /** Agents waiting on the paired machines, as their last answer said. */
  let pairedWaiting = $derived(
    Object.values(probes).reduce((n, p) => n + (p.spaces ? machineAgents(p.spaces).filter((a) => a.agent.state === "waiting").length : 0), 0),
  );
  /** Waiting on every machine; on a linked machine's screens its spaces are already among the probes'. */
  let everyWaiting = $derived((remoteKey ? 0 : waitingCount) + pairedWaiting);

  // Agents waiting for you show up in the browser tab title.
  $effect(() => {
    document.title = waitingCount ? `(${waitingCount}) Hydro` : "Hydro";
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
        const m = navMachine;
        if (m) probes = { ...probes, [m.id]: { state: "revoked", info: probes[m.id]?.info ?? null, spaces: null } };
        error = (await import("./lib/probe")).revokedText(m?.name);
      } else {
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
      if (token) reachable = false;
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
    if (!consoles.some((c) => c.id === activeConsoleId)) activeConsoleId = consoles.at(-1)?.id ?? null;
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
    const stops = untrack(() => keys.map((k) => connectEvents(eventsSocketUrl(k), (e) => onEvent(k, e), (up) => setLive(k, up))));
    return () => stops.forEach((stop) => stop());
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
    if (e.type === "notify") {
      import("./lib/alerts").then((a) => (alerts = a.recordAlert(localStorage, { ...e, machine, at: Date.now() })));
      if (showsToast({ desktop: client.desktop, visible: document.visibilityState === "visible", phone, current: machine === CURRENT })) showToast({ ...e, id: ++toastId, machine });
      return;
    }
    const probe = probes[machine];
    if (probe?.spaces) probes = { ...probes, [machine]: { ...probe, spaces: applyAgent(probe.spaces, e) } };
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
    land();
  }

  /** Opens the pending console once the spaces on screen belong to its machine and list it. */
  function land() {
    const p = pending;
    const s = p && spaces.find((s) => s.consoles.some((c) => c.id === p.id));
    if (!p || !s || p.machine !== (remoteKey ? navMachine?.id : CURRENT)) return;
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
    activeSpaceId = id;
    activeConsoleId = spaces.find((s) => s.id === id)?.consoles.at(-1)?.id ?? null;
    drawerOpen = false;
    focusConsole();
  }

  function openPage(p: "processes") {
    page = page === p ? "console" : p;
    creating = false;
    drawerOpen = false;
  }

  function openSettings() {
    settingsOpen = true;
    creating = false;
    drawerOpen = false;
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

  async function newConsole() {
    const s = activeSpace;
    // Windows or WSL, asked only on machines with WSL (lib/consoleKind, in the lazy dialog chunk).
    const body = s && (await (await loadDialog()).consoleKind(session!, s));
    if (!body) return;
    const c = await call<{ id: string }>("POST", `/spaces/${s.id}/consoles`, body);
    await refresh();
    if (c) activeConsoleId = c.id;
  }

  async function closeConsole(id: string) {
    closeTab({ console: id });
    await call("DELETE", `/consoles/${id}`);
    await refresh();
  }

  let copied = $state(false);
  /** A click on the project path beside the console tabs copies it. */
  function copyPath(path: string) {
    navigator.clipboard?.writeText(path).then(() => {
      copied = true;
      setTimeout(() => (copied = false), 1500);
    }, () => {});
  }

  function dismissBanner(id: string) {
    dismissed = new Set([...dismissed, id]);
  }

  /** A token from the sign-in screen: typed, or the key of a pairing with the machine serving the UI. */
  function signIn(t: string) {
    saveToken(t);
    token = t;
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
      else attachNote = "Image sent; its console is no longer open";
    } catch (e) {
      attachNote = errorMessage(e);
    } finally {
      attaching = false;
      if (attachNote) setTimeout(() => (attachNote = null), 6000);
      if (attachPicker) attachPicker.value = "";
    }
  }

  onMount(() => {
    refresh();
    loadMachine();
    loadOwner();
    openFromHash();
    // Sprite symbols only lazy views use (public/sprite-lazy.svg), kept out of the first load like fileIcons.ts.
    fetch("sprite-lazy.svg").then((r) => (r.ok ? r.text() : "")).then((svg) => svg && document.body.insertAdjacentHTML("beforeend", svg), () => {});
    // The shell follows what the phone keyboard leaves visible.
    if (touch || app) import("./lib/keyboard").then((k) => k.followViewport(window, document.documentElement));
    if (app)
      import("./lib/native").then((n) => (native = n.start(window, localStorage, { paired: () => paired, open: reveal, push: (on) => (push = on), api })));
    const clock = setInterval(() => (now = Date.now()), 15_000);
    const onResize = () => (viewport = window.innerWidth);
    window.addEventListener("resize", onResize);
    window.addEventListener("popstate", onPopState);
    window.addEventListener("hashchange", openFromHash);
    return () => {
      clearInterval(clock);
      window.removeEventListener("resize", onResize);
      window.removeEventListener("popstate", onPopState);
      window.removeEventListener("hashchange", openFromHash);
    };
  });
</script>

<Sprite />
{#if chrome}
  {#await loadTitleBar() then bar}
    <bar.default {error}>{#if token && !phone && activeSpace && consoleShown}{@render consoleTabs(activeSpace)}{/if}</bar.default>
  {/await}
{/if}
{#if !token && !app}
  {#await loadSignIn() then view}<view.default onsignin={signIn} />{/await}
{:else if phone}
  <div class="phone">
    {#if linking}
      {#await loadLink() then view}
        <view.default url={linking.url} {app} onlinked={linked} oncancel={() => (linking = null)} />
      {/await}
    {:else if nav.screen === "project" && activeSpace}
      {@const tab = nav.tab}
      {@const here = activeSpace}
      {@const agent = tab === "consoles" ? activeAgent : null}
      <header class="ptop">
        <button class="icon-btn" aria-label="Back to projects" onclick={goBack}><Icon name="i-back" /></button>
        {#if agent}<AgentIcon kind={agent.kind} label={agent.label} state={agent.state} size={24} />{/if}
        <span class="t" class:gap={!!agent}>
          <b>{agent ? agent.label : tab === "consoles" ? here.name : projectTabs.find(([t]) => t === tab)?.[1]}</b>
          <span>{projectLine(navMachine?.name, here.name)}{agent?.activity ? ` · ${activityLine(agent.activity, now)}` : ""}</span>
        </span>
        {#if agent?.state === "waiting"}
          <button class="chip status waiting" onclick={() => terminal?.focus()}><span class="dot waiting"></span>Needs you</button>
        {:else if agent}
          <span class="chip status {agent.state}"><span class="dot {agent.state}"></span>{agentLook(agent.state).label}</span>
        {/if}
        {#if tab === "review"}
          <div class="segmented">
            <button class:on={review === "changes"} onclick={() => (review = "changes")}>Changes</button>
            <button class:on={review === "prs"} onclick={() => (review = "prs")}>PRs</button>
          </div>
        {/if}
        <button class="icon-btn" aria-label="Project menu" onclick={() => (menu = "project")}><Icon name="i-more" /></button>
      </header>
      {#if error}<div class="error">{error}</div>{/if}
      <div class="pbody">
        {#if tab === "consoles"}
          {#if here.consoles.length}{@render consoleTabs(here)}{/if}
          {#if banner && !banner.active}{@render bannerBar(banner)}{/if}
          <div class="viewport" onfocusin={(e) => (typing = touch && e.target instanceof HTMLTextAreaElement)} onfocusout={() => (typing = false)}>
            {#if activeConsoleId}
              {@render terminalView()}
            {:else}
              <div class="placeholder"><button class="btn tonal" onclick={newConsole}><Icon name="i-add" size={18} />Open a console in {here.name}</button></div>
            {/if}
          </div>
          {#if activeConsoleId}{@render keyBar()}{/if}
        {:else if tab === "agents"}
          <div class="viewport">
            {#await loadAgents() then view}
              <view.default {machines} {spaces} {probes} {now} onopen={reveal} />
            {/await}
          </div>
        {:else}
          {#key `${tab}:${review}`}
            {#await loaders[tab === "review" ? review : tab]()}
              <div class="placeholder">Loading…</div>
            {:then view}
              <div class="viewport"><view.default token={session!} space={here} compact={true} /></div>
            {:catch e}
              <div class="alert">{errorMessage(e)}</div>
            {/await}
          {/key}
        {/if}
      </div>
      {#if !typing}
        <nav class="pnav" aria-label="Project">
          {#each projectTabs as [t, label, icon]}
            {@const waits = t === "consoles" ? here.consoles.filter((c) => c.agent?.state === "waiting").length : 0}
            <button class:on={tab === t} aria-current={tab === t ? "page" : undefined} onclick={() => go(withTab(nav, t))}>
              <span class="pill"><Icon name={icon} />{#if waits}<span class="app-badge waiting">{waits}</span>{/if}</span>{label}
            </button>
          {/each}
        </nav>
      {/if}
      {#if menu === "project"}
        <Sheet title={here.name} onclose={() => (menu = null)}>
          <p class="sheet-sub">{here.cwd}</p>
          <button class="opt" onclick={() => { go(withTab(nav, "consoles")); newConsole(); }}><Icon name="i-add" /><span class="tx"><b>New console</b><span>A shell in this project</span></span></button>
          <button class="opt danger" onclick={() => deleteSpace(here)}><Icon name="i-close" /><span class="tx"><b>Delete project</b><span>Closes its {plural(here.consoles.length, "console")}</span></span></button>
        </Sheet>
      {/if}
    {:else if nav.screen === "projects" && navMachine}
      {@const m = navMachine}
      {@const waitingAgent = allAgents.find((a) => a.agent.state === "waiting")}
      {@const look = machineState(!m.current && probes[m.id]?.state === "revoked" ? "revoked" : reachable ? "online" : "offline")}
      <header class="ptop">
        <button class="icon-btn" aria-label="Back to machines" onclick={goBack}><Icon name="i-back" /></button>
        <span class="t"><b>{m.name}</b><span><span class="dot {look.dot}"></span> {look.text}{m.os ? ` · ${m.os}` : ""}</span></span>
        <button class="icon-btn" aria-label="Machine menu" onclick={() => (menu = "machine")}><Icon name="i-more" /></button>
      </header>
      {#if error}<div class="error">{error}</div>{/if}
      <div class="pbody">
        <div class="pscroll">
          {#if waitingAgent}
            <div class="mini">
              <AgentIcon kind={waitingAgent.agent.kind} label={waitingAgent.agent.label} size={24} />
              <span class="tx"><b>{waitingText(waitingAgent.agent)}</b><span>{waitingAgent.space.name} · {waitingAgent.console.title}</span></span>
              <button class="btn filled sm reply" onclick={() => openAgent(waitingAgent)}>Reply</button>
            </div>
          {/if}
          <div class="ph label-s">PROJECTS · {spaces.length}</div>
          {#each spaces as s (s.id)}
            {@const lead = leadAgent(s)}
            {@const branch = branches[s.id] ?? null}
            <button class="proj" onclick={() => go(project(m.id, s.id))} title={s.cwd}>
              <Icon name={branch ? "f-git" : "f-folder"} size={24} />
              <span class="tx"><b>{s.name}</b><span>{lead?.activity?.text || projectDetail(branch, s.consoles.length)}</span></span>
              {#if lead}<AgentIcon kind={lead.kind} label={lead.label} state={lead.state} />{/if}
              <Icon name="i-chev" size={18} />
            </button>
          {:else}
            <p class="hint">No projects yet. Open a project folder to start.</p>
          {/each}
        </div>
        <button class="fab" onclick={() => (creating = true)}><Icon name="i-add" />Project</button>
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
            onforget={() => forget(m)}
            onopen={(s: string, c: string) => { go(project(m.id, s)); openConsole(s, c); }}
            onchange={refresh}
          />
        {/await}
      {/if}
    {:else}
      {@const section = nav.screen === "home" ? nav.section : "machines"}
      <header class="ptop">
        <span class="logo"><Icon name="i-hydro" size={18} /></span>
        <span class="t gap"><b>Hydro</b><span>{homeSubtitle(machines.length, everyWaiting)}</span></span>
      </header>
      {#if error && section !== "settings"}<div class="error">{error}</div>{/if}
      <div class="pbody">
        {#if section === "machines"}
          <div class="pscroll">
            <div class="ph label-s">MACHINES</div>
            {#each machines as m (m.id)}
              {@const probe = m.current ? null : probes[m.id]}
              {@const st = m.current ? (reachable ? "online" : "offline") : (probe?.state ?? "checking")}
              {@const look = machineState(st)}
              {@const mine = m.current ? spaces : (probe?.spaces ?? [])}
              {@const status = st === "online" ? machineStatus(mine) : null}
              {@const crew = machineAgents(mine)}
              <button class="mach" class:off={st !== "online"} onclick={() => go(machineProjects(m.id))}>
                <span class="hd">
                  <span class="os"><Icon name={machineIcon(m)} /></span>
                  <span class="tx"><b>{m.name}</b><span>{machineDetail(m)}</span></span>
                  <span class="state" class:online={st === "online"} class:bad={st === "revoked"}><span class="dot {look.dot}"></span>{look.text}</span>
                </span>
                {#if status}
                  <span class="ft">
                    <span class="stack">{#each crew.slice(0, 6) as a (a.console.id)}<AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} />{/each}</span>
                    <span class="grow act">{crew[0]?.agent.activity?.text ?? ""}</span>
                    <span class="chip status {status.tone}"><span class="dot {status.tone}"></span>{status.text}</span>
                  </span>
                {/if}
              </button>
            {/each}
            <button class="btn tonal linkbtn" onclick={() => (linking = { url: "" })}><Icon name="i-add" size={18} />{machines.length ? "Link a machine" : "Link your first machine"}</button>
          </div>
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
  <div class="shell" class:wide class:drawer-open={drawerOpen} class:dragging={dragging !== null}>
    <nav class="drawer" aria-label="Spaces and agents" style:width={wide ? `${leftWidth}px` : null}>
      <div class="brand">
        <span class="logo"><Icon name="i-hydro" size={18} /></span>
        <span class="title-m">Hydro</span>
        <span class="conn" title={error ? `Error: ${error}` : "Connected"}><span class="dot {error ? 'error' : 'done'}"></span>{location.hostname}</span>
      </div>
      <button class="btn tonal new" onclick={() => { creating = true; drawerOpen = false; }}>
        <Icon name="i-add" size={18} />Open project
      </button>
      <div class="section label-s on-variant">SPACES</div>
      <ul class="spaces">
        {#each spaces as space (space.id)}
          <li>
            <button class="nav-item" class:active={space.id === activeSpaceId && page === "console"} onclick={() => selectSpace(space.id)} title={space.cwd}>
              <Icon name="f-git" size={24} />
              <span class="text"><b>{space.name}</b><span>{plural(space.consoles.length, "console")}</span></span>
              <span class="stack">
                {#each agentsOf(space) as c (c.id)}<AgentIcon kind={c.agent!.kind} label={c.agent!.label} state={c.agent!.state} />{/each}
              </span>
            </button>
            <button class="icon-btn sm del" title="Delete space" aria-label="Delete space {space.name}" onclick={() => deleteSpace(space)}><Icon name="i-close" size={16} /></button>
          </li>
        {:else}
          <li class="empty">No spaces yet. Open a project folder to start.</li>
        {/each}
      </ul>
      <div class="divider"></div>
      <div class="section label-s on-variant">AGENTS{allAgents.length ? ` · ${allAgents.length}` : ""}</div>
      <div class="agents">
        {#each byProject(allAgents) as p (p.space.id)}
          <div class="pj label-s">{p.space.name}</div>
          {#each p.agents as a (a.console.id)}
          <button
            class="nav-item compact"
            class:active={a.console.id === activeConsoleId && onConsole}
            onclick={() => { openConsole(a.space.id, a.console.id); drawerOpen = false; }}
            title="{agentTip(a.agent, now, a.console.id)}
{a.space.name} / {a.console.title}"
          >
            <AgentIcon kind={a.agent.kind} label={a.agent.label} state={a.agent.state} size={24} />
            <span class="text" class:nohooks={hooks?.silent(a.agent, a.console.id, now)}><b>{a.agent.label}</b><span>{a.agent.activity?.text ?? a.console.title}</span></span>
            <span class="chip status {a.agent.state}"><span class="dot {a.agent.state}"></span>{agentLook(a.agent.state).label}</span>
          </button>
          {/each}
        {:else}
          <p class="hint">Agents you start in a Hydro console (gentle-shell, claude, codex…) show up here.</p>
        {/each}
      </div>
      <div class="bottom">
        <div class="divider"></div>
        <button class="nav-item compact" class:active={page === "processes"} onclick={() => openPage("processes")}>
          <Icon name="i-cpu" />
          <span class="text"><b>Processes</b><span>{plural(spaces.reduce((n, s) => n + s.consoles.length, 0), "console")}</span></span>
        </button>
        <button class="nav-item compact" class:active={settingsOpen} onclick={openSettings}>
          <Icon name="i-tune" />
          <span class="text"><b>Settings</b><span>{owner ? "Panels, connection, devices" : "Panels, connection"}</span></span>
        </button>
      </div>
    </nav>
    {#if wide}
      {@render handle("left", "Resize spaces panel")}
    {/if}
    <button class="scrim" aria-label="Close menu" onclick={() => (drawerOpen = false)}></button>

    <section class="main">
      <!-- The project's name and path sit beside the console tabs; this row only switches views in narrow windows. -->
      {#if activeSpace && !wide && onConsole}
        <header class="appbar">
          <div class="segmented modes">
            <button class:on={mode === "terminal"} onclick={() => (mode = "terminal")}>Terminal</button>
            {#each views as [v, label]}
              <button class:on={mode === v} onclick={() => openView(v)}>{label}</button>
            {/each}
          </div>
        </header>
      {/if}
      {#if activeSpace && consoleShown && !chrome}{@render consoleTabs(activeSpace)}{/if}
      {#if error}<div class="error">{error}</div>{/if}
      {#if banner}{@render bannerBar(banner)}{/if}
      <div class="viewport" class:card={wide && onConsole && !!(activeConsoleId || fileOn)}>
        {#if page === "processes"}
          {#await loadProcesses() then view}
            <view.default token={token!} onopen={openConsole} onchange={refresh} {spaces} live={!!token && !!live[token]} />
          {/await}
        {:else if activeSpace && !wide && mode !== "terminal"}
          {#await loaders[mode]()}
            <div class="placeholder">Loading…</div>
          {:then view}
            <view.default token={token!} space={activeSpace} compact={narrowScreen} onopen={openFile} opened={strip} />
          {:catch e}
            <div class="alert">{errorMessage(e)}</div>
          {/await}
        {:else if activeConsoleId}
          <!-- Kept running under a file tab; inert so typing never reaches the hidden console. -->
          <div class="layer" inert={!!fileOn}>{@render terminalView()}</div>
        {:else if activeSpace}
          <div class="placeholder"><button class="btn tonal" onclick={newConsole}><Icon name="i-add" size={18} />Open a console in {activeSpace.name}</button></div>
        {:else}
          <div class="placeholder"><button class="btn tonal" onclick={() => (creating = true)}><Icon name="i-add" size={18} />Open a project folder</button></div>
        {/if}
        {#if fileOn && activeSpace}
          <div class="layer">
            {#await loadFileTab() then view}
              <view.default token={token!} spaceId={activeSpace.id} path={fileOn} onopen={openFile} onback={() => pickConsole(activeConsoleId)} />
            {/await}
          </div>
        {/if}
      </div>
      {#if activeConsoleId && consoleShown && !fileOn}{@render keyBar()}{/if}
    </section>

    {#if wide}
      {#if !collapsed}{@render handle("right", "Resize review panel")}{/if}
      <aside class="panel" class:collapsed aria-label="Review" style:width="{collapsed ? RAIL : rightWidth}px">
        <div class="ptabs" role="tablist" aria-label="Review" aria-orientation={collapsed ? "vertical" : "horizontal"}>
          {#each views as [v, label, icon]}
            {@const open = panel === v && !collapsed}
            <button
              class="ptab"
              class:on={open}
              role="tab"
              aria-selected={panel === v}
              aria-expanded={panel === v ? !collapsed : undefined}
              title={open ? `Collapse panel (${label})` : collapsed ? `Show ${label}` : label}
              onclick={() => pickTab(v)}
            >
              <span class="pill"><Icon name={icon} size={collapsed ? RAIL_ICON : 20} /></span>{label}
            </button>
          {/each}
        </div>
        {#if !collapsed}
          <div class="panel-body">
            {#if activeSpace}
              {#key panel}
                {#await loaders[panel]()}
                  <div class="placeholder">Loading…</div>
                {:then view}
                  <view.default token={token!} space={activeSpace} compact={rightWidth < 760} onopen={openFile} opened={strip} />
                {:catch e}
                  <div class="alert">{errorMessage(e)}</div>
                {/await}
              {/key}
            {:else}
              <div class="placeholder">Open a project to review its files and changes here.</div>
            {/if}
          </div>
        {/if}
      </aside>
    {/if}
    {#if creating}{@render openProject(location.hostname)}{/if}
    {#if settingsOpen}
      <Sheet title="Settings" dialog large onclose={closeSettings}>{@render settings()}</Sheet>
    {/if}
  </div>
{/if}

{#if token && toasts.length}
  {#await loadToasts() then view}
    <view.default {toasts} {phone} onopen={(t: Toast) => { dropToast(t.id); reveal(t.machine, t.console_id); }} ondismiss={dropToast} />
  {/await}
{/if}

{#snippet openProject(machine: string)}
  <Sheet title="Open project" dialog onclose={closeCreating}>
    {#await loadNewSpace() then view}
      <view.default token={session!} {machine} oncreated={spaceCreated} oncancel={closeCreating} />
    {/await}
  </Sheet>
{/snippet}

{#snippet consoleTabs(space: Space)}
  <div class="tabs" role="tablist" aria-label="Consoles">
    {#each space.consoles as c (c.id)}
      <div class="tab" class:active={c.id === activeConsoleId && !strip.file} class:exited={c.exited} class:wsl={c.wsl}>
        <button
          role="tab"
          aria-selected={c.id === activeConsoleId && !strip.file}
          onclick={() => pickConsole(c.id)}
          title={c.agent ? agentTip(c.agent, now, c.id) : c.title}
        >
          {#if c.agent}
            <AgentIcon kind={c.agent.kind} label={c.agent.label} state={c.agent.state} />{c.agent.label}<span class="sub label-m">{c.title}</span>
          {:else}
            <Icon name="i-terminal" size={18} />{c.title}
          {/if}
        </button>
        <button class="x" title="Close console" aria-label="Close {c.title}" onclick={() => closeConsole(c.id)}><Icon name="i-close" size={16} /></button>
      </div>
    {/each}
    {#each strip.files as path (path)}
      {@const name = path.slice(path.lastIndexOf("/") + 1)}
      <div class="tab" class:active={path === strip.file}>
        <button role="tab" aria-selected={path === strip.file} title={path} onclick={() => setCenter(activeSpaceId, openCenterFile(strip, path))}><Icon name={fileIcon(path)} size={18} />{name}</button>
        <button class="x" title="Close file" aria-label="Close {name}" onclick={() => closeTab({ file: path })}><Icon name="i-close" size={16} /></button>
      </div>
    {/each}
    <button class="icon-btn" title="New console" aria-label="New console" onclick={newConsole}><Icon name="i-add" /></button>
    {#if !phone}
      <button class="where" title="Copy {space.cwd}" onclick={() => copyPath(space.cwd)}><b>{space.name}</b><span>{copied ? "Copied" : space.cwd}</span></button>
    {/if}
  </div>
{/snippet}

{#snippet bannerBar(b: Banner)}
  <div class="banner" role="status">
    <AgentIcon kind={b.agent.kind} label={b.agent.label} size={24} />
    <span class="msg" title={agentTip(b.agent, now, b.console.id)}><b>{waitingText(b.agent)}</b> · {b.active ? "it is waiting for your reply" : b.console.title}</span>
    {#if b.active}
      {#if wide}<button class="btn text sm" onclick={() => openView("changes")}>Show diff</button>{/if}
      <button class="btn filled sm reply" onclick={() => terminal?.focus()}>Reply</button>
    {:else}
      <button class="btn filled sm reply" onclick={() => pickConsole(b.console.id)}>Open</button>
    {/if}
    <button class="icon-btn sm" title="Dismiss" aria-label="Dismiss" onclick={() => dismissBanner(b.console.id)}><Icon name="i-close" size={16} /></button>
  </div>
{/snippet}

{#snippet terminalView()}
  {#key activeConsoleId}
    <Terminal bind:this={terminal} token={session!} consoleId={activeConsoleId!} />
  {/key}
{/snippet}

{#snippet keyBar()}
  <div class="keys">
    <!-- pointerdown default would move focus off the keyboard field and close the keyboard. -->
    {#if touch}<button class="kbd" onpointerdown={(e) => e.preventDefault()} onclick={() => terminal?.toggleKeyboard()} title="Keyboard" aria-label="Keyboard"><Icon name="i-keyboard" size={18} /></button>{/if}
    {#each keys as [label, seq]}
      <button onpointerdown={(e) => e.preventDefault()} onclick={() => terminal?.sendKey(seq)}>{label}</button>
    {/each}
    <button onpointerdown={(e) => e.preventDefault()} onclick={() => attachPicker?.click()} disabled={attaching} title={attaching ? "Sending image…" : "Send an image to the agent"} aria-label="Send an image to the agent"><Icon name="i-attach" size={18} /></button>
    <input type="file" accept="image/*" hidden bind:this={attachPicker} onchange={onAttach} />
    {#if attachNote}<span class="attach-note" role="alert">{attachNote}</span>{/if}
  </div>
{/snippet}

{#snippet settings()}
  {#await loadSettings() then view}
    <view.default token={settingsToken!} {owner} {phone} {app} {push} {spaces} machine={machineInfo} panels="Spaces {leftWidth} px · review {rightWidth} px" onreset={resetWidths} ondisconnect={disconnect} />
  {/await}
{/snippet}

{#snippet homeNav(on: Section)}
  <nav class="pnav" aria-label="Main">
    {#each sections as [s, label, icon]}
      <button class:on={on === s} aria-current={on === s ? "page" : undefined} onclick={() => go(home(s))}>
        <span class="pill"><Icon name={icon} />{#if s === "agents" && everyWaiting}<span class="app-badge waiting">{everyWaiting}</span>{/if}</span>{label}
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
    {#if dragging === side}<span class="tip {side}">↔ {shown(side)} px · saved on release</span>{/if}
  </div>
{/snippet}

<style>
  .shell { display: flex; height: calc(100dvh - var(--bar, 0px)); background: var(--surface); }
  .shell.dragging { cursor: col-resize; user-select: none; }
  .logo { width: 32px; height: 32px; border-radius: 10px; background: linear-gradient(135deg, var(--primary-container), #003258); color: var(--on-primary-container); display: grid; place-items: center; flex: none; }

  /* Navigation drawer */
  .drawer { width: 260px; flex-shrink: 0; background: var(--surface-low); display: flex; flex-direction: column; gap: 4px; padding: 12px; min-height: 0; overflow: hidden; }
  .brand { display: flex; align-items: center; gap: 10px; padding: 4px 8px 8px; }
  /* The desktop app's title bar carries the brand. */
  :global(.chrome) .brand { display: none; }
  .conn { margin-left: auto; display: inline-flex; align-items: center; gap: 6px; font-size: 11px; color: var(--on-surface-variant); min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .new { margin: 4px 0 8px; flex: none; }
  .section { padding: 10px 16px 6px; }
  .spaces { list-style: none; margin: 0; padding: 0; overflow: auto; min-height: 56px; flex-shrink: 1; }
  .spaces li { position: relative; }
  .spaces li.empty { color: var(--on-surface-variant); padding: 8px 16px; font-size: 13px; }
  .spaces .del { position: absolute; right: 4px; top: 50%; translate: 0 -50%; opacity: 0; }
  .spaces li:hover .del, .spaces .del:focus-visible { opacity: 1; }
  .spaces li:hover .stack { visibility: hidden; }
  .stack { display: flex; gap: 6px; }
  .divider { height: 1px; background: var(--outline-variant); margin: 8px 12px; flex: none; }
  .agents { overflow: auto; min-height: 0; flex-shrink: 1; }
  .agents .pj { margin: 8px 12px 2px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  /* Not reporting through hooks: a muted dot after the name; the row's tooltip says why. */
  .nohooks b::after { content: ""; display: inline-block; width: 6px; height: 6px; margin: 0 0 1px 6px; border-radius: 50%; background: var(--outline); }
  .hint { margin: 0 16px 6px; font-size: 12px; color: var(--on-surface-variant); line-height: 1.4; }
  .bottom { margin-top: auto; flex: none; }
  .scrim { display: none; }

  /* Resize handles */
  .handle { position: relative; width: 6px; flex-shrink: 0; cursor: col-resize; display: grid; place-items: center; touch-action: none; }
  .handle::before { content: ""; width: 2px; height: 100%; background: var(--outline-variant); }
  .handle::after { content: ""; position: absolute; top: 50%; width: 4px; height: 32px; margin-top: -16px; border-radius: 2px; background: var(--outline); }
  .handle:hover::before, .handle:hover::after, .handle.hot::before, .handle.hot::after, .handle:focus-visible::before, .handle:focus-visible::after { background: var(--primary); }
  .handle:focus-visible { outline: none; }
  .tip { position: absolute; top: 50%; left: 12px; margin-top: -18px; white-space: nowrap; padding: 6px 10px; border-radius: var(--r-xs); background: var(--surface-highest); color: var(--on-surface); font-size: 12px; box-shadow: 0 2px 6px rgba(0, 0, 0, 0.4); z-index: 5; pointer-events: none; }
  .tip.right { left: auto; right: 12px; }

  /* Center */
  .main { display: flex; flex-direction: column; min-width: 0; min-height: 0; flex: 1; }
  .appbar { display: flex; align-items: center; justify-content: flex-end; min-height: 48px; padding: 0 8px; min-width: 0; }
  .grow { flex: 1; }
  .modes { flex-shrink: 0; }
  .modes button { padding: 0 10px; white-space: nowrap; }
  .tabs { display: flex; align-items: flex-end; gap: 4px; padding: 0 12px; border-bottom: 1px solid var(--outline-variant); overflow-x: auto; flex: none; }
  .tab { display: flex; align-items: center; position: relative; flex-shrink: 0; }
  .tab > button[role="tab"] { display: flex; align-items: center; gap: 8px; height: 44px; padding: 0 4px 0 14px; background: transparent; color: var(--on-surface-variant); font-weight: 500; border-radius: 0; }
  .tab .sub { color: var(--on-surface-variant); }
  .tab.active > button[role="tab"] { color: var(--primary); }
  .tab.active::after { content: ""; position: absolute; left: 10px; right: 10px; bottom: 0; height: 3px; border-radius: 3px 3px 0 0; background: var(--primary); pointer-events: none; }
  .tab.exited > button[role="tab"] { text-decoration: line-through; }
  .tab .x { width: 24px; height: 24px; padding: 0; margin-right: 8px; display: grid; place-items: center; border-radius: 50%; background: transparent; color: var(--on-surface-variant); }
  /* The project's name and path in small type at the end of the tab row (Herdr's "name C:\path" line). */
  .where { margin-left: auto; align-self: center; display: flex; gap: 6px; min-width: 0; max-width: 45%; padding: 2px 6px; background: transparent; font-size: 11px; line-height: 16px; color: var(--outline); white-space: nowrap; }
  .where b { font-weight: 600; color: var(--on-surface-variant); }
  .where span { overflow: hidden; text-overflow: ellipsis; }
  .where:hover span { color: var(--on-surface); }
  /* Desktop app: the tab row is the title bar's middle; its empty space drags the window. */
  :global(.titlebar) .tabs { flex: 1; min-width: 0; align-items: stretch; gap: 2px; padding: 0 4px; border-bottom: 0; scrollbar-width: none; }
  :global(.titlebar) .tab > button[role="tab"] { height: 100%; gap: 6px; padding-left: 10px; font-size: 13px; }
  :global(.titlebar) .tab .x { width: 20px; height: 20px; margin-right: 4px; }
  :global(.titlebar) .tab.active::after { height: 2px; }
  :global(.titlebar) .tabs > .icon-btn { width: 28px; height: 28px; align-self: center; }
  div.error { background: #3a1d26; color: var(--error); padding: 6px 12px; margin: 8px 16px 0; border-radius: var(--r-sm); }
  .banner { display: flex; align-items: center; gap: 12px; margin: 12px 16px 0; padding: 8px 8px 8px 16px; border-radius: var(--r-md); background: var(--waiting-container); color: var(--on-waiting-container); flex: none; }
  .banner .msg { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .banner .btn.text { color: var(--waiting); }
  .banner .reply { background: var(--waiting); color: #2a1800; }
  .banner .icon-btn { color: var(--on-waiting-container); }
  .viewport { position: relative; flex: 1; min-height: 0; container-type: inline-size; }
  .viewport.card { margin: 12px 16px 12px; border-radius: var(--r-md); background: var(--surface-lowest); overflow: hidden; }
  .layer { position: absolute; inset: 0; }
  .linkbtn { width: 100%; margin-top: 4px; }
  .mach .state.bad { color: var(--error); }
  /* Key bar: 36 px Material chips over the keyboard (artboard 03). */
  .keys { display: none; gap: 6px; padding: 8px 8px calc(8px + env(safe-area-inset-bottom)); background: var(--surface-container); overflow-x: auto; scrollbar-width: none; flex: none; }
  .keys button { flex: none; height: 36px; min-width: 40px; padding: 0 10px; border-radius: var(--r-sm); background: var(--surface-highest); display: grid; place-items: center; font: 500 13px var(--font); }
  .keys .kbd { background: var(--primary-container); color: var(--on-primary-container); }
  .keys button:disabled { opacity: 0.5; }
  .keys .attach-note { flex: none; align-self: center; font-size: 12px; color: var(--error); white-space: nowrap; }

  /* Review panel */
  .panel { display: flex; flex-direction: column; min-height: 0; min-width: 0; flex-shrink: 0; background: var(--surface-low); border-left: 1px solid var(--outline-variant); }
  /* Collapsed: a rail of tabs; the border is the divider, so no handle and no gap. */
  .panel.collapsed .ptabs { flex-direction: column; padding: 6px 2px; gap: 2px; }
  .panel.collapsed .ptab { width: 100%; padding: 2px 0 6px; font-size: 10px; line-height: 12px; }
  .panel.collapsed .ptab .pill { width: 32px; height: 24px; }
  .ptabs { display: flex; align-items: center; gap: 2px; padding: 8px 8px 0; flex: none; }
  .ptab { display: flex; flex-direction: column; align-items: center; gap: 2px; width: 72px; padding: 4px 0 8px; border-radius: var(--r-md); background: transparent; color: var(--on-surface-variant); font-size: 12px; font-weight: 500; }
  .ptab:hover { box-shadow: none; }
  .ptab .pill { width: 56px; height: 30px; border-radius: 15px; display: grid; place-items: center; }
  .ptab:hover .pill { background: var(--hover); }
  .ptab.on { color: var(--on-surface); }
  .ptab.on .pill { background: var(--secondary-container); color: var(--on-secondary-container); }
  .panel-body { flex: 1; min-height: 0; position: relative; container-type: inline-size; }

  /* Windows narrower than the three columns: the drawer stays, review views replace the console. */
  @media (max-width: 999px) {
    .drawer { width: 240px; padding: 8px; }
    .nav-item { min-height: 48px; }
  }
  @media (pointer: coarse) { .keys { display: flex; } }

  /* Phones: machines → projects → project, each screen with a top bar and a bottom navigation (artboards 03, 07). */
  /* As tall as what the keyboard leaves visible (`--vh`, keyboard.ts); nothing in it scrolls the page. */
  .phone { display: flex; flex-direction: column; height: calc(var(--vh, 100dvh) - var(--bar, 0px)); overflow: hidden; background: var(--surface); }
  .ptop { display: flex; align-items: center; gap: 6px; min-height: 56px; padding: env(safe-area-inset-top) 4px 0 8px; flex: none; min-width: 0; }
  .ptop > .logo { margin: 0 6px; }
  .ptop .t { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .ptop .t.gap { margin-left: 6px; }
  .ptop .t b { font-size: 16px; font-weight: 600; line-height: 22px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ptop .t > span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ptop .chip { flex: none; }
  .ptop .segmented button { padding: 0 10px; }
  .dot.off { background: var(--outline); }
  .pbody { flex: 1; min-height: 0; position: relative; display: flex; flex-direction: column; }
  .pbody > .viewport { flex: 1; }
  .viewport.scroll { overflow: auto; }
  .pscroll { flex: 1; overflow: auto; padding: 0 16px 96px; }
  .ph { color: var(--on-surface-variant); margin: 14px 4px 8px; }
  .phone .hint { margin: 8px 4px; }
  .mach { width: 100%; display: flex; flex-direction: column; gap: 10px; margin-bottom: 10px; padding: 14px; border-radius: var(--r-lg); background: var(--surface-high); text-align: left; }
  .mach.off { background: var(--surface-low); opacity: 0.72; }
  .mach .hd, .mach .ft { display: flex; align-items: center; gap: 12px; width: 100%; }
  .mach .act { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; color: var(--on-surface-variant); }
  .mach .ft { gap: 8px; }
  .mach .os { width: 40px; height: 40px; border-radius: 12px; background: var(--surface-highest); display: grid; place-items: center; color: var(--on-surface); flex: none; }
  .mach .tx, .proj .tx, .mini .tx, .opt .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .mach .tx b { font-weight: 600; }
  .mach .tx span, .proj .tx span, .mini .tx span, .opt .tx span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mach .state { display: inline-flex; align-items: center; gap: 6px; font-size: 12px; color: var(--on-surface-variant); flex: none; }
  .mach .state.online { color: var(--done); }
  .proj { width: 100%; display: flex; align-items: center; gap: 12px; min-height: 64px; padding: 8px 4px; border-radius: 0; border-bottom: 1px solid var(--outline-variant); background: transparent; text-align: left; }
  .proj .tx b { font-weight: 500; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .mini { display: flex; align-items: center; gap: 10px; padding: 10px 12px; margin: 4px 0 6px; border-radius: var(--r-md); background: linear-gradient(rgba(255, 185, 81, 0.1), rgba(255, 185, 81, 0.1)), var(--surface-high); border: 1px solid rgba(255, 185, 81, 0.35); }
  .mini .tx { font-size: 13px; line-height: 18px; }
  .mini .reply { background: var(--waiting); color: #2a1800; }
  .fab { position: absolute; right: 16px; bottom: 16px; height: 56px; padding: 0 20px; border-radius: 16px; background: var(--primary-container); color: var(--on-primary-container); display: flex; align-items: center; gap: 10px; font-weight: 500; box-shadow: 0 4px 10px rgba(0, 0, 0, 0.35); }
  .pnav { display: grid; grid-template-columns: repeat(5, 1fr); padding: 12px 0 calc(12px + env(safe-area-inset-bottom)); background: var(--surface-container); flex: none; }
  .pnav button { display: flex; flex-direction: column; align-items: center; gap: 4px; padding: 0; background: transparent; border-radius: 0; font-size: 12px; font-weight: 500; color: var(--on-surface-variant); }
  .pnav button:hover, .pnav button:active { box-shadow: none; }
  .pnav .pill { position: relative; width: 64px; height: 32px; border-radius: 16px; display: grid; place-items: center; }
  .pnav .app-badge { top: -4px; right: 8px; }
  .pnav .on { color: var(--on-surface); }
  .pnav .on .pill { background: var(--secondary-container); color: var(--on-secondary-container); }
  .phone .tabs { padding: 0 4px; scrollbar-width: none; }
  .phone .tab > button[role="tab"] { height: 40px; padding-left: 10px; }
  .phone .tab .sub { display: none; }
  .phone .banner { margin: 8px 8px 0; }
  .phone .keys { display: flex; }
  .sheet-sub { margin: 0; padding: 0 20px 8px; font-size: 13px; color: var(--on-surface-variant); overflow-wrap: anywhere; }
  .opt { width: 100%; display: flex; align-items: center; gap: 14px; min-height: 64px; padding: 12px 24px; border-radius: 0; background: transparent; text-align: left; }
  .opt .tx b { font-weight: 500; }
  .opt.danger:hover { color: var(--error); }
</style>
