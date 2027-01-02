; Installeur Windows de Zogmate (NSIS).
; Construction : makensis -DVERSION=0.4.0 -DBIN=<dossier des .exe> installer/zogmate.nsi

Unicode true
!include "MUI2.nsh"
!include "FileFunc.nsh"
!include "Sections.nsh"
!include "WinMessages.nsh"
!include "nsDialogs.nsh"
!include "LogicLib.nsh"
!include "WinVer.nsh"
!include "x64.nsh"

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
; dictionnaire ne les compte qu'une fois. Il doit dépasser l'écart entre les deux
; copies (environ 76 Mo en 0.40.0) : à 64 Mo, l'installeur a doublé de poids. À
; 192 Mo, makensis (32 bits) manque de mémoire.
SetCompressorDictSize 96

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
UninstPage custom un.AccountPage un.AccountLeave
!insertmacro MUI_UNPAGE_CONFIRM
!insertmacro MUI_UNPAGE_INSTFILES
; L'installeur prend la langue de Windows : français si Windows est en
; français, anglais (première langue déclarée) dans tous les autres cas.
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "French"

LangString TXT_Run ${LANG_ENGLISH} "Launch Zogmate"
LangString TXT_Run ${LANG_FRENCH} "Lancer Zogmate"
LangString TXT_TooOld ${LANG_ENGLISH} "Zogmate needs Windows 10 or 11, 64-bit. On this PC, you can use it in a browser: app.zogmate.com"
LangString TXT_TooOld ${LANG_FRENCH} "Zogmate demande Windows 10 ou 11, en 64 bits. Sur ce PC, vous pouvez l'utiliser dans un navigateur : app.zogmate.com"
LangString SEC_Client ${LANG_ENGLISH} "Zogmate (application)"
LangString SEC_Client ${LANG_FRENCH} "Zogmate (application)"
LangString SEC_Server ${LANG_ENGLISH} "Server (to host on this PC)"
LangString SEC_Server ${LANG_FRENCH} "Serveur (pour héberger sur ce PC)"
LangString LNK_Server ${LANG_ENGLISH} "Zogmate Server"
LangString LNK_Server ${LANG_FRENCH} "Serveur Zogmate"
LangString TXT_Publisher ${LANG_ENGLISH} "Zogmate"
LangString TXT_Publisher ${LANG_FRENCH} "Zogmate"

; Désinstallation : que devient le compte ?
LangString ACC_Title ${LANG_ENGLISH} "Your Zogmate account"
LangString ACC_Title ${LANG_FRENCH} "Votre compte Zogmate"
LangString ACC_Sub ${LANG_ENGLISH} "Export it before you go, and choose whether it stays on this PC."
LangString ACC_Sub ${LANG_FRENCH} "Exportez-le avant de partir, et choisissez s'il reste sur ce PC."
LangString ACC_Intro ${LANG_ENGLISH} "Your account lives on this PC, not on a server: your tag, roles, friends, favorites and Sparks. If it is lost without a backup, nobody can give it back to you."
LangString ACC_Intro ${LANG_FRENCH} "Votre compte est sur ce PC, pas sur un serveur : votre tag, vos rôles, vos amis, vos favoris et vos Sparks. Perdu sans sauvegarde, personne ne peut vous le rendre."
LangString ACC_File ${LANG_ENGLISH} "To find it again on another PC, export it to a file protected by a password (private messages kept on this PC are not included)."
LangString ACC_File ${LANG_FRENCH} "Pour le retrouver ailleurs, exportez-le dans un fichier protégé par un mot de passe (sans les messages privés gardés sur ce PC)."
LangString ACC_Pass ${LANG_ENGLISH} "Password (8 characters or more)"
LangString ACC_Pass ${LANG_FRENCH} "Mot de passe (8 caractères au moins)"
LangString ACC_Again ${LANG_ENGLISH} "Same password again"
LangString ACC_Again ${LANG_FRENCH} "Le même, une seconde fois"
LangString ACC_Export ${LANG_ENGLISH} "Export my account..."
LangString ACC_Export ${LANG_FRENCH} "Exporter mon compte..."
LangString ACC_Delete ${LANG_ENGLISH} "Also delete my account from this PC"
LangString ACC_Delete ${LANG_FRENCH} "Supprimer aussi mon compte de ce PC"
LangString ACC_Keep ${LANG_ENGLISH} "Leave this unticked to find your account again when you reinstall Zogmate. Servers you host on this PC are never deleted."
LangString ACC_Keep ${LANG_FRENCH} "Sans cocher, vous retrouverez votre compte en réinstallant Zogmate. Les serveurs que vous hébergez sur ce PC ne sont jamais supprimés."
LangString ACC_Short ${LANG_ENGLISH} "The password must be at least 8 characters long."
LangString ACC_Short ${LANG_FRENCH} "Le mot de passe doit compter au moins 8 caractères."
LangString ACC_Differ ${LANG_ENGLISH} "The two passwords are different."
LangString ACC_Differ ${LANG_FRENCH} "Les deux mots de passe sont différents."
LangString ACC_FileKind ${LANG_ENGLISH} "Zogmate account"
LangString ACC_FileKind ${LANG_FRENCH} "Compte Zogmate"
LangString ACC_FileName ${LANG_ENGLISH} "my-account.zogmate"
LangString ACC_FileName ${LANG_FRENCH} "mon-compte.zogmate"
LangString ACC_Replace ${LANG_ENGLISH} "This file already exists. Replace it?"
LangString ACC_Replace ${LANG_FRENCH} "Ce fichier existe déjà. Le remplacer ?"
LangString ACC_Done ${LANG_ENGLISH} "Account exported. Keep the file and its password safe."
LangString ACC_Done ${LANG_FRENCH} "Compte exporté. Gardez le fichier et son mot de passe."
LangString ACC_Failed ${LANG_ENGLISH} "The account could not be exported. Try another folder, or export it from Zogmate: Settings, My devices."
LangString ACC_Failed ${LANG_FRENCH} "Le compte n'a pas pu être exporté. Essayez un autre dossier, ou exportez-le depuis Zogmate : Réglages, Mes appareils."
LangString ACC_Sure ${LANG_ENGLISH} "Your account will be deleted from this PC and you have not exported it. Without a file or another device, you will lose it for good.$\r$\n$\r$\nDelete it anyway?"
LangString ACC_Sure ${LANG_FRENCH} "Votre compte sera supprimé de ce PC et vous ne l'avez pas exporté. Sans fichier ni autre appareil, il sera perdu pour de bon.$\r$\n$\r$\nLe supprimer quand même ?"
LangString ACC_Open ${LANG_ENGLISH} "Zogmate is still open. Close it, then retry."
LangString ACC_Open ${LANG_FRENCH} "Zogmate est encore ouvert. Fermez-le, puis réessayez."

