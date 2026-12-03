; Halcyon — Windows 11 One-Click Modern NSIS Installer
; Author: ShadowStriker40 | License: GPL-3.0-or-later

!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.1.0"
!endif

Name "Halcyon ${VERSION}"
OutFile "..\dist\Halcyon-Setup-x64.exe"
Unicode True
InstallDir "$LOCALAPPDATA\Programs\Halcyon"
InstallDirRegKey HKCU "Software\Halcyon" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma

!define MUI_ABORTWARNING
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_LICENSE "..\LICENSE"
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH

!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES

!insertmacro MUI_LANGUAGE "English"

Section "Halcyon Core (Required)" SecCore
  SectionIn RO
  SetOutPath "$INSTDIR"

  File "..\target\release\halcyon.exe"
  File "..\target\release\halcyon-shell.exe"
  File "..\DESIGN.md"
  File "..\CREDITS.md"
  File "..\LICENSE"

  SetOutPath "$INSTDIR\assets"
  File /r "..\assets\*.*"

  ; Start Menu & Desktop shortcuts
  CreateDirectory "$SMPROGRAMS\Halcyon"
  CreateShortCut "$SMPROGRAMS\Halcyon\Halcyon Studio.lnk" "$INSTDIR\halcyon.exe"
  CreateShortCut "$SMPROGRAMS\Halcyon\Halcyon Emergency Restore.lnk" "$INSTDIR\halcyon.exe" "panic-restore"
  CreateShortCut "$SMPROGRAMS\Halcyon\Uninstall Halcyon.lnk" "$INSTDIR\Uninstall.exe"
  CreateShortCut "$DESKTOP\Halcyon Studio.lnk" "$INSTDIR\halcyon.exe"

  ; Registry uninstall entry
  WriteRegStr HKCU "Software\Halcyon" "InstallDir" "$INSTDIR"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Halcyon" "DisplayName" "Halcyon Desktop Environment"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Halcyon" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Halcyon" "Publisher" "ShadowStriker40"
  WriteRegStr HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Halcyon" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteUninstaller "$INSTDIR\Uninstall.exe"
SectionEnd

Section "Uninstall"
  ; Always restore stock Windows 11 shell & remove boot task before deleting binaries
  nsExec::ExecToLog '"$INSTDIR\halcyon.exe" panic-restore'

  Delete "$DESKTOP\Halcyon Studio.lnk"
  RMDir /r "$SMPROGRAMS\Halcyon"
  RMDir /r "$INSTDIR\assets"
  Delete "$INSTDIR\halcyon.exe"
  Delete "$INSTDIR\halcyon-shell.exe"
  Delete "$INSTDIR\DESIGN.md"
  Delete "$INSTDIR\CREDITS.md"
  Delete "$INSTDIR\LICENSE"
  Delete "$INSTDIR\Uninstall.exe"
  RMDir "$INSTDIR"

  DeleteRegKey HKCU "Software\Halcyon"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Halcyon"
SectionEnd
