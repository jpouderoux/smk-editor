#!/usr/bin/env bash
# Windows x64 build from Linux. Prerequisites: sudo apt install mingw-w64 (and wine for --smoke);
# rustup target add x86_64-pc-windows-gnu (scripts/install-deps-linux.sh --windows does it all)
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
target=x86_64-pc-windows-gnu
exe="target/$target/release/smk-editor.exe"
# The C++ runtime of the SAT solver goes in the program: no DLL to ship.
export CXXSTDLIB_x86_64_pc_windows_gnu=static=stdc++
# CaDiCaL asks for the prefetch instruction through the 3DNow! header (a no-op where it is missing).
export CXXFLAGS_x86_64_pc_windows_gnu="-m3dnow ${CXXFLAGS:-}"
export RUSTFLAGS="-L native=$(dirname "$(x86_64-w64-mingw32-g++ -print-file-name=libstdc++.a)") -C link-arg=-static ${RUSTFLAGS:-}"
cargo build --release --locked --target "$target"
echo "Program: $PWD/$exe"
x86_64-w64-mingw32-objdump -p "$exe" | sed -n 's/.*DLL Name: /  uses /p'
if [[ "${1:-}" == --smoke ]]; then
  prefix="$(mktemp -d)"
  # Wine takes a few seconds to leave its folder.
  trap 'for _ in {1..20}; do rm -rf "$prefix" 2>/dev/null && break; sleep 1; done' EXIT
  run=(env WINEPREFIX="$prefix" WINEDEBUG=-all wine "$exe" --smoke-test)
  if command -v xvfb-run >/dev/null; then run=(xvfb-run -a "${run[@]}"); fi
  timeout 180 "${run[@]}"
fi
