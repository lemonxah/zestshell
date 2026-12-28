#!/bin/bash
set -euo pipefail

IMAGE="${1:-}"
cd "$(dirname "$0")"
[ -d share ] || cd usr
BIN="$HOME/.local/bin"
SHARE="${XDG_DATA_HOME:-$HOME/.local/share}"
mkdir -p "$BIN" "$SHARE/applications" "$SHARE/dbus-1/services" "$SHARE/zestshell/settings"

for program in bin/*; do
    if [ -n "$IMAGE" ]; then
        ln -sfn "$IMAGE" "$BIN/${program##*/}"
    else
        cp -P --remove-destination "$program" "$BIN/"
    fi
done
cp --remove-destination share/zestshell/settings/*.toml "$SHARE/zestshell/settings/"
for service in share/dbus-1/services/*.service; do
    sed "s|^Exec=/usr/bin/|Exec=$BIN/|" "$service" > "$SHARE/dbus-1/services/${service##*/}"
done
sed "s|^Exec=\(.*\)|Exec=\"$BIN/\1\"|; s|^TryExec=\(.*\)|TryExec=$BIN/\1|" \
    share/applications/zestshell-settings.desktop > "$SHARE/applications/zestshell-settings.desktop"

echo "The programs are in $BIN"
echo "D-Bus finds the settings services after the next login"
