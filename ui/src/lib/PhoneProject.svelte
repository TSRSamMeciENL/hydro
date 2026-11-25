<script lang="ts">
  // A project on the phone (artboards 03, 07): its top bar, the Consoles/Agents/Review/Files/History tabs and the
  // project menu. Loaded when the phone shell mounts; the console tabs, the banner, the terminal and the key bar are
  // App.svelte's snippets, so the terminal and its state stay in the shell.
  import type { Component, Snippet } from "svelte";
  import { errorMessage, type AgentInfo, type Space } from "./api";
  import type { Banner } from "./tabs";
  import type { Machine, MachineState } from "./machines";
  import { projectLine, type ProjectTab } from "./mobile";
  import { activityLine } from "./events";
  import { agentLook } from "./agentState";
  import Sheet from "./Sheet.svelte";
  import Icon from "./Icon.svelte";
  import AgentIcon from "./AgentIcon.svelte";

  type ReviewView = "files" | "changes" | "history" | "prs";
  let {
    tab,
    here,
    agent,
    machineName,
    now,
    error,
    banner,
    activeConsoleId,
    review,
    menu,
    typing,
    touch,
    session,
    machines,
    spaces,
    probes,
    loaders,
    consoleTabs,
    bannerBar,
    terminalView,
    keyBar,
    onback,
    onfocus,
    onreview,
    onmenu,
    ontyping,
    ontab,
    onnewconsole,
    ondelete,
    onreveal,
  }: {
    tab: ProjectTab;
    here: Space;
    agent: AgentInfo | null;
    machineName: string | undefined;
    now: number;
    error: string | null;
    banner: Banner | null;
    activeConsoleId: string | null;
    review: "changes" | "prs";
    menu: "machine" | "project" | null;
    typing: boolean;
    touch: boolean;
    session: string;
    machines: Machine[];
    spaces: Space[];
    probes: Record<string, { state: MachineState; spaces: Space[] | null }>;
    loaders: Record<ReviewView, () => Promise<{ default: Component<any> }>>;
    consoleTabs: Snippet<[Space]>;
    bannerBar: Snippet<[Banner]>;
    terminalView: Snippet;
    keyBar: Snippet;
    onback: () => void;
    onfocus: () => void;
    onreview: (r: "changes" | "prs") => void;
    onmenu: (m: "project" | null) => void;
    ontyping: (on: boolean) => void;
    ontab: (t: ProjectTab) => void;
    onnewconsole: () => void;
    ondelete: (space: Space) => void;
    onreveal: (machine: string, id: string) => void;
  } = $props();

  const loadAgents = () => import("./AgentsList.svelte");
  const projectTabs: [ProjectTab, string, string][] = [
    ["consoles", "Consoles", "i-terminal"],
    ["agents", "Agents", "i-agent"],
    ["review", "Review", "i-diff"],
    ["files", "Files", "i-files"],
    ["history", "History", "i-history"],
  ];
  const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
</script>

