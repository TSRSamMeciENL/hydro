<script lang="ts">
  // Static markup only: mounted once at the top of the app so every <use href="#..."> resolves.
</script>

<!-- One inline sprite for every icon: UI glyphs (i-*), agents (a-*) and file types (f-*), from design/hydro-material/04. -->
<svg width="0" height="0" style="position:absolute" aria-hidden="true">
<defs>
<linearGradient id="hy-gem" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="#4285F4"/><stop offset="1" stop-color="#9B72CB"/></linearGradient></defs>

  <symbol id="i-terminal" viewBox="0 0 24 24"><path d="M4 5h16a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1V6a1 1 0 0 1 1-1zM7 10l3 2-3 2M12.5 15H17" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-folder" viewBox="0 0 24 24"><path d="M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-branch" viewBox="0 0 24 24"><path d="M6 4v10M6 20a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM18 9a2 2 0 1 0 0-4 2 2 0 0 0 0 4zM18 9c0 5-6 4-11.5 8" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-commit" viewBox="0 0 24 24"><path d="M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM3 12h6M15 12h6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-diff" viewBox="0 0 24 24"><path d="M12 3v8M8 7h8M8 18h8M5 3h14a1 1 0 0 1 1 1v16a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-pr" viewBox="0 0 24 24"><path d="M6 4v16M6 4a2 2 0 1 0 0 .01M18 20a2 2 0 1 0 0-.01M18 18V9a3 3 0 0 0-3-3h-3M14 3l-2 3 2 3" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-history" viewBox="0 0 24 24"><path d="M3 12a9 9 0 1 0 3-6.7L3 8M3 3v5h5M12 7v5l3 2" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-files" viewBox="0 0 24 24"><path d="M14 3H7a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2V8zM14 3v5h5M9 13h6M9 17h4" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-cpu" viewBox="0 0 24 24"><path d="M7 7h10v10H7zM10 3v2M14 3v2M10 19v2M14 19v2M3 10h2M3 14h2M19 10h2M19 14h2" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-agent" viewBox="0 0 24 24"><path d="M8 9h8a3 3 0 0 1 3 3v4a3 3 0 0 1-3 3H8a3 3 0 0 1-3-3v-4a3 3 0 0 1 3-3zM12 5v4M12 5a1 1 0 1 0 0-.01M9.5 14h.01M14.5 14h.01" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-tune" viewBox="0 0 24 24"><path d="M4 7h10M18 7h2M4 17h4M12 17h8M16 5v4M10 15v4" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-add" viewBox="0 0 24 24"><path d="M12 5v14M5 12h14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-close" viewBox="0 0 24 24"><path d="M6 6l12 12M18 6L6 18" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-more" viewBox="0 0 24 24"><path d="M12 6h.01M12 12h.01M12 18h.01" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-search" viewBox="0 0 24 24"><path d="M11 18a7 7 0 1 0 0-14 7 7 0 0 0 0 14zM20 20l-4-4" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-keyboard" viewBox="0 0 24 24"><path d="M3 7a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v10a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1zM7 10h.01M11 10h.01M15 10h.01M7 14h10" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-bell" viewBox="0 0 24 24"><path d="M6 16V11a6 6 0 1 1 12 0v5l2 2H4zM10 20a2 2 0 0 0 4 0" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-check" viewBox="0 0 24 24"><path d="M5 12l5 5L20 7" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-back" viewBox="0 0 24 24"><path d="M15 18l-6-6 6-6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-chev" viewBox="0 0 24 24"><path d="M9 6l6 6-6 6" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-expand" viewBox="0 0 24 24"><path d="M4 9V4h5M20 15v5h-5M15 4h5v5M9 20H4v-5" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-link" viewBox="0 0 24 24"><path d="M10 14a4 4 0 0 0 5.7 0l3-3a4 4 0 0 0-5.7-5.7l-1 1M14 10a4 4 0 0 0-5.7 0l-3 3a4 4 0 0 0 5.7 5.7l1-1" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-comment" viewBox="0 0 24 24"><path d="M4 5h16v11H9l-5 4z" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-upload" viewBox="0 0 24 24"><path d="M12 16V4M7 9l5-5 5 5M5 20h14" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-split" viewBox="0 0 24 24"><path d="M12 4v16M4 4h16v16H4z" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="i-home" viewBox="0 0 24 24"><path d="M4 11l8-7 8 7v9a1 1 0 0 1-1 1h-5v-6h-4v6H5a1 1 0 0 1-1-1z" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="a-pi" viewBox="0 0 24 24"><rect x="1" y="1" width="22" height="22" rx="6" fill="#7C4DFF"/><path d="M6.5 8.5h11M9.6 8.5v8.2M14.4 8.5v6.6c0 .9.5 1.5 1.6 1.5" stroke="#fff" stroke-width="2" fill="none" stroke-linecap="round"/></symbol>

  <symbol id="a-claude" viewBox="0 0 24 24"><rect x="1" y="1" width="22" height="22" rx="6" fill="#D97757"/><g stroke="#fff" stroke-width="2" stroke-linecap="round"><path d="M12 5.5v13M5.5 12h13M7.4 7.4l9.2 9.2M16.6 7.4l-9.2 9.2"/></g></symbol>

  <symbol id="a-codex" viewBox="0 0 24 24"><rect x="1" y="1" width="22" height="22" rx="6" fill="#10A37F"/><path d="M12 5.5l5.7 3.3v6.4L12 18.5l-5.7-3.3V8.8z" stroke="#fff" fill="none" stroke-width="1.8" stroke-linejoin="round"/><circle cx="12" cy="12" r="2" fill="#fff"/></symbol>

  <symbol id="a-opencode" viewBox="0 0 24 24"><rect x="1" y="1" width="22" height="22" rx="6" fill="#262626" stroke="#5c5c5c"/><path d="M9.5 7.5L5.5 12l4 4.5M14.5 7.5l4 4.5-4 4.5" stroke="#fff" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="a-gemini" viewBox="0 0 24 24"><rect x="1" y="1" width="22" height="22" rx="6" fill="url(#hy-gem)"/><path d="M12 4.5c.6 4 3.5 6.9 7.5 7.5-4 .6-6.9 3.5-7.5 7.5-.6-4-3.5-6.9-7.5-7.5 4-.6 6.9-3.5 7.5-7.5z" fill="#fff"/></symbol>

  <symbol id="a-aider" viewBox="0 0 24 24"><rect x="1" y="1" width="22" height="22" rx="6" fill="#0E9F8E"/><path d="M7 17l5-10 5 10M9 13.5h6" stroke="#fff" stroke-width="2" fill="none" stroke-linecap="round" stroke-linejoin="round"/></symbol>

  <symbol id="f-ts" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#3178C6"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#fff">TS</text></symbol>

  <symbol id="f-js" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#F0DB4F"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#2b2600">JS</text></symbol>

  <symbol id="f-rs" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#C4643A"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#fff">RS</text></symbol>

  <symbol id="f-py" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#3776AB"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#fff">PY</text></symbol>

  <symbol id="f-go" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#00ADD8"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#fff">GO</text></symbol>

  <symbol id="f-md" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#4F7CAC"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="8.5" fill="#fff">M↓</text></symbol>

  <symbol id="f-json" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#C9A227"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#231c00">&#123; &#125;</text></symbol>

  <symbol id="f-css" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#2965F1"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="12" fill="#fff">#</text></symbol>

  <symbol id="f-html" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#E44D26"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="8" fill="#fff">&lt;/&gt;</text></symbol>

  <symbol id="f-toml" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#8B5E3C"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="8.5" fill="#fff">TO</text></symbol>

  <symbol id="f-yaml" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#B83C4A"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="7" fill="#fff">YML</text></symbol>

  <symbol id="f-sh" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#3E4A3D"/><text x="12" y="15.5" text-anchor="middle" font-family="Segoe UI,Roboto,Arial,sans-serif" font-weight="700" font-size="9" fill="#9EE09E">$_</text></symbol>

  <symbol id="f-vue" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#1E2B26"/><path d="M5 6h3.5L12 12l3.5-6H19l-7 12z" fill="#41B883"/><path d="M8.5 6H11l1 1.8L13 6h2.5L12 12z" fill="#35495E"/></symbol>

  <symbol id="f-svelte" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#FF3E00"/><path d="M15.5 7.5c-1.6-1.4-4.3-1-5.6.7l-1.6 2c-1 1.4-.6 3.3.9 4.2M8.5 16.5c1.6 1.4 4.3 1 5.6-.7l1.6-2c1-1.4.6-3.3-.9-4.2" stroke="#fff" stroke-width="1.8" fill="none" stroke-linecap="round"/></symbol>

  <symbol id="f-lock" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#4A4F57"/><path d="M8.5 11V9a3.5 3.5 0 0 1 7 0v2M7.5 11h9v6.5h-9z" stroke="#E1E2E8" stroke-width="1.6" fill="none" stroke-linejoin="round"/></symbol>

  <symbol id="f-folder" viewBox="0 0 24 24"><path d="M2.5 6.5A1.5 1.5 0 0 1 4 5h5.2l2 2H20a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 20 19H4a1.5 1.5 0 0 1-1.5-1.5z" fill="#E8B84B"/><path d="M2.5 9.5h19" stroke="#B88A23" stroke-width="1"/></symbol>

  <symbol id="f-folder-src" viewBox="0 0 24 24"><path d="M2.5 6.5A1.5 1.5 0 0 1 4 5h5.2l2 2H20a1.5 1.5 0 0 1 1.5 1.5v9A1.5 1.5 0 0 1 20 19H4a1.5 1.5 0 0 1-1.5-1.5z" fill="#4CAF7A"/><path d="M10 11.5l-2 2 2 2M14 11.5l2 2-2 2" stroke="#fff" stroke-width="1.5" fill="none" stroke-linecap="round"/></symbol>

  <symbol id="f-git" viewBox="0 0 24 24"><rect x="2" y="2" width="20" height="20" rx="4" fill="#F05033"/><path d="M9 7.5v9M9 16.5a1.5 1.5 0 1 0 0 .01M15 9.5a1.5 1.5 0 1 0 0 .01M15 11c0 2.5-3 2.5-6 4" stroke="#fff" stroke-width="1.6" fill="none" stroke-linecap="round"/></symbol>

  <symbol id="f-file" viewBox="0 0 24 24"><path d="M6 3h8l5 5v12a1 1 0 0 1-1 1H6a1 1 0 0 1-1-1V4a1 1 0 0 1 1-1z" fill="#5F6670"/><path d="M14 3v5h5" fill="#8D9199"/></symbol>

</svg>
