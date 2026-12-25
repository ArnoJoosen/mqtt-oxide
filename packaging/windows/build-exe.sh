#!/usr/bin/env bash
# Builds dist/MqttOxide-<version>-x86_64-windows.exe. Runs on Windows, in Git Bash.
# The app needs no other files. Its license texts are in the menu, under Licenses.
set -euo pipefail

cd "$(dirname "$0")/../.."

version=$(packaging/version.sh)
program=dist/MqttOxide-$version-x86_64-windows.exe

# Without this, the app needs the Visual C++ runtime, which not every computer has.
export RUSTFLAGS="-C target-feature=+crt-static"
cargo build --release --locked

mkdir -p dist
cp target/release/mqttoxide.exe "$program"

echo "Built $program"
