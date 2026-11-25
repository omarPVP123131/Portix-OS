# Versionado y releases de Portix OS

Decisión (2026-06-07): esquema semántico simple con dos marcas históricas.

## Esquema

| Tag | Commit | Contenido |
|---|---|---|
| `v1.0.0` | `d32c4a1` | Estado **certificado** de referencia: triaje + saneamiento + T-006 + Shell real + entorno. MASTER-PASS 3860/3860/0 ×2 (logs `cert_full_2/3` en Drive). |
| `v2.0.0` | cierre del Hito 2 | Sonda `sonda_ecosistema_gui_linux.py` con pasos 0-8 certificados (SDKs, compilación base, ecosistema Qt6/SDL2/EGL, Qt6 Studio en portix-wm, multiventana+portapapeles, SDL2 Wayland, EGL 120 fps, `GSK_RENDERER=gl`) + re-certificación 3860 limpia + familia de deadlocks cerrada. |

Después de `v2.0.0`, el trabajo continúa con el roadmap gráfico
(`docs/ROADMAP_WAYLAND_HYBRID_300.md`, fases 1501-1800) y los tags siguen
semántica `v2.x` (hitos intermedios) hasta el siguiente salto mayor.

## Política de GitHub

- **El repo publica sólo código** (kernel, boot, scripts, docs, tests).
- **Las imágenes del sistema (~2 GB) NO van al repo**: el mantenedor genera las
  imágenes con `python3 scripts/build.py --no-run` + `scripts/diag/montar_imagen.py`
  (o las copia de Drive) y las adjunta como **GitHub Release assets**.
- Cada tag lleva notas de release con: estado de certificación (puntos de la
  sonda), defectos conocidos abiertos y enlaces a los logs de evidencia (Drive).

## Nota

Las ramas de trabajo pueden moverse entre tags (`v1.0.0` apunta al commit exacto
del MASTER-PASS; `v2.0.0` se crea cuando el Hito 2 quede certificado).
