#!/usr/bin/env bash
# Make the packages of a release in dist/, for Linux and Windows, from the last commit.
# usage: scripts/package.sh [source folder of snes9x2010]
# Needs Docker (the Linux program is built in an old system, to run on more of them) and what
# scripts/build-windows-cross.sh needs. The emulator core, which has its own licence, goes in packages of its own.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
core="${1:-../snes9x2010}"
version="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)"
docker build -q -t smk-editor-package --build-arg RUST="$(rustc --version | cut -d' ' -f2)" scripts/package
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work"/{linux,windows,core,out,work-linux,work-windows}
for system in linux windows; do git archive HEAD | tar x -C "$work/$system"; done
if [[ -f "$core/Makefile.libretro" ]]; then git -C "$core" archive HEAD | tar x -C "$work/core"; fi
docker run --rm --user "$(id -u):$(id -g)" -e HOME=/tmp -v "$work/linux:/src" -v "$work/core:/core:ro" -v "$work/work-linux:/work" -v "$work/out:/out" \
  smk-editor-package bash /src/scripts/package/make.sh linux "$version" /src /core /work /out &
linux=$!
bash "$work/windows/scripts/package/make.sh" windows "$version" "$work/windows" "$work/core" "$work/work-windows" "$work/out" || { wait; exit 1; }
wait "$linux"
rm -rf dist
mkdir dist
(cd "$work/out" && sha256sum ./*.* | sed 's# \./# #' >SHA256SUMS)
cp "$work"/out/* dist/
ls -l dist
