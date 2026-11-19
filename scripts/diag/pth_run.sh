#!/bin/busybox sh
# [HITO2] Banco de pruebas de hilos/futex dentro del invitado.
#
# El binario se compila ESTÁTICO en el anfitrión y se sirve por HTTP: así no hay
# que instalar el SDK (`pkg deb-add ...`, 15-30 min) sólo para diagnosticar.
# Cada caso va bajo `timeout 20` para que un cuelgue no arrastre al resto.
echo "[DIAG] descargando binario estatico del banco"
/bin/busybox chmod 755 /tmp/pth_test 2>/dev/null
ls -l /tmp/pth_test
for c in 1 2 3 4 5 6; do
  echo "[DIAG] === caso $c ==="
  /bin/busybox timeout 20 /tmp/pth_test $c
  echo "[DIAG] caso $c rc=$?"
done
echo "[DIAG] reproduccion completada"
