#!/bin/sh
# Compile l'essai depuis Linux (mingw-w64).
set -e
cd "$(dirname "$0")"
x86_64-w64-mingw32-windres essai.rc -O coff -o /tmp/essai-res.o
x86_64-w64-mingw32-gcc -O2 -Wall -municode -mwindows -static -s essai.c /tmp/essai-res.o \
    -o zogmate-essai-overlay.exe -lgdi32 -lshell32
