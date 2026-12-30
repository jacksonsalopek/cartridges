#!/usr/bin/env bash
# Keep the local collection across runs without changing the XDG environment
# of Steam, RetroArch, or other children.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
unset CARTRIDGES_FIXTURE CARTRIDGES_DEMO_FRIENDS
binary="$root/target/release/cartridges"
if [[ ! -x "$binary" || "$0" -nt "$binary" || -n $(find "$root/crates" "$root/src" "$root/assets" "$root/Cargo.toml" "$root/Cargo.lock" -newer "$binary" -print -quit) ]]; then
    cargo build --locked --release --manifest-path "$root/Cargo.toml" --bin cartridges --target-dir "$root/target"
fi
exec "$binary" --library-dir "$root/.library" "$@"
