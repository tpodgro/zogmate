; Installeur Windows de Zogmate (NSIS).
; Construction : makensis -DVERSION=0.4.0 -DBIN=<dossier des .exe> installer/zogmate.nsi

Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "Sections.nsh"
!include "WinMessages.nsh"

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
; Installation dans le dossier de l'utilisateur : ni l'installation ni les mises
; à jour automatiques ne demandent les droits d'administrateur.
InstallDir "$LOCALAPPDATA\Programs\Zogmate"
InstallDirRegKey HKCU "Software\Zogmate" "InstallDir"
RequestExecutionLevel user
SetCompressor /SOLID lzma
; Les images du lobby sont dans l'application et dans le serveur : un grand
; dictionnaire ne les compte qu'une fois.
SetCompressorDictSize 64

!define MUI_ICON "..\assets\zogmate.ico"
!define MUI_UNICON "..\assets\zogmate.ico"
!define MUI_ABORTWARNING
!define MUI_FINISHPAGE_RUN
!define MUI_FINISHPAGE_RUN_TEXT "$(TXT_Run)"
!define MUI_FINISHPAGE_RUN_FUNCTION LaunchApp

!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_COMPONENTS
!insertmacro MUI_PAGE_DIRECTORY
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
; L'installeur prend la langue de Windows : français si Windows est en
; français, anglais (première langue déclarée) dans tous les autres cas.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"

LangString TXT_Run ${LANG_ENGLISH} "Launch Zogmate"
LangString TXT_Run ${LANG_FRENCH} "Lancer Zogmate"
LangString SEC_Client ${LANG_ENGLISH} "Zogmate (application)"
LangString SEC_Client ${LANG_FRENCH} "Zogmate (application)"
LangString SEC_Server ${LANG_ENGLISH} "Server (to host on this PC)"
LangString SEC_Server ${LANG_FRENCH} "Serveur (pour héberger sur ce PC)"
LangString LNK_Server ${LANG_ENGLISH} "Zogmate Server"
LangString LNK_Server ${LANG_FRENCH} "Serveur Zogmate"
LangString TXT_Publisher ${LANG_ENGLISH} "Zogmate (free software)"
LangString TXT_Publisher ${LANG_FRENCH} "Zogmate (logiciel libre)"

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductName" "Zogmate"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileDescription" "Zogmate Setup"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "LegalCopyright" "Free software (AGPL-3.0)"
VIAddVersionKey /LANG=${LANG_FRENCH} "ProductName" "Zogmate"
VIAddVersionKey /LANG=${LANG_FRENCH} "FileDescription" "Installation de Zogmate"
VIAddVersionKey /LANG=${LANG_FRENCH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_FRENCH} "LegalCopyright" "Logiciel libre (AGPL-3.0)"

Function LaunchApp
  Exec '"$INSTDIR\zogmate.exe"'
FunctionEnd

; Jusqu'à la 0.16.0, Zogmate s'installait dans « Program Files ». On retire cette
; ancienne copie : Windows demande une dernière fois l'accord de l'utilisateur.
; S'il refuse, elle reste et on ne le lui redemande plus.
Function RemoveOldCopy
  ReadRegStr $2 HKLM "Software\Zogmate" "InstallDir"
  StrCmp $2 "" old_done
  StrCmp $2 "$INSTDIR" old_done
  IfFileExists "$2\Desinstaller.exe" 0 old_done
  ReadRegStr $3 HKCU "Software\Zogmate" "OldCopyKept"
  StrCmp $3 "1" old_done
  WriteRegStr HKCU "Software\Zogmate" "OldCopyKept" "1"
  ; L'application qui a lancé la mise à jour finit de se fermer.
  Sleep 3000
  ClearErrors
  ExecShell "runas" "$2\Desinstaller.exe" "/S" SW_HIDE
  IfErrors old_done
  StrCpy $0 0
  wait_old:
    IfFileExists "$2\Desinstaller.exe" 0 old_gone
    IntOp $0 $0 + 1
    IntCmp $0 60 old_done
    Sleep 500
    Goto wait_old
  old_gone:
  ; Le temps que ses raccourcis et ses clés de registre partent aussi.
  Sleep 1500
  old_done:
FunctionEnd

; Zogmate reste souvent ouvert près de l'horloge : on lui demande de se fermer.
; Il répond « ZogmateTray » (crates/zogmate-client/src/gui/tray/windows.rs).
!macro CloseApp
  FindWindow $0 "ZogmateTray"
  IntCmp $0 0 +3
  SendMessage $0 ${WM_CLOSE} 0 0 /TIMEOUT=2000
  Sleep 1500
!macroend

