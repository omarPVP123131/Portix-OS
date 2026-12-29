# Web de Portix OS

Sitio estático que se sirve con GitHub Pages en
<https://omarPVP123131.github.io/Portix-OS/>.

## Qué hay aquí

El artefacto compilado tal cual se sirve (sin paso de compilación en este
repo): páginas por sección en la raíz (`index.html`, `descargar/`,
`arquitectura/`, `estado/`, `documentacion/`, `contacto/`, `privacidad/`,
`cookies/`, `terminos/`), CSS/JS con hash en `assets/` e imágenes optimizadas
(avif/webp) derivadas de capturas reales del sistema.

Origen: el ZIP `Portix-OS-github-pages-2026-12-28.zip` (2026-12-28), con las
correcciones de contenido del 2026-12-29: fuera la presentación del escritorio
como «Wayland» (es `portix-wm`, con el compositor `portix-wl` embebido para
clientes Linux), estado puesto al día (alpha.19 y el total 3335/3335/0
coherentes con `docs/estado.json`) y enlaces «Docs» al repositorio en vez de
a Mintlify.

## Despliegue

`.github/workflows/pages.yml` despliega esta carpeta en GitHub Pages con cada
push a `master` que toque `web/` (y a mano con *workflow_dispatch*). En
Settings → Pages, la fuente debe ser «GitHub Actions».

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

Las capturas que antes vivían en `public/img/` se sustituyeron por las
derivadas de `assets/images/`; los originales siguen en
`docs/evidencias/t297/`.
