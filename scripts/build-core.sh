#!/usr/bin/env bash
# Build the emulator core used to test the tracks, and put it next to the program.
# usage: scripts/build-core.sh linux|windows [source folder of snes9x2010]
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
system="${1:?linux or windows}"
source="${2:-../snes9x2010}"
[[ -f "$source/Makefile.libretro" ]] || { echo "snes9x2010 not found in $source: https://github.com/libretro/snes9x2010" >&2; exit 1; }
case "$system" in
  linux) options=(platform=unix) name=snes9x2010_libretro.so out=target/release ;;
  windows) options=(platform=win CC=x86_64-w64-mingw32-gcc CXX=x86_64-w64-mingw32-g++) name=snes9x2010_libretro.dll out=target/x86_64-pc-windows-gnu/release ;;
  *) echo "linux or windows" >&2; exit 1 ;;
esac
# In a copy: the source folder stays clean.
work="target/core-$system"
mkdir -p "$work" "$out"
git -C "$source" archive HEAD | tar x -C "$work"
make -C "$work" -f Makefile.libretro "${options[@]}" -j"$(nproc)" >"$work/build.log" 2>&1 || { tail -20 "$work/build.log" >&2; exit 1; }
strip "$work/$name" 2>/dev/null || true
cp "$work/$name" "$work/LICENSE.txt" "$out/"
mv "$out/LICENSE.txt" "$out/snes9x2010-LICENSE.txt"
echo "Core: $PWD/$out/$name"