Section "$(SEC_Client)" SecClient
  SectionIn RO
  SetOutPath "$INSTDIR"
  !insertmacro CloseApp
  ; Mise à jour lancée depuis l'application : on attend qu'elle se ferme
  ; (15 secondes au plus) avant de remplacer son fichier.
  StrCpy $0 0
  wait_app:
    IfFileExists "$INSTDIR\zogmate.exe" 0 app_closed
    ClearErrors
    FileOpen $1 "$INSTDIR\zogmate.exe" a
    IfErrors 0 app_free
    IntOp $0 $0 + 1
    IntCmp $0 30 app_closed
    Sleep 500
    Goto wait_app
  app_free:
    FileClose $1
  app_closed:
  Call RemoveOldCopy
  SetOutPath "$INSTDIR"
  File "${BIN}\zogmate.exe"
  ; Servait au lecteur Twitch, jusqu'à la 0.29.
  Delete "$INSTDIR\WebView2Loader.dll"
  File /oname=LISEZMOI.txt "..\README.md"
  File /oname=LICENCE.txt "..\LICENSE"
  ; Les licences d'avant le passage à l'AGPL.
  Delete "$INSTDIR\LICENCE-MIT.txt"
  Delete "$INSTDIR\LICENCE-APACHE.txt"

  CreateDirectory "$SMPROGRAMS\Zogmate"
  CreateShortcut "$SMPROGRAMS\Zogmate\Zogmate.lnk" "$INSTDIR\zogmate.exe"
  CreateShortcut "$DESKTOP\Zogmate.lnk" "$INSTDIR\zogmate.exe"

  ; Liens d'invitation zogmate://adresse
  WriteRegStr HKCU "Software\Classes\zogmate" "" "URL:Zogmate"
  WriteRegStr HKCU "Software\Classes\zogmate" "URL Protocol" ""
  WriteRegStr HKCU "Software\Classes\zogmate\DefaultIcon" "" "$INSTDIR\zogmate.exe,0"
  WriteRegStr HKCU "Software\Classes\zogmate\shell\open\command" "" '"$INSTDIR\zogmate.exe" "%1"'

  ; Désinstallation (Paramètres > Applications)
  WriteRegStr HKCU "Software\Zogmate" "InstallDir" "$INSTDIR"
  WriteUninstaller "$INSTDIR\Desinstaller.exe"
  !define UNINST "Software\Microsoft\Windows\CurrentVersion\Uninstall\Zogmate"
  WriteRegStr HKCU "${UNINST}" "DisplayName" "Zogmate"
  WriteRegStr HKCU "${UNINST}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${UNINST}" "Publisher" "$(TXT_Publisher)"
  WriteRegStr HKCU "${UNINST}" "DisplayIcon" "$INSTDIR\zogmate.exe"
  WriteRegStr HKCU "${UNINST}" "UninstallString" '"$INSTDIR\Desinstaller.exe"'
  WriteRegStr HKCU "${UNINST}" "InstallLocation" "$INSTDIR"
  WriteRegDWORD HKCU "${UNINST}" "NoModify" 1
  WriteRegDWORD HKCU "${UNINST}" "NoRepair" 1
SectionEnd

Section "$(SEC_Server)" SecServer
  SetOutPath "$INSTDIR"
  File "${BIN}\zogmate-server.exe"
  File "..\zogmate-server.example.toml"
  CreateShortcut "$SMPROGRAMS\Zogmate\$(LNK_Server).lnk" "$INSTDIR\zogmate-server.exe"
SectionEnd

LangString DESC_Client ${LANG_ENGLISH} "The app to talk, chat, share your screen and your files."
LangString DESC_Server ${LANG_ENGLISH} "Lets you host your own server on this PC."
LangString DESC_Client ${LANG_FRENCH} "Le logiciel pour parler, discuter, partager son écran et ses fichiers."
LangString DESC_Server ${LANG_FRENCH} "Permet d'héberger votre propre serveur sur ce PC."
!insertmacro MUI_FUNCTION_DESCRIPTION_BEGIN
  !insertmacro MUI_DESCRIPTION_TEXT ${SecClient} $(DESC_Client)
  !insertmacro MUI_DESCRIPTION_TEXT ${SecServer} $(DESC_Server)
!insertmacro MUI_FUNCTION_DESCRIPTION_END

; Mise à jour silencieuse (/S) : on garde le choix fait à l'installation.
; Si le serveur n'avait pas été installé, on ne l'ajoute pas.
Function .onInit
  IfSilent 0 init_done
  StrCpy $2 "$INSTDIR"
  IfFileExists "$2\zogmate.exe" init_known 0
  ReadRegStr $2 HKLM "Software\Zogmate" "InstallDir"
  StrCmp $2 "" init_done
  IfFileExists "$2\zogmate.exe" 0 init_done
  init_known:
  IfFileExists "$2\zogmate-server.exe" init_done 0
  !insertmacro UnselectSection ${SecServer}
  init_done:
FunctionEnd

; Avec /RELANCER (mise à jour depuis l'application), on rouvre Zogmate.
Function .onInstSuccess
  IfSilent 0 success_done
  ${GetParameters} $0
  ClearErrors
  ${GetOptions} $0 "/RELANCER" $1
  IfErrors success_done
  Call LaunchApp
  success_done:
FunctionEnd

Section "Uninstall"
  !insertmacro CloseApp
  Delete "$INSTDIR\zogmate.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\zogmate-server.exe"
  Delete "$INSTDIR\zogmate-server.example.toml"
  Delete "$INSTDIR\LISEZMOI.txt"
  Delete "$INSTDIR\LICENCE.txt"
  Delete "$INSTDIR\LICENCE-MIT.txt"
  Delete "$INSTDIR\LICENCE-APACHE.txt"
  Delete "$INSTDIR\Desinstaller.exe"
  RMDir "$INSTDIR"
  Delete "$SMPROGRAMS\Zogmate\Zogmate.lnk"
  Delete "$SMPROGRAMS\Zogmate\Serveur Zogmate.lnk"
  Delete "$SMPROGRAMS\Zogmate\Zogmate Server.lnk"
  RMDir "$SMPROGRAMS\Zogmate"
  Delete "$DESKTOP\Zogmate.lnk"
  DeleteRegKey HKCU "Software\Classes\zogmate"
  DeleteRegKey HKCU "Software\Microsoft\Windows\CurrentVersion\Uninstall\Zogmate"
  DeleteRegKey HKCU "Software\Zogmate"
  ; Les réglages, l'identité et les données du serveur (%APPDATA%\Zogmate)
  ; sont conservés volontairement.
SectionEnd
