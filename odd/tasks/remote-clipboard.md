# Remote clipboard and downloads

A PC viewing another paired PC ("estación") must paste text and images, copy text and download files like the phone.
Copy out of a console must also work on the phone. Branch `fix/remote-clipboard`.

## Specs

- S1 "cuando me conecto de una PC a otra, desde la PC cliente no puedo pegar imagenes, texto, o descargar archivos.
  Deberia ser como el movil cuando te conectas como "estacion" desde un exe de hydro"
  - S1a paste text into a console (Ctrl+V, Ctrl+Shift+V, Shift+Insert).
  - S1b paste an image into a console: it is uploaded to the console's machine and its path typed, like the phone's
    attach button.
  - S1c download a file of the paired machine.
- S2 "Tambien en mobile y asumo que en PC estaciuon hay otro problema no puedo copiar texto directo desde la consola o
  el agente"
  - S2a desktop: Ctrl+C with a selection and Ctrl+Shift+C copy the selection (Ctrl+C without one still interrupts).
  - S2b phone: "Mantener pulsado → hoja con el texto" (user's pick, L3): a long press opens a sheet with the console's
    text as plain selectable text, copied with Android's own selection, plus "Copiar todo".

## Tasks

- T1 S1a S1b S2a — terminal clipboard keys + image paste (`ui/src/lib/terminalClipboard.ts`, `Terminal.svelte`) — inline — 8c5e3c0
- T2 S1c — "Descargar" in the desktop's Archivos right-click menu (`Files.svelte`, `tests/filesMenu.test.ts`) — inline — 156762b
- T3 S2b — phone long press copy sheet — inline — 8c5e3c0

## Log

- L1 User: "Tengo un problema con la conexion remota, en movil va perfecto eso es innegable pero cuando me conecto de una
  PC a otra, desde la PC cliente no puedo pegar imagenes, texto, o descargar archivos. DDeberia ser como el movil cuando
  te conectas como "estacion" desde un exe de hydro"
- L2 User: "Tambien en mobile y asumo que en PC estaciuon hay otro problema no puedo copiar texto directo desde la
  consola o el agente"
- L3 Explore: xterm 6 turns Ctrl+V into ^V and cancels the keydown, so no paste event runs; nothing reads clipboard
  images; Ctrl+C always sends ^C; remote download fetches a blob and clicks a link never inserted in the document; the
  phone's touch layer preventDefaults touchstart, so no selection. User picked "Mantener pulsado → hoja con el texto".
- L4 Verify (ego lite, two scratch daemons, client paired to remote): remote download via the viewer's Descargar works
  in Chromium with the current `saveBlob` (detached blob link), so T2 is not reproduced outside WebView2; Ctrl+V PASS.
  Found `note()` writing bare `\n` instead of `\r\n` (fixed). Shift+Insert, S2a, S1b blocked by an ego clipboard prompt.
- L5 User, asked what fails when downloading in the .exe: "No encuentro dónde descargar". The desktop's right-click
  menu on an Archivos row had no Descargar (only the phone's sheet and the open file's icon): T2 adds it there.
- L6 Verify: Shift+Insert, Ctrl+Shift+V, Ctrl+C/Ctrl+Shift+C over a selection and image paste (uploaded to the paired
  machine, path typed) PASS in ego lite. Ctrl+C without a selection still sends ^C; the scratch console did not stop
  ping, the known open ConPTY issue (dbc4f67), not this change. The right-click Descargar starts the same blob download
  as the viewer's icon; ego lite later cancelled both alike, so the saved file is left to the user's .exe check.
- L7 User, in the v0.2.3 .exe as a station: "aun no me deja copiar ni pegar texto de la consola, solo me deja las
  imagenes"; asked, paste with Ctrl+V works ("Aparece lo que copie"), copy fails with "Selecciono + Ctrl+C" and
  "Selecciono y ya". Cause: copy used only `navigator.clipboard.writeText`, which the desktop app's WebView2 refuses.
  Fix: `copySelection` runs the copy command (xterm fills its copy event, no permission), writeText only as fallback;
  a mouse selection copies on mouseup, as in Windows Terminal. ego lite with writeText forced to reject: select and
  Ctrl+C both copied the selection, no ^C sent.
