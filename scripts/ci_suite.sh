#!/usr/bin/env bash
# Ejecuta la suite en la CI y deja el resultado legible sin token: resumen del
# paso, anotaciones y build/logs/. Lo usan el paso de la rápida y cada trozo.
#
#   scripts/ci_suite.sh NOMBRE LIMITE [argumentos de headless_runner.py]
#   p. ej.: scripts/ci_suite.sh rapida 40m --rapida
#           scripts/ci_suite.sh "trozo ecosistema" 60m --trozo ecosistema
#
# GitHub admite unas 10 anotaciones de cada nivel por paso, así que se reparten:
# notice = resumen y progreso, warning = cola del runner, error = cada fallo con
# su contexto. La cola del serie del núcleo va en otro paso (ci_serial_suite).
set -u
nombre=$1; limite=$2; shift 2
mkdir -p build/logs
echo "::notice title=suite::$nombre (límite $limite)"
set +e
# timeout propio por debajo del límite del paso: si GitHub mata el paso no
# queda ninguna anotación y no se sabe dónde se paró.
timeout --signal=INT --kill-after=60s "$limite" python3 -u scripts/headless_runner.py "$@" 2>&1 | tee build/logs/suite.log
rc=${PIPESTATUS[0]}
set -e
[ "$rc" = 124 ] && echo "::notice title=suite::cortada por el timeout de $limite"
limpio=$(sed 's/\x1b\[[0-9;]*m//g' build/logs/suite.log)
total=$(grep -a "TOTAL:" <<<"$limpio" | tail -1)
{ echo "## Suite: $nombre"; echo ""; echo "${total:-sin resumen: la suite no terminó}"; } >> "$GITHUB_STEP_SUMMARY"
echo "::notice title=suite::${total:-sin resumen}"
npass=$(grep -ac '\[PASS\]' <<<"$limpio" || true)
nfail=$(grep -ac '\[FAIL\]' <<<"$limpio" || true)
echo "::notice title=suite (progreso)::PASS=${npass} FAIL=${nfail}"

# Cada fallo con lo que vio el runner ([DEBUG FAIL LOG] o --> ACTUAL LOG):
# es lo único que permite diagnosticar sin descargar el log.
python3 - build/logs/suite.log <<'PY' | head -n 10
import re, sys
t = re.sub(r"\x1b\[[0-9;]*m", "", open(sys.argv[1], encoding="utf-8", errors="replace").read())
lineas = t.splitlines()
vistos = set()
for i, l in enumerate(lineas):
    # Con o sin motivo detrás: «✗ etiqueta [FAIL] (motivo)».
    m = re.match(r"\s*✗ (.+?) \[FAIL\]\s*(.*)$", l)
    if not m or m.group(1) in vistos:
        continue
    vistos.add(m.group(1))
    ctx = parecido = ""
    for s in lineas[i + 1:i + 14]:
        if re.match(r"\s*[✓✗] ", s):
            break  # siguiente comprobación
        for marca in ("[DEBUG FAIL LOG]:", "--> ACTUAL LOG:"):
            if marca in s and not ctx:
                ctx = s.split(marca, 1)[-1].strip()
        if "[DEBUG PARECIDO]:" in s:
            parecido = s.split("[DEBUG PARECIDO]:", 1)[-1].strip()[:500]
    ctx = ctx.replace("\\r", "").replace("\\n", " ⏎ ")[-(700 - len(parecido)):]
    if parecido:
        ctx = f"parecido: {parecido}%0Avisto: {ctx}"
    motivo = f" {m.group(2).strip()[:200]}" if m.group(2).strip() else ""
    msg = f"{m.group(1).strip()[:200]}{motivo}%0A{ctx}".replace("\r", "")
    print(f"::error title=suite (fallo)::{msg}")
PY

if [ "$rc" != 0 ]; then
  grep -av '^\s*$' <<<"$limpio" | grep -av 'DEBUG\|T024\|canales:\|reloj:' | tail -n 10 | while IFS= read -r l; do
    echo "::warning title=suite (runner)::${l:0:300}"
  done
fi
exit "$rc"
