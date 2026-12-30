#!/usr/bin/env bash
# Build an unpackable prefix for local integration testing. No host installation.
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build --release --locked --bin cartridges
target=${CARGO_TARGET_DIR:-target}
stage=$(mktemp -d "$target/native.XXXXXX")
trap 'rm -rf -- "$stage"' EXIT
id=io.github.jsalopek.Cartridges
name="cartridges-linux-$(uname -m)"
prefix="$stage/$name"
install -Dm755 "$target/release/cartridges" "$prefix/bin/cartridges"
install -Dm644 "packaging/$id.desktop" "$prefix/share/applications/$id.desktop"
install -Dm644 assets/icons/brand.png "$prefix/share/pixmaps/$id.png"
install -Dm644 README.md "$prefix/share/doc/cartridges/README.md"
install -Dm644 -t "$prefix/share/doc/cartridges/docs" docs/spec.md docs/migration.md docs/sources.md docs/verification.md
install -Dm644 -t "$prefix/share/licenses/cartridges" licenses/*
tar -C "$stage" -czf "$target/$name.tar.gz" "$name"
printf 'Created %s/%s.tar.gz\n' "$target" "$name"
