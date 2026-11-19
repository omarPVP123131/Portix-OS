#!/bin/busybox sh
# [HITO2] Reproduce el paso 1 de CMake (AUTOMOC) y los demás comandos de
# Ninja, imprimiendo el código de retorno de cada uno. Sirve para ver si el
# cuelgue es del núcleo o de esta secuencia concreta.
set -x
mkdir -p /tmp/eco-build/qt6
cd /tmp/eco-build/qt6 || exit 1
echo "[DIAG] configurando Qt6 con CMake"
/usr/bin/cmake -S /usr/src/linux-gui/cmake-qt6 -B /tmp/eco-build/qt6 \
  -G Ninja -DCMAKE_TOOLCHAIN_FILE=/usr/src/linux-gui/cmake-qt6/portix-toolchain.cmake \
  -DCMAKE_BUILD_TYPE=Release
echo "[DIAG] cmake configure rc=$?"
/usr/bin/ninja -C /tmp/eco-build/qt6 -t commands > /tmp/cmds.txt 2>/dev/null
echo "[DIAG] ninja -t commands rc=$? lineas=$(wc -l < /tmp/cmds.txt)"
n=0
while IFS= read -r cmd; do
  n=$((n + 1))
  echo "[STEP $n] $cmd"
  /bin/busybox sh -c "$cmd"
  rc=$?
  echo "[STEP $n] rc=$rc"
  if [ $rc -ne 0 ]; then break; fi
  if [ $n -ge 6 ]; then break; fi
done < /tmp/cmds.txt
echo "[DIAG] pasos completados=$n"
ls -l /tmp/eco-build/qt6/portix-qt6-studio 2>/dev/null
