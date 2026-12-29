#!/usr/bin/env bash
# Installe l'app sur l'émulateur branché, la fait vivre une soirée et rapporte ses écrans.
# Un serveur Zogmate écoute sur cette machine, port 9987.
set -uo pipefail
cd "$(dirname "$0")/.."
APK="${APK:-essais/android/app/build/outputs/apk}"
mkdir -p sortie
adb install -r -g "$APK/debug/app-debug.apk" || adb install -r "$APK/debug/app-debug.apk" || exit 1
adb install -r "$APK/androidTest/debug/app-debug-androidTest.apk" || exit 1
adb logcat -c
timeout 400 adb shell am instrument -w -e serveur 10.0.2.2:9987 com.zogmate.essai.test/androidx.test.runner.AndroidJUnitRunner | tee sortie/essai.txt
adb logcat -d > sortie/logcat.txt
adb pull /sdcard/Android/data/com.zogmate.essai/files/ecrans sortie/ || true

# La version finale, réduite par R8 : elle s'installe, démarre et reste debout.
ls -l "$APK"/*/*.apk
adb logcat -c
if ! timeout 120 adb install -r "$APK/release/app-release.apk"; then
  # Figée ou refusée : dire pourquoi, puis passer par un fichier posé sur le téléphone,
  # comme quand on touche un APK téléchargé.
  echo "l'installation directe n'aboutit pas"
  timeout 20 adb devices
  timeout 20 adb shell df /data
  timeout 20 adb shell ps | grep -E "dex2oat|installd|system_server"
  timeout 20 adb logcat -d | grep -iE "PackageManager|PackageInstaller|installd|dex2oat|lowmemory|DeviceStorage|ANR|Watchdog" | tail -60
  adb kill-server; timeout 60 adb wait-for-device
  timeout 60 adb push "$APK/release/app-release.apk" /data/local/tmp/finale.apk || exit 1
  timeout 180 adb shell pm install -r /data/local/tmp/finale.apk | tee sortie/installation.txt
  grep -q Success sortie/installation.txt || exit 1
fi
adb logcat -c
adb shell am start -W -a android.intent.action.VIEW -d "zogmate://10.0.2.2:9987" com.zogmate
sleep 12
adb exec-out screencap -p > sortie/version-finale.png
adb logcat -d > sortie/logcat-finale.txt
adb shell pidof com.zogmate > /dev/null || { echo "la version finale ne démarre pas"; grep -A30 "FATAL" sortie/logcat-finale.txt; exit 1; }
if grep -q "Zogmate.*démarrage" sortie/logcat-finale.txt; then grep -A20 "Zogmate.*démarrage" sortie/logcat-finale.txt; exit 1; fi

grep -q "^OK (" sortie/essai.txt
