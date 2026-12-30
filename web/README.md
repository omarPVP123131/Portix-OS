# Web de Portix OS

Sitio estático que se sirve con GitHub Pages en
<https://omarPVP123131.github.io/Portix-OS/>.

## Qué hay aquí

El artefacto compilado tal cual se sirve (sin paso de compilación en este
repo): páginas por sección en la raíz (`index.html`, `descargar/`,
`arquitectura/`, `estado/`, `documentacion/`, `contacto/`, `privacidad/`,
`cookies/`, `terminos/`); estilos y script en la raíz (`styles.css`,
`normalize.css`, `app.js`); imágenes optimizadas en `images/`; fuentes en
`assets/fonts/` e iconos en `assets/images/`. La portada abre con la captura
«Terminal compilando» (`images/portix-compilando*`, 2.2.0-alpha.19) y su
galería reúne 7 capturas de esa preversión (terminal, escritorio, Monitor,
menú de inicio, Archivos, Visor y Calculadora), derivadas de las capturas de
T-297 conservadas en `docs/evidencias/t297/`.

## Origen

La versión oficial es `Portix-OS-github-pages-unified-t297-2026-12-28.zip`,
sincronizada con el master `d7e41b1` e incluye la galería T-297. Sustituye a
la primera versión compilada del 2026-12-28, a la que ya se le habían
corregido las afirmaciones sobre el escritorio (es `portix-wm`, con el
compositor `portix-wl` embebido para clientes Linux) y el estado (alpha.19 y
el total 3335/3335/0, coherentes con `docs/estado.json`).

## Despliegue

`.github/workflows/pages.yml` despliega esta carpeta en GitHub Pages con cada
push a `master` que toque `web/` (y a mano con *workflow_dispatch*). En
Settings → Pages, la fuente es «GitHub Actions».
`robots.txt` y `.well-known/security.txt` no se publican: bajo el subdirectorio
`/Portix-OS/` no tienen efecto estándar (solo valen en la raíz del dominio).

## Actualizar

Edita los HTML de aquí y haz push. El workflow de Pages ejecuta antes de
subir el artefacto `scripts/generate_web.py`, que regenera sin framework los
datos vivos desde `docs/estado.json` (versión publicada y en desarrollo,
certificación), `kernel/src/version.rs` (preversión exacta de las capturas)
y `SHA256SUMS`/`LEEME-ARTEFACTOS.md` de la release publicada (tamaños y
hashes de cada tarjeta con `data-artifact`), además de los tokens `?v=` de
CSS/JS. En local: `python3 scripts/generate_web.py --sha256sums SHA256SUMS
--leeme LEEME-ARTEFACTOS.md`. Pruebas: `scripts/test_generate_web.py`.

## Documentación

La documentación vive en `docs/` del repositorio y se lee en GitHub; los
enlaces «Docs» de la web apuntan ahí. El sitio de Mintlify se retiró el
2026-12-29: ya no hay configuración de Mintlify en el repo (`docs.json`,
`index.mdx` y `.mintignore` eliminados) ni publicación aparte de la web
oficial de esta carpeta.

Las capturas originales están en `docs/evidencias/t297/`; las de `images/`
son derivadas optimizadas de esa evidencia y de la Terminal de compilación
capturada en QEMU para esta versión.
