#!/usr/bin/env bash
# [T-109] Sonda del ecosistema gráfico (Qt6, GTK4, SDL2, EGL) en la CI.
#
#   scripts/ci_sonda_gui.sh LIMITE      p. ej.: scripts/ci_sonda_gui.sh 270m
#
# Arranca la imagen recién construida (build/dist/portix.img) con KVM, instala
# el SDK de Debian con `pkg deb-add`, compila dentro de Portix los Studio de
# userland/linux-gui y los ejecuta bajo portix-wm (scripts/
# sonda_ecosistema_gui_linux.py, pasos 0-8). Las capturas, el serie y el log
# quedan en build/sonda-gui/, que el workflow sube como artefacto.
#
# Se lee sin token: cada [MEDICION], [SCREENSHOT] y el [RESUMEN ECOSISTEMA] van
# como anotación y al resumen del paso. Sale con != 0 si la sonda falla, si se
# corta por el límite o si una captura falta o no muestra nada
# (scripts/captura_png.py).
set -u
limite=${1:-270m}
salida=build/sonda-gui
mkdir -p "$salida"
log="$salida/sonda.log"
echo "::notice title=sonda gui::límite $limite; imagen build/dist/portix.img"
timeout --signal=INT --kill-after=60s "$limite" \
  python3 -u scripts/sonda_ecosistema_gui_linux.py --img build/dist/portix.img \
  --cache-local --evidencias build/sonda-gui 2>&1 | tee "$log"
rc=${PIPESTATUS[0]}
[ "$rc" = 124 ] && echo "::error title=sonda gui::cortada por el límite de $limite"

limpio=$(sed 's/\x1b\[[0-9;]*m//g' "$log")
# Hasta 10 anotaciones de cada nivel por paso: las mediciones como notice, el
# resumen y las capturas aparte.
grep -a "^\[IMG-SHA256\]\|^\[MEDICION" <<<"$limpio" | head -n 9 | while IFS= read -r l; do
  echo "::notice title=sonda gui (medición)::${l:0:400}"
done
resumen=$(grep -a "^\[RESUMEN ECOSISTEMA\]" <<<"$limpio" | tail -1)
echo "::notice title=sonda gui (resumen)::${resumen:-sin resumen: la sonda no llegó al final} (rc=$rc)"
grep -a "^\[SCREENSHOT\]" <<<"$limpio" | head -n 5 | while IFS= read -r l; do
  echo "::warning title=sonda gui (captura)::${l:0:300}"
done
grep -a "^\[FAIL\]\|^\[DIAG" <<<"$limpio" | head -n 5 | while IFS= read -r l; do
  echo "::error title=sonda gui (fallo)::${l:0:300}"
done

python3 scripts/captura_png.py build/sonda-gui > "$salida/capturas.txt" 2>&1
rc_cap=$?
cat "$salida/capturas.txt"
grep -a "FALLO" "$salida/capturas.txt" | head -n 5 | while IFS= read -r l; do
  echo "::error title=sonda gui (captura)::$l"
done

{
  echo "## Sonda del ecosistema gráfico"
  echo ""
  echo '```'
  grep -a "^\[IMG-SHA256\]\|^\[MEDICION\|^\[RESUMEN ECOSISTEMA\]" <<<"$limpio"
  cat "$salida/capturas.txt"
  echo "rc sonda=$rc capturas=$rc_cap"
  echo '```'
} >> "${GITHUB_STEP_SUMMARY:-/dev/null}"

[ "$rc" = 0 ] || exit "$rc"
exit "$rc_cap"
