<script lang="ts">
  // Settings' Updates section (odd/tasks/updates.md S6, and S7's read-only phone state): sign in with GitHub, ask for
  // access, wait for the approval, then see the versions and install. A lazy chunk: Settings mounts it with `{#await}`.
  import { untrack } from "svelte";
  import { api, errorMessage, HttpError } from "./api";
  import { appVersion, installText, openExternal, phoneDownload, phoneUpdate, POLL_MS, shouldPoll, updatesView, type Role, type UpdateStatus, type UpdatesAction } from "./updates";
  import Icon from "./Icon.svelte";

  let {
    token,
    role,
    phone = false,
  }: {
    token: string;
    /** The PC's owner token (sign in, request, install) or a device key: read-only, it shows that PC's state. */
    role: Role;
    /** The phone's Settings page instead of the desktop sheet. */
    phone?: boolean;
  } = $props();

  let status = $state<UpdateStatus | null>(null);
  /** An older hydrod has no updates routes (404): the section shows nothing. */
  let unsupported = $state(false);
  let busy = $state<UpdatesAction | "sign_out" | null>(null);
  let failure = $state<string | null>(null);
  let copied = $state(false);
  let view = $derived(updatesView(unsupported ? null : status, role));
  let login = $derived(status?.account?.login ?? null);
  let latest = $derived(status?.latest ?? null);
  /** The phone's own app version (its capability grants Tauri's app module), read once; null in a browser. */
  let ownVersion = $state<string | null>(null);
  /**
   * Until when the section keeps asking after a sign-in it started (ms since the epoch): the running code's expiry.
   * The flow leaves the status while the check that follows it runs, so `sign_in` alone would stop the polling there
   * and leave the section on "Get updates" over a signed-in machine (S8).
   */
  let watchUntil = $state<number | null>(null);
  let appUpdate = $derived(phone && phoneUpdate(status, ownVersion) ? (latest?.version ?? null) : null);
  let appDownload = $derived(appUpdate ? phoneDownload(latest) : null);

  $effect(() => {
    if (!phone) return;
    untrack(() => appVersion(window).then((v) => (ownVersion = v), () => {}));
  });

  async function load() {
    try {
      status = await api<UpdateStatus>(token, "GET", "/updates");
      unsupported = false;
      failure = null;
    } catch (e) {
      if (e instanceof HttpError && e.status === 404) unsupported = true;
      else failure = errorMessage(e);
    }
  }

  $effect(() => {
    void token;
    untrack(() => load());
  });

  // A device flow or an install runs on the daemon: ask again every 3 s until it ends. Any other state stops polling.
  $effect(() => {
    if (!shouldPoll(status, watchUntil)) return;
    const timer = setTimeout(() => untrack(() => load()), POLL_MS);
    return () => clearTimeout(timer);
  });

  /** The running code's expiry is the latest the wait can go on, even once the flow has left the status. */
  $effect(() => {
    const expires = status?.sign_in?.expires_at;
    if (!expires) return;
    const at = Date.parse(expires);
    if (Number.isFinite(at)) watchUntil = at;
  });

  /** The device flow's page opened once for this code; the link stays for a second visit (S6). */
  let opened = $state<string | null>(null);
  $effect(() => {
    const signIn = status?.sign_in;
    if (view.state !== "signing_in" || !signIn || opened === signIn.user_code) return;
    opened = signIn.user_code;
    untrack(() => openExternal(signIn.verification_uri));
  });

  let install = $derived(installText(status?.install));

  const PATHS: Record<UpdatesAction, string> = {
    sign_in: "/updates/sign-in",
    request: "/updates/request",
    check: "/updates/check",
    install: "/updates/install",
  };

  async function run(action: UpdatesAction) {
    busy = action;
    failure = null;
    try {
      if (action === "install") {
        // 202: the download and the installer run on the daemon; the following reads show its progress.
        await api(token, "POST", PATHS.install);
        await load();
      } else {
        status = await api<UpdateStatus>(token, "POST", PATHS[action]);
      }
    } catch (e) {
      failure = errorMessage(e);
    } finally {
      busy = null;
    }
  }

  async function signOut() {
    busy = "sign_out";
    failure = null;
    watchUntil = null;
    try {
      await api(token, "DELETE", "/updates/sign-in");
      await load();
    } catch (e) {
      failure = errorMessage(e);
    } finally {
      busy = null;
    }
  }

  async function copy(code: string) {
    try {
      await navigator.clipboard.writeText(code);
      copied = true;
      setTimeout(() => (copied = false), 2000);
    } catch {
      failure = "No se pudo copiar el código: selecciónalo y cópialo a mano.";
    }
  }

  /** Sign out, offered beside every state that holds a token (S6: it is not only for the approved account). */
  const signOutLabel = () => (busy === "sign_out" ? "Cerrando sesión…" : "Cerrar sesión");

  /** How a device key's client words the PC's state: it never acts on it, it only reports it (S7). */
  const accessWords = (s: UpdateStatus | null): string =>
    !s || s.access === "unknown"
      ? "Sin sesión iniciada en el PC"
      : s.access === "none"
        ? "Sin acceso a las actualizaciones en el PC"
        : s.access === "requested"
          ? "Acceso pedido en el PC, pendiente de aprobación"
          : s.access === "invited"
            ? "Aprobado en el PC: acepta allí la invitación"
            : "Aprobado";
