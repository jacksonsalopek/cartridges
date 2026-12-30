#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
sandbox=$(mktemp -d)
trap 'rm -rf -- "$sandbox"' EXIT
export XDG_DATA_HOME="$sandbox/data" XDG_CONFIG_HOME="$sandbox/config" XDG_CACHE_HOME="$sandbox/cache"
mkdir -p "$XDG_DATA_HOME"
touch "$XDG_DATA_HOME/.fixture-root"
export CARTRIDGES_FIXTURE="$PWD/.fixtures"
if [[ ${1:-} == --friends ]]; then
    export CARTRIDGES_DEMO_FRIENDS=1
fi
"${CARTRIDGES_BIN:-target/debug/cartridges}"
