; SiR Latency Monitor installer (NSIS 3, Unicode), per-user.
; Built by scripts/build-native-installer.ps1, which passes:
;   /DVERSION=1.4.0 /DVIVERSION=1.4.0.0 /DSRCDIR=<release dir> /DROOTDIR=<repo root> /DOUTFILE=<setup.exe>
;
; Installs to %LOCALAPPDATA%\SiR Latency Monitor. The app was called NetPulse
; before 1.4.0: an existing NetPulse install is closed and removed, and its
; settings, launch-at-sign-in choice and data folder are carried over.

Unicode true
ManifestDPIAware true
SetCompressor /SOLID lzma

!include "MUI2.nsh"
!include "x64.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

!define APPNAME "SiR Latency Monitor"

; Test builds (/DTESTROOT=<folder>) keep every path and registry key away from
; the real profile: files go under TESTROOT and keys under REGROOT, and no
; running app is asked to quit by its shared quit event.
!ifdef TESTROOT
  !define D_APPDATA "${TESTROOT}\AppData\Roaming"
  !define D_LOCAL "${TESTROOT}\AppData\Local"
  !define D_START "${TESTROOT}\StartMenu"
  !define D_DESK "${TESTROOT}\Desktop"
  !define REGROOT "Software\SiRLatencyInstallerTest\"
  !define QUIT_NEW ""
  !define QUIT_OLD ""
!else
  !define D_APPDATA "$APPDATA"
  !define D_LOCAL "$LOCALAPPDATA"
  !define D_START "$SMPROGRAMS"
  !define D_DESK "$DESKTOP"
  !define REGROOT ""
  !define QUIT_NEW "--sir-latency-quit"
  !define QUIT_OLD "--netpulse-quit"
!endif
!define EXENAME "sir-latency-monitor.exe"
!define PROCNAME "sir-latency-monitor"
!define PUBLISHER "SiR_KaMiKaZeE"
!define UNINSTKEY "${REGROOT}Software\Microsoft\Windows\CurrentVersion\Uninstall\SiR Latency Monitor"
!define APPKEY "${REGROOT}Software\SiR Latency Monitor"
!define RUNKEY "${REGROOT}Software\Microsoft\Windows\CurrentVersion\Run"
!define RUNVALUE "com.sir.latencymonitor"

; NetPulse 1.2.x (Tauri) and 1.3.x used these.
!define LEGACY_NAME "NetPulse"
!define LEGACY_EXE "NetPulse.exe"
!define LEGACY_UNINSTKEY "${REGROOT}Software\Microsoft\Windows\CurrentVersion\Uninstall\NetPulse"
!define LEGACY_APPKEY "${REGROOT}Software\NetPulse"
!define LEGACY_RUNVALUE "com.netpulse.monitor"

Name "${APPNAME}"
OutFile "${OUTFILE}"
InstallDir "${D_LOCAL}\${APPNAME}"
InstallDirRegKey HKCU "${APPKEY}" ""
RequestExecutionLevel user
BrandingText "${APPNAME} ${VERSION}"

VIProductVersion "${VIVERSION}"
VIAddVersionKey "ProductName" "${APPNAME}"
VIAddVersionKey "ProductVersion" "${VERSION}"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "FileDescription" "${APPNAME} Setup"
VIAddVersionKey "CompanyName" "${PUBLISHER}"
VIAddVersionKey "LegalCopyright" "Copyright (C) 2026 ${PUBLISHER}. GPL-3.0."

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

; Ask a running copy started from DIR\EXE to quit (QUITARG), wait for it, then
; force it if needed. Only processes started from that exact path are touched.
; The installer is 32-bit, so the 64-bit PowerShell (Sysnative) is used: a 32-bit
; one cannot read the path of a 64-bit process and would never find the app.
!macro CLOSE_APP DIR EXE PROC QUITARG
  !if "${QUITARG}" != ""
    IfFileExists "${DIR}\${EXE}" 0 +2
      ExecWait '"${DIR}\${EXE}" ${QUITARG}'
  !endif
  StrCpy $R1 0
  ${Do}
    nsExec::ExecToStack `"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "if (Get-Process -Name '${PROC}' -ErrorAction SilentlyContinue | Where-Object { $$_.Path -eq '${DIR}\${EXE}' }) { exit 1 } else { exit 0 }"`
    Pop $R0
    Pop $R2
    ${If} $R0 == 0
      ${Break}
    ${EndIf}
    IntOp $R1 $R1 + 1
    ${If} $R1 > 20
      nsExec::Exec `"$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe" -NoProfile -NonInteractive -Command "Get-Process -Name '${PROC}' -ErrorAction SilentlyContinue | Where-Object { $$_.Path -eq '${DIR}\${EXE}' } | Stop-Process -Force"`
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

