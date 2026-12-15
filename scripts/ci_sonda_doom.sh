#!/usr/bin/env bash
# [T-226] DOOM de Debian dentro de Portix en la CI (RFC-0016).
#
#   scripts/ci_sonda_doom.sh LIMITE      p. ej.: scripts/ci_sonda_doom.sh 90m
#
# Arranca la imagen recién construida (build/dist/portix.img) con KVM, instala dentro
# `pkg deb-add chocolate-doom freedoom`, mide el icono «DOOM» de portix-wm (sin y con DOOM)
# y un timedemo con sus fps (scripts/sonda_doom.py). Capturas, serie y log en
# build/sonda-doom/, que el workflow sube como artefacto. Cada [MEDICION] y el
# [RESUMEN DOOM] van como anotación (se leen sin token). Sale con != 0 si la sonda falla,
# si se corta por el límite o si una captura falta o no muestra nada.
set -u
limite=${1:-90m}
salida=build/sonda-doom
mkdir -p "$salida"
log="$salida/sonda.log"
echo "::notice title=sonda doom::límite $limite; imagen build/dist/portix.img"
timeout --signal=INT --kill-after=60s "$limite" \
  python3 -u scripts/sonda_doom.py --img build/dist/portix.img \
  --cache-local --evidencias "$salida" 2>&1 | tee "$log"
rc=${PIPESTATUS[0]}
[ "$rc" = 124 ] && echo "::error title=sonda doom::cortada por el límite de $limite"

limpio=$(sed 's/\x1b\[[0-9;]*m//g' "$log")
grep -a "^\[IMG-SHA256\]\|^\[MEDICION\|^\[SCREENSHOT\]" <<<"$limpio" | head -n 8 | while IFS= read -r l; do
  l=${l//%/%25}; echo "::notice title=sonda doom::${l:0:400}"
done
resumen=$(grep -a "^\[RESUMEN DOOM\]" <<<"$limpio" | tail -1)
echo "::notice title=sonda doom (resumen)::${resumen:-sin resumen: la sonda no llegó al final} (rc=$rc)"
# Los [FAIL] y cada bloque [DIAG …] troceado: sin token es lo único que dice por qué falló.
python3 - "$log" <<'PY'
import re, sys
t = re.sub(r"\x1b\[[0-9;]*m", "", open(sys.argv[1], encoding="utf-8", errors="replace").read()).replace("\r", "")
lineas = t.splitlines()
def esc(x):
    return x.replace("%", "%25").replace("\n", "%0A")
errores = 0
for l in lineas:
    if l.startswith("[FAIL]") and errores < 2:
        print(f"::error title=sonda doom (fallo)::{esc(l[:300])}")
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
    for n, k in enumerate(range(0, len(texto) or 1, 900), 1):
        if errores >= 8:
            break
        print(f"::error title=sonda doom ({l[1:].split(']')[0].lower()} {n})::{esc(texto[k:k + 900] or '(vacío)')}")
        errores += 1
PY

rc_cap=0
for f in DOOM-TIMEDEMO.png DOOM-ESCRITORIO.png DOOM-ESCRITORIO-2.png; do
  python3 - "$salida/$f" <<'PY' || rc_cap=1
import sys
sys.path.insert(0, "scripts")
from captura_png import captura_valida, MIN_COLORES
ok, colores = captura_valida(sys.argv[1])
print(f"[CAPTURA] {sys.argv[1]} {'OK' if ok else 'FALLO'} colores={colores} (minimo {MIN_COLORES})")
sys.exit(0 if ok else 1)
PY
done

{
  echo "## DOOM dentro de Portix (T-226)"
  echo ""
  echo '```'
  grep -a "^\[IMG-SHA256\]\|^\[MEDICION\|^\[RESUMEN DOOM\]" <<<"$limpio"
  echo "rc sonda=$rc capturas=$rc_cap"
  echo '```'
} >> "${GITHUB_STEP_SUMMARY:-/dev/null}"

[ "$rc" = 0 ] || exit "$rc"
exit "$rc_cap"