VIProductVersion "${VERSION}.0"
VIAddVersionKey /LANG=${LANG_ENGLISH} "ProductName" "Zogmate"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileDescription" "Zogmate Setup"
VIAddVersionKey /LANG=${LANG_ENGLISH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_ENGLISH} "LegalCopyright" "© 2026 TOMAZKI, PolyForm Strict 1.0.0 licence"
VIAddVersionKey /LANG=${LANG_FRENCH} "ProductName" "Zogmate"
VIAddVersionKey /LANG=${LANG_FRENCH} "FileDescription" "Installation de Zogmate"
VIAddVersionKey /LANG=${LANG_FRENCH} "FileVersion" "${VERSION}"
VIAddVersionKey /LANG=${LANG_FRENCH} "LegalCopyright" "© 2026 TOMAZKI, licence PolyForm Strict 1.0.0"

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
  ; Pour les PC dont le pilote n'a pas OpenGL (voir angle.sh).
  File "${BIN}\av_libglesv2.dll"
  File "${BIN}\LICENCE-ANGLE.txt"
  ; Servait au lecteur Twitch, jusqu'à la 0.29.
  Delete "$INSTDIR\WebView2Loader.dll"
  File /oname=LISEZMOI.txt "..\README.md"
  File /oname=LICENCE.txt "..\LICENSE"
  ; Les licences des versions jusqu'à la 0.32.0.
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
  ; Ailleurs, l'application ne démarre pas, et Windows ne dit pas pourquoi.
  ${IfNot} ${AtLeastWin10}
  ${OrIfNot} ${RunningX64}
    MessageBox MB_OK|MB_ICONSTOP "$(TXT_TooOld)" /SD IDOK
    Quit
  ${EndIf}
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

; ---- Désinstallation ----

Var AccPass
Var AccAgain
Var AccExport
Var AccStatus
Var AccBox
; Rempli dès que le compte est dans un fichier.
Var Exported
; « 1 » : effacer aussi le compte. Jamais sans que la case ait été cochée : une
; désinstallation silencieuse (/S) le garde.
Var DropAccount

; Rien à dire s'il n'y a pas de compte sur ce PC.
Function un.AccountPage
  IfFileExists "$APPDATA\Zogmate\identity-key.der" +2 0
  Abort
  !insertmacro MUI_HEADER_TEXT "$(ACC_Title)" "$(ACC_Sub)"
  nsDialogs::Create 1018
  Pop $0
  ${If} $0 == error
    Abort
  ${EndIf}
  ${NSD_CreateLabel} 0 0 100% 26u "$(ACC_Intro)"
  Pop $0
  ${NSD_CreateLabel} 0 28u 100% 18u "$(ACC_File)"
  Pop $0
  ${NSD_CreateLabel} 0 50u 155u 10u "$(ACC_Pass)"
  Pop $0
  ${NSD_CreatePassword} 160u 48u 120u 12u ""
  Pop $AccPass
  ${NSD_CreateLabel} 0 65u 155u 10u "$(ACC_Again)"
  Pop $0
  ${NSD_CreatePassword} 160u 63u 120u 12u ""
  Pop $AccAgain
  ${NSD_CreateButton} 0 79u 100u 14u "$(ACC_Export)"
  Pop $AccExport
  ${NSD_OnClick} $AccExport un.ExportAccount
  IfFileExists "$INSTDIR\zogmate.exe" +2 0
  EnableWindow $AccExport 0
  ${NSD_CreateLabel} 106u 78u 194u 17u ""
  Pop $AccStatus
  ${If} $Exported != ""
    ${NSD_SetText} $AccStatus "$(ACC_Done)"
  ${EndIf}
  ${NSD_CreateCheckbox} 0 100u 100% 11u "$(ACC_Delete)"
  Pop $AccBox
  ${If} $DropAccount == 1
    ${NSD_Check} $AccBox
  ${EndIf}
  ${NSD_CreateLabel} 0 113u 100% 18u "$(ACC_Keep)"
  Pop $0
  nsDialogs::Show
