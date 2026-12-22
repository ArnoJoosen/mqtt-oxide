#!/usr/bin/env bash
# Installs what CI needs to build and test on Ubuntu/Debian. Run as root.
set -euo pipefail

export DEBIAN_FRONTEND=noninteractive
apt-get update
apt-get install -y --no-install-recommends \
  build-essential ca-certificates clang cmake curl file git jq pkg-config zstd \
  libasound2-dev libfontconfig-dev libfreetype-dev libssl-dev \
  libvulkan-dev libwayland-dev libxcb1-dev libxkbcommon-dev \
  libxkbcommon-x11-dev

curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
echo "$HOME/.cargo/bin" >> "$GITHUB_PATH"
