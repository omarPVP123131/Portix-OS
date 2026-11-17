#!/bin/busybox sh
# Compilación del ecosistema gráfico/build completo dentro de Portix OS (Ring 3):
#   1) Qt6 Widgets con CMake + Ninja + AUTOMOC  -> /usr/local/bin/portix-qt6-studio
#   2) SDL2 con Meson + Ninja                    -> /usr/local/bin/portix-sdl2-studio
#   3) EGL/GLES2 (Mesa llvmpipe) con GCC-14      -> /usr/local/bin/portix-egl-studio
set -e

export PATH=/usr/bin:/bin
export CC=/usr/bin/x86_64-linux-gnu-gcc-14
export CXX=/usr/bin/x86_64-linux-gnu-g++-14
SRC=/usr/src/linux-gui
BUILD=/tmp/eco-build
OUT=/usr/local/bin

/bin/busybox mkdir -p "$BUILD" "$OUT"

echo "[ECO-BUILD] cmake: $(/usr/bin/cmake --version | /bin/busybox head -n 1)"
echo "[ECO-BUILD] meson: $(/usr/bin/meson --version) ninja: $(/usr/bin/ninja --version)"

# ── 1. Qt6 con CMake + Ninja + AUTOMOC ───────────────────────────────────────
/bin/busybox rm -rf "$BUILD/qt6"
# Qt6_DIR explicito: en Portix el CMake invitado no detecta la arquitectura
# multiarch (CMAKE_LIBRARY_ARCHITECTURE), asi que su busqueda por defecto no
# recorre /usr/lib/x86_64-linux-gnu/cmake. Es la via estandar de CMake.
/usr/bin/cmake -S "$SRC/cmake-qt6" -B "$BUILD/qt6" -G Ninja \
    -DCMAKE_BUILD_TYPE=Release \
    -DCMAKE_TOOLCHAIN_FILE="$SRC/cmake-qt6/portix-toolchain.cmake"
/usr/bin/cmake --build "$BUILD/qt6" -j1
/bin/busybox cp "$BUILD/qt6/portix-qt6-studio" "$OUT/portix-qt6-studio"
echo "[ECO-BUILD] compilado $OUT/portix-qt6-studio ($(/bin/busybox wc -c < "$OUT/portix-qt6-studio") bytes)"
/usr/bin/readelf -d "$OUT/portix-qt6-studio" | /bin/busybox grep NEEDED

# ── 2. SDL2 con Meson + Ninja ────────────────────────────────────────────────
/bin/busybox rm -rf "$BUILD/sdl2"
/usr/bin/meson setup "$BUILD/sdl2" "$SRC/meson-sdl2"
/usr/bin/meson compile -C "$BUILD/sdl2"
/bin/busybox cp "$BUILD/sdl2/portix-sdl2-studio" "$OUT/portix-sdl2-studio"
echo "[ECO-BUILD] compilado $OUT/portix-sdl2-studio ($(/bin/busybox wc -c < "$OUT/portix-sdl2-studio") bytes)"
/usr/bin/readelf -d "$OUT/portix-sdl2-studio" | /bin/busybox grep NEEDED

# ── 3. EGL/GLES2 con GCC-14 directo ──────────────────────────────────────────
EGL_FLAGS=$(/usr/bin/pkg-config --cflags --libs egl glesv2 wayland-client)
/usr/bin/x86_64-linux-gnu-gcc-14 -O2 -Wall -Wextra \
    "$SRC/portix_egl_studio.c" \
    $EGL_FLAGS \
    -o "$OUT/portix-egl-studio"
echo "[ECO-BUILD] compilado $OUT/portix-egl-studio ($(/bin/busybox wc -c < "$OUT/portix-egl-studio") bytes)"
/usr/bin/readelf -d "$OUT/portix-egl-studio" | /bin/busybox grep NEEDED

echo "[ECO-BUILD-OK] ecosistema Qt6/CMake + SDL2/Meson + EGL compilado dentro de Portix OS"
