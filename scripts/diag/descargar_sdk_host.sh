#!/bin/sh
# Repone en el anfitrión la caché regenerable del SDK de la Fase C.
# No instala paquetes en el anfitrión: un estado dpkg vacío obliga a resolver
# también dependencias que aquí ya estuvieran instaladas, y --download-only
# deja los .deb en build/cache-pkgs. Se usan los índices APT del anfitrión.
# Uso: sh scripts/diag/descargar_sdk_host.sh
set -eu
RAIZ="$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
CACHE="$RAIZ/build/cache-pkgs"
mkdir -p "$CACHE/partial"
ESTADO="$(mktemp /var/tmp/portix-sdk-status.XXXXXX)"
trap 'rm -f "$ESTADO"' EXIT HUP INT TERM

apt-get -o Debug::NoLocking=1 \
  -o Dir::State::status="$ESTADO" \
  -o Dir::Cache::archives="$CACHE/" \
  --download-only --no-install-recommends -y install \
  cmake ninja-build meson pkg-config \
  g++-14 qt6-base-dev qt6-base-dev-tools qt6-wayland \
  libwayland-dev libwayland-bin wayland-protocols \
  libcairo2-dev libgtk-4-dev libegl-dev libgles-dev libsdl2-dev

printf '[SDK] paquetes descargados: '
find "$CACHE" -maxdepth 1 -type f -name '*.deb' | wc -l
