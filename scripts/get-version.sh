#!/usr/bin/env bash
# scripts/get-version.sh
# Читает версию из src-tauri/tauri.conf.json через node scripts/get-version.js
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
node "${SCRIPT_DIR}/get-version.js" "$@"
