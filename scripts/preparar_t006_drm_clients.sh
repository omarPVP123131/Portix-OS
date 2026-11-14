#!/usr/bin/env bash
# Extrae sin modificar modetest y kmscube de paquetes oficiales Debian trixie.
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/.." && pwd)
OUT="$ROOT/build/packages"
mkdir -p "$OUT"
fetch() {
    local url=$1 deb=$2 sha=$3
    if [[ ! -f "$deb" ]]; then
        curl -fL --retry 3 --output "$deb.tmp" "$url"
        mv "$deb.tmp" "$deb"
    fi
    echo "$sha  $deb" | sha256sum -c -
}
DRM_DEB="$OUT/libdrm-tests_2.4.124-2_amd64.deb"
CUBE_DEB="$OUT/kmscube_0.0.0~git20210103-1+b2_amd64.deb"
fetch "https://deb.debian.org/debian/pool/main/libd/libdrm/libdrm-tests_2.4.124-2_amd64.deb" \
    "$DRM_DEB" "387a1206956ea7ccb8562b0f8d060c4e0224a34b1cb8dc630ec1f446775d5be6"
fetch "https://deb.debian.org/debian/pool/main/k/kmscube/kmscube_0.0.0~git20210103-1+b2_amd64.deb" \
    "$CUBE_DEB" "dfa40a966c06c483786c2f7a1a45d4a7de4c976cb3c211e4f5c0838d8a724d51"
TMP=$(mktemp -d "$OUT/.t006-drm-clients.XXXXXX")
trap 'rm -rf "$TMP"' EXIT
dpkg-deb -x "$DRM_DEB" "$TMP/drm"
dpkg-deb -x "$CUBE_DEB" "$TMP/cube"
install -m 0755 "$TMP/drm/usr/bin/modetest" "$OUT/modetest"
install -m 0755 "$TMP/cube/usr/bin/kmscube" "$OUT/kmscube"
echo "efee11b03e18ab2e1f66e8a398f2d140f559a46841063a15f2927e640dbba208  $OUT/modetest" | sha256sum -c -
echo "62fefff785138c95d54affbfeca03feb7eb9682e2ad98046d41e38c8473e15df  $OUT/kmscube" | sha256sum -c -
sha256sum "$OUT/modetest" "$OUT/kmscube" > "$OUT/drm-clients-sha256.txt"
readelf -d "$OUT/modetest" | grep NEEDED
readelf -d "$OUT/kmscube" | grep NEEDED