<header class="ptop">
  <button class="icon-btn" aria-label="Back to projects" onclick={onback}><Icon name="i-back" /></button>
  {#if agent}<AgentIcon kind={agent.kind} label={agent.label} state={agent.state} size={24} />{/if}
  <span class="t" class:gap={!!agent}>
    <b>{agent ? agent.label : tab === "consoles" ? here.name : projectTabs.find(([t]) => t === tab)?.[1]}</b>
    <span>{projectLine(machineName, here.name)}{agent?.activity ? ` · ${activityLine(agent.activity, now)}` : ""}</span>
  </span>
  {#if agent?.state === "waiting"}
    <button class="chip status waiting" onclick={onfocus}><span class="dot waiting"></span>Needs you</button>
  {:else if agent}
    <span class="chip status {agent.state}"><span class="dot {agent.state}"></span>{agentLook(agent.state).label}</span>
  {/if}
  {#if tab === "review"}
    <div class="segmented">
      <button class:on={review === "changes"} onclick={() => onreview("changes")}>Changes</button>
      <button class:on={review === "prs"} onclick={() => onreview("prs")}>PRs</button>
    </div>
  {/if}
  <button class="icon-btn" aria-label="Project menu" onclick={() => onmenu("project")}><Icon name="i-more" /></button>
</header>
{#if error}<div class="error">{error}</div>{/if}
<div class="pbody">
  {#if tab === "consoles"}
    {#if here.consoles.length}{@render consoleTabs(here)}{/if}
    {#if banner && !banner.active}{@render bannerBar(banner)}{/if}
    <div class="viewport" onfocusin={(e) => ontyping(touch && e.target instanceof HTMLTextAreaElement)} onfocusout={() => ontyping(false)}>
      {#if activeConsoleId}
        {@render terminalView()}
      {:else}
        <div class="placeholder"><button class="btn tonal" onclick={onnewconsole}><Icon name="i-add" size={18} />Open a console in {here.name}</button></div>
      {/if}
    </div>
    {#if activeConsoleId}{@render keyBar()}{/if}
  {:else if tab === "agents"}
    <div class="viewport">
      {#await loadAgents() then view}
        <view.default {machines} {spaces} {probes} {now} onopen={onreveal} />
      {/await}
    </div>
  {:else}
    {#key `${tab}:${review}`}
      {#await loaders[tab === "review" ? review : tab]()}
        <div class="placeholder">Loading…</div>
      {:then view}
        <div class="viewport"><view.default token={session} space={here} compact={true} /></div>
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
      <button class:on={tab === t} aria-current={tab === t ? "page" : undefined} onclick={() => ontab(t)}>
        <span class="pill"><Icon name={icon} />{#if waits}<span class="app-badge waiting">{waits}</span>{/if}</span>{label}
      </button>
    {/each}
  </nav>
{/if}
{#if menu === "project"}
  <Sheet title={here.name} onclose={() => onmenu(null)}>
    <p class="sheet-sub">{here.cwd}</p>
    <button class="opt" onclick={() => { ontab("consoles"); onnewconsole(); }}><Icon name="i-add" /><span class="tx"><b>New console</b><span>A shell in this project</span></span></button>
    <button class="opt danger" onclick={() => ondelete(here)}><Icon name="i-close" /><span class="tx"><b>Delete project</b><span>Closes its {plural(here.consoles.length, "console")}</span></span></button>
  </Sheet>
{/if}

<style>
  /* The phone screens' shared parts, as in App.svelte. */
  div.error { background: var(--closed-bg); color: var(--error); padding: 4px 10px; margin: 6px 6px 0; border-radius: var(--r-xs); font-size: 12px; }
  .viewport { position: relative; flex: 1; min-height: 0; container-type: inline-size; }
  .ptop { display: flex; align-items: center; gap: 4px; min-height: calc(var(--p-top) + env(safe-area-inset-top)); padding: env(safe-area-inset-top) 4px 0; border-bottom: var(--hair); flex: none; min-width: 0; }
  .ptop .t { flex: 1; min-width: 0; display: flex; flex-direction: column; padding-left: 4px; }
  .ptop .t.gap { margin-left: 4px; }
  .ptop .t b { font-size: 14px; font-weight: 600; line-height: 18px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ptop .t > span { font-size: 11.5px; line-height: 15px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .ptop .chip { flex: none; }
  .ptop .segmented button { padding: 0 10px; }
  .pbody { flex: 1; min-height: 0; position: relative; display: flex; flex-direction: column; }
  .pbody > .viewport { flex: 1; }
  .pnav { display: grid; grid-auto-flow: column; grid-auto-columns: 1fr; min-height: calc(var(--p-nav) + env(safe-area-inset-bottom)); padding: 0 0 env(safe-area-inset-bottom); background: var(--surface-low); border-top: var(--hair); flex: none; }
  .pnav button { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 2px; padding: 0; background: transparent; border-radius: 0; font-size: 11px; line-height: 14px; font-weight: 500; color: var(--on-surface-variant); }
  .pnav button:hover, .pnav button:active { box-shadow: none; }
  .pnav .pill { position: relative; width: 48px; height: 26px; border-radius: 13px; display: grid; place-items: center; }
  .pnav .app-badge { top: -4px; right: 2px; }
  .pnav .on { color: var(--on-surface); }
  .pnav .on .pill { background: var(--secondary-container); color: var(--on-secondary-container); }
  /* Project menu: the path in the monospace meta style, then 48 px options. */
  .sheet-sub { margin: 0; padding: 2px 20px 8px; font: 11.5px/16px var(--mono); color: var(--on-surface-variant); overflow-wrap: anywhere; }
  .opt { width: 100%; display: flex; align-items: center; gap: 14px; min-height: 48px; padding: 6px 20px; border-radius: 0; background: transparent; text-align: left; }
  .opt > :global(svg) { color: var(--on-surface-variant); }
  .opt .tx { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .opt .tx b { font-size: 14px; line-height: 19px; font-weight: 500; }
  .opt .tx span { font-size: 12px; line-height: 16px; color: var(--on-surface-variant); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .opt.danger, .opt.danger > :global(svg) { color: var(--error); }
</style>
