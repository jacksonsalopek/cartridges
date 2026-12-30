#!/usr/bin/env bash
# Test with a disposable copy by default. --apply opts into editing the
# sibling checkout, leaving any unrelated work and installed binaries alone.
set -euo pipefail
root=$(cd "$(dirname "$0")/.." && pwd)
apply=false
if [[ ${1:-} == --apply ]]; then
    apply=true
    shift
fi
if (( $# > 1 )); then
    echo "Usage: $0 [--apply] [TRIBUTARY_CHECKOUT]" >&2
    exit 2
fi
app=$(realpath "${1:-$root/../fluidaudio/tributary}")
shared=$root/crates/fluid-ui
patch=$root/integrations/tributary.patch
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
test -f "$app/crates/gui/src/sidebar.rs"
linked=false
if [[ -L $app/crates/fluid-ui && $app/crates/fluid-ui -ef $shared ]]; then
    # Confirm the adapter is in place before testing a linked checkout.
    git -C "$app" apply --reverse --check "$patch"
    linked=true
elif [[ -e $app/crates/fluid-ui || -L $app/crates/fluid-ui ]]; then
    echo "A crates/fluid-ui entry already exists. Leaving it untouched." >&2
    exit 1
else
    git -C "$app" apply --check "$patch"
fi
if [[ $apply == true ]]; then
    if [[ $linked == true ]]; then
        echo "Tributary already links to $shared."
        exit 0
    fi
    ln -srT "$shared" "$app/crates/fluid-ui"
    if ! git -C "$app" apply "$patch"; then
        unlink "$app/crates/fluid-ui"
        exit 1
    fi
    echo "Linked Tributary to $shared. Review the checkout before committing."
    exit 0
fi
mkdir -p "$root/target"
scratch=$(mktemp -d "$root/target/tributary-ui.XXXXXXXX")
trap 'rm -rf -- "$scratch"' EXIT
cp -r "$app/Cargo.lock" "$app/Cargo.toml" "$app/crates" "$scratch"
if [[ $linked == true ]]; then
    # The copied relative link was resolved from the original checkout.
    unlink "$scratch/crates/fluid-ui"
else
    patch -s -d "$scratch" -p1 < "$patch"
fi
ln -sT "$shared" "$scratch/crates/fluid-ui"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
export ZIG_GLOBAL_CACHE_DIR="${ZIG_GLOBAL_CACHE_DIR:-$root/target/zig-shared}"
export ZIG_LOCAL_CACHE_DIR="${ZIG_LOCAL_CACHE_DIR:-$root/target/zig-local}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
cargo test --locked --manifest-path "$scratch/Cargo.toml" -p tributary
