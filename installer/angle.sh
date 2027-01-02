#!/bin/sh
# Met ANGLE (licence BSD) à côté de l'application : il affiche Zogmate par DirectX sur
# les PC dont le pilote n'a pas OpenGL (voir crates/zogmate-client/src/gui/rescue.rs).
# C'est la version qu'Avalonia fabrique et signe. Son empreinte est vérifiée.
# Usage : installer/angle.sh target/release
set -e
OUT="${1:?dossier de zogmate.exe}"
V=2.1.27548.20260419
SUM=76d67901097e9173d155efc4c2b7d2c8e3122f2c2e0415028eb0c88478a386f9
N=avalonia.angle.windows.natives
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
curl -sSf --retry 5 -o "$TMP/angle.zip" "https://api.nuget.org/v3-flatcontainer/$N/$V/$N.$V.nupkg"
echo "$SUM  $TMP/angle.zip" | sha256sum -c -
unzip -q -o -j "$TMP/angle.zip" runtimes/win-x64/native/av_libglesv2.dll LICENSE -d "$TMP"
mkdir -p "$OUT"
cp "$TMP/av_libglesv2.dll" "$OUT/"
cp "$TMP/LICENSE" "$OUT/LICENCE-ANGLE.txt"
