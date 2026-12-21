; Installeur Windows de Zogmate (NSIS).
; Construction : makensis -DVERSION=0.4.0 -DBIN=<dossier des .exe> installer/zogmate.nsi

Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef BIN
  !define BIN "..\target\release"
!endif
!ifndef OUT
  !define OUT "Zogmate-Setup-${VERSION}.exe"
!endif

Name "Zogmate"
OutFile "${OUT}"
InstallDir "$PROGRAMFILES64\Zogmate"
InstallDirRegKey HKLM "Software\Zogmate" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

!define MUI_ICON "..\assets\zogmate.ico"
!define MUI_UNICON "..\assets\zogmate.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Lancer Zogmate"
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchApp

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "French"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=${LANG_FRENCH} "ProductName" "Zogmate"
VIAddVersionKey /LANG=${LANG_FRENCH} "FileDescription" "Installation de Zogmate"
VIAddVersionKey /LANG=${LANG_FRENCH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_FRENCH} "LegalCopyright" "Logiciel libre (MIT / Apache-2.0)"

; Lance l'application sans les droits administrateur de l'installeur.
Function LaunchApp
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\zogmate.exe"'
FunctionEnd

Section "Zogmate (application)" SecClient
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "${BIN}\zogmate.exe"
  File /oname=LISEZMOI.txt "..\README.md"
  File /oname=LICENCE-MIT.txt "..\LICENSE-MIT"
  File /oname=LICENCE-APACHE.txt "..\LICENSE-APACHE"

  CreateDirectory "$SMPROGRAMS\Zogmate"
  CreateShortcut "$SMPROGRAMS\Zogmate\Zogmate.lnk" "$INSTDIR\zogmate.exe"
  CreateShortcut "$DESKTOP\Zogmate.lnk" "$INSTDIR\zogmate.exe"

  ; Liens d'invitation zogmate://adresse
  WriteRegStr HKCR "zogmate" "" "URL:Zogmate"
  WriteRegStr HKCR "zogmate" "URL Protocol" ""
  WriteRegStr HKCR "zogmate\DefaultIcon" "" "$INSTDIR\zogmate.exe,0"
  WriteRegStr HKCR "zogmate\shell\open\command" "" '"$INSTDIR\zogmate.exe" "%1"'

  ; Désinstallation (Paramètres > Applications)
  WriteRegStr HKLM "Software\Zogmate" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\Desinstaller.exe"
  !define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Zogmate"
  WriteRegStr HKLM "${UNINST}" "DisplayName" "Zogmate"
  WriteRegStr HKLM "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST}" "Publisher" "Zogmate (logiciel libre)"
  WriteRegStr HKLM "${UNINST}" "DisplayIcon" "$INSTDIR\zogmate.exe"
  WriteRegStr HKLM "${UNINST}" "UninstallString" '"$INSTDIR\Desinstaller.exe"'
  WriteRegStr HKLM "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegDWORD HKLM "${UNINST}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST}" "NoRepair" 1
SectionEnd

Section "Serveur (pour héberger sur ce PC)" SecServer
  SetOutPath "$INSTDIR"
  File "${BIN}\zogmate-server.exe"
  File "..\zogmate-server.example.toml"
  CreateShortcut "$SMPROGRAMS\Zogmate\Serveur Zogmate.lnk" "$INSTDIR\zogmate-server.exe"
  ; Autorise le serveur dans le pare-feu Windows.
  nsExec::Exec 'netsh advfirewall firewall delete rule name="Zogmate Serveur"'
  nsExec::Exec 'netsh advfirewall firewall add rule name="Zogmate Serveur" dir=in action=allow program="$INSTDIR\zogmate-server.exe" enable=yes profile=any'
SectionEnd

LangString DESC_Client ${LANG_FRENCH} "Le logiciel pour parler, discuter, partager son écran et ses fichiers."
LangString DESC_Server ${LANG_FRENCH} "Permet d'héberger votre propre serveur sur ce PC. Ajoute une règle au pare-feu Windows."
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecClient} $(DESC_Client)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecServer} $(DESC_Server)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  nsExec::Exec 'netsh advfirewall firewall delete rule name="Zogmate Serveur"'
  Delete "$INSTDIR\zogmate.exe"
  Delete "$INSTDIR\zogmate-server.exe"
  Delete "$INSTDIR\zogmate-server.example.toml"
  Delete "$INSTDIR\LISEZMOI.txt"
  Delete "$INSTDIR\LICENCE-MIT.txt"
  Delete "$INSTDIR\LICENCE-APACHE.txt"
  Delete "$INSTDIR\Desinstaller.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Zogmate\Zogmate.lnk"
  Delete "$SMPROGRAMS\Zogmate\Serveur Zogmate.lnk"
  RMDir "$SMPROGRAMS\Zogmate"
  Delete "$DESKTOP\Zogmate.lnk"
  DeleteRegKey HKCR "zogmate"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\Zogmate"
  DeleteRegKey HKLM "Software\Zogmate"
  ; Les réglages, l'identité et les données du serveur (%APPDATA%\Zogmate)
  ; sont conservés volontairement.
SectionEnd
