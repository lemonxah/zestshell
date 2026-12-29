#!/bin/bash
set -euo pipefail

STAGED="$(cd "${1:?usage: pkg/tarball/build-tarball.sh STAGED_DIR [VERSION]}" && pwd)"
cd "$(dirname "$0")/../.."
VERSION="${2:-$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/')}"
NAME="zestshell-$VERSION-linux-$(uname -m)"
OUT="$PWD/target/packages"
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
TREE="$WORK/$NAME"

mkdir -p "$TREE/share" "$TREE/lib" "$OUT"
cp -a "$STAGED/bin" "$TREE/bin"
cp -a "$STAGED/share/applications" "$STAGED/share/dbus-1" "$STAGED/share/zestshell" "$TREE/share/"
cp -a "$STAGED/lib/udev" "$TREE/lib/"
install -m755 pkg/tarball/install.sh "$TREE/install.sh"
install -m644 LICENSE README.md "$TREE/"
install -m644 crates/ui/icons/LICENSE "$TREE/LICENSE.lucide"
install -m644 shell/data/LICENSE "$TREE/LICENSE.unicode"

tar -C "$WORK" --sort=name --owner=0 --group=0 --numeric-owner -cf - "$NAME" | xz -T0 -6 > "$OUT/$NAME.tar.xz"
echo "$OUT/$NAME.tar.xz"
