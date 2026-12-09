#!/bin/busybox sh
# Compilación del ecosistema gráfico/build completo dentro de Portix OS (Ring 3):
#   1) Qt6 Widgets con CMake + Ninja + AUTOMOC  -> /usr/local/bin/portix-qt6-studio
#   2) SDL2 con Meson + Ninja                    -> /usr/local/bin/portix-sdl2-studio
#   3) EGL/GLES2 (Mesa llvmpipe) con GCC-14      -> /usr/local/bin/portix-egl-studio
set -e
# Cada bloque (Qt6, SDL2, EGL) se mide aunque falle otro anterior: un fallo se
# anota en FALLOS y el guion termina con rc=1 tras intentar los tres (T-109).
FALLOS=""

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
# Diagnóstico (T-179): sólo el PRIMER build tras el arranque falla (el hijo
# de uv_spawn de AutoMoc sale con 127 antes de execve); repetido, pasa. Por
# eso el trazador de llamadas del núcleo se enciende ya para el primero.
ECO_DESDE=$(/bin/busybox sh -c 'echo $$')
echo "[ECO-DIAG] antes: $(/bin/busybox grep mmap_fichero_perezoso /proc/smp 2>/dev/null || true)"
echo clear > /proc/syscalls 2>/dev/null || true
echo on > /proc/syscalls 2>/dev/null || true
# Con «set -e» el fallo se recoge sin abortar el guion.
ECO_RC=0
/usr/bin/cmake --build "$BUILD/qt6" -j1 || ECO_RC=$?
echo off > /proc/syscalls 2>/dev/null || true
ECO_HASTA=$(/bin/busybox sh -c 'echo $$')
if [ "$ECO_RC" -eq 0 ]; then
    /bin/busybox cp "$BUILD/qt6/portix-qt6-studio" "$OUT/portix-qt6-studio"
    echo "[ECO-BUILD] compilado $OUT/portix-qt6-studio ($(/bin/busybox wc -c < "$OUT/portix-qt6-studio") bytes)"
    /usr/bin/readelf -d "$OUT/portix-qt6-studio" | /bin/busybox grep NEEDED
else
    FALLOS="$FALLOS qt6"
    echo "[ECO-DIAG] qt6: falló el primer cmake --build (rc=$ECO_RC); traza de ese build"
    echo "[ECO-DIAG] después: $(/bin/busybox grep mmap_fichero_perezoso /proc/smp 2>/dev/null || true)"
    # Sin filtro el informe sólo muestra 24 llamadas: se recorre con «pid N»
    # cada pid creado durante el build (el anillo guarda las 512 últimas).
    echo "[ECO-DIAG-TRAZA-INICIO] pids $ECO_DESDE..$ECO_HASTA"
    P=$ECO_DESDE
    while [ "$P" -lt "$ECO_HASTA" ]; do
        echo "pid $P" > /proc/syscalls || true
        /bin/busybox cat /proc/syscalls | /bin/busybox grep -E '^ +[0-9]+ +[0-9]+ +(Linux|Portix) ' || true
        P=$((P + 1))
    done
    echo "pid 0" > /proc/syscalls || true
    echo "[ECO-DIAG-TRAZA-FIN]"
    # Segundo build, sin trazar: en las sondas anteriores pasaba entero.
    if /usr/bin/cmake --build "$BUILD/qt6" -j1 > /tmp/eco-diag-2.txt 2>&1; then
        echo "[ECO-DIAG] qt6: el segundo cmake --build pasa (T-179: falla sólo el primero)"
    else
        echo "[ECO-DIAG] qt6: el segundo cmake --build también falla"
        /bin/busybox grep -E "spawn failed|FAILED" /tmp/eco-diag-2.txt | /bin/busybox head -3 || true
    fi
fi

# ── 2. SDL2 con Meson + Ninja ────────────────────────────────────────────────
/bin/busybox rm -rf "$BUILD/sdl2"
if /usr/bin/meson setup "$BUILD/sdl2" "$SRC/meson-sdl2" && /usr/bin/meson compile -C "$BUILD/sdl2"; then
    /bin/busybox cp "$BUILD/sdl2/portix-sdl2-studio" "$OUT/portix-sdl2-studio"
    echo "[ECO-BUILD] compilado $OUT/portix-sdl2-studio ($(/bin/busybox wc -c < "$OUT/portix-sdl2-studio") bytes)"
    /usr/bin/readelf -d "$OUT/portix-sdl2-studio" | /bin/busybox grep NEEDED
else
    FALLOS="$FALLOS sdl2"
fi

# ── 3. EGL/GLES2 con GCC-14 directo ──────────────────────────────────────────
EGL_FLAGS=$(/usr/bin/pkg-config --cflags --libs egl glesv2 wayland-client)
if /usr/bin/x86_64-linux-gnu-gcc-14 -O2 -Wall -Wextra \
    "$SRC/portix_egl_studio.c" \
    $EGL_FLAGS \
    -o "$OUT/portix-egl-studio"; then
    echo "[ECO-BUILD] compilado $OUT/portix-egl-studio ($(/bin/busybox wc -c < "$OUT/portix-egl-studio") bytes)"
    /usr/bin/readelf -d "$OUT/portix-egl-studio" | /bin/busybox grep NEEDED
else
    FALLOS="$FALLOS egl"
fi

if [ -n "$FALLOS" ]; then
    echo "[ECO-BUILD-FALLO]$FALLOS"
    exit 1
fi
echo "[ECO-BUILD-OK] ecosistema Qt6/CMake + SDL2/Meson + EGL compilado dentro de Portix OS"
