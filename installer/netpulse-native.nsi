; NetPulse native installer (NSIS 3, Unicode), per-user.
; Built by scripts/build-native-installer.ps1, which passes:
;   /DVERSION=1.2.6 /DVIVERSION=1.2.6.0 /DSRCDIR=<release dir> /DROOTDIR=<repo root> /DOUTFILE=<setup.exe>
;
; Installs to %LOCALAPPDATA%\NetPulse and uses the same uninstall key as the
; earlier Tauri build, so installing over it upgrades in place.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!define APPNAME "NetPulse"
!define EXENAME "NetPulse.exe"
!define PUBLISHER "NetPulse"
!define UNINSTKEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\NetPulse"
!define APPKEY "Software\NetPulse\NetPulse"
!define RUNKEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define RUNVALUE "com.netpulse.monitor"

Name "${APPNAME}"
OutFile "${OUTFILE}"
InstallDir "$LOCALAPPDATA\${APPNAME}"
InstallDirRegKey HKCU "${APPKEY}" ""
RequestExecutionLevel user
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "${VIVERSION}"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} Setup"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "LegalCopyright" "${PUBLISHER}"

!define MUI_ICON "${ROOTDIR}\native\assets\icon.ico"
!define MUI_UNICON "${ROOTDIR}\native\assets\icon.ico"
!define MUI_ABORTWARNING
!define MUI_COMPONENTSPAGE_SMALLDESC
!define MUI_FINISHPAGE_RUN "$INSTDIR\${EXENAME}"
!define MUI_FINISHPAGE_RUN_TEXT "Launch ${APPNAME}"

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "${ROOTDIR}\LICENSE.txt"
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

; Ask a running copy from this folder to quit, wait for it, then force it if needed.
; Only processes started from $INSTDIR are touched.
!macro CLOSE_RUNNING_APP
  IfFileExists "$INSTDIR\${EXENAME}" 0 +2
    ExecWait '"$INSTDIR\${EXENAME}" --netpulse-quit'
  StrCpy $R1 0
  ${Do}
    nsExec::ExecToStack `powershell.exe -NoProfile -NonInteractive -Command "if (Get-Process -Name NetPulse -ErrorAction SilentlyContinue | Where-Object { $$_.Path -eq '$INSTDIR\${EXENAME}' }) { exit 1 } else { exit 0 }"`
    Pop $R0
    Pop $R2
    ${If} $R0 == 0
      ${Break}
    ${EndIf}
    IntOp $R1 $R1 + 1
    ${If} $R1 > 20
      nsExec::Exec `powershell.exe -NoProfile -NonInteractive -Command "Get-Process -Name NetPulse -ErrorAction SilentlyContinue | Where-Object { $$_.Path -eq '$INSTDIR\${EXENAME}' } | Stop-Process -Force"`
      Sleep 1000
      ${Break}
    ${EndIf}
    Sleep 500
  ${Loop}
!macroend

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_ICONSTOP "${APPNAME} requires 64-bit Windows 10 or later."
    Abort
  ${EndIf}
FunctionEnd

Section "!${APPNAME} (required)" SecCore
  SectionIn RO
  !insertmacro CLOSE_RUNNING_APP
  SetOutPath "$INSTDIR"
  File "${SRCDIR}\${EXENAME}"
  File "${ROOTDIR}\LICENSE.txt"
  File "${ROOTDIR}\THIRD_PARTY_NOTICES.md"
  File "${ROOTDIR}\TERMS_OF_SERVICE.md"
  File "${ROOTDIR}\PRIVACY_POLICY.md"

  WriteUninstaller "$INSTDIR\uninstall.exe"
  WriteRegStr HKCU "${APPKEY}" "" "$INSTDIR"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayName" "${APPNAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINSTKEY}" "Publisher" "${PUBLISHER}"
  WriteRegStr HKCU "${UNINSTKEY}" "DisplayIcon" '"$INSTDIR\${EXENAME}"'
  WriteRegStr HKCU "${UNINSTKEY}" "InstallLocation" '"$INSTDIR"'
  WriteRegStr HKCU "${UNINSTKEY}" "MainBinaryName" "${EXENAME}"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" "$0"
SectionEnd

Section "Start menu shortcut" SecStartMenu
  CreateShortcut "$SMPROGRAMS\${APPNAME}.lnk" "$INSTDIR\${EXENAME}" "" "$INSTDIR\${EXENAME}" 0
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortcut "$DESKTOP\${APPNAME}.lnk" "$INSTDIR\${EXENAME}" "" "$INSTDIR\${EXENAME}" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "The native NetPulse latency and packet-loss monitor."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} "Add a Start menu shortcut."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Add a desktop shortcut."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  !insertmacro CLOSE_RUNNING_APP
  Delete "$SMPROGRAMS\${APPNAME}.lnk"
  Delete "$DESKTOP\${APPNAME}.lnk"
  ; Only remove the launch-at-login value if it points at this install.
  ReadRegStr $0 HKCU "${RUNKEY}" "${RUNVALUE}"
  ${If} $0 == '"$INSTDIR\${EXENAME}"'
  ${OrIf} $0 == "$INSTDIR\${EXENAME}"
    DeleteRegValue HKCU "${RUNKEY}" "${RUNVALUE}"
  ${EndIf}
  Delete "$INSTDIR\${EXENAME}"
  Delete "$INSTDIR\uninstall.exe"
  Delete "$INSTDIR\LICENSE.txt"
  Delete "$INSTDIR\THIRD_PARTY_NOTICES.md"
  Delete "$INSTDIR\TERMS_OF_SERVICE.md"
  Delete "$INSTDIR\PRIVACY_POLICY.md"
  RMDir "$INSTDIR"
  DeleteRegKey HKCU "${UNINSTKEY}"
  DeleteRegKey HKCU "${APPKEY}"
  DeleteRegKey /ifempty HKCU "Software\NetPulse"
  ; Settings in %APPDATA%\NetPulse and log files are left in place.
SectionEnd
