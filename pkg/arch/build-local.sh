#!/bin/bash
set -euo pipefail

cd "$(dirname "$0")/../.."
VERSION=$(grep '^version' Cargo.toml | head -1 | sed 's/.*"\(.*\)".*/\1/')
WORK=target/package
mkdir -p "$WORK"
cp pkg/arch/zestshell/PKGBUILD "$WORK/PKGBUILD"
git ls-files --cached --others --exclude-standard -z |
    tar --null --files-from=- --transform "s|^|zestshell-$VERSION/|" -czf "$WORK/zestshell-${VERSION/-/}.tar.gz"
cd "$WORK"
OLD="src/zestshell-$VERSION"
[ ! -d "$OLD" ] || find "$OLD" -mindepth 1 -maxdepth 1 ! -name target -exec rm -rf {} +
makepkg --force --nodeps --noconfirm
makepkg --packagelist
