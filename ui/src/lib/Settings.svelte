<script lang="ts">
  import type { MachineInfo } from "./machines";

  /** General (panels, connection) and, for the owner on desktop, Devices; a large modal on desktop, a page on phones. */
  let {
    token,
    owner,
    phone,
    machine,
    panels,
    onreset,
    ondisconnect,
  }: {
    token: string;
    owner: boolean;
    phone: boolean;
    machine: MachineInfo | null;
    /** "Spaces 272 px · review 816 px": the side panel widths, desktop only. */
    panels: string;
    onreset: () => void;
    ondisconnect: () => void;
  } = $props();
  const loadDevices = () => import("./Devices.svelte");
  let tab = $state<"general" | "devices">("general");
  let devices = $derived(owner && !phone && tab === "devices");
</script>

<div class="settings" class:full={devices} class:phone>
  {#if phone}<h2 class="title-l">Settings</h2>{/if}
  <!-- Devices is the owner's page; a device key never sees it (it would only get 403 "owner only"). -->
  {#if owner && !phone}
    <nav class="subtabs" aria-label="Settings sections">
      <button class:on={!devices} aria-current={!devices ? "page" : undefined} onclick={() => (tab = "general")}>General</button>
      <button class:on={devices} aria-current={devices ? "page" : undefined} onclick={() => (tab = "devices")}>Devices</button>
    </nav>
  {/if}
  {#if devices}
    {#await loadDevices() then view}
      <view.default {token} {machine} />
    {/await}
  {:else}
    {#if !phone}
      <div class="setting">
        <span class="text"><b>Side panels</b><span>{panels}, saved on this device</span></span>
        <button class="btn outlined sm" onclick={onreset}>Reset sizes</button>
      </div>
    {/if}
    <div class="setting">
      <span class="text"><b>Connection</b><span>{location.host}</span></span>
      <button class="btn outlined sm" onclick={ondisconnect}>Disconnect</button>
    </div>
  {/if}
</div>

<style>
  .settings { padding: 8px 24px 24px; display: flex; flex-direction: column; gap: 12px; height: 100%; overflow: auto; box-sizing: border-box; }
  .settings.phone { max-width: 640px; padding: 16px; height: auto; overflow: visible; }
  .settings h2 { margin: 0 0 8px; }
  .subtabs { display: flex; gap: 4px; border-bottom: 1px solid var(--outline-variant); margin-bottom: 4px; flex: none; }
  .subtabs button { height: 44px; padding: 0 14px; background: transparent; border-radius: 0; color: var(--on-surface-variant); font-weight: 500; position: relative; }
  .subtabs button:hover { box-shadow: none; color: var(--on-surface); }
  .subtabs .on { color: var(--primary); }
  .subtabs .on::after { content: ""; position: absolute; left: 10px; right: 10px; bottom: 0; height: 3px; border-radius: 3px 3px 0 0; background: var(--primary); }
  .setting { display: flex; align-items: center; gap: 16px; padding: 12px 16px; border-radius: var(--r-md); background: var(--surface-container); flex: none; }
  .setting .text { flex: 1; display: flex; flex-direction: column; min-width: 0; }
  .setting .text b { font-weight: 500; }
  .setting .text span { font-size: 12px; color: var(--on-surface-variant); }
</style>
