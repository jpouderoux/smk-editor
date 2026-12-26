#!/usr/bin/env bash
# Build one package, from a clean copy of the sources. Called by scripts/package.sh, in the container for Linux.
# usage: make.sh linux|windows VERSION SOURCES CORE WORK OUT
set -euo pipefail
system="$1" version="$2" src="$3" core="$4" work="$5" out="$6"
cd "$src"
# No path of this computer in the program
map=
for folder in "${CARGO_HOME:-$HOME/.cargo}=/cargo" "$(rustc --print sysroot)=/rust" "$src=/src"; do
  export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$folder"
  map+=" -ffile-prefix-map=$folder"
done
export CFLAGS="$map" CXXFLAGS="$map"
if [[ "$system" == linux ]]; then
  triple=x86_64-unknown-linux-gnu program=smk-editor library=snes9x2010_libretro.so options=(platform=unix)
  cargo build --release --locked --target "$triple"
else
  triple=x86_64-pc-windows-gnu program=smk-editor.exe library=snes9x2010_libretro.dll
  options=(platform=win CC=x86_64-w64-mingw32-gcc CXX=x86_64-w64-mingw32-g++)
  scripts/build-windows-cross.sh
fi
folders=("smk-editor-$version-$system-x64")
to="$work/${folders[0]}"
mkdir -p "$to/licences" "$to/docs"
cp "target/$triple/release/$program" README.md LICENSE "$to/"
cp docs/*.png "$to/docs/"
cp assets/fonts/*.txt "$to/licences/"
python3 scripts/package/third_party.py "$triple" >"$to/licences/libraries.txt"
if [[ -f "$core/Makefile.libretro" ]]; then
  folders+=("snes9x2010-core-$system-x64")
  to="$work/${folders[1]}"
  mkdir -p "$to"
  cp -r "$core" "$work/core"
  env -u CFLAGS -u CXXFLAGS make -C "$work/core" -f Makefile.libretro "${options[@]}" -j"$(nproc)" >"$work/core.log" 2>&1 || { tail -20 "$work/core.log" >&2; exit 1; }
  strip "$work/core/$library"
  cp "$work/core/$library" "$to/"
  cp "$work/core/LICENSE.txt" "$to/snes9x2010-LICENSE.txt"
fi
cd "$work"
for folder in "${folders[@]}"; do
  if [[ "$system" == linux ]]; then tar czf "$out/$folder.tar.gz" "$folder"; else zip -qr "$out/$folder.zip" "$folder"; fi
done
