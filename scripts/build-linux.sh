#!/usr/bin/env bash
# Build SMK Editor on Linux, with the emulator core when its sources are there.
# usage: scripts/build-linux.sh [--smoke] [--core FOLDER]
#   --smoke        open the window once and close it, to check the program
#   --core FOLDER  sources of snes9x2010 (../snes9x2010 if not given)
# Prerequisites: scripts/install-deps-linux.sh
set -euo pipefail
here="$PWD"
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
smoke=0 sources=
while (($#)); do
  case "$1" in
    --smoke) smoke=1 ;;
    --core) sources="$(cd -- "$here" && realpath -- "${2:?folder of snes9x2010}")"; shift ;;
    -h | --help) sed -n '2,6s/^# //p' "${BASH_SOURCE[0]}"; exit ;;
    *) echo "unknown option: $1 (see --help)" >&2; exit 2 ;;
  esac
  shift
done
# rustup just installed: its folder is not in the PATH of this terminal yet.
export PATH="$PATH:${CARGO_HOME:-$HOME/.cargo}/bin"
missing=()
for tool in cargo c++ pkg-config; do command -v "$tool" >/dev/null || missing+=("$tool"); done
if command -v pkg-config >/dev/null; then
  for library in alsa libudev; do pkg-config --exists "$library" || missing+=("$library"); done
fi
if ((${#missing[@]})); then
  echo "Missing: ${missing[*]}. Run scripts/install-deps-linux.sh first." >&2
  exit 1
fi

export CARGO_TARGET_DIR="$PWD/target"
cargo build --release --locked
program="$CARGO_TARGET_DIR/release/smk-editor"
core="$CARGO_TARGET_DIR/release/snes9x2010_libretro.so"
if [[ -n "$sources" ]]; then
  scripts/build-core.sh linux "$sources"
elif [[ ! -f "$core" && -f ../snes9x2010/Makefile.libretro ]]; then
  scripts/build-core.sh linux
fi
if ((smoke)); then
  run=("$program" --smoke-test)
  if [[ -z "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]]; then
    command -v xvfb-run >/dev/null || { echo "--smoke needs a display, or xvfb-run" >&2; exit 1; }
    run=(xvfb-run -a "${run[@]}")
  fi
  timeout 60 "${run[@]}"
fi
echo "Program: $program"
if [[ ! -f "$core" ]]; then
  echo "No emulator core: the Test button will ask for one. The cores of RetroArch are found, or build it:"
  echo "  git clone https://github.com/libretro/snes9x2010 ../snes9x2010 && scripts/build-core.sh linux"
fi
