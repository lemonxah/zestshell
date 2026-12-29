#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/.."
[ $# -gt 0 ] || { echo "usage: pkg/try.sh IMAGE..." >&2; exit 1; }
ENGINE=$(command -v podman || command -v docker || true)
[ -n "$ENGINE" ] || { echo "podman or docker is required" >&2; exit 1; }
VERSION=$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/')

inside() {
    set -Eeuo pipefail
    trap 'echo "FAILED on $IMAGE: $BASH_COMMAND" >&2' ERR
    export DEBIAN_FRONTEND=noninteractive
    starts() {
        for program in zestshell zestshell-settings zestshell-system zestwall; do
            [ "$("$@" "$program" --version)" = "$program $EXPECTED" ]
        done
        "$@" zsctl --help | grep 'zsctl <command>' >/dev/null
        echo "OK $KIND on $IMAGE"
    }
    services() {
        for service in System:zestshell-system Term:zestshell-system\ zestterm Wallpaper:zestwall\ settings; do
            grep -qx "Exec=$2/${service#*:}" "$1/dbus-1/services/org.zest.${service%%:*}.service"
        done
        for settings in lock shell system wallpaper zestterm; do
            [ -s "$1/zestshell/settings/$settings.toml" ]
        done
        [ -s "$1/applications/zestshell-settings.desktop" ]
    }
    . /etc/os-release
    shopt -s nullglob
    tried=
    release="$ID${VERSION_ID%%.*}"
    if [ "$ID" = ubuntu ]; then
        [ "${VERSION_ID%%.*}" -ge 24 ] && release=debian13 || release=debian12
    fi
    deb=(/packages/*"-${release}"_*.deb)
    if [ "$ID" != fedora ] && [ ${#deb[@]} -gt 0 ]; then
        KIND=deb
        apt-get update -qq
        apt-get install -y -qq --no-install-recommends "${deb[0]}" >/dev/null 2>&1
        services /usr/share /usr/bin
        [ -s /usr/lib/udev/rules.d/70-zestshell.rules ]
        starts env
        tried=1
    fi
    rpm=(/packages/*.rpm)
    if [ "$ID" = fedora ] && [ ${#rpm[@]} -gt 0 ]; then
        KIND=rpm
        dnf install -y -q --setopt=install_weak_deps=False "${rpm[0]}" >/dev/null
        services /usr/share /usr/bin
        [ -s /usr/lib/udev/rules.d/70-zestshell.rules ]
        starts env
        tried=1
    fi
    export HOME=/tmp/home
    mkdir -p "$HOME"
    image=(/packages/*.AppImage)
    if [ ${#image[@]} -gt 0 ]; then
        KIND=AppImage
        cp "${image[0]}" /tmp/zestshell.AppImage
        chmod +x /tmp/zestshell.AppImage
        export APPIMAGE_EXTRACT_AND_RUN=1
        starts /tmp/zestshell.AppImage
        APPIMAGE=/tmp/zestshell.AppImage /tmp/zestshell.AppImage --install
        services "$HOME/.local/share" "$HOME/.local/bin"
        starts env PATH="$HOME/.local/bin:$PATH"
        rm -r "$HOME/.local"
        tried=1
    fi
    tarball=(/packages/*.tar.xz)
    if [ ${#tarball[@]} -gt 0 ]; then
        KIND=tarball
        [ "$ID" = fedora ] || { apt-get update -qq && apt-get install -y -qq xz-utils >/dev/null 2>&1; }
        mkdir -p /tmp/tree
        tar -xJf "${tarball[0]}" -C /tmp/tree
        if [ "$ID" = fedora ]; then
            dnf install -y -q libxkbcommon >/dev/null
        else
            apt-get install -y -qq libxkbcommon0 >/dev/null 2>&1
        fi
        /tmp/tree/*/install.sh
        services "$HOME/.local/share" "$HOME/.local/bin"
        starts env PATH="$HOME/.local/bin:$PATH"
        tried=1
    fi
    [ -n "$tried" ] || { echo "no package for $IMAGE in target/packages" >&2; exit 1; }
}

for image in "$@"; do
    "$ENGINE" run --rm -v "$PWD/target/packages:/packages:ro,Z" -e "IMAGE=$image" -e "EXPECTED=$VERSION" \
        "$image" bash -c "$(declare -f inside); inside"
done
