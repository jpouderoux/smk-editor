#!/usr/bin/env bash
# Install what is needed to build SMK Editor on Linux.
# usage: scripts/install-deps-linux.sh [-y] [--windows]
#   -y         do not ask for confirmation
#   --windows  also what scripts/build-windows-cross.sh needs (Debian, Ubuntu, Fedora, Arch)
# Packages of the system: apt, dnf, pacman or zypper, with sudo. Rust: rustup, in the home folder,
# unless a recent one is there.
set -euo pipefail
cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.."
yes=0 windows=0
for option in "$@"; do
  case "$option" in
    -y | --yes) yes=1 ;;
    --windows) windows=1 ;;
    -h | --help) sed -n '2,7s/^# //p' "${BASH_SOURCE[0]}"; exit ;;
    *) echo "unknown option: $option (see --help)" >&2; exit 2 ;;
  esac
done
root=()
if [[ $EUID != 0 ]]; then
  command -v sudo >/dev/null || { echo "sudo is missing: run this script as root for the packages" >&2; exit 1; }
  root=(sudo)
fi
confirm=()

# Compiler, ALSA (sound), udev (gamepads), then the libraries a window needs when it opens.
if command -v apt-get >/dev/null; then
  packages=(build-essential pkg-config libasound2-dev libudev-dev curl ca-certificates git
    libgl1 libegl1 libwayland-client0 libxkbcommon0 libxkbcommon-x11-0 libx11-xcb1 libxcursor1 libxi6 libxrandr2)
  ((windows)) && packages+=(mingw-w64 wine xvfb xauth)
  ((yes)) && confirm=(-y)
  "${root[@]}" apt-get update
  "${root[@]}" apt-get install "${confirm[@]}" "${packages[@]}"
elif command -v dnf >/dev/null; then
  packages=(gcc gcc-c++ make pkgconf-pkg-config alsa-lib-devel systemd-devel curl ca-certificates git
    libglvnd-glx libglvnd-egl libwayland-client libxkbcommon libxkbcommon-x11 libX11-xcb libXcursor libXi libXrandr)
  ((windows)) && packages+=(mingw64-gcc-c++ mingw64-winpthreads-static wine xorg-x11-server-Xvfb)
  ((yes)) && confirm=(-y)
  "${root[@]}" dnf install "${confirm[@]}" "${packages[@]}"
elif command -v pacman >/dev/null; then
  packages=(base-devel alsa-lib systemd-libs curl ca-certificates git
    libglvnd wayland libxkbcommon libxkbcommon-x11 libx11 libxcursor libxi libxrandr)
  ((windows)) && packages+=(mingw-w64-gcc wine xorg-server-xvfb)
  ((yes)) && confirm=(--noconfirm)
  "${root[@]}" pacman -S --needed "${confirm[@]}" "${packages[@]}"
elif command -v zypper >/dev/null; then
  ((windows)) && { echo "--windows is not supported on openSUSE" >&2; exit 1; }
  packages=(gcc gcc-c++ make pkgconf-pkg-config alsa-devel libudev-devel curl ca-certificates git tar gzip
    libglvnd libwayland-client0 libxkbcommon0 libxkbcommon-x11-0 libX11-xcb1 libXcursor1 libXi6 libXrandr2)
  ((yes)) && confirm=(-y)
  "${root[@]}" zypper install "${confirm[@]}" "${packages[@]}"
else
  echo "Unknown distribution. Install a C++ compiler, make, pkg-config, git, curl and the development files of ALSA and udev, then run this script again." >&2
  exit 1
fi

# Rust: the version Cargo.toml asks for, or later.
wanted="$(sed -n 's/^rust-version = "\(.*\)"/\1/p' Cargo.toml)"
export PATH="$PATH:${CARGO_HOME:-$HOME/.cargo}/bin"
recent() {
  local have
  have="$(rustc --version 2>/dev/null | cut -d' ' -f2)" && [[ -n "$have" ]] &&
    [[ "$(printf '%s\n' "$wanted" "$have" | sort -V | head -1)" == "$wanted" ]]
}
fresh=0
if ! recent; then
  if command -v rustup >/dev/null; then
    rustup update stable
    rustup default stable
  else
    echo "Rust $wanted or later is needed: installing rustup from https://rustup.rs"
    installer="$(mktemp)"
    trap 'rm -f "$installer"' EXIT
    curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs -o "$installer"
    options=(--profile minimal)
    # A Rust of the distribution, too old, may stay beside it.
    ((yes)) && options+=(-y)
    RUSTUP_INIT_SKIP_PATH_CHECK=yes sh "$installer" "${options[@]}"
    fresh=1
  fi
  export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
  hash -r
  recent || { echo "Rust is still older than $wanted: $(rustc --version 2>&1)" >&2; exit 1; }
fi
if ((windows)); then
  command -v rustup >/dev/null || { echo "The Windows build needs rustup: https://rustup.rs" >&2; exit 1; }
  rustup target add x86_64-pc-windows-gnu
fi
echo
echo "Ready, with $(rustc --version)."
((fresh)) && echo "In this terminal, first run: . \"${CARGO_HOME:-$HOME/.cargo}/env\""
echo "Next: scripts/build-linux.sh"
