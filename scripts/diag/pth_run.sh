#!/bin/busybox sh
# [HITO2] Banco de pruebas de hilos/futex dentro del invitado.
# Cada caso va bajo `timeout 20` para que un cuelgue no arrastre al resto.
echo "[DIAG] compilando reproduccion de hilos"
/usr/bin/x86_64-linux-gnu-gcc-14 -O1 -pthread -o /tmp/pth_test /tmp/pth_test.c
echo "[DIAG] gcc rc=$?"
for c in 1 2 3 4 5 6; do
  echo "[DIAG] === caso $c ==="
  /bin/busybox timeout 20 /tmp/pth_test $c
  echo "[DIAG] caso $c rc=$?"
done
echo "[DIAG] reproduccion completada"
