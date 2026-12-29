#!/usr/bin/env bash
# Installe l'app sur l'émulateur branché, la fait vivre une soirée et rapporte ses écrans.
# Un serveur Zogmate écoute sur cette machine, port 9987.
set -uo pipefail
cd "$(dirname "$0")/.."
APK="${APK:-essais/android/app/build/outputs/apk}"
mkdir -p sortie

# L'installation directe se fige parfois sur l'émulateur d'Android 7, quel que soit l'APK.
# On dit alors ce que fait le téléphone, puis on y pose le fichier, comme quand on touche
# un APK téléchargé. Une installation refusée reste un échec.
installe() {
  local apk="$1" sortie
  shift
  timeout 90 adb install -r "$@" "$apk" && return
  echo "l'installation directe de $(basename "$apk") n'aboutit pas"
  timeout 20 adb devices
  timeout 20 adb shell df /data
  timeout 20 adb shell ps | grep -E "dex2oat|installd|system_server"
  timeout 20 adb logcat -d | grep -iE "PackageManager|PackageInstaller|installd|dex2oat|lowmemory|DeviceStorage|ANR|Watchdog" | tail -40
  adb kill-server
  timeout 60 adb wait-for-device || return 1
  timeout 60 adb push "$apk" /data/local/tmp/app.apk || return 1
  sortie="$(timeout 120 adb shell pm install -r "$@" /data/local/tmp/app.apk)"
  echo "$sortie"
  grep -q Success <<< "$sortie"
}

installe "$APK/debug/app-debug.apk" -g || exit 1
installe "$APK/androidTest/debug/app-debug-androidTest.apk" || exit 1
adb logcat -c
timeout 400 adb shell am instrument -w -e serveur 10.0.2.2:9987 com.zogmate.essai.test/androidx.test.runner.AndroidJUnitRunner | tee sortie/essai.txt
adb logcat -d > sortie/logcat.txt
adb pull /sdcard/Android/data/com.zogmate.essai/files/ecrans sortie/ || true

# La version finale, réduite par R8 : elle s'installe, démarre et reste debout.
installe "$APK/release/app-release.apk" || exit 1
adb logcat -c
adb shell am start -W -a android.intent.action.VIEW -d "zogmate://10.0.2.2:9987" com.zogmate
sleep 12
adb exec-out screencap -p > sortie/version-finale.png
adb logcat -d > sortie/logcat-finale.txt
adb shell pidof com.zogmate > /dev/null || { echo "la version finale ne démarre pas"; grep -A30 "FATAL" sortie/logcat-finale.txt; exit 1; }
if grep -q "Zogmate.*démarrage" sortie/logcat-finale.txt; then grep -A20 "Zogmate.*démarrage" sortie/logcat-finale.txt; exit 1; fi

grep -q "^OK (" sortie/essai.txt
