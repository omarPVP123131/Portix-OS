#!/bin/sh
# Prepara la imagen de trabajo del Hito 2 Fase C en un paso.
# `scripts/build.py` regenera build/rootfs-ext2 y build/packages: las fuentes
# de miniqt se generan de MIN_QT y las pruebas se recompilan antes de inyectar.
# Previo: compilar el proyecto y descargar el SDK con descargar_sdk_host.sh.
# Uso: sh scripts/diag/preparar_imagen.sh [/var/tmp/portix_qt.img]
set -eu
IMG="${1:-/var/tmp/portix_qt.img}"
RAIZ="$(CDPATH= cd -- "$(dirname "$0")/../.." && pwd)"
cd "$RAIZ"

echo "[PREP] generando proyecto Qt mínimo y compilando pruebas"
python3 - <<'PY'
import os
import sys
sys.path.insert(0, 'scripts/diag')
from diag_cmake_autogen import MIN_QT
os.makedirs('build/packages', exist_ok=True)
for nombre, contenido in MIN_QT.items():
    with open(os.path.join('build/packages', nombre), 'w', encoding='utf-8') as f:
        f.write(contenido)
PY
mkdir -p build/diag-bin
for nombre in p_tuberia2 p_socketpair p_sp_stdio p_epoll p_fionbio p_clone_tid; do
  # [T-216] RFC-0024, regla 9: -Wall -Wextra -Werror como el resto del C del repo.
  gcc -O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie -Wall -Wextra -Werror \
      -o "build/diag-bin/$nombre" "scripts/diag/$nombre.c"
done
# Igual glibc que el SDK inyectado: reproduce pthread_rwlock + fork de libuv.
gcc -O2 -pthread -Wall -Wextra -Werror -o build/diag-bin/p_rwlock_fork \
    scripts/diag/p_rwlock_fork.c
gcc -O2 -Wall -Wextra -Werror -o build/diag-bin/p_oom \
    scripts/diag/p_oom.c
gcc -O2 -Wall -Wextra -Werror -o build/diag-bin/p_tuberia3 \
    scripts/diag/p_tuberia3.c
gcc -O2 -Wall -Wextra -Werror -o build/diag-bin/p_sendto \
    scripts/diag/p_sendto.c
gcc -O2 -Wall -Wextra -Werror -o build/diag-bin/p_pty \
    scripts/diag/p_pty.c

echo "[PREP] imagen: $IMG"
python3 scripts/diag/montar_imagen.py "$IMG"

echo "[PREP] SDK + proyecto Qt6 + pruebas"
python3 scripts/diag/inyectar_sdk.py --img "$IMG" \
  --incluir build/packages/CMakeLists.txt \
            build/packages/main.cpp \
            build/packages/ventana.cpp \
            build/packages/ventana.h \
  --destino /root/miniqt
python3 scripts/diag/inyectar_sdk.py --img "$IMG" --solo-ficheros \
  --incluir build/diag-bin/p_tuberia2 build/diag-bin/p_socketpair \
            build/diag-bin/p_sp_stdio build/diag-bin/p_epoll \
            build/diag-bin/p_fionbio build/diag-bin/p_clone_tid \
            build/diag-bin/p_rwlock_fork build/diag-bin/p_oom \
            build/diag-bin/p_tuberia3 build/diag-bin/p_sendto \
            build/diag-bin/p_pty scripts/diag/t3.sh --destino /root

echo "[PREP] comprobación"
ls -l build/rootfs-ext2/root/miniqt
echo "[PREP] listo: $IMG"
