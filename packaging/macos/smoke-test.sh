#!/usr/bin/env bash
# Opens the finished dmg, starts the app and checks that its window opens and stays open.
set -euo pipefail

cd "$(dirname "$0")/../.."

work=$(mktemp -d)
app_id=''
finish() {
  [[ -z $app_id ]] || kill "$app_id" 2>/dev/null || true
  sleep 1
  hdiutil detach -quiet -force "$work/disk" || true
}
trap finish EXIT

hdiutil attach -quiet -nobrowse -readonly -mountpoint "$work/disk" dist/MqttOxide-*-macos.dmg
"$work/disk/MQTT Oxide.app/Contents/MacOS/mqttoxide" &
app_id=$!

# Exits with 0 when this process has a normal window on the screen.
cat > "$work/window.swift" <<'EOF'
import CoreGraphics
import Foundation
let id = Int(CommandLine.arguments[1])!
let windows = CGWindowListCopyWindowInfo([.optionOnScreenOnly], kCGNullWindowID) as? [[String: Any]] ?? []
let found = windows.contains {
    $0[kCGWindowOwnerPID as String] as? Int == id && $0[kCGWindowLayer as String] as? Int == 0
}
exit(found ? 0 : 1)
EOF
swiftc -o "$work/window" "$work/window.swift"

for _ in {1..60}; do
  kill -0 "$app_id" || { echo "FAILED: the app stopped" >&2; exit 1; }
  if "$work/window" "$app_id"; then
    sleep 5
    kill -0 "$app_id" || { echo "FAILED: the app stopped after its window opened" >&2; exit 1; }
    echo "The macOS app opens."
    exit 0
  fi
  sleep 0.5
done
echo "FAILED: no window opened" >&2
exit 1
