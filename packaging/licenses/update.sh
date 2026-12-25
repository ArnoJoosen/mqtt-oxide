#!/usr/bin/env bash
# Updates LICENSES.txt: our license and those of all libraries, for every system. The app shows
# this file. Most libraries require us to include these texts in the download.
# Run it on Linux after a change of the libraries, and commit the result. CI checks that.
set -euo pipefail

cd "$(dirname "$0")/../.."
out=packaging/licenses/LICENSES.txt

# Pinned, so that a new upstream build cannot change ours unnoticed.
CARGO_ABOUT_URL=https://github.com/EmbarkStudios/cargo-about/releases/download/0.9.3/cargo-about-0.9.3-x86_64-unknown-linux-musl.tar.gz
CARGO_ABOUT_SHA256=3ad1e94ea1e63d69d1961f4fb15ccbbe9575d906111f96d2cb4dce6df48f71b4

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

curl --fail --silent --show-error --location --retry 3 \
  --output "$work/cargo-about.tar.gz" "$CARGO_ABOUT_URL"
echo "$CARGO_ABOUT_SHA256  $work/cargo-about.tar.gz" | sha256sum --check --quiet
tar -xzf "$work/cargo-about.tar.gz" -C "$work" --strip-components=1

"$work/cargo-about" generate --locked --fail \
  --config packaging/licenses/about.toml \
  --output-file "$work/libraries.txt" \
  packaging/licenses/about.hbs
# cargo-about does not see the separate license of the icons inside gpui-kit-assets.
assets=$(cargo metadata --locked --format-version 1 |
  grep -o '"manifest_path":"[^"]*/gpui-kit-assets-[^"]*/Cargo.toml"' | head -n 1 | cut -d'"' -f4)

line=$(printf '=%.0s' {1..80})
{
  printf 'MQTT Oxide\n\n'
  cat LICENSE
  printf '\n%s\nLucide icons\n\n' "$line"
  cat "$(dirname "$assets")/LICENSE-LUCIDE"
  printf '\n%s\n' "$line"
  cat "$work/libraries.txt"
} | sed 's/[[:space:]]*$//' > "$out"
echo "Updated $out"
