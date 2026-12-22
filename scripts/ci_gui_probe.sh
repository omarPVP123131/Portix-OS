#!/usr/bin/env bash
# [T-109] Sonda del ecosistema gráfico (Qt6, GTK4, SDL2, EGL) en la CI.
#
#   scripts/ci_gui_probe.sh LIMITE      p. ej.: scripts/ci_gui_probe.sh 270m
#
# Arranca la imagen recién construida (build/dist/portix.img) con KVM, instala
# el SDK de Debian con `pkg deb-add`, compila dentro de Portix los Studio de
# userland/linux-gui y los ejecuta bajo portix-wm (scripts/
# probe_gui_linux_ecosystem.py, pasos 0-8). Las capturas, el serie y el log
# quedan en build/sonda-gui/, que el workflow sube como artefacto.
#
# Se lee sin token: cada [MEDICION], [SCREENSHOT] y el [RESUMEN ECOSISTEMA] van
# como anotación y al resumen del paso. Sale con != 0 si la sonda falla, si se
# corta por el límite o si una captura falta o no muestra nada
# (scripts/capture_png.py).
set -u
limit=${1:-270m}
out_dir=build/sonda-gui
mkdir -p "$out_dir"
log="$out_dir/sonda.log"
echo "::notice title=sonda gui::límite $limit; imagen build/dist/portix.img"
timeout --signal=INT --kill-after=60s "$limit" \
  python3 -u scripts/probe_gui_linux_ecosystem.py --img build/dist/portix.img \
  --cache-local --evidence build/sonda-gui 2>&1 | tee "$log"
rc=${PIPESTATUS[0]}
[ "$rc" = 124 ] && echo "::error title=sonda gui::cortada por el límite de $limit"

clean=$(sed 's/\x1b\[[0-9;]*m//g' "$log")
# Hasta 10 anotaciones de cada nivel por paso: las mediciones como notice, el
# resumen y las capturas aparte.
grep -a "^\[IMG-SHA256\]\|^\[MEDICION" <<<"$clean" | head -n 9 | while IFS= read -r l; do
  l=${l//%/%25}; echo "::notice title=sonda gui (medición)::${l:0:400}"
done
summary=$(grep -a "^\[RESUMEN ECOSISTEMA\]" <<<"$clean" | tail -1)
echo "::notice title=sonda gui (resumen)::${summary:-sin resumen: la sonda no llegó al final} (rc=$rc)"
# Avisos (máx. ~10): las capturas y lo que la sonda copia del invitado
# sangrado («  [ECO-BUILD…», «  error:», NEEDED…).
grep -a "^\[SCREENSHOT\]" <<<"$clean" | head -n 5 | while IFS= read -r l; do
  l=${l//%/%25}; echo "::warning title=sonda gui (captura)::${l:0:300}"
done
grep -a "^  .*\(\[ECO-BUILD\|\[GUI-BUILD\|error:\|Error\|FAILED\)" <<<"$clean" | head -n 4 | while IFS= read -r l; do
  l=${l//%/%25}; echo "::warning title=sonda gui (invitado)::${l:0:400}"
done
# Errores (máx. ~10): los [FAIL] y cada bloque [DIAG …] con su contenido (las
# líneas que lo siguen), troceado: sin token es lo único que permite saber por
# qué falló un paso dentro de Portix.
python3 - "$log" <<'PY'
import re, sys
t = re.sub(r"\x1b\[[0-9;]*m", "", open(sys.argv[1], encoding="utf-8", errors="replace").read()).replace("\r", "")
lineas = t.splitlines()
def esc(x):
    return x.replace("%", "%25").replace("\n", "%0A")
errores = 0
for l in lineas:
    if l.startswith("[FAIL]") and errores < 2:
        print(f"::error title=sonda gui (fallo)::{esc(l[:300])}")
        errores += 1
SIGUIENTE = re.compile(r"^\[(MEDICION|PASS|FAIL|SCREENSHOT|RESUMEN|INFO|IMG-SHA256|DIAG)")
for i, l in enumerate(lineas):
    if not l.startswith("[DIAG"):
        continue
    cuerpo = []
    for s in lineas[i + 1:]:
        if SIGUIENTE.match(s):
            break
        if s.strip() and not s.lstrip().startswith(("[T024-", "canales:", "reloj:", "[DEBUG ")):
            cuerpo.append(s.rstrip())
    texto = "\n".join(cuerpo)[-4500:]
    trozos = [texto[k:k + 900] for k in range(0, len(texto), 900)] or ["(vacío)"]
    for n, trozo in enumerate(trozos, 1):
        if errores >= 7:
            break
        print(f"::error title=sonda gui ({l[1:].split(']')[0].lower()} {n}/{len(trozos)})::{esc(trozo)}")
        errores += 1
PY

python3 scripts/capture_png.py build/sonda-gui > "$out_dir/capturas.txt" 2>&1
rc_cap=$?
cat "$out_dir/capturas.txt"
capture_failures=$(grep -a "FALLO" "$out_dir/capturas.txt" | sed 's/^\[CAPTURA\] //' | paste -sd ';' -)
[ -n "$capture_failures" ] && echo "::error title=sonda gui (capturas)::${capture_failures:0:900}"

{
  echo "## Sonda del ecosistema gráfico"
  echo ""
  echo '```'
  grep -a "^\[IMG-SHA256\]\|^\[MEDICION\|^\[RESUMEN ECOSISTEMA\]" <<<"$clean"
  cat "$out_dir/capturas.txt"
  echo "rc sonda=$rc capturas=$rc_cap"
  echo '```'
} >> "${GITHUB_STEP_SUMMARY:-/dev/null}"

[ "$rc" = 0 ] || exit "$rc"
exit "$rc_cap"
