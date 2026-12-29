#!/usr/bin/env bash
# Compile le cœur Rust pour Android et range les bibliothèques où Gradle les prend.
# Usage : android/coeur.sh [arm64-v8a armeabi-v7a x86_64 x86]
#   PROFIL=dev : sans optimisation, pour vérifier vite que tout compile.
set -euo pipefail
cd "$(dirname "$0")/.."

SDK="${ANDROID_HOME:?il faut ANDROID_HOME}"
NDK="${ANDROID_NDK_HOME:-$(ls -d "$SDK"/ndk/*/ | sort -V | tail -1)}"
OUTILS="$(echo "${NDK%/}"/toolchains/llvm/prebuilt/*/bin)"
MINI=24
PROFIL="${PROFIL:-mobile}"

for ABI in "${@:-arm64-v8a}"; do
  case "$ABI" in
    arm64-v8a) CIBLE=aarch64-linux-android; CLANG=aarch64-linux-android ;;
    armeabi-v7a) CIBLE=armv7-linux-androideabi; CLANG=armv7a-linux-androideabi ;;
    x86_64) CIBLE=x86_64-linux-android; CLANG=x86_64-linux-android ;;
    x86) CIBLE=i686-linux-android; CLANG=i686-linux-android ;;
    *) echo "processeur inconnu : $ABI" >&2; exit 1 ;;
  esac
  CC="$OUTILS/$CLANG$MINI-clang"
  BAS="${CIBLE//-/_}"
  HAUT="$(echo "$BAS" | tr '[:lower:]' '[:upper:]')"
  # Pages de 16 ko : les téléphones récents refusent les bibliothèques en 4 ko.
  env "CC_$BAS=$CC" "CXX_$BAS=$CC++" "AR_$BAS=$OUTILS/llvm-ar" "RANLIB_$BAS=$OUTILS/llvm-ranlib" \
    "CARGO_TARGET_${HAUT}_LINKER=$CC" \
    "CARGO_TARGET_${HAUT}_RUSTFLAGS=-Clink-arg=-Wl,-z,max-page-size=16384 -Clink-arg=-Wl,--build-id" \
    cargo build -p zogmate-mobile --lib --target "$CIBLE" --profile "$PROFIL"
  DIR="$PROFIL"; [ "$PROFIL" = dev ] && DIR=debug
  mkdir -p "android/app/src/main/jniLibs/$ABI"
  cp "${CARGO_TARGET_DIR:-target}/$CIBLE/$DIR/libzogmate_mobile.so" "android/app/src/main/jniLibs/$ABI/"
  # Le traitement de la voix est en C++ : sa bibliothèque voyage avec.
  LIB="$CIBLE"; [ "$ABI" = armeabi-v7a ] && LIB=arm-linux-androideabi
  cp "$OUTILS/../sysroot/usr/lib/$LIB/libc++_shared.so" "android/app/src/main/jniLibs/$ABI/"
done
