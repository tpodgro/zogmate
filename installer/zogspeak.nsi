; Installeur Windows de ZOGSPEAK (NSIS).
; Construction : makensis -DVERSION=0.2.0 -DBIN=<dossier des .exe> installer/zogspeak.nsi

Unicode true
!include "MUI2.nsh"

!ifndef VERSION
  !define VERSION "0.0.0"
!endif
!ifndef BIN
  !define BIN "..\target\release"
!endif
!ifndef OUT
  !define OUT "ZOGSPEAK-Setup-${VERSION}.exe"
!endif

Name "ZOGSPEAK"
OutFile "${OUT}"
InstallDir "$PROGRAMFILES64\ZOGSPEAK"
InstallDirRegKey HKLM "Software\ZOGSPEAK" "InstallDir"
RequestExecutionLevel admin
SetCompressor /SOLID lzma

!define MUI_ICON "..\assets\zogspeak.ico"
!define MUI_UNICON "..\assets\zogspeak.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "Lancer ZOGSPEAK"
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
VIAddVersionKey /LANG=${LANG_FRENCH} "ProductName" "ZOGSPEAK"
VIAddVersionKey /LANG=${LANG_FRENCH} "FileDescription" "Installation de ZOGSPEAK"
VIAddVersionKey /LANG=${LANG_FRENCH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_FRENCH} "LegalCopyright" "Logiciel libre (MIT / Apache-2.0)"

; Lance l'application sans les droits administrateur de l'installeur.
Function LaunchApp
  Exec '"$WINDIR\explorer.exe" "$INSTDIR\zogspeak.exe"'
FunctionEnd

Section "ZOGSPEAK (application)" SecClient
  SectionIn RO
  SetOutPath "$INSTDIR"
  File "${BIN}\zogspeak.exe"
  File /oname=LISEZMOI.txt "..\README.md"
  File /oname=LICENCE-MIT.txt "..\LICENSE-MIT"
  File /oname=LICENCE-APACHE.txt "..\LICENSE-APACHE"

  CreateDirectory "$SMPROGRAMS\ZOGSPEAK"
  CreateShortcut "$SMPROGRAMS\ZOGSPEAK\ZOGSPEAK.lnk" "$INSTDIR\zogspeak.exe"
  CreateShortcut "$DESKTOP\ZOGSPEAK.lnk" "$INSTDIR\zogspeak.exe"

  ; Liens d'invitation zogspeak://adresse
  WriteRegStr HKCR "zogspeak" "" "URL:ZOGSPEAK"
  WriteRegStr HKCR "zogspeak" "URL Protocol" ""
  WriteRegStr HKCR "zogspeak\DefaultIcon" "" "$INSTDIR\zogspeak.exe,0"
  WriteRegStr HKCR "zogspeak\shell\open\command" "" '"$INSTDIR\zogspeak.exe" "%1"'

  ; Désinstallation (Paramètres > Applications)
  WriteRegStr HKLM "Software\ZOGSPEAK" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\Desinstaller.exe"
  !define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\ZOGSPEAK"
  WriteRegStr HKLM "${UNINST}" "DisplayName" "ZOGSPEAK"
  WriteRegStr HKLM "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKLM "${UNINST}" "Publisher" "ZOGSPEAK (logiciel libre)"
  WriteRegStr HKLM "${UNINST}" "DisplayIcon" "$INSTDIR\zogspeak.exe"
  WriteRegStr HKLM "${UNINST}" "UninstallString" '"$INSTDIR\Desinstaller.exe"'
  WriteRegStr HKLM "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegDWORD HKLM "${UNINST}" "NoModify" 1
  WriteRegDWORD HKLM "${UNINST}" "NoRepair" 1
SectionEnd

Section "Serveur (pour héberger sur ce PC)" SecServer
  SetOutPath "$INSTDIR"
  File "${BIN}\zogspeak-server.exe"
  File "..\zogspeak-server.example.toml"
  CreateShortcut "$SMPROGRAMS\ZOGSPEAK\Serveur ZOGSPEAK.lnk" "$INSTDIR\zogspeak-server.exe"
  ; Autorise le serveur dans le pare-feu Windows.
  nsExec::Exec 'netsh advfirewall firewall delete rule name="ZOGSPEAK Serveur"'
  nsExec::Exec 'netsh advfirewall firewall add rule name="ZOGSPEAK Serveur" dir=in action=allow program="$INSTDIR\zogspeak-server.exe" enable=yes profile=any'
SectionEnd

LangString DESC_Client ${LANG_FRENCH} "Le logiciel pour parler, discuter, partager son écran et ses fichiers."
LangString DESC_Server ${LANG_FRENCH} "Permet d'héberger votre propre serveur sur ce PC. Ajoute une règle au pare-feu Windows."
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecClient} $(DESC_Client)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecServer} $(DESC_Server)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

Section "Uninstall"
  nsExec::Exec 'netsh advfirewall firewall delete rule name="ZOGSPEAK Serveur"'
  Delete "$INSTDIR\zogspeak.exe"
  Delete "$INSTDIR\zogspeak-server.exe"
  Delete "$INSTDIR\zogspeak-server.example.toml"
  Delete "$INSTDIR\LISEZMOI.txt"
  Delete "$INSTDIR\LICENCE-MIT.txt"
  Delete "$INSTDIR\LICENCE-APACHE.txt"
  Delete "$INSTDIR\Desinstaller.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\ZOGSPEAK\ZOGSPEAK.lnk"
  Delete "$SMPROGRAMS\ZOGSPEAK\Serveur ZOGSPEAK.lnk"
  RMDir "$SMPROGRAMS\ZOGSPEAK"
  Delete "$DESKTOP\ZOGSPEAK.lnk"
  DeleteRegKey HKCR "zogspeak"
  DeleteRegKey HKLM "Software\Microsoft\Windows\CurrentVersion\Uninstall\ZOGSPEAK"
  DeleteRegKey HKLM "Software\ZOGSPEAK"
  ; Les réglages, l'identité et les données du serveur (%APPDATA%\ZOGSPEAK)
  ; sont conservés volontairement.
SectionEnd
