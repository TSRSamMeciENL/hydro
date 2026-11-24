# Design pitfalls (real incidents)

Each entry comes from an incident in `odd/tasks/phase*.md`, cited by phase and Log id.

- Budget overflow forced late moves to lazy chunks: `fileIcons.ts` (phase 11 L6), `probe.ts` (phase 12 L9), 7 symbols
  to `sprite-lazy.svg` (phase 13 L32). Design lazy from the start. With 2 bytes left after phase 16 slice A the WSL
  badge became CSS on the path and the WSL console choice rides the `dialog.ts` chunk (phase 16 L8); after slice C
  120.401 KiB of 121.00 KiB is used (phase 16 L26), so there is still no room for first-load code.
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
