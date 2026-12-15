; NSIS 3 installer script for wamt on Windows.
;
; Build the binaries first, then run (from the repository root):
;
;     makensis packaging\windows\installer.nsi
;
; Every path below is relative to this script's directory, so the working
; directory does not matter; the output file lands next to the script.
;
; NSIS is not part of the Rust toolchain:
;   Fedora      sudo dnf install nsis          (gives you /usr/bin/makensis)
;   Windows     https://nsis.sourceforge.io/Download, or "choco install nsis"
; NSIS cross builds a Windows installer on Linux just as well as on Windows.

Unicode true
SetCompressor /SOLID lzma

!define PRODUCT_NAME      "wamt"
!define PRODUCT_VERSION   "0.1.0"
!define PRODUCT_PUBLISHER "wamt"
!define PRODUCT_WEB_SITE  "https://example.invalid/wamt"
!define PRODUCT_DIR_REGKEY  "Software\Microsoft\Windows\CurrentVersion\App Paths\wamt-gui.exe"
!define PRODUCT_UNINST_KEY  "Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCT_NAME}"

!include "MUI2.nsh"
!include "LogicLib.nsh"
!include "FileFunc.nsh"

; ---------------------------------------------------------------------------
; Install mode. Per-user is the default: no elevation prompt, everything lives
; under %LOCALAPPDATA% and HKCU. Comment the define out for a per-machine
; install (Program Files + HKLM + an elevation prompt).
; ---------------------------------------------------------------------------
!define INSTALL_PER_USER

!ifdef INSTALL_PER_USER
  InstallDir "$LOCALAPPDATA\Programs\wamt"
  RequestExecutionLevel user
  !define REG_ROOT HKCU
!else
  InstallDir "$PROGRAMFILES64\wamt"
  RequestExecutionLevel admin
  !define REG_ROOT HKLM
!endif

!define MUI_ABORTWARNING
; The icon make-icon.py draws, for the installer, the uninstaller and the
; Start Menu shortcuts. MUI_ICON has to be defined before the page macros.
!define MUI_ICON "..\..\assets\wamt.ico"
!define MUI_UNICON "..\..\assets\wamt.ico"
!define MUI_WELCOMEPAGE_TITLE "Welcome to the wamt ${PRODUCT_VERSION} Setup Wizard"
!define MUI_WELCOMEPAGE_TEXT "This wizard installs the wamt command line tool and the wamt-gui window.$\r$\n$\r$\nBoth store their data in %APPDATA%\wamt\wamt.db, which the uninstaller leaves alone.$\r$\n$\r$\nClick Next to continue."
!define MUI_FINISHPAGE_RUN "$INSTDIR\wamt-gui.exe"
!define MUI_FINISHPAGE_RUN_TEXT "Start wamt"

!insertmacro MUI_PAGE_WELCOME
; Add "!insertmacro MUI_PAGE_LICENSE" once the repository has a LICENSE file.
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Name "${PRODUCT_NAME} ${PRODUCT_VERSION}"
OutFile "wamt-${PRODUCT_VERSION}-installer.exe"
InstallDirRegKey ${REG_ROOT} "${PRODUCT_DIR_REGKEY}" ""
ShowInstDetails show
ShowUninstDetails show

VIProductVersion "0.1.0.0"
VIAddVersionKey FileDescription "${PRODUCT_NAME}"
VIAddVersionKey ProductName "${PRODUCT_NAME}"
VIAddVersionKey ProductVersion "${PRODUCT_VERSION}"
VIAddVersionKey FileVersion "${PRODUCT_VERSION}"
VIAddVersionKey CompanyName "${PRODUCT_PUBLISHER}"
VIAddVersionKey LegalCopyright "MIT licensed"

Section "${PRODUCT_NAME}" SEC_MAIN
  SetOutPath "$INSTDIR"
  File "..\..\target\release\wamt.exe"
  File "..\..\target\release\wamt-gui.exe"
  ; The shortcuts point their icon here. wamt-gui.exe carries no icon resource,
  ; so without this the Start Menu and any pinned task bar button show the
  ; generic one even though the running window sets its own.
  File "..\..\assets\wamt.ico"

  ; $SMPROGRAMS follows the shell context, so pick the one that matches the
  ; install mode instead of leaving whatever the previous page set up.
  !ifdef INSTALL_PER_USER
    SetShellVarContext current
  !else
    SetShellVarContext all
  !endif

  CreateDirectory "$SMPROGRAMS\${PRODUCT_NAME}"
  CreateShortCut "$SMPROGRAMS\${PRODUCT_NAME}\wamt.lnk" "$INSTDIR\wamt-gui.exe" "" "$INSTDIR\wamt.ico" 0
  CreateShortCut "$SMPROGRAMS\${PRODUCT_NAME}\wamt command line.lnk" "$INSTDIR\wamt.exe" "" "$INSTDIR\wamt.ico" 0
  CreateShortCut "$SMPROGRAMS\${PRODUCT_NAME}\Uninstall wamt.lnk" "$INSTDIR\uninstall.exe"

  WriteUninstaller "$INSTDIR\uninstall.exe"

  ${GetSize} "$INSTDIR" "/S=0K" $0 $1 $2
  IntFmt $0 "0x%08X" $0
  WriteRegDWORD ${REG_ROOT} "${PRODUCT_UNINST_KEY}" "EstimatedSize" "$0"
  WriteRegStr  ${REG_ROOT} "${PRODUCT_UNINST_KEY}" "DisplayName" "${PRODUCT_NAME}"
  WriteRegStr  ${REG_ROOT} "${PRODUCT_UNINST_KEY}" "DisplayVersion" "${PRODUCT_VERSION}"
  WriteRegStr  ${REG_ROOT} "${PRODUCT_UNINST_KEY}" "DisplayIcon" "$INSTDIR\wamt-gui.exe"
  WriteRegStr  ${REG_ROOT} "${PRODUCT_UNINST_KEY}" "Publisher" "${PRODUCT_PUBLISHER}"
  WriteRegStr  ${REG_ROOT} "${PRODUCT_UNINST_KEY}" "URLInfoAbout" "${PRODUCT_WEB_SITE}"
  WriteRegStr  ${REG_ROOT} "${PRODUCT_UNINST_KEY}" "UninstallString" "$INSTDIR\uninstall.exe"
  WriteRegDWORD ${REG_ROOT} "${PRODUCT_UNINST_KEY}" "NoModify" 1
  WriteRegDWORD ${REG_ROOT} "${PRODUCT_UNINST_KEY}" "NoRepair" 1
  WriteRegStr  ${REG_ROOT} "${PRODUCT_DIR_REGKEY}" "" "$INSTDIR\wamt-gui.exe"
SectionEnd

Section "Uninstall"
  !ifdef INSTALL_PER_USER
    SetShellVarContext current
  !else
    SetShellVarContext all
  !endif

  Delete "$SMPROGRAMS\${PRODUCT_NAME}\wamt.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\wamt command line.lnk"
  Delete "$SMPROGRAMS\${PRODUCT_NAME}\Uninstall wamt.lnk"
  RMDir  "$SMPROGRAMS\${PRODUCT_NAME}"

  Delete "$INSTDIR\wamt.exe"
  Delete "$INSTDIR\wamt-gui.exe"
  Delete "$INSTDIR\wamt.ico"
  Delete "$INSTDIR\uninstall.exe"
  RMDir  "$INSTDIR"

  DeleteRegKey ${REG_ROOT} "${PRODUCT_UNINST_KEY}"
  DeleteRegKey ${REG_ROOT} "${PRODUCT_DIR_REGKEY}"
SectionEnd
