# T-229, parte 1 de 2: distribuciones `es` y `latam` en el núcleo

**Ticket:** T-229 (P2, RFC-0015). **Alcance de esta parte:** el núcleo traduce las teclas con la
distribución elegida, con teclas muertas, y entrega los caracteres a la consola, a bash y a
`portix-wm`. **Parte 2:** elegirla desde la barra de `portix-wm` y recordarla al reiniciar.

## Antes

- `kernel/src/drivers/input/keyboard.rs` tenía una sola tabla, la estadounidense (`sc_to_char`).
  No había ñ, ni ¿ ¡, ni teclas muertas; `Key::Char` era siempre ASCII.
- Ni la consola, ni el anillo Ring 3 (`console_input.rs`), ni `sys_poll_key` sabían de bytes
  fuera de ASCII.

## Cambio

- **`kernel/src/drivers/input/keymap.rs` (nuevo, solo `core`).** Tres distribuciones, `us`, `es`
  y `latam` (las de Linux, teclado ISO), como tablas [normal, Mayúsculas, AltGr] por scancode del
  conjunto 1. Cada tecla da un punto de código Latin-1, que es también su punto de código Unicode.
  Hay 4 teclas muertas: aguda, grave, diéresis y circunfleja. El euro no cabe en Latin-1 y no se da.
- **`keyboard.rs`.** `translate` sustituye a `sc_to_char`:
  - Ctrl+letra da el mismo código C0 en las tres distribuciones (Ctrl+Alt+T sigue abriendo bash).
  - Una tecla muerta espera a la letra: ´ y a dan á. Con espacio, o pulsada dos veces, da el acento
    solo. Delante de una letra que no se compone (´ y x) da «´x»: la x queda en `take_pending`.
  - Intro, las flechas y las demás teclas que no son de carácter olvidan el acento pendiente.
- **`/proc/sys/portix/teclado`** (0644, solo root escribe, como el resto de nodos de control):
  se lee `us`, `es` o `latam`; escribir otro nombre da EINVAL y no cambia nada. Es lo que usará
  la barra en la parte 2.
- **A Ring 3 llega UTF-8.**
  - `console_input.rs`: en el anillo, sin sesión, y en la disciplina de línea de la sesión del
    terminal, á entra como sus dos bytes UTF-8. Retroceso borra el carácter entero, como IUTF8 en
    Linux, y Ctrl+U también.
  - `sys_poll_key` devuelve el punto de código (0xA0..=0xFF). `portix_rt::gfx::poll_key` ya lo
    convertía bien a `char`, y `vt::tecla` (la Terminal de `portix-wm`) ahora lo manda al pty en
    UTF-8.
- **`main.rs`** (en la deuda de tamaño) sigue con 902 líneas: la letra pendiente se lee en las
  mismas dos líneas que ya entregaban la tecla al terminal y al editor del núcleo.

Lo que no cambia todavía: la consola del núcleo, su editor y el emulador `vt.rs` pintan solo ASCII.
Una á se escribe y llega bien, pero se ve como `?` o no se pinta. Las fuentes con acentos son de
T-227.

## Prueba

- `cargo check` del núcleo y de `portix-wm`: sin avisos nuevos (los 2 de siempre, en
  `portix-wl/src/real.rs`). La build completa (`build.py --no-run`) pasa.
- **`scripts/test_t229_teclado_host.py`** (nuevo) compila `keymap.rs` y `keyboard.rs` en el
  anfitrión y les da scancodes. Hay 8 pruebas:
  - `us` no cambia;
  - en `es`: ñ Ñ ¡ ¿ ç y los símbolos de AltGr y de Mayúsculas;
  - las teclas muertas de `es`: á é í ó ú Á ü à ê; el acento solo con espacio, dos veces y delante
    de una x («´x»); otra muerta detrás; Intro en medio;
  - en `latam`: ñ ¿ ¡ { [ } ] | ° @; é ü ô y ´ solo;
  - Ctrl+Alt+T y Ctrl+C iguales en las tres distribuciones;
  - Bloq Mayús con la ñ;
  - el UTF-8 de `keymap::utf8`;
  - el nodo /proc: nombre bueno, nombre malo, y la lectura.
- `test_t111_vt_host.py` comprueba además que `vt::tecla(0xF1)` manda «ñ» en UTF-8.
- **En la suite** (`scripts/keyboard_layout_check.py`, sección Portix-Store, trozo lenguajes):
  2 comprobaciones nuevas, y `ESPERADAS` pasa de 3293 a 3295.
  - `echo es`, luego `echo fr` y luego `cat` de `/proc/sys/portix/teclado`: `cat` da `es`.
  - Se ejecuta `portix-bench wm-teclado` (el WM de T-247 con un lector de stdin bloqueado). Por el
    8042 emulado (`sendkey` de QEMU, scancodes de un teclado físico) se teclea «¿Qué? ñandú,
    pingüino ¡sí!». La Terminal del WM debe quedarse con ese texto exacto como línea pendiente.
  - Al final vuelve a `us`, porque las comprobaciones de después teclean con nombres de un teclado
    estadounidense.
  - Va en un módulo aparte porque `headless_runner.py` está en la deuda de tamaño; sigue con 8311
    líneas.

### Resultados en local (QEMU sin KVM)

`--solo portix-store`, primera pasada:

- la comprobación del WM pasó;
- la de /proc falló solo por el patrón. Las trazas del núcleo se colaban entre la línea `es` y la
  marca, aunque el valor era el bueno (`cat` dio `es` después de `echo fr`). Ahora se busca la
  última línea que es solo el nombre de una distribución.

Segunda pasada: las 2 comprobaciones pasan (`cat dio es`). La línea del WM es:

```
[WM-ENTRADA] teclas=26 a_terminal=26 sin_destino=0 foco=2 linea_pendiente='¿Qué? ñandú, pingüino ¡sí!'
```

Son 26 caracteres para 30 pulsaciones: las 4 teclas muertas no cuentan como tecla. Las de T-247
también pasan.

Con `--solo portix-store` sola, la tienda no tiene el índice de Real HTTP y sus comprobaciones
fallan igual que sin este cambio. Con `--solo "real http ingest,portix-store"` (lo que hace el
trozo lenguajes) pasan las 91: la tienda, `execve` al borde de página, T-247 y las 2 de T-229.

Las 3 comprobaciones de cierre que fallan con `--solo` (debugfs de L2, T-001 y L2b) son las de
siempre en una suite parcial.

## En la CI (run 50672505801, `8da2c16`)

- La suite completa en trozos pasó entera: la unión certifica **3295/3295/0**.
- El job «Imagen sin base (--sin-base)» falló. En la sonda de T-248, la Terminal abrió `/bin/sh`
  (medición 1), pero no le llegó nada de lo que se escribió: las mediciones 2 a 5 no ven ninguna
  línea, y las capturas 3, 4 y 5 son iguales.
- En local (TCG), con la imagen sin base de este árbol, las mediciones 1, 2, 3 y 5 de la misma sonda
  pasan: `eco_simple=True` y `linea_300=True veces=2`. La 4 se cortó a propósito a los 30 s, porque
  descarga los paquetes de Debian.
- No se pudo reproducir, así que esta parte no se certifica con ese run. La certifica el run de la
  parte 2, que vuelve a pasar la suite y la imagen sin base. Si la imagen sin base vuelve a fallar,
  es un error de verdad y se investiga antes de cerrar T-229.

## Certificación

Suite completa en la CI: **3297/3297/0 (con la parte 2)**, run 50676431812, `19a2b89`, con todos los jobs en verde, también la imagen sin base. T-229 queda hecho.
