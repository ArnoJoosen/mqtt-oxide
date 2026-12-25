#!/usr/bin/env bash
# See smoke-test.ps1. This makes it start in the same way as on the other systems.
set -euo pipefail
pwsh -NoProfile -File "$(dirname "$0")/smoke-test.ps1"
