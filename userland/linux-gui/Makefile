# Makefile para compilar aplicaciones gráficas Linux nativas dentro de Portix OS
# Requiere paquetes Debian trixie instalados mediante:
#   pkg deb-add gcc-14 libc6-dev pkgconf make libwayland-dev wayland-protocols libcairo2-dev libgtk-4-dev

export PATH := /usr/bin:/bin
CC          := /usr/bin/x86_64-linux-gnu-gcc-14
PKG_CONFIG  := /usr/bin/pkg-config
SCANNER     := /usr/bin/wayland-scanner
XDG_XML     := /usr/share/wayland-protocols/stable/xdg-shell/xdg-shell.xml

BUILD_DIR   := /tmp/linux-gui-build
OUT_DIR     := /usr/local/bin

WL_CFLAGS   := $(shell $(PKG_CONFIG) --cflags wayland-client cairo)
WL_LIBS     := $(shell $(PKG_CONFIG) --libs wayland-client cairo)
GTK_CFLAGS  := $(shell $(PKG_CONFIG) --cflags gtk4)
GTK_LIBS    := $(shell $(PKG_CONFIG) --libs gtk4)

.PHONY: all wayland gtk4 eco clean

# Ecosistema (Qt6/CMake, SDL2/Meson, EGL): ver compilar_ecosistema.sh
eco:
	/bin/busybox sh compilar_ecosistema.sh

all: wayland gtk4

$(BUILD_DIR)/xdg-shell-client-protocol.h: $(XDG_XML)
	mkdir -p $(BUILD_DIR) $(OUT_DIR)
	$(SCANNER) client-header $(XDG_XML) $@

$(BUILD_DIR)/xdg-shell-protocol.c: $(XDG_XML) $(BUILD_DIR)/xdg-shell-client-protocol.h
	$(SCANNER) private-code $(XDG_XML) $@

wayland: $(OUT_DIR)/portix-wl-studio

$(OUT_DIR)/portix-wl-studio: portix_wayland_cairo.c $(BUILD_DIR)/xdg-shell-protocol.c $(BUILD_DIR)/xdg-shell-client-protocol.h
	mkdir -p $(OUT_DIR)
	$(CC) -O2 -Wall -Wextra -I$(BUILD_DIR) portix_wayland_cairo.c $(BUILD_DIR)/xdg-shell-protocol.c $(WL_CFLAGS) $(WL_LIBS) -o $@

gtk4: $(OUT_DIR)/portix-gtk4-studio

$(OUT_DIR)/portix-gtk4-studio: portix_gtk4_studio.c
	mkdir -p $(OUT_DIR)
	$(CC) -O2 -Wall -Wextra portix_gtk4_studio.c $(GTK_CFLAGS) $(GTK_LIBS) -o $@

clean:
	rm -rf $(BUILD_DIR) $(OUT_DIR)/portix-wl-studio $(OUT_DIR)/portix-gtk4-studio
