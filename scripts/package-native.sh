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
for icon in packaging/icons/hicolor/*/apps/"$id".{png,svg} packaging/icons/hicolor/symbolic/apps/"$id"-symbolic.svg; do
    install -Dm644 "$icon" "$prefix/share/${icon#packaging/}"
done
for file in README.md CONTRIBUTING.md docs/{guide,installation,spec,migration,sources,verification}.md \
            assets/icons/brand.png assets/icons/{steam,heroic,lutris,itch,retroarch}.svg \
            docs/images/{library,cover-grid,desktop-list,playlist,list,details,search}.png \
            docs/images/cartridges-spin.gif; do
    install -Dm644 "$file" "$prefix/share/doc/cartridges/$file"
done
install -Dm644 -t "$prefix/share/licenses/cartridges" licenses/*
ln -s ../../licenses/cartridges "$prefix/share/doc/cartridges/licenses"
tar -C "$stage" -czf "$target/$name.tar.gz" "$name"
printf 'Created %s/%s.tar.gz\n' "$target" "$name"
