Target amd64-unicode
Name "Nearside"
OutFile "${OUTPUT}"
Icon "../../src-tauri/icons/icon.ico"
UninstallIcon "../../src-tauri/icons/icon.ico"
RequestExecutionLevel user
SetCompressor /SOLID lzma
AutoCloseWindow true
!ifdef SIGN_WINDOWS
  !uninstfinalize 'python3 "authenticode.py" "%1"' = 0
!endif
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
!define NOTIFYKEY "Software\Classes\AppUserModelId\app.nearside.desktop"
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Nearside"

!include LogicLib.nsh

; Keep the command literal. No filenames or user data are interpolated as code.
; StopMcp holds process handles across the identity check and refuses unknown arguments.
; Recheck the file even after success, since the client can restart a server.
!define /file STOP_SCRIPT "StopMcp.ps1"
!searchreplace STOP_COMMAND "${STOP_SCRIPT}" "$" "$$"

!macro CheckClosed PATH MESSAGE
  ${Do}
    ${For} $1 0 5
      ${IfNot} ${FileExists} "${PATH}"
        ${ExitDo}
      ${EndIf}
      ClearErrors
      FileOpen $0 "${PATH}" a
      ${IfNot} ${Errors}
        FileClose $0
        ${ExitDo}
      ${EndIf}
      !if "${PATH}" == "$INSTDIR\Nearside.exe"
        ${If} $1 == 0
          ReadEnvStr $2 LOCALAPPDATA
          ${If} "$2\Programs\Nearside" == "$INSTDIR"
            ExecShellWait "open" "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe" `-NoLogo -NoProfile -NonInteractive -Command "${STOP_COMMAND}"` SW_HIDE $2
          ${EndIf}
        ${EndIf}
      !endif
      Sleep 200
    ${Next}
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "${MESSAGE}" /SD IDCANCEL IDRETRY +2
    Abort
  ${Loop}
!macroend

!macro PrepareUpdate
  !insertmacro CheckClosed "$INSTDIR\receiver\bin\uxplay.exe" "Nearside's receiver is still in use. Close the mirror, wait for UxPlay to exit, then choose Retry."
  !insertmacro CheckClosed "$INSTDIR\Nearside.exe" "Setup can't update Nearside.exe. Close the Nearside window. If it's already closed, pause the Nearside MCP server in your client and choose Retry."
!macroend

Function .onInit
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Nearside"
  !insertmacro PrepareUpdate
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  File /r "${STAGE}/*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Nearside.lnk" "$INSTDIR\Nearside.exe"
  WriteRegStr HKCU "${NOTIFYKEY}" "DisplayName" "Nearside"
  WriteRegStr HKCU "${REGKEY}" "DisplayName" "Nearside"
  WriteRegStr HKCU "${REGKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${REGKEY}" "DisplayIcon" "$INSTDIR\Nearside.exe"
  WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${REGKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${REGKEY}" "NoRepair" 1
  ; Retire only the credentials created by the 0.7.x clipboard experiment.
  ClearErrors
  Delete "$LOCALAPPDATA\Nearside\clipboard-phone.bin"
  Delete "$LOCALAPPDATA\Nearside\clipboard-host.bin"
  ${If} ${Errors}
    MessageBox MB_OK|MB_ICONEXCLAMATION "Could not remove old clipboard pairing files from $LOCALAPPDATA\Nearside." /SD IDOK
  ${EndIf}
  IfSilent done
  Exec '"$INSTDIR\Nearside.exe"'
  done:
SectionEnd

Section "Uninstall"
  !insertmacro PrepareUpdate
  Delete "$SMPROGRAMS\Nearside.lnk"
  DeleteRegValue HKCU "Software\Microsoft\Windows\CurrentVersion\Run" "Nearside"
  ; A reinstall must require a fresh opt-in before advertising at launch.
  DeleteRegValue HKCU "Software\Nearside" "Standby"
  Delete "$LOCALAPPDATA\Nearside\companion.dat"
  DeleteRegKey HKCU "${NOTIFYKEY}"
  DeleteRegKey HKCU "${REGKEY}"
  !include "${MANIFEST}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
