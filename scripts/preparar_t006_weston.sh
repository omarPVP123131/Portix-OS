#!/usr/bin/env bash
# Extrae sin modificar weston-simple-shm del paquete oficial de Debian trixie.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/build/packages"
DEB="$OUT/weston_14.0.2-1_amd64.deb"
URL="https://deb.debian.org/debian/pool/main/w/weston/weston_14.0.2-1_amd64.deb"
DEB_SHA="cb2cddfc082a6f14d15e4682cdbb9778439f9b89123ed41356f108ccb3ebb48e"
BIN_SHA="381e550976bd0060e6d795bf82f35ca9625a15a3779401beb49ad218ed85b43c"
TERM_SHA="2a17b4f5f75892187156e9a9cccafd9d495cc6e3dfe7acb52bff9c5289b13e9b"
mkdir -p "$OUT"
if [[ ! -f "$DEB" ]]; then
    curl -fL --retry 3 --output "$DEB.tmp" "$URL"
    mv "$DEB.tmp" "$DEB"
fi
echo "$DEB_SHA  $DEB" | sha256sum -c -
TMP=$(mktemp -d "$OUT/.t006-weston.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
dpkg-deb -x "$DEB" "$TMP"
install -m 0755 "$TMP/usr/bin/weston-simple-shm" "$OUT/weston-simple-shm"
install -m 0755 "$TMP/usr/bin/weston-terminal" "$OUT/weston-terminal"
mkdir -p "$OUT/weston-data"
for asset in sign_close.png sign_maximize.png sign_minimize.png; do
    install -m 0644 "$TMP/usr/share/weston/$asset" "$OUT/weston-data/$asset"
done
sha256sum "$OUT"/weston-data/*.png > "$OUT/weston-data-sha256.txt"
echo "$BIN_SHA  $OUT/weston-simple-shm" | sha256sum -c -
echo "$TERM_SHA  $OUT/weston-terminal" | sha256sum -c -
readelf -d "$OUT/weston-simple-shm" | grep NEEDED
readelf -d "$OUT/weston-terminal" | grep NEEDED
