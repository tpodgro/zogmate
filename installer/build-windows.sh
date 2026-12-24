#!/bin/sh
# Compile Zogmate pour Windows depuis Linux (MinGW) puis fabrique l'installeur.
# Usage : installer/build-windows.sh 0.6.0
set -e
V="${1:?version}"
cd "$(dirname "$0")/.."
T=x86_64-pc-windows-gnu
# La bibliothèque C++ du décodeur vidéo est liée dans l'exécutable : aucune
# DLL à fournir avec l'application.
LIBDIR="$(dirname "$(x86_64-w64-mingw32-g++ -print-file-name=libstdc++.a)")"
CXXSTDLIB_x86_64_pc_windows_gnu="static=stdc++" \
RUSTFLAGS="-L native=$LIBDIR" \
    cargo build --release --target $T -p zogmate-client -p zogmate-server --bins
if x86_64-w64-mingw32-objdump -p target/$T/release/zogmate.exe | grep -qi 'libstdc++\|libgcc\|pthread'; then
    echo "zogmate.exe dépend encore d'une DLL MinGW" >&2
    exit 1
fi
# Ouvre le lecteur Twitch. MinGW ne sait pas la lier dans l'exécutable.
cp "$(ls -t target/$T/release/build/webview2-com-sys-*/out/x64/WebView2Loader.dll target/$T/release/build/webview2-com-sys/*/out/x64/WebView2Loader.dll 2>/dev/null | head -1)" target/$T/release/
mkdir -p dist
makensis -V2 -DVERSION="$V" -DBIN=../target/$T/release -DOUT=../dist/Zogmate-Setup-"$V".exe installer/zogmate.nsi
