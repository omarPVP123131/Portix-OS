# Web de Portix OS

Sitio estático que se sirve con GitHub Pages en
<https://omarPVP123131.github.io/Portix-OS/>.

## Qué hay aquí

El artefacto compilado tal cual se sirve (sin paso de compilación en este
repo): páginas por sección en la raíz (`index.html`, `descargar/`,
`arquitectura/`, `estado/`, `documentacion/`, `contacto/`, `privacidad/`,
`cookies/`, `terminos/`); estilos y script en la raíz (`styles.css`,
`normalize.css`, `app.js`); imágenes optimizadas en `images/`; fuentes en
`assets/fonts/` e iconos en `assets/images/`; y la galería real de T-297 en
`capturas-t297/` (10 capturas a 1920×1080 con variantes WebP).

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

## Actualizar

Edita los HTML de aquí y haz push: no hay build que regenerar. Si algún día la
web se genera desde fuentes, este README deberá describir ese proceso y esta
carpeta podría pasar a ser solo la salida.

## Mintlify

El subdominio `omar-pvp-123131.mintlify.site` sirve hoy la plantilla inicial
de Mintlify, no estos documentos: falta fijar el directorio de contenido en
`docs/` en el panel de Mintlify (el `docs.json` vive en `docs/`). Hasta
entonces, los enlaces «Docs» de la web apuntan a `docs/` en GitHub. La
documentación en sí no cambia: es la misma carpeta `docs/` del repo.

Las capturas originales están en `docs/evidencias/t297/`; las de `images/`
son derivadas optimizadas de evidencia anterior (t227 y escritorio).
