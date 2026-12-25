#!/usr/bin/env bash
# Builds dist/MqttOxide-<version>-macos.dmg, for Apple and Intel processors. Runs on macOS.
# Needs the folder dist/licenses, made on Linux by packaging/licenses/collect.sh.
set -euo pipefail

cd "$(dirname "$0")/../.."

version=$(packaging/version.sh)
export MACOSX_DEPLOYMENT_TARGET=11.0

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
contents="$work/MQTT Oxide.app/Contents"
mkdir -p "$contents/MacOS" "$contents/Resources" dist

programs=()
for target in aarch64-apple-darwin x86_64-apple-darwin; do
  rustup target add "$target"
  cargo build --release --locked --target "$target"
  programs+=("target/$target/release/mqttoxide")
done
lipo -create "${programs[@]}" -output "$contents/MacOS/mqttoxide"
strip "$contents/MacOS/mqttoxide"

sed "s/@VERSION@/$version/" packaging/macos/Info.plist > "$contents/Info.plist"
plutil -lint "$contents/Info.plist"
cp packaging/macos/mqttoxide.icns dist/licenses/* "$contents/Resources/"

# "-" is a signature without an Apple account. Apple processors refuse apps without any.
codesign --force --sign - "$work/MQTT Oxide.app"
codesign --verify --strict "$work/MQTT Oxide.app"

ln -s /Applications "$work/Applications"
hdiutil create -quiet -ov -format UDZO -volname "MQTT Oxide" -srcfolder "$work" \
  "dist/MqttOxide-$version-macos.dmg"

echo "Built dist/MqttOxide-$version-macos.dmg"
