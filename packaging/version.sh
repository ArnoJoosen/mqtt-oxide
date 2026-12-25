#!/usr/bin/env bash
# Prints the version of the app.
set -euo pipefail

cd "$(dirname "$0")/.."

version=$(cargo pkgid | sed 's/.*[#@]//')
# CI sets RELEASE_TAG for a release, which must have the version of Cargo.toml.
if [[ -n ${RELEASE_TAG:-} && ${RELEASE_TAG#v} != "$version" ]]; then
  echo "The tag is $RELEASE_TAG, but Cargo.toml has version $version. Use the tag v$version." >&2
  exit 1
fi
echo "$version"
