; NSIS hooks for the per-user NEXUS FS installer (S8-05).
; Stops the running desktop app and service before files are replaced or removed so an update
; or uninstall never leaves a half-written installation behind.

!macro StopNexusFsBeforeFileChange
  ; Ask the main window to close first so the app can store its window state.
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /IM nexus-desktop.exe'
  Pop $0
  Pop $1
  Sleep 2000

  ; nexusd runs detached without a window; stop it before its binaries change.
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /IM nexusd.exe /T'
  Pop $0
  Pop $1
  Sleep 500
  nsExec::ExecToStack '"$SYSDIR\taskkill.exe" /F /IM nexusd.exe /T'
  Pop $0
  Pop $1
  Sleep 500
!macroend

!macro NSIS_HOOK_PREINSTALL
  !insertmacro StopNexusFsBeforeFileChange
!macroend

!macro NSIS_HOOK_PREUNINSTALL
  ; An uninstall removes program files only. Never delete app data, WebView data or user files,
  ; even when /DELETEAPPDATA is passed or the interactive checkbox is selected.
  StrCpy $DeleteAppDataCheckboxState 0
  !insertmacro StopNexusFsBeforeFileChange
!macroend
