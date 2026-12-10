<script lang="ts">
  // The phone's first screen while it has no session (odd/tasks/browser-phone.md L15 bug 4). A browser tab offers the
  // owner token or a link by code; the installed app gets a session of its own on iOS — a home-screen app's storage is
  // not Safari's — so it asks for a code from the machine that already serves it, with no address to type. A lazy chunk:
  // a normal load never sees either screen.
  import { installedNeedsCode, isStandalone } from "./pwa";
  import LinkMachine from "./LinkMachine.svelte";
  import SignIn from "./SignIn.svelte";
  import type { PairedEntry } from "./machines";

  /** A session from either screen: the key of a pairing, or the owner token pasted by hand. */
  let { onsignin }: { onsignin: (token: string) => void } = $props();

  /** Decided at mount, so the installed app never flashes the browser's sign-in form. Its back button falls back to that
   *  form, which is where a hand-pasted owner token still works. */
  let code = $state(installedNeedsCode({ standalone: isStandalone(window), token: false, app: false }));
</script>

{#if code}
  <div class="pair">
    <LinkMachine
      url={location.origin}
      subtitle="Vincula este navegador a {location.host}"
      standalone
      onlinked={(entry: PairedEntry) => onsignin(entry.key)}
      oncancel={() => (code = false)}
    />
  </div>
{:else}
  <SignIn {onsignin} />
{/if}

<style>
  /* As tall as the window the browser reports, and clear of a landscape notch, exactly like App's `.phone` shell. */
  .pair { display: flex; flex-direction: column; height: calc(100dvh - var(--bar, 0px)); padding-left: env(safe-area-inset-left); padding-right: env(safe-area-inset-right); }
  /* The installed app pairs on this very screen, and its own window is `100vh` (`dvh` can still arrive uninitialised,
     browser-phone L18): the code card must not sit above a strip at the bottom. */
  @media (display-mode: standalone), (display-mode: fullscreen) {
    .pair { height: calc(100vh - var(--bar, 0px)); }
  }
</style>
