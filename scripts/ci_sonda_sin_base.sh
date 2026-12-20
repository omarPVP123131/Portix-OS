#!/usr/bin/env bash
# [T-248] El escritorio de la imagen sin base (build.py --sin-base) en la CI (RFC-0015).
#
#   scripts/ci_sonda_sin_base.sh LIMITE      p. ej.: scripts/ci_sonda_sin_base.sh 40m
#
# Arranca build/dist/portix.img (construida con --sin-base) con KVM y mide con
# scripts/sonda_sin_base.py que la Terminal abre /bin/sh, que una orden no sale repetida,
# que una línea de 300 caracteres llega entera y que `pkg deb-add bash nano`, la orden que
# da el aviso, funciona en esa Terminal y deja bash. Capturas, serie y log en
# build/sonda-sin-base/. Cada [MEDICION] y el [RESUMEN SIN BASE] van como anotación (se
# leen sin token). Sale con != 0 si la sonda falla o se corta por el límite.
set -u
limit=${1:-40m}
out_dir=build/sonda-sin-base
mkdir -p "$out_dir"
log="$out_dir/sonda.log"
timeout --signal=INT --kill-after=60s "$limit" \
  python3 -u scripts/sonda_sin_base.py --img build/dist/portix.img \
  --cache-local --evidencias "$out_dir" 2>&1 | tee "$log"
rc=${PIPESTATUS[0]}
[ "$rc" = 124 ] && echo "::error title=sonda sin base::cortada por el límite de $limit"
clean=$(sed 's/\x1b\[[0-9;]*m//g' "$log")
grep -a "^\[IMG-SHA256\]\|^\[MEDICION\|^\[SCREENSHOT\]\|^\[FAIL\]\|^\[REINTENTO\]\|^\[FOCO\]" <<<"$clean" | head -n 20 | while IFS= read -r l; do
  l=${l//%/%25}; echo "::notice title=sonda sin base::${l:0:400}"
done
summary=$(grep -a "^\[RESUMEN SIN BASE\]" <<<"$clean" | tail -1)
echo "::notice title=sonda sin base (resumen)::${summary:-sin resumen: la sonda no llegó al final} (rc=$rc)"
serial="$out_dir/SONDA-SIN-BASE.serial.log"
if [ "$rc" != 0 ] && [ -f "$serial" ]; then
  msg=$(grep -a "WM-PTY\|WM-EDITOR\|WM-CLICK\|Ayuda vista\|DEB-\|PANIC" "$serial" | tail -n 25 | tr -d '\r' | sed 's/%/%25/g' | awk '{printf "%s%%0A", $0}')
  echo "::error title=sonda sin base (serie)::${msg:0:6000}"
fi
exit "$rc"