; Replaces a NetPulse install: carries its settings over, closes it, runs its
; uninstaller silently (which keeps settings) and removes what is left.
Function RemoveLegacyInstall
  ; Settings first, so nothing an old uninstaller does can lose them.
  ${IfNot} ${FileExists} "${D_APPDATA}\${APPNAME}\settings.json"
  ${AndIf} ${FileExists} "${D_APPDATA}\${LEGACY_NAME}\settings.json"
    CreateDirectory "${D_APPDATA}\${APPNAME}"
    CopyFiles /SILENT "${D_APPDATA}\${LEGACY_NAME}\*.*" "${D_APPDATA}\${APPNAME}"
  ${EndIf}

  ; Remember whether NetPulse started at sign-in.
  ReadRegStr $5 HKCU "${RUNKEY}" "${LEGACY_RUNVALUE}"

  ReadRegStr $4 HKCU "${LEGACY_UNINSTKEY}" "InstallLocation"
  ${If} $4 == ""
    StrCpy $4 "${D_LOCAL}\${LEGACY_NAME}"
  ${EndIf}
  ; InstallLocation may be quoted.
  StrCpy $0 $4 1
  ${If} $0 == '"'
    StrCpy $4 $4 "" 1
    StrCpy $4 $4 -1
  ${EndIf}

  ${If} ${FileExists} "$4\${LEGACY_EXE}"
    DetailPrint "Replacing NetPulse in $4"
    !insertmacro CLOSE_APP "$4" "${LEGACY_EXE}" "NetPulse" "${QUIT_OLD}"
    ${If} ${FileExists} "$4\uninstall.exe"
      ; _?= keeps the uninstaller in place and makes ExecWait wait for it.
      ExecWait '"$4\uninstall.exe" /S _?=$4'
      Delete "$4\uninstall.exe"
    ${EndIf}
    Delete "$4\${LEGACY_EXE}"
    Delete "$4\LICENSE.txt"
    Delete "$4\THIRD_PARTY_NOTICES.md"
    Delete "$4\TERMS_OF_SERVICE.md"
    Delete "$4\PRIVACY_POLICY.md"
    RMDir "$4"
  ${EndIf}

  Delete "${D_START}\${LEGACY_NAME}.lnk"
  Delete "${D_DESK}\${LEGACY_NAME}.lnk"
  DeleteRegKey HKCU "${LEGACY_UNINSTKEY}"
  DeleteRegKey HKCU "${LEGACY_APPKEY}\${LEGACY_NAME}"
  DeleteRegKey /ifempty HKCU "${LEGACY_APPKEY}"
  DeleteRegValue HKCU "${RUNKEY}" "${LEGACY_RUNVALUE}"
  DeleteRegKey HKCU "${REGROOT}Software\Classes\AppUserModelId\${LEGACY_RUNVALUE}"
  ${If} $5 != ""
    WriteRegStr HKCU "${RUNKEY}" "${RUNVALUE}" '"$INSTDIR\${EXENAME}"'
  ${EndIf}
FunctionEnd

Section "!${APPNAME} (required)" SecCore
  SectionIn RO
  !insertmacro CLOSE_APP "$INSTDIR" "${EXENAME}" "${PROCNAME}" "${QUIT_NEW}"
  Call RemoveLegacyInstall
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
  WriteRegStr HKCU "${UNINSTKEY}" "URLInfoAbout" "https://github.com/KaMiKaZeE1221/SiR-Latency-Monitor"
  WriteRegStr HKCU "${UNINSTKEY}" "UninstallString" '"$INSTDIR\uninstall.exe"'
  WriteRegStr HKCU "${UNINSTKEY}" "QuietUninstallString" '"$INSTDIR\uninstall.exe" /S'
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINSTKEY}" "NoRepair" 1
  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD HKCU "${UNINSTKEY}" "EstimatedSize" "$0"
SectionEnd

Section "Start menu shortcut" SecStartMenu
  CreateShortcut "${D_START}\${APPNAME}.lnk" "$INSTDIR\${EXENAME}" "" "$INSTDIR\${EXENAME}" 0
SectionEnd

Section "Desktop shortcut" SecDesktop
  CreateShortcut "${D_DESK}\${APPNAME}.lnk" "$INSTDIR\${EXENAME}" "" "$INSTDIR\${EXENAME}" 0
SectionEnd

!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecCore} "The ${APPNAME} latency and packet-loss monitor."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecStartMenu} "Add a Start menu shortcut."
  !insertmacro MUI_DESCRIPTION_TEXT ${SecDesktop} "Add a desktop shortcut."
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  !insertmacro CLOSE_APP "$INSTDIR" "${EXENAME}" "${PROCNAME}" "${QUIT_NEW}"
  Delete "${D_START}\${APPNAME}.lnk"
  Delete "${D_DESK}\${APPNAME}.lnk"
  ; Only remove the launch-at-sign-in value if it points at this install.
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
  ; Settings in %APPDATA%\SiR Latency Monitor and log files are left in place.
SectionEnd
