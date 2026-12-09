# T-109 · ANTES

Árbol `5bfbd5c` (T-106 certificado), 2026-11-28.

## Situación

- **Cuándo se pasó la sonda por última vez:** `scripts/sonda_ecosistema_gui_linux.py`
  (pasos 0-8: SDK, compilación base, Qt6/CMake, SDL2/Meson, EGL, Qt6 Studio en
  `portix-wm`, multiventana con portapapeles, resize y cierre, SDL2 por Wayland, EGL
  120 frames, GTK4 con `GSK_RENDERER=gl`) solo se había pasado a mano para la
  v2.0.0.
- **Sobre qué corrió entonces:** sobre una imagen de trabajo con el SDK ya
  instalado (`eco_work.img`) y con el `portix-wm` de antes de la limpieza. Ese
  `portix-wm` aún tenía la ventana «Cliente externo», retirada en T-107.
- **Por qué no se puede repetir aquí:** compila Qt6 dentro del invitado y necesita
  KVM. La máquina de trabajo no tiene `/dev/kvm` y la CI sí.
- **Qué hay en la CI:** ningún trabajo la lanza. Los trozos de la suite no la
  incluyen.
- **Las capturas del repositorio:** las de `docs/evidencias/ecosistema-gui-linux/`
  son de la v2.0.0, y nada lo decía.
- **El log del repositorio:** `sonda_v8_python_log.txt` se corta en la medición 2.

## Una captura vacía pasaba

`capturar_png` (`scripts/sonda_compilar_gui_linux.py`), que usan esta sonda y las
de T-006, daba la captura por buena con que el fichero existiera y no estuviera
vacío. Un `screendump` real de QEMU sin nada compuesto pasa ese control:

```
screendump real de QEMU sin nada compuesto: 1569 bytes
control de antes (is_file y tamaño > 0): ok=True
control de T-109 (captura_valida): (False, 2)
```

La última línea es el control nuevo; aquí se muestra para comparar.

## La prueba nueva sobre el árbol anterior

`scripts/test_sonda_gui_ci.py` copiado sobre `5bfbd5c`: fallan 12 de las 13 pruebas.

| Resultado | Pruebas |
|---|---|
| Fallo | No existe el workflow, ni el guion de la CI, ni el `LEEME` que marque las capturas como de la v2.0.0. `capturar_png` no usa ningún control del contenido. |
| Error | No existe el módulo `captura_png` (las 6 pruebas de capturas). |
| Pasa | Los 26 rótulos que espera la sonda siguen teniendo emisor en el `portix-wm` limpio, `portix-wl`, los Studio y el núcleo. La limpieza no los rompió. |

```
ERROR: test_falta_una_captura_y_el_guion_falla
ERROR: test_la_sonda_hace_las_capturas_de_la_lista
ERROR: test_lo_que_no_es_png_no_vale
ERROR: test_pocos_colores_no_valen
ERROR: test_un_solo_color_no_vale
ERROR: test_una_imagen_con_contenido_vale
FAIL: test_capturar_png_exige_una_captura_valida
FAIL: test_leeme_marca_las_capturas_como_v2_0_0
FAIL: test_guion_falla_si_falla_la_sonda_o_una_captura
FAIL: test_un_push_no_cancela_la_sonda
FAIL: test_workflow_existe_y_se_lanza_a_mano_con_marca_y_cada_semana
FAIL: test_workflow_sube_las_capturas_como_artefacto
Ran 13 tests in 0.163s
FAILED (failures=6, errors=6)
```
