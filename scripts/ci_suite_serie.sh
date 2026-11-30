#!/usr/bin/env bash
# Cola del serie del núcleo cuando la suite falla: dónde se paró Portix.
f=build/headless_serial.log
[ -f "$f" ] || { echo "sin $f"; exit 0; }
tr -d '\r' < "$f" | sed 's/\x1b\[[0-9;]*m//g' | grep -av '^\s*$' | tail -n 9 | while IFS= read -r l; do
  echo "::error title=suite (serie del núcleo)::${l:0:300}"
done
