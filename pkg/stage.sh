#!/bin/bash
set -euo pipefail

USAGE="usage: pkg/stage.sh DESTINATION [RELEASE_DIR]"
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
DEST="${1:?$USAGE}"
BUILD="${2:-$ROOT/target/release}"

install -Dm755 -t "$DEST/bin" "$BUILD"/{zestshell,zestshell-settings,zestshell-system,zestwall}
ln -sfn zestshell "$DEST/bin/zsctl"
install -Dm644 "$ROOT/data/zestshell-settings.desktop" "$DEST/share/applications/zestshell-settings.desktop"
install -Dm644 -t "$DEST/share/zestshell/settings" "$ROOT"/data/settings/*.toml
install -Dm644 -t "$DEST/share/dbus-1/services" "$ROOT"/data/dbus/*.service
install -Dm644 -t "$DEST/lib/udev/rules.d" "$ROOT"/data/udev/*.rules
install -Dm644 -t "$DEST/share/doc/zestshell" "$ROOT/README.md"
install -Dm644 -t "$DEST/share/doc/zestshell/docs" "$ROOT"/docs/*.md