</script>

{#if view.state !== "unsupported"}
  {#if phone}<div class="lbl">Actualizaciones</div>{/if}
  <div class="up" class:phone>
    {#if view.state === "signing_in" && status?.sign_in}
      {@const signIn = status.sign_in}
      <div class="urow">
        <span class="utext"><b>Inicia sesión en GitHub</b><span>Escribe este código en GitHub para que Hydro pueda leer sus versiones.</span></span>
      </div>
      <div class="urow">
        <code class="code" aria-label="Código de inicio de sesión">{signIn.user_code}</code>
        <button class="btn outlined sm" onclick={() => copy(signIn.user_code)}>{#if copied}<Icon name="i-check" size={16} /> Copiado{:else}Copiar{/if}</button>
        {#if view.link}
          <a class="btn text sm" href={view.link.url} target="_blank" rel="noopener noreferrer"><Icon name="i-link" size={16} />{view.link.label}</a>
        {/if}
      </div>
    {:else if view.state === "signed_out"}
      <div class="urow">
        <span class="utext">
          <b>{view.readOnly ? "Actualizaciones" : "Obtener actualizaciones"}</b>
          <span>{view.readOnly ? accessWords(status) : "Hydro es un repositorio privado: inicia sesión con GitHub para ver sus versiones."}</span>
        </span>
        {#if view.action}<button class="btn filled sm" disabled={busy !== null} onclick={() => run(view.action!)}>{busy === view.action ? "Abriendo GitHub…" : view.label}</button>{/if}
      </div>
    {:else if view.state === "signed_in_unknown"}
      <!-- Signed in, but the check could not read the access: the machine holds a token (the account may still be
           unknown), so no "Get updates", which the daemon refuses with 409 (S8, B1). -->
      <div class="urow">
        <span class="utext">
          <b>{login ? `Sesión iniciada como ${login}` : "Sesión iniciada en GitHub"}</b>
          <span>{view.readOnly ? "No se pudo leer el acceso de este PC en GitHub" : "Hydro no pudo saber si esta cuenta tiene acceso. Comprueba de nuevo, o cierra la sesión y empieza otra vez."}</span>
        </span>
        {#if view.action}<button class="btn outlined sm" disabled={busy !== null} onclick={() => run(view.action!)}>{busy === view.action ? "Checking…" : view.label}</button>{/if}
        {#if view.canSignOut}<button class="btn text sm" disabled={busy !== null} onclick={signOut}>{signOutLabel()}</button>{/if}
      </div>
    {:else if view.state === "none"}
      <div class="urow">
        <span class="utext">
          <b>Acceso</b>
          <span>{view.readOnly ? accessWords(status) : "Tu cuenta de GitHub aún no está en el repositorio. Pide acceso: el propietario lo aprueba en GitHub."}</span>
        </span>
        {#if view.action}<button class="btn filled sm" disabled={busy !== null} onclick={() => run(view.action!)}>{busy === view.action ? "Pidiendo…" : view.label}</button>{/if}
        {#if view.canSignOut}<button class="btn text sm" disabled={busy !== null} onclick={signOut}>{signOutLabel()}</button>{/if}
      </div>
    {:else if view.state === "requested"}
      <div class="urow">
        <span class="utext"><b>Esperando aprobación</b><span>{view.readOnly ? accessWords(status) : "La solicitud está abierta; el propietario la aprueba en GitHub."}</span></span>
        {#if view.link}<a class="btn text sm" href={view.link.url} target="_blank" rel="noopener noreferrer"><Icon name="i-link" size={16} />{view.link.label}</a>{/if}
        {#if view.canSignOut}<button class="btn text sm" disabled={busy !== null} onclick={signOut}>{signOutLabel()}</button>{/if}
      </div>
    {:else if view.state === "invited"}
      <div class="urow">
        <span class="utext"><b>Aprobado</b><span>{view.readOnly ? accessWords(status) : "Acepta la invitación en GitHub y comprueba de nuevo."}</span></span>
        {#if view.link}<a class="btn text sm" href={view.link.url} target="_blank" rel="noopener noreferrer"><Icon name="i-link" size={16} />{view.link.label}</a>{/if}
        {#if view.action}<button class="btn outlined sm" disabled={busy !== null} onclick={() => run(view.action!)}>{busy === view.action ? "Checking…" : view.label}</button>{/if}
        {#if view.canSignOut}<button class="btn text sm" disabled={busy !== null} onclick={signOut}>{signOutLabel()}</button>{/if}
      </div>
    {:else if view.state === "granted"}
      <div class="urow">
        <span class="utext">
          <b>{login ?? "Sesión iniciada"}</b>
          <span>{view.readOnly ? "Las actualizaciones se gestionan en el PC" : "Recibe las versiones de Hydro desde GitHub"}</span>
        </span>
        {#if view.canSignOut}<button class="btn text sm" disabled={busy !== null} onclick={signOut}>{signOutLabel()}</button>{/if}
      </div>
      <div class="urow">
        <span class="utext"><b>Versión actual</b><span>{status?.current ?? "—"}</span></span>
      </div>
      <div class="urow">
        <span class="utext">
          <b>Última versión</b>
          <span>{latest ? latest.version : "Aún no hay ninguna publicada"}</span>
        </span>
        {#if view.link}<a class="btn text sm" href={view.link.url} target="_blank" rel="noopener noreferrer"><Icon name="i-link" size={16} />{view.link.label}</a>{/if}
        {#if view.action && view.action !== "install"}<button class="btn outlined sm" disabled={busy !== null} onclick={() => run(view.action!)}>{busy === view.action ? "Checking…" : view.label}</button>{/if}
      </div>
      {#if status?.available && latest}
        <div class="urow">
          <span class="utext"><b>Hydro {latest.version} ya está disponible</b><span>Hydro sigue funcionando tal como está hasta que la instales.</span></span>
          {#if view.action === "install"}
            <button class="btn filled sm" disabled={busy !== null} onclick={() => run("install")}>{busy === "install" ? "Iniciando…" : view.label}</button>
          {/if}
        </div>
      {/if}
      {#if install}
        <div class="urow">
          <span class="utext">
            <b>{install.title}</b>
            <span class:failed={install.failed}>{install.detail}</span>
          </span>
        </div>
      {/if}
    {/if}
    {#if appUpdate}
      <!-- The phone app itself is older than the release the PC sees (hydro-floating S12): the release page on GitHub,
           which Android hands to the GitHub app when it is installed and to the default browser otherwise. -->
      <div class="appcard">
        <div class="utext">
          <b>Hydro {appUpdate} disponible</b>
          <span>tienes {ownVersion ?? "—"}</span>
        </div>
        {#if latest?.notes_url}
          <a class="notes" href={latest.notes_url} target="_blank" rel="noopener noreferrer">Notas de la versión<Icon name="i-chev" size={16} /></a>
        {/if}
        {#if appDownload}
          <a class="btn filled sm wide" href={appDownload.url} target="_blank" rel="noopener noreferrer">{appDownload.label}</a>
          <span class="hint">Se abre en la app de GitHub; si no está, en el navegador.</span>
        {/if}
      </div>
    {/if}
    {#if view.error}
      <!-- S8: whatever the state, a check that failed says why. Never hidden behind the granted view. -->
      <div class="check-error" role="status">{view.error}</div>
    {/if}
    {#if failure}<div class="failure" role="alert">{failure}</div>{/if}
  </div>
{/if}

<style>
  .up { display: flex; flex-direction: column; }
  .urow { display: flex; align-items: center; gap: 12px; padding: 10px 4px; border-bottom: var(--hair); }
  .up.phone .urow { padding: 12px 16px; border-bottom: 1px solid var(--surface-container); }
  .utext { flex: 1; display: flex; flex-direction: column; gap: 2px; min-width: 0; }
  .utext b { font-weight: 500; overflow-wrap: anywhere; }
  .up.phone .utext b { font-size: 14px; line-height: 19px; }
  .utext span { font: var(--t-meta); color: var(--on-surface-variant); }
  .utext span.failed { color: var(--error); }
  .code { font: 600 15px/20px var(--mono); letter-spacing: 0.12em; color: var(--primary); padding: 4px 8px; border: 1px solid var(--outline-variant); border-radius: var(--r-xs); }
  .failure { padding: 10px 4px; font: var(--t-meta); color: var(--error); overflow-wrap: anywhere; }
  .up.phone .failure { padding: 10px 16px; }
  .check-error { padding: 10px 4px; font: var(--t-meta); color: var(--on-surface-variant); overflow-wrap: anywhere; }
  .up.phone .check-error { padding: 10px 16px; }
  /* The phone's update card (hydro-floating S12, mockup 17 screens 4-5): the release, the version it runs, its notes
     and one way in — the release page, never a download inside Hydro. */
  .appcard { display: flex; flex-direction: column; gap: 10px; margin: 12px 16px; padding: 14px; background: var(--surface-high); border: 1px solid var(--outline-variant); border-radius: var(--r-lg); }
  .appcard .utext b { font-size: 15px; line-height: 20px; }
  .notes { display: flex; align-items: center; gap: 6px; height: 36px; padding: 0 10px; color: var(--on-surface-variant); text-decoration: none; border-bottom: var(--hair); }
  .notes:hover { color: var(--on-surface); }
  .up.phone .btn.wide { justify-content: center; height: 40px; }
  .hint { font: var(--t-meta); color: var(--outline); text-align: center; }
  /* Phone: the section title, as Settings' other sections (label-caps in the monospace stack). */
  .lbl { display: flex; align-items: center; height: 32px; padding: 0 16px; font: var(--t-label); letter-spacing: 0.08em; color: var(--outline); text-transform: uppercase; overflow: hidden; white-space: nowrap; }
</style>
