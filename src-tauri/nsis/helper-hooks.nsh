; Installs and removes the helper service with the app. Both run as
; administrator (installMode perMachine, see tauri.helper-windows.conf.json).
; The helper copies itself to "Program Files\Lastgig\helper" and runs from
; there; only the one-time copy in $INSTDIR is shipped by the installer.

!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Installing the Lastgig helper service"
  nsExec::ExecToLog '"$INSTDIR\lastgig-helper-win.exe" install --app "$INSTDIR\${MAINBINARYNAME}.exe"'
  Pop $0
  ${If} $0 != "0"
    ; The app still opens without it, and says that nothing is measured.
    MessageBox MB_OK|MB_ICONEXCLAMATION "The Lastgig helper could not be installed, so nothing will be measured or paused.$\n$\nInstall Lastgig under Program Files and run this installer again." /SD IDOK
  ${EndIf}
!macroend

; Removing the service lifts every pause. An update keeps it: the installer
; replaces it afterwards.
!macro NSIS_HOOK_PREUNINSTALL
  ${If} $UpdateMode <> 1
    DetailPrint "Removing the Lastgig helper service"
    ${If} ${FileExists} "$INSTDIR\lastgig-helper-win.exe"
      nsExec::ExecToLog '"$INSTDIR\lastgig-helper-win.exe" uninstall'
      Pop $0
      ${If} $0 != "0"
        ; The stopped service's file can stay locked for a moment.
        Sleep 2000
        nsExec::ExecToLog '"$INSTDIR\lastgig-helper-win.exe" uninstall'
        Pop $0
      ${EndIf}
      ${If} $0 != "0"
        ; Going on would leave a service that may still be pausing apps.
        MessageBox MB_OK|MB_ICONSTOP "The Lastgig helper could not be removed, so Lastgig was not uninstalled. Restart the computer and try again." /SD IDOK
        SetErrorLevel 1
        Abort
      ${EndIf}
    ${Else}
      nsExec::ExecToLog '"$SYSDIR\sc.exe" stop LastgigHelper'
      Pop $0
      nsExec::ExecToLog '"$SYSDIR\sc.exe" delete LastgigHelper'
      Pop $0
    ${EndIf}
  ${EndIf}
!macroend
