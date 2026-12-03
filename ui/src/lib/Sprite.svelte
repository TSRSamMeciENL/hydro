<script lang="ts">
  // Static markup only: mounted once at the top of the app so every <use href="#..."> resolves.
</script>

<!-- The symbols the first screen itself draws (App.svelte), with the mockup's geometry (design/hydro-floating 01):
     24 viewBox, no presentation attributes (Icon.svelte inherits fill none, currentColor, the 1.6 stroke and the round
     caps from app.css `.ic`), only what needs it overriding them on its own path. Everything else lives in
     public/sprite-lazy.svg, which App.svelte fetches on mount, and the tree/file glyphs in fileIcons.ts. -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true">
  <!-- The Hydro mark (brand 14, apps/desktop/icons-src/hydro-24.svg): the 24 px master, filled; the brand tile behind
       it is CSS (.logo), here and in the drawer's brand row. -->
  <symbol id="i-hydro" viewBox="0 0 24 24"><path d="M8 2.5h1a.5.5 0 0 1 .5.5v1.5a.5.5 0 0 1-.5.5h-1a.5.5 0 0 1-.5-.5v-1.5a.5.5 0 0 1 .5-.5zm-3 6.5v-1a3.5 3.5 0 0 1 7 0v1h-7zm0-1.5h7a1 1 0 0 1 1 1v.5a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-.5a1 1 0 0 1 1-1zm1 2h5a.5.5 0 0 1 .5.5v9a.5.5 0 0 1-.5.5h-5a.5.5 0 0 1-.5-.5v-9a.5.5 0 0 1 .5-.5zm-3.5 2.5h3a.5.5 0 0 1 .5.5v2a.5.5 0 0 1-.5.5h-3a.5.5 0 0 1-.5-.5v-2a.5.5 0 0 1 .5-.5zm9 0h2a.5.5 0 0 1 .5.5v2a.5.5 0 0 1-.5.5h-2a.5.5 0 0 1-.5-.5v-2a.5.5 0 0 1 .5-.5zm-6.5 7h7a1 1 0 0 1 1 1v.5a1 1 0 0 1-1 1h-7a1 1 0 0 1-1-1v-.5a1 1 0 0 1 1-1zm1.85-6.11l.98.61l-.98.61a.75.75 0 0 0 .8 1.28l2-1.25a.75.75 0 0 0 0-1.28l-2-1.25a.75.75 0 0 0-.8 1.28zm9.15-1.89a1 1 0 0 1 0-2h4a1 1 0 0 1 0 2zm0 3.5a1 1 0 0 1 0-2h6a1 1 0 0 1 0 2zm0 3.5a1 1 0 0 1 0-2h2a1 1 0 0 1 0 2z" fill="currentColor"/></symbol>

  <!-- The phone's bottom navigation: Equipos (monitor), Agentes (bot), Alertas (bell), Ajustes (tune). -->
  <symbol id="i-monitor" viewBox="0 0 24 24"><rect x="2" y="3" width="20" height="14" rx="2"/><path d="M8 21h8M12 17v4"/></symbol>
  <symbol id="i-bot" viewBox="0 0 24 24"><rect x="4" y="8" width="16" height="12" rx="2"/><path d="M12 8V4H8M2 14h2M20 14h2M9 13v2M15 13v2"/></symbol>
  <symbol id="i-bell" viewBox="0 0 24 24"><path d="M6 8a6 6 0 0 1 12 0c0 7 3 9 3 9H3s3-2 3-9"/><path d="M10.3 21a1.9 1.9 0 0 0 3.4 0"/></symbol>
  <symbol id="i-tune" viewBox="0 0 24 24"><path d="M4 21v-7M4 10V3M12 21v-9M12 8V3M20 21v-5M20 12V3M1 14h6M9 8h6M17 16h6"/></symbol>

  <!-- The old names for those two: Sidebar and Drawer ask for i-home and i-agent, so both are the same glyph. -->
  <symbol id="i-home" viewBox="0 0 24 24"><use href="#i-monitor"/></symbol>
  <symbol id="i-agent" viewBox="0 0 24 24"><use href="#i-bot"/></symbol>

  <!-- Commands: the plus, the close, the back arrow, the chevron, the vertical menu dots and the keyboard. -->
  <symbol id="i-add" viewBox="0 0 24 24"><path d="M12 5v14M5 12h14"/></symbol>
  <symbol id="i-close" viewBox="0 0 24 24"><path d="M18 6 6 18M6 6l12 12"/></symbol>
  <symbol id="i-back" viewBox="0 0 24 24"><path d="m15 6-6 6 6 6"/></symbol>
  <symbol id="i-chev" viewBox="0 0 24 24"><path d="m9 6 6 6-6 6"/></symbol>
  <symbol id="i-more-v" viewBox="0 0 24 24"><path d="M12 5h.01M12 12h.01M12 19h.01" stroke-width="3"/></symbol>
  <symbol id="i-keyboard" viewBox="0 0 24 24"><rect x="2" y="5" width="20" height="14" rx="2"/><path d="M6 9h.01M10 9h.01M14 9h.01M18 9h.01M7 15h10"/></symbol>
</svg>
