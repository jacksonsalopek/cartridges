#!/usr/bin/env bash
# Build a disposable headless copy. Never patch the application, registry or installed GPUI.
set -euo pipefail
cd "$(dirname "$0")/.."
host=$(rustc -vV | sed -n 's/^host: //p')
gpui=$(cargo metadata --locked --format-version 1 --filter-platform "$host" | python3 -c '
import json,sys,os
print(os.path.dirname(next(p["manifest_path"] for p in json.load(sys.stdin)["packages"] if p["name"]=="gpui" and p["version"]=="0.2.2")))')
root=$PWD
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
mkdir -p "$CARGO_TARGET_DIR"
export CARGO_TARGET_DIR="$(realpath "$CARGO_TARGET_DIR")"
export CARTRIDGES_FIXTURE="$root/.fixtures" NO_AT_BRIDGE=1
unset CARTRIDGES_DEMO_FRIENDS HOST_XDG_CONFIG_HOME HOST_XDG_DATA_HOME
export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}" RUSTUP_HOME="${RUSTUP_HOME:-$HOME/.rustup}"
staging=$(mktemp -d "$CARGO_TARGET_DIR/ui-test.XXXXXX")
trap 'rm -rf -- "$staging"' EXIT
cp -r assets src crates Cargo.lock "$staging/"
cp -r "$gpui" "$staging/gpui"
cp scripts/ui/paint.rs "$staging/gpui/src/platform/test/"
patch -s -d "$staging/gpui" -p1 < scripts/ui/gpui-0.2.2.patch
sed 's/gpui = { version = "=0.2.2"/gpui = { path = "gpui", features = ["test-support"]/' Cargo.toml > "$staging/Cargo.toml"
printf '\n[patch.crates-io]\ngpui = { path = "gpui" }\n' >> "$staging/Cargo.toml"
mkdir -p "$staging/src/flows"
cp scripts/ui/*.rs "$staging/src/flows/"
mv "$staging/src/flows/flows.rs" "$staging/src/flows/mod.rs"
printf '\n#[cfg(test)]\nmod flows;\n' >> "$staging/src/main.rs"
cd "$staging"
cargo test --offline --bin cartridges --no-run
for scale in 1 1.5; do
    base="$staging/scratch/$scale"
    export XDG_CONFIG_HOME="$base/config" XDG_DATA_HOME="$base/data" XDG_CACHE_HOME="$base/cache"
    export QA_SCALE="$scale" QA_OUT="$CARGO_TARGET_DIR/previews/$scale"
    export HOME="$base/home"
    mkdir -p "$QA_OUT" "$HOME"
    cargo test --offline --bin cartridges flows:: -- --nocapture
done
