# Accent color

A per-device "Color de acento" setting in Ajustes (desktop and phone): a palette plus a free color, applied to the
primary tokens; the agent's working state follows it. Branch `feat/accent-color`.

## Specs

- S1. "no quiero cambiar los estados sino mas bien poder seleccioanr el color primario de la aplicacion" — the user
  picks the app's primary (accent) color in Ajustes.
- S2. "también me gustaría poder cambiar el color primario de la app de escriotrio" — on the desktop app too, not only
  the phone.
- S3. Palette: "Los de la captura" — verde, azul, naranja, violeta, rosa, rojo, celeste, amarillo (lightened for the
  dark theme); today's blue stays the default.
- S4. Free color: "Sí, paleta + color libre" — a "+" that opens the native color picker, as in the screenshot.
- S5. Storage: "En cada dispositivo" — localStorage, the PC and the phone are set apart.
- S6. "Trabajando": "Sigue al acento" — the working dot, ring and chip use the chosen accent.
- S7. "waiting estaba pensando en proponer un secundario dentro de la paleta con el violeta como predeterminado" —
  a second color ("Color secundario") from the same palette (plus a free color, like S4) drives "Te necesita"; today's
  violet (#c9b6ff, the palette's Violeta) is its default; kept per device like S5.
- S8. "el error fijo en rojo en lo posible aplicar un efecto de sombra para diferenciarlo si en algun momento alguien
  elije el rojo como primario o secundario" — Error keeps its fixed red and gains a glow (shadow) on its dot, ring
  and chip, so it stays apart from a red primary or secondary.

## Tasks

- T1 (S1-S8) inline: `ui/src/lib/accent.ts` (load/save/derive/apply), applied before mount in `main.ts`; primary-blue
  literals (`--working`, `--row-on`, `--sel`, `.chip.working`, SignIn logo, xterm cursor) follow `--primary`;
  `AccentPicker.svelte` in Settings (desktop General and the phone's "Este dispositivo" group); tests; hydro-design
  rule 1 note; secondary (waiting) tokens and WaitingBanner gradient follow --waiting; the error glow. Commit: 738ebd2.

## Log

- L1 (user, verbatim): "por cierto es posible editar el color de estado, actualmente se ve como un azul y me gustaria
  cambiarlo a un verde" / "el cambio no seria total a verde, sino poder seleccionarlo" / "no quiero cambiar los
  estados sino mas bien poder seleccioanr el color primario de la aplicacion" / screenshot of another app's "Aspecto e
  Inicio › Color de acento" (8 swatches + a "+" ring) / "también me gustaría poder cambiar el color primario de la app
  de escriotrio".
- L2 Decisions (ask_user_question): working follows the accent; palette + free color; the screenshot's colors; stored
  per device. This lifts hydro-design rule 1 ("keep the approved palette") for the primary role only: the surfaces,
  the other states and the brand assets (favicon, app icons, Android notification accent) keep their colors.
- L4 (user, verbatim): "con respecto a los colores de estado, el working pasaria a ser el primario, waiting estaba
  pensando en proponer un secundario dentro de la paleta con el violeta como predeterminado, el error fijo en rojo en
  lo posible aplicar un efecto de sombra para diferenciarlo si en algun momento alguien elije el rojo como primario o
  secundario". The palette's Violeta becomes exactly #c9b6ff so the secondary's default is a swatch.
- L3 Known trade-off: a violet accent sits near "Te necesita" (#c9b6ff) and a red one near Error; states still read by
  text and only working pulses (hydro-design rule 4). A free color may read worse (accepted by the user).
- L5 T1 evidence: `ui/tests/accent.test.ts` 17/17 (all eight swatches and the dark/white/yellow free colors pass 4.5:1
  for both roles; a mid-grey free color falls back to white or black on-color); `ui` `npm test` 958/958; `svelte-check
  --threshold error` 0 errors, 0 warnings; `npm run build` ok; first-load JS 122.594 KiB gzip of the 145.20 budget (the
  picker lives in the Settings chunk). No palette hex was changed (Violeta #c9b6ff, Azul #9ecaff as defaults).
