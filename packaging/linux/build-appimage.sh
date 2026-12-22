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
CARGO_ABOUT_URL=https://github.com/EmbarkStudios/cargo-about/releases/download/0.9.3/cargo-about-0.9.3-x86_64-unknown-linux-musl.tar.gz
CARGO_ABOUT_SHA256=3ad1e94ea1e63d69d1961f4fb15ccbbe9575d906111f96d2cb4dce6df48f71b4
RUNTIME_URL=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
RUNTIME_SHA256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

if [[ $(uname -m) != x86_64 ]]; then
  echo "Only x86_64 is supported." >&2
  exit 1
fi

version=$(cargo pkgid | sed 's/.*[#@]//')
# CI sets RELEASE_TAG for a release, which must have the version of Cargo.toml.
if [[ -n ${RELEASE_TAG:-} && ${RELEASE_TAG#v} != "$version" ]]; then
  echo "The tag is $RELEASE_TAG, but Cargo.toml has version $version. Use the tag v$version." >&2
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
download "$CARGO_ABOUT_URL" "$CARGO_ABOUT_SHA256" "$work/cargo-about.tar.gz"
tar -xzf "$work/cargo-about.tar.gz" -C "$work" --strip-components=1
chmod +x "$work/linuxdeploy"

cargo build --release --locked
strip -o "$work/mqttoxide" "${CARGO_TARGET_DIR:-target}/release/mqttoxide"

appdir=$work/AppDir
doc=$appdir/usr/share/doc/mqttoxide
install -Dm644 -t "$doc" LICENSE
# The license texts of all libraries, which most of them require us to include.
"$work/cargo-about" generate --locked --fail \
  --config packaging/licenses/about.toml \
  --output-file "$doc/THIRD-PARTY-LICENSES.txt" \
  packaging/licenses/about.hbs
# cargo-about does not see the separate license of the icons inside gpui-kit-assets.
assets=$(cargo metadata --locked --format-version 1 |
  grep -o '"manifest_path":"[^"]*/gpui-kit-assets-[^"]*/Cargo.toml"' | head -n 1 | cut -d'"' -f4)
install -Dm644 "$(dirname "$assets")/LICENSE-LUCIDE" "$doc/LUCIDE-ICONS-LICENSE.txt"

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
