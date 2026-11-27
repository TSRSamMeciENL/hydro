; hydro registers the hydro:// URL protocol for the current user at start (HKCU\Software\Classes\hydro: a toast click
; opens its console through it). The install is per user too, so the uninstaller takes the key back: nothing else
; would ever remove it, and a leftover key would point at a deleted exe.
!macro NSIS_HOOK_PREUNINSTALL
  DeleteRegKey HKCU "Software\Classes\hydro"
!macroend
