# T-229, parte 2 de 2: la distribución se elige en la barra y se recuerda al reiniciar

**Ticket:** T-229 (P2, RFC-0015). La parte 1 (`8da2c16`, [L1-nucleo.md](L1-nucleo.md)) dejó en el
núcleo las distribuciones `us`, `es` y `latam`, las teclas muertas y `/proc/sys/portix/teclado`.

## Cambio

- **`portix-wm/src/keyboard_layout.rs` (nuevo).** Pone un botón en la barra, a la izquierda del
  reloj, con la etiqueta `US`, `ES` o `LA`.
  - Al abrirse, el WM lee la distribución del núcleo.
  - Cada clic pasa a la siguiente (us → es → latam → us), la escribe en el nodo y la guarda en
    `/etc/portix/teclado` (crea `/etc/portix` si hace falta).
  - Cada clic deja una línea por la serie:
    `[WM-TECLADO] distribucion=… aplicada=si|no guardada=si|no`.
  - `main.rs` gana 5 líneas (749 → 754): el módulo, la lectura al arrancar y el clic. `draw.rs`
    gana 1 línea, el pintado.
- **`init`.** Antes de abrir el escritorio aplica `/etc/portix/teclado`, si existe, escribiéndolo
  en el nodo. Un nombre que el núcleo no conoce da EINVAL y se queda la distribución que había.
  - `init --teclado` hace solo ese paso y sale con 0 si la aplicó. Con eso la suite prueba el paso
    del arranque sin reiniciar.
  - Sigue sin escribir nada en la consola.
- **Sin orden `teclado` en la consola.** El plan la tenía como opcional. Fuera del escritorio
  basta con `write /proc/sys/portix/teclado es` (o `echo es > …` en bash); para que dure al
  reiniciar, se escribe también en `/etc/portix/teclado`.

## Prueba

- `cargo check` de `portix-wm` e `init`: sin avisos nuevos. La build completa pasa.
- **En la suite** (`scripts/keyboard_layout_check.py`) hay 2 comprobaciones más, y `ESPERADAS`
  pasa de 3295 a 3297. Las dos van en la misma sesión del WM de la parte 1:
  - Después de teclear, un clic de ratón real (HMP) en el botón pasa de `es` a `latam`. El WM
    tiene que imprimir `distribucion=latam aplicada=si guardada=si`.
  - Ya en la consola: `echo us`, luego `/bin/init --teclado` y luego `cat` del nodo dan `latam`.
  - Al final se vuelve a `us` y se borra `/etc/portix/teclado`.
- **Reinicio de verdad, en local** (`notas/t229/reinicio.py`, QEMU sin KVM):
  - **Arranque 1:** con el escritorio que abre init, un clic en el botón da
    `[WM-TECLADO] distribucion=es aplicada=si guardada=si`. Después, `poweroff`: QEMU sale con 0 y
    se ve el aviso «Apagando el sistema...». El disco se conserva.
  - **Arranque 2:** desde ese disco, `cat /proc/sys/portix/teclado` da `es`. La barra del
    escritorio que abrió init dice ES:

![La barra tras reiniciar: ES junto al reloj](barra-tras-reiniciar.png)

### Resultados de la suite en local

`--solo "real http ingest,portix-store"`: pasan las 4 comprobaciones de T-229 y 93 en total.
Fallan solo las 3 de cierre que siempre fallan en una suite parcial (debugfs de L2, T-001 y L2b).

```
[WM-TECLADO] distribucion=latam aplicada=si guardada=si
T-229: init --teclado (lo que init hace al arrancar) aplica la distribucion guardada (latam tras poner us) [PASS] (cat dio latam)
```

## Certificación

Suite completa en la CI: **3297/3297/0**, run 50676431812, `19a2b89`, con todos los jobs en verde, también la imagen sin base. T-229 queda hecho.
