#!/usr/bin/env bash
# Tiempos de la suite por sección (build/tiempos_secciones.txt, que escribe
# headless_runner.py línea a línea): resumen del paso y las 10 fases más largas
# como anotaciones. Duración de cada fase = inicio de la siguiente - su inicio.
f=build/tiempos_secciones.txt
[ -s "$f" ] || { echo "sin $f"; exit 0; }
mkdir -p build/logs
python3 - "$f" > build/logs/tiempos.txt <<'PY'
import sys
filas = [l.rstrip("\n").split("\t", 1) for l in open(sys.argv[1], encoding="utf-8") if "\t" in l]
t = [(float(a), b) for a, b in filas]
dur = [(t[i + 1][0] - t[i][0] if i + 1 < len(t) else 0.0, t[i][1]) for i in range(len(t))]
total = t[-1][0] if t else 0
print(f"TOTAL hasta la última fase: {total/60:.1f} min ({len(t)} fases; la última, sin medir)")
for d, n in sorted(dur, reverse=True):
    print(f"{d/60:6.1f} min  {n}")
PY
{ echo "## Tiempos de la suite ${1:-}"; echo ""; echo '```'; head -n 45 build/logs/tiempos.txt; echo '```'; } >> "$GITHUB_STEP_SUMMARY"
head -n 10 build/logs/tiempos.txt | while IFS= read -r l; do echo "::notice title=suite (tiempos${1:+ $1})::${l:0:200}"; done
