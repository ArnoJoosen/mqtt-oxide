#!/usr/bin/env bash
# Installs what CI needs to build and test on Ubuntu/Debian. Run as root.
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends \
  build-essential ca-certificates clang cmake curl file git pkg-config zstd \
  libasound2-dev libfontconfig-dev libfreetype-dev libssl-dev \
  libvulkan-dev libwayland-dev libxcb1-dev libxkbcommon-dev \
  libxkbcommon-x11-dev

# A fixed version, so that a new release of Rust with new lint rules does not suddenly fail CI.
# Raise it now and then, and fix what the new rules find.
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal \
  --default-toolchain 1.100.1 --component clippy --component rustfmt
echo "$HOME/.cargo/bin" >> "$GITHUB_PATH"
