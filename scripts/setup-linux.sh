#!/usr/bin/env bash
# One-time setup for Debian / Ubuntu / Linux Mint.
# Installs system libraries needed to build Tauri + xcap (screen capture),
# then installs the Rust toolchain via rustup if it is missing.
set -euo pipefail

echo "==> Installing system dependencies (sudo required)..."
sudo apt update
sudo apt install -y \
  build-essential curl wget file pkg-config \
  libwebkit2gtk-4.1-dev \
  libxdo-dev \
  libssl-dev \
  libayatana-appindicator3-dev \
  librsvg2-dev \
  libx11-dev libxcb1-dev libxcb-randr0-dev \
  libpipewire-0.3-dev libspa-0.2-dev \
  libwayland-dev libxkbcommon-dev \
  libgbm-dev libegl-dev libgl1-mesa-dev libdrm-dev libgles2 libegl1 \
  clang

# Load cargo into PATH if rustup was installed earlier.
# shellcheck disable=SC1091
[ -f "$HOME/.cargo/env" ] && . "$HOME/.cargo/env"

if ! command -v cargo >/dev/null 2>&1; then
  echo "==> Installing Rust (rustup)..."
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
  # shellcheck disable=SC1091
  source "$HOME/.cargo/env"
fi

echo "==> Rust: $(rustc --version) / $(cargo --version)"
echo
echo "Done. Now run:"
echo "  cd src-tauri && cargo run"
echo "(first build takes a few minutes; a tray icon appears - click it -> Settings…)"
