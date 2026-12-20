; Veloce custom NSIS hooks.
;
; The app stores its silent tray auto-start entry under a dedicated Run value
; (VeloceAutoStart). Tauri's stock uninstaller only knows the product-named value,
; so clean up our dedicated value here when the user actually uninstalls Veloce.
; Updates do not execute the uninstall section and therefore never reach this hook.

!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "VeloceAutoStart"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Veloce"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "VeloceAutoStart"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run" "Veloce"
!macroend