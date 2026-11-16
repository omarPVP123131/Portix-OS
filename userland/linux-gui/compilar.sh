#!/bin/busybox sh
# Compilación nativa en Ring 3 dentro de Portix OS de dos aplicaciones gráficas Linux:
#   1) portix-wl-studio   (Wayland wl_shm + xdg-shell + wl_output + Cairo 2D)
#   2) portix-gtk4-studio (GTK4 GtkApplication + CSS + D-Bus + GSK Cairo)
set -eu

export PATH=/usr/bin:/bin
SRC=/usr/src/linux-gui
BUILD=/tmp/linux-gui-build
OUT=/usr/local/bin

/bin/busybox mkdir -p "$BUILD" "$OUT"

echo "[GUI-BUILD] gcc: $(/usr/bin/x86_64-linux-gnu-gcc-14 --version | /bin/busybox head -n 1)"
echo "[GUI-BUILD] pkg-config: $(/usr/bin/pkg-config --version)"
echo "[GUI-BUILD] wayland-client: $(/usr/bin/pkg-config --modversion wayland-client) cairo: $(/usr/bin/pkg-config --modversion cairo) gtk4: $(/usr/bin/pkg-config --modversion gtk4)"

XDG_XML=/usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml
/usr/bin/wayland-scanner client-header "$XDG_XML" "$BUILD/xdg-shell-client-protocol.h"
/usr/bin/wayland-scanner private-code "$XDG_XML" "$BUILD/xdg-shell-protocol.c"
echo "[GUI-BUILD] wayland-scanner genero xdg-shell-client-protocol.h y xdg-shell-protocol.c"

WL_FLAGS=$(/usr/bin/pkg-config --cflags --libs wayland-client cairo)
/usr/bin/x86_64-linux-gnu-gcc-14 -O2 -Wall -Wextra -Werror \
    -I"$BUILD" \
    "$SRC/portix_wayland_cairo.c" \
    "$BUILD/xdg-shell-protocol.c" \
    $WL_FLAGS \
    -o "$OUT/portix-wl-studio"
echo "[GUI-BUILD] compilado $OUT/portix-wl-studio ($(/bin/busybox wc -c < "$OUT/portix-wl-studio") bytes)"

GTK_FLAGS=$(/usr/bin/pkg-config --cflags --libs gtk4)
/usr/bin/x86_64-linux-gnu-gcc-14 -O2 -Wall -Wextra -Werror \
    "$SRC/portix_gtk4_studio.c" \
    $GTK_FLAGS \
    -o "$OUT/portix-gtk4-studio"
echo "[GUI-BUILD] compilado $OUT/portix-gtk4-studio ($(/bin/busybox wc -c < "$OUT/portix-gtk4-studio") bytes)"

/usr/bin/readelf -l "$OUT/portix-wl-studio" | /bin/busybox grep "Requesting program interpreter"
/usr/bin/readelf -d "$OUT/portix-wl-studio" | /bin/busybox grep NEEDED
/usr/bin/readelf -l "$OUT/portix-gtk4-studio" | /bin/busybox grep "Requesting program interpreter"
/usr/bin/readelf -d "$OUT/portix-gtk4-studio" | /bin/busybox grep NEEDED
echo "[GUI-BUILD-OK] ambos binarios ELF64 graficos compilados y enlazados dentro de Portix OS"
