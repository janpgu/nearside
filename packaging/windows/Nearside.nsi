Target amd64-unicode
Name "Nearside"
OutFile "${OUTPUT}"
Icon "../../src-tauri/icons/icon.ico"
RequestExecutionLevel user
SetCompressor /SOLID lzma
AutoCloseWindow true
Page instfiles
UninstPage uninstConfirm
UninstPage instfiles
!define REGKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\Nearside"

!include LogicLib.nsh

!macro CheckClosed PATH
  ${If} ${FileExists} "${PATH}"
    ClearErrors
    FileOpen $0 "${PATH}" a
    ${If} ${Errors}
      MessageBox MB_OK|MB_ICONEXCLAMATION "Close Nearside and any running copy of UxPlay before continuing." /SD IDOK
      Abort
    ${EndIf}
    FileClose $0
  ${EndIf}
!macroend

Function .onInit
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\Nearside"
  !insertmacro CheckClosed "$INSTDIR\Nearside.exe"
  !insertmacro CheckClosed "$INSTDIR\receiver\bin\uxplay.exe"
FunctionEnd

Function un.onInit
  !insertmacro CheckClosed "$INSTDIR\Nearside.exe"
  !insertmacro CheckClosed "$INSTDIR\receiver\bin\uxplay.exe"
FunctionEnd

Section
  SetOutPath "$INSTDIR"
  File /r "${STAGE}/*"
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  CreateShortcut "$SMPROGRAMS\Nearside.lnk" "$INSTDIR\Nearside.exe"
  WriteRegStr HKCU "${REGKEY}" "DisplayName" "Nearside"
  WriteRegStr HKCU "${REGKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${REGKEY}" "DisplayIcon" "$INSTDIR\Nearside.exe"
  WriteRegStr HKCU "${REGKEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${REGKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${REGKEY}" "NoRepair" 1
  IfSilent done
  Exec '"$INSTDIR\Nearside.exe"'
  done:
SectionEnd

Section "Uninstall"
  Delete "$SMPROGRAMS\Nearside.lnk"
  DeleteRegKey HKCU "${REGKEY}"
  !include "${MANIFEST}"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"
SectionEnd
