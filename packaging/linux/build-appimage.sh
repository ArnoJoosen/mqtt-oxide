#!/usr/bin/env bash
# Builds dist/MqttOxide-<version>-x86_64.AppImage.
#
# The AppImage needs at least the glibc version of the system it is built on,
# so build it on an old distribution. CI uses Ubuntu 22.04.
set -euo pipefail

cd "$(dirname "$0")/../.."

# Pinned, so that a new upstream build cannot change ours unnoticed.
LINUXDEPLOY_URL=https://github.com/linuxdeploy/linuxdeploy/releases/download/1-alpha-20251107-1/linuxdeploy-x86_64.AppImage
LINUXDEPLOY_SHA256=c20cd71e3a4e3b80c3483cef793cda3f4e990aca14014d23c544ca3ce1270b4d
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

if [[ $(uname -m) != x86_64 ]]; then
  echo "Only x86_64 is supported." >&2
  exit 1
fi

version=$(cargo pkgid | sed 's/.*[#@]//')
# CI sets RELEASE_TAG for a release, which must have the version of Cargo.toml.
if [[ -n ${RELEASE_TAG:-} && $RELEASE_TAG != "v$version" ]]; then
  echo "The tag is $RELEASE_TAG, but Cargo.toml has version $version (tag v$version)." >&2
  exit 1
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

download() { # url sha256 file
  curl --fail --silent --show-error --location --retry 3 --output "$3" "$1"
  echo "$2  $3" | sha256sum --check --quiet
}

download "$LINUXDEPLOY_URL" "$LINUXDEPLOY_SHA256" "$work/linuxdeploy"
download "$RUNTIME_URL" "$RUNTIME_SHA256" "$work/runtime"
chmod +x "$work/linuxdeploy"

cargo build --release --locked
strip -o "$work/mqttoxide" "${CARGO_TARGET_DIR:-target}/release/mqttoxide"

appdir=$work/AppDir
install -Dm644 -t "$appdir/usr/share/doc/mqttoxide" LICENSE licenses/*

mkdir -p dist
# linuxdeploy is an AppImage itself; unpacking it avoids needing FUSE.
export APPIMAGE_EXTRACT_AND_RUN=1
# Its built-in strip is too old for the libraries of newer distributions.
export NO_STRIP=1
export LDAI_RUNTIME_FILE=$work/runtime
export LDAI_OUTPUT=dist/MqttOxide-$version-x86_64.AppImage
"$work/linuxdeploy" \
  --appdir "$appdir" \
  --executable "$work/mqttoxide" \
  --desktop-file packaging/linux/mqtt_oxide.desktop \
  --icon-file packaging/linux/mqttoxide.svg \
  --output appimage

echo "Built $LDAI_OUTPUT"
