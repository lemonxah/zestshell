#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/../.."
[ "${ZESTSHELL_INNER:-}" = 1 ] || exec pkg/container.sh appimage "${1:-ubuntu:22.04}" pkg/appimage/build-appimage.sh

VERSION=$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/')
APPDIR="$CARGO_TARGET_DIR/AppDir"
OUT="$PWD/target/packages"
NAME="zestshell-$VERSION-x86_64.AppImage"

cargo build --workspace --release --locked
rm -rf "$APPDIR"
mkdir -p "$OUT"
pkg/stage.sh "$APPDIR/usr" "$CARGO_TARGET_DIR/release"
pkg/tarball/build-tarball.sh "$APPDIR/usr" "$VERSION"

SYSTEM="/usr/lib/$(gcc -print-multiarch)"
for lib in libxkbcommon.so.0 libwayland-client.so.0 libwayland-egl.so.1; do
    install -Dm644 "$SYSTEM/$lib" "$APPDIR/usr/lib/fallback/$lib/$lib"
done
for package in libxkbcommon0 libwayland-client0 libwayland-egl1; do
    install -Dm644 "/usr/share/doc/$package/copyright" "$APPDIR/usr/share/doc/$package/copyright"
done

install -Dm644 LICENSE "$APPDIR/usr/share/doc/zestshell/LICENSE"
install -Dm644 crates/ui/icons/LICENSE "$APPDIR/usr/share/doc/zestshell/LICENSE.lucide"
install -Dm644 shell/data/LICENSE "$APPDIR/usr/share/doc/zestshell/LICENSE.unicode"
install -m755 pkg/appimage/AppRun "$APPDIR/AppRun"
install -m755 pkg/tarball/install.sh "$APPDIR/install.sh"
install -m644 pkg/appimage/zestshell.desktop "$APPDIR/zestshell.desktop"
sed 's/currentColor/#7f9ccf/' crates/ui/icons/app-window.svg | rsvg-convert -w 256 -h 256 -o "$APPDIR/zestshell.png"
cp "$APPDIR/zestshell.png" "$APPDIR/.DirIcon"

cd "$OUT"
rm -f "$NAME" "$NAME.zsync"
ARCH=x86_64 VERSION="$VERSION" appimagetool --runtime-file /opt/runtime-x86_64 "$APPDIR" "$NAME"
