# Design pitfalls (real incidents)

Each entry comes from an incident in `odd/tasks/phase*.md`, cited by phase and Log id.

- Budget overflow forced late moves to lazy chunks: `fileIcons.ts` (phase 11 L6), `probe.ts` (phase 12 L9), 7 symbols
  to `sprite-lazy.svg` (phase 13 L32). Design lazy from the start. With 2 bytes left after phase 16 slice A the WSL
  badge became CSS on the path and the WSL console choice rides the `dialog.ts` chunk (phase 16 L8); 121.07 KiB of
  145.20 KiB is used after the SamDev merge of upstream v0.1.10, so first-load code still goes lazy.
- Browser `confirm()` looked broken — all confirmations moved to `ask()` (phase 10 L12-L13).
- Settings and Open project were full pages; users want a large modal / sheet (phase 10 L10, phase 9 S3).
- Narrow desktop modes squeezed at 761–999 px and the Changes list overflowed the page (phase 8 L12): test that range.
- Page scrolled sideways on a Samsung S23 FE (phase 13 L11/L13): keep `html, body { overflow: hidden }`
  (`app.css:55`); only panels scroll.
- Key-bar keys hidden behind a hidden scrollbar at 384 px (phase 13 L20): put essential actions first.
- Collapsed rail and center header wasted space (phase 12 S6-S7, L8): do not add header rows to the center.
- Idle agents shown as "Needs you" (phase 11 S3, phase 12 S1): never derive waiting in the UI.
- Viewer lost scroll on each refresh because an effect depended on the whole `space` object (phase 13 L14): key
  effects on derived strings.
- Markdown renderer had quadratic-time DoS on crafted lines (phase 13 L14): no backtracking regexes.
- Tray icon was a blurry downscale (phase 13 L32): small sizes use the hand-tuned 16/24 masters.
- A component class named like a global one inherits its rules: the console status line's state text used `.st`,
  app.css's 12 px git-status letter, and "Working" rendered as "Wor" (phase 18 T4a). Check `app.css` first.
- Flex items shrink in proportion to their basis: a long agent activity shrank the branch and the project name to
  "ma…" too. Pin what must stay (`flex: none`, names capped in `ch`) and let only the long segment shrink (phase 18
  T4a, `ConsoleStatus.svelte`).
- Touch targets were moved from a container query to `(max-width: 760px), (pointer: coarse)`: the desktop review
  panel's default 540 px matched a container query, so the desktop got phone-sized rows and buttons (phase 18 T4c).
  Container queries decide layout, the media query decides touch size — `Files.svelte` uses both, on purpose.
- `color-mix()` needs Chromium 111+ (Edge 111, Chrome 111, Android WebView 111). It is used for the Needs-you border,
  a file open in a tab, changed file names and the quick-open selection ring; check the **Android WebView** version on
  the beta before relying on it there (phase 18 L11; not verified on a real phone).
- A grid/flex column without `min-width: 0`/`minmax(0, 1fr)` grows past its panel when a file name is long, and the
  phone page scrolls sideways (phase 18 L14: the Files tree in the review panel).