FunctionEnd

Function un.ExportAccount
  Pop $0
  ${NSD_GetText} $AccPass $1
  ${NSD_GetText} $AccAgain $2
  StrLen $0 $1
  ${If} $0 < 8
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(ACC_Short)"
    Return
  ${EndIf}
  ${If} $1 S!= $2
    MessageBox MB_OK|MB_ICONEXCLAMATION "$(ACC_Differ)"
    Return
  ${EndIf}
  nsDialogs::SelectFileDialog save "$DOCUMENTS\$(ACC_FileName)" "$(ACC_FileKind)|*.zogmate"
  Pop $3
  ${If} $3 == ""
    Return
  ${EndIf}
  ; Windows a déjà demandé s'il faut remplacer ce fichier-là, mais pas celui
  ; dont on complète le nom.
  StrCpy $0 $3 "" -8
  ${If} $0 != ".zogmate"
    StrCpy $3 "$3.zogmate"
    IfFileExists $3 0 +2
    MessageBox MB_YESNO|MB_ICONQUESTION "$(ACC_Replace)" IDYES +2
    Return
  ${EndIf}
  ; Zogmate écrit lui-même le fichier. Le mot de passe passe par
  ; l'environnement : une ligne de commande se lit depuis les autres programmes.
  System::Call 'kernel32::SetEnvironmentVariable(t "ZOGMATE_MOT_DE_PASSE", t r1)'
  ClearErrors
  ExecWait '"$INSTDIR\zogmate.exe" --exporter-compte "$3"' $0
  ${If} ${Errors}
    StrCpy $0 1
  ${EndIf}
  System::Call 'kernel32::SetEnvironmentVariable(t "ZOGMATE_MOT_DE_PASSE", p 0)'
  ${If} $0 = 0
  ${AndIf} ${FileExists} $3
    StrCpy $Exported $3
    ${NSD_SetText} $AccStatus "$(ACC_Done)"
  ${Else}
    MessageBox MB_OK|MB_ICONSTOP "$(ACC_Failed)"
  ${EndIf}
FunctionEnd

Function un.AccountLeave
  ${NSD_GetState} $AccBox $DropAccount
  ${If} $DropAccount == 1
  ${AndIf} $Exported == ""
    MessageBox MB_YESNO|MB_ICONEXCLAMATION|MB_DEFBUTTON2 "$(ACC_Sure)" IDYES +2
    Abort
  ${EndIf}
FunctionEnd

; Seulement ce que l'application y a mis : ni les serveurs hébergés
; (« serveur », « serveur-2 »...), ni les clips, ni un fichier rangé là.
!macro DropAccountFrom DIR
  Delete "${DIR}\identity-*.der"
  Delete "${DIR}\identity-*.der.ancien"
  Delete "${DIR}\settings.*"
  Delete "${DIR}\known_servers.toml"
  Delete "${DIR}\reprise.toml"
  Delete "${DIR}\zogmate.log"
  Delete "${DIR}\zogmate.ancien.log"
  Delete "${DIR}\zogmate.arret"
  RMDir /r "${DIR}\prives"
  RMDir /r "${DIR}\prives-illisibles"
  RMDir /r "${DIR}\cache"
  RMDir /r "${DIR}\gifs"
  RMDir /r "${DIR}\icones"
  RMDir /r "${DIR}\twitch"
  RMDir "${DIR}"
!macroend

Section "Uninstall"
  !insertmacro CloseApp
  ${If} $DropAccount == 1
    ; Encore ouverte, l'application réécrirait ses réglages en se fermant.
    un_retry:
    ClearErrors
    Delete "$INSTDIR\zogmate.exe"
    IfErrors 0 un_closed
    MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "$(ACC_Open)" IDRETRY un_retry
    Abort
    un_closed:
    !insertmacro DropAccountFrom "$APPDATA\Zogmate"
    ; L'ancien nom de l'application : son compte serait repris à la prochaine
    ; installation.
    !insertmacro DropAccountFrom "$APPDATA\ZOGSPEAK"
  ${EndIf}
  Delete "$INSTDIR\zogmate.exe"
  Delete "$INSTDIR\WebView2Loader.dll"
  Delete "$INSTDIR\av_libglesv2.dll"
  Delete "$INSTDIR\LICENCE-ANGLE.txt"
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
  ; Sans la case cochée, les réglages et l'identité (%APPDATA%\Zogmate) restent.
  ; Les données des serveurs hébergés restent toujours.
SectionEnd
