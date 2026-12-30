# T-299 — Causa raíz: el arnés clicaba el círculo rojo que T-297 retiró

## Síntoma

En CI, el trozo languages pierde dos comprobaciones en los runs
52641454515 (`c5f8bc7`) y 52653330745 (`dd07f1c`):

- «WM: cerrar la Ayuda crea la marca help-seen (T-112)»: tras el cierre,
  `/var/lib/portix/help-seen` no existe.
- «WM: con la marca, la sesion siguiente no abre la Ayuda (T-112)»: la
  Ayuda se abrió otra vez (consecuencia de la anterior).

La certificación anterior (`6de31c4`, 2026-12-29 01:12 UTC) sí pasaba
esas comprobaciones.

## Causa: geometría de botones de T-297, no el escritorio ni la carga

El fallo es del **arnés** (`scripts/headless/desktop.py::_wm_help`), que
clicaba el **círculo rojo izquierdo** de la barra de título de la Ayuda
(ventana en x=120, y=60; clic en +16,+14). Ese círculo cerraba antes de
T-297 y dejó de cerrar en T-297:

- Antes de `04f0d4e`, `on_close` era el círculo rojo
  (`button(8, 24)`: x+8..x+24, y+6..y+22) **o** una zona [X] a la
  derecha. El clic de la prueba caía dentro.
- `04f0d4e` (T-297, 2026-12-29 03:25 UTC, **dos horas después** de la
  certificación `6de31c4`) rediseñó la barra: los tres botones viven a
  la derecha (`title_button(from_right)`: cerrar desde x+ancho−34,
  26×20 en y+4..y+24; maximizar 62; minimizar 90) y el círculo rojo
  dejó de cerrar («antes también el círculo rojo», dice el propio
  código). Minimizar y maximizar también se movieron desde la
  izquierda a la derecha.
- El commit compañero `c60afd4` («Pruebas del anfitrión al nuevo diseño
  del WM») actualizó las pruebas Rust del anfitrión a la geometría
  nueva, pero **no** el clic de `_wm_help`, que quedó apuntando al
  aire: hoy (136, 74) cae en la barra de título de la Ayuda, empieza un
  arrastre que no se mueve (umbral de 4 px) y no cierra nada. Sin
  cierre no hay `mark_help_seen()` y la marca nunca se crea.

Es determinista e independiente de la carga de CI: con la geometría
actual el clic no puede cerrar en ninguna máquina. La primera suite
completa tras T-297 (`c5f8bc7`) es el primer rojo. La nota inicial del
ticket («el escritorio no cambió» entre la certificación y el primer
fallo) era incorrecta: `04f0d4e` y `c60afd4` están en ese intervalo y
son la causa. La ruta de la marca en el escritorio no tiene fallo:
`mark_help_seen()` crea `/var/lib/portix/help-seen` y
`first_boot_help()` la lee, como prueban las pasadas locales con el
mismo binario del escritorio tras corregir solo el clic.

El clic de `_wm_help` era el único rancio de la suite: el resto de
`_mouse_click` del arnés (barra de tareas, menú de inicio) no toca los
botones de título, y las sondas posteriores a T-297 ya apuntaban a la
derecha.

## Arreglo

`_wm_help` calcula el centro del botón real al abrirse la Ayuda, con
los datos que el propio WM imprime en el log de serie:

- framebuffer: `_wm_screen(idx)` («Framebuffer mapeado: WxH»),
- `cell_w`: «celda de N px» del arranque de la fuente (8 a 1024×768),
- ancho de la Ayuda: `min(68*cell_w+40, fb_w-24)` (la misma fórmula de
  `main.rs`), y centro del botón: `x + ancho − 34 + 13`, `y + 14`.

Sin cambios en el escritorio. Si la geometría vuelve a cambiar, la
comprobación vuelve a fallar en voz alta en vez de cerrar en falso.

## Verificación local (2026-12-30)

Cinco pasadas **seguidas** y válidas de las secciones «real http
ingest» + «portix-store» (mismo orden y dependencia que el trozo
languages de CI; correr solo «portix-store» deja la Store sin índice y
no cuenta):

```
python3 scripts/headless_runner.py --only 'real http ingest,portix-store'
```

Las tres comprobaciones de la Ayuda pasaron en las 5 pasadas (15/15):

| pasada | abre sola | crea la marca | siguiente sesión no la abre | total |
|---|---|---|---|---|
| 1 | ✓ | ✓ | ✓ | 94/97 |
| 2 | ✓ | ✓ | ✓ | 94/97 |
| 3 | ✓ | ✓ | ✓ | 93/97 |
| 4 | ✓ | ✓ | ✓ | 93/97 |
| 5 | ✓ | ✓ | ✓ | 93/97 |

Fallos residuales locales, ajenos a T-299:

- L2, L2b y T-001 (debugfs del anfitrión sobre ext2): el sandbox no
  tiene `debugfs`/`e2fsck` instalados; en CI esas comprobaciones
  pasan (los runs rojos de T-299 eran 157/159, solo las dos de la
  Ayuda).
- Destellos de integridad de entrada del teclado serie (T-247 en una
  pasada, T-229 en dos) bajo la carga del sandbox; no afectan a la
  Ayuda ni aparecen en CI.

## Criterio

- Causa sabida (arnés o escritorio): **arnés**, corregido. ✓
- 5 pasadas seguidas de la sección en local: ✓ (2026-12-30).
- Suite completa de CI en verde: ✓ 3335/3335/0 en la run 52707366716
  (sobre `b841402`, tras los arreglos de T-002 y T-106 que destaparon
  las corridas intermedias). T-299 queda «Hecho» y la certificación
  asentada en `docs/estado.json`.
