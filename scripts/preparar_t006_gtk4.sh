#!/usr/bin/env bash
# Extrae sin modificar gtk4-widget-factory del paquete oficial Debian trixie.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/build/packages"
DEB="$OUT/gtk-4-examples_4.18.6+ds-2_amd64.deb"
URL="https://deb.debian.org/debian/pool/main/g/gtk4/gtk-4-examples_4.18.6+ds-2_amd64.deb"
DEB_SHA="f488adb7a59e489951068cb969b593ec721f2a48e8bdef2941163edd3b166a2e"
BIN_SHA="d51e5277f591cf3f5d903e3fc613d6192d9ed335aecea895e91f1bffe1daa62e"
mkdir -p "$OUT"
if [[ ! -f "$DEB" ]]; then
    curl -fL --retry 3 --output "$DEB.tmp" "$URL"
    mv "$DEB.tmp" "$DEB"
fi
echo "$DEB_SHA  $DEB" | sha256sum -c -
TMP=$(mktemp -d "$OUT/.t006-gtk4.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
dpkg-deb -x "$DEB" "$TMP"
install -m 0755 "$TMP/usr/bin/gtk4-widget-factory" "$OUT/gtk4-widget-factory"
echo "$BIN_SHA  $OUT/gtk4-widget-factory" | sha256sum -c -
readelf -d "$OUT/gtk4-widget-factory" | grep NEEDED
