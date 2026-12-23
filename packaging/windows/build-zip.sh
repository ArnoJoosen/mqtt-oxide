#!/usr/bin/env bash
# Builds dist/MqttOxide-<version>-x86_64-windows.zip. Runs on Windows, in Git Bash.
# Needs the folder dist/licenses, made on Linux by packaging/licenses/collect.sh.
set -euo pipefail

cd "$(dirname "$0")/../.."

version=$(packaging/version.sh)
folder=dist/MqttOxide

# Without this, the app needs the Visual C++ runtime, which not every computer has.
export RUSTFLAGS="-C target-feature=+crt-static"
cargo build --release --locked

mkdir -p "$folder"
cp target/release/mqttoxide.exe "$folder/MqttOxide.exe"
cp dist/licenses/* "$folder/"
(cd dist && 7z a -bso0 "MqttOxide-$version-x86_64-windows.zip" MqttOxide)

echo "Built dist/MqttOxide-$version-x86_64-windows.zip"
