# Capturas del ecosistema gráfico Linux

Las cinco capturas y `sonda_v8_python_log.txt` de esta carpeta son de la **v2.0.0**
(Hito 2, 2026-11). Se hicieron con una imagen de trabajo con el SDK ya instalado
(`eco_work.img`) y con el `portix-wm` de entonces. Ese `portix-wm` todavía tenía
la ventana «Cliente externo», retirada en T-107. Se conservan como registro
histórico y no describen el sistema actual.

| Captura | Qué muestra (v2.0.0) |
|---|---|
| `QT6-STUDIO-1.png` | Qt6 Studio (CMake + Ninja + AUTOMOC) compuesto en portix-wm |
| `MULTIVENTANA-1.png` | GTK4 Studio y Qt6 Studio a la vez, en dos ventanas |
| `MULTIVENTANA-2-resize.png` | La misma escena tras redimensionar con doble clic en la barra de título |
| `SDL2-STUDIO-1.png` | SDL2 Studio (Meson + Ninja) con el driver Wayland |
| `GTK4-GL-1.png` | GTK4 Studio con `GSK_RENDERER=gl` |

## Las capturas vigentes

Desde T-109 la sonda (`scripts/sonda_ecosistema_gui_linux.py`) corre en la CI, en
el workflow [`sonda-gui.yml`](../../../.github/workflows/sonda-gui.yml). Se lanza:

- a mano;
- con «[sonda gui]» en el mensaje del commit;
- cada domingo sobre master.

Parte de la imagen recién construida, instala el SDK con `pkg deb-add`, compila
los Studio dentro de Portix y los ejecuta sobre el `portix-wm` actual.

- **Capturas, serie y log:** en el artefacto `sonda-gui-<commit>` de cada run, que
  se guarda 90 días.
- **Comprobación de las capturas:** cada una tiene que ser un PNG legible con al
  menos 16 colores distintos (`scripts/captura_png.py`). Una pantalla negra o sin
  componer no cuenta.
- **Mediciones de los pasos 0-8 y resumen:** salen como anotaciones del run y en el
  resumen del paso, que se leen sin token.
- **Primera pasada completa:** run 48485960421 (`3c33a66`, 2026-11-28), con las 13
  mediciones en `True`. Copia de sus capturas en
  [`docs/evidencias/t109/capturas/`](../t109/capturas/), que no caduca.
