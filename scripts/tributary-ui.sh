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
footer=$root/integrations/tributary-footer.patch
unset GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE
test -f "$app/crates/gui/src/sidebar.rs"
# Treat a disposable checkout nested in another repository as its own root.
export GIT_CEILING_DIRECTORIES="$(dirname "$app"):$root/target"
linked=false
patches=("$patch" "$footer")
if [[ -L $app/crates/fluid-ui && $app/crates/fluid-ui -ef $shared ]]; then
    # An existing link can predate the shared footer. Verify the base adapter
    # before considering an upgrade, then apply only the missing changes.
    git -C "$app" apply --reverse --check "$patch"
    linked=true
    if git -C "$app" apply --reverse --check "$footer" 2>/dev/null; then
        patches=()
    else
        patches=("$footer")
    fi
elif [[ -e $app/crates/fluid-ui || -L $app/crates/fluid-ui ]]; then
    echo "A crates/fluid-ui entry already exists. Leaving it untouched." >&2
    exit 1
fi
if (( ${#patches[@]} )); then
    git -C "$app" apply --check "${patches[@]}"
fi
if [[ $apply == true ]]; then
    if (( ! ${#patches[@]} )); then
        echo "Tributary already links to $shared."
        exit 0
    fi
    if [[ $linked == false ]]; then
        ln -srT "$shared" "$app/crates/fluid-ui"
    fi
    if ! git -C "$app" apply "${patches[@]}"; then
        if [[ $linked == false ]]; then
            unlink "$app/crates/fluid-ui"
        fi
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
fi
if (( ${#patches[@]} )); then
    git -C "$scratch" apply "${patches[@]}"
fi
ln -sT "$shared" "$scratch/crates/fluid-ui"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
export ZIG_GLOBAL_CACHE_DIR="${ZIG_GLOBAL_CACHE_DIR:-$root/target/zig-shared}"
export ZIG_LOCAL_CACHE_DIR="${ZIG_LOCAL_CACHE_DIR:-$root/target/zig-local}"
export CARGO_PROFILE_DEV_DEBUG="${CARGO_PROFILE_DEV_DEBUG:-0}"
cargo test --locked --manifest-path "$scratch/Cargo.toml" -p tributary
