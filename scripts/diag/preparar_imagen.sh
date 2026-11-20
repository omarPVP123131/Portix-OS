#!/bin/sh
# Prepara la imagen de trabajo del Hito 2 Fase C en UN paso.
#
# Por que existe: `scripts/build.py` BORRA `build/rootfs-ext2` cada vez que se
# recompila el nucleo, y con el arbol se pierden los ficheros que se habian
# inyectado (el SDK, /root/miniqt, las pruebas). Olvidarlo cuesta una pasada
# entera de diagnostico (paso 2026-11-20 01:55).
#
# Uso:
#   sh scripts/diag/preparar_imagen.sh [imagen]
#
# Por defecto /var/tmp/portix_qt.img. Deja siempre, dentro de la imagen:
#   - el SDK de C/C++/CMake/Ninja/Qt6 (desde build/cache-pkgs)
#   - /root/miniqt  (proyecto Qt6 con Q_OBJECT)
#   - /root/p_tuberia2 (prueba de tuberias en Ring 3)
set -e
IMG="${1:-/var/tmp/portix_qt.img}"
RAIZ="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$RAIZ"

echo "[PREP] imagen: $IMG"
python3 scripts/diag/montar_imagen.py "$IMG"

echo "[PREP] SDK + proyecto Qt6 + pruebas"
python3 scripts/diag/inyectar_sdk.py --img "$IMG" \
  --incluir build/packages/CMakeLists.txt \
            build/packages/main.cpp \
            build/packages/ventana.cpp \
            build/packages/ventana.h \
  --destino /root/miniqt
python3 scripts/diag/inyectar_sdk.py --img "$IMG" \
  --incluir scripts/diag/p_tuberia2 scripts/diag/p_socketpair scripts/diag/p_sp_stdio scripts/diag/p_epoll --destino /root

echo "[PREP] comprobacion"
ls -l build/rootfs-ext2/root/miniqt
echo "[PREP] listo: $IMG"
