# T-227: `portix-wm` con fuente TrueType suavizada

**Ticket:** T-227 (P2, RFC-0015). **Criterios:** todo el texto de `portix-wm` sale de una fuente
TrueType libre con suavizado, legible a 1024×768 y a 1920×1080; acentos y ñ correctos; captura de
antes y después.

## Antes

- `portix-wm/src/font.rs` era una tabla de 8×8 píxeles, solo ASCII y sin suavizado. Cualquier otro
  carácter se pintaba como `?`.
- La Terminal del WM (`kernel/src/ui/vt.rs`, el emulador VT del núcleo) guardaba un byte ASCII por
  celda: lo que bash escribía en UTF-8 llegaba roto (`?Qu??`, `?and?`).
- A 1920×1080 no se podía llegar: el cargador UEFI no encontraba GOP (T-278) y el núcleo forzaba
  Bochs VBE a 1024×768. Por eso no hay captura de «antes» a 1920×1080: con la imagen anterior esa
  pantalla no existía.

## Cambio

- **Fuente.** `userland/bin/portix-wm/assets/DejaVuSansMono-Latin1.ttf` (14 924 bytes): DejaVu Sans
  Mono (licencia libre, `LICENSE-DejaVu.txt` al lado), recortada con `pyftsubset` a ASCII, Latin-1,
  las comillas tipográficas, las rayas, la viñeta, los puntos suspensivos, el euro y las 4 flechas.
  Va dentro del binario (`include_bytes!`).
- **Rasterizador propio, sin crates externos** (`portix-wm/src/truetype.rs`, 446 líneas): lee
  `cmap` formato 4, `loca`, `glyf` (glifos simples y compuestos: la «á» de DejaVu es la «a» más el
  acento), `hmtx`, `head` y `hhea`, aplana las curvas cuadráticas y calcula la cobertura de cada
  píxel con un acumulador de área. El resultado coincide con FreeType sin *hinting*
  (`scripts/test_t227_fuente_host.py` lo compara glifo a glifo).
- **`font.rs`.** `font::init(ancho, alto)` rasteriza una vez todos los glifos al arrancar:
  - por debajo de 1600×900, 13,3 px con celda de 8 px y línea de 15 px;
  - a 1600×900 o más, 14,7 px con celda de 9 px y línea de 17 px.
  `draw_char` mezcla cada píxel con el fondo según la cobertura (con una tabla de contraste) y
  `text_width` sustituye a los «8 × longitud» que había por todo el WM (centrados, botones, la
  rejilla del VT, `ws_xpixel` del pty).
- **Terminal.** El VT decodifica UTF-8 y guarda en cada celda el byte de Windows-1252 del carácter
  (Latin-1 más € – — ‘ ’ “ ” • …). Lo que no cabe se guarda como `?`. La consola de texto del núcleo
  (`terminal_r3.rs`), que sigue con su fuente de 8×8, pinta `?` en esas celdas.
- **Textos con acentos.** Ayuda, menú, Portix-Store, títulos, barra y mensajes del WM.

## Prueba

- Build completa sin avisos nuevos; `code_order`, `check_repo` y las pruebas de anfitrión
  (`test_t227_fuente_host.py`, `test_t111_vt_host.py`).
- **En la suite** (`scripts/font_check.py`, dentro de la prueba de la Terminal del WM) hay 2
  comprobaciones más y `ESPERADAS` pasa de 3297 a 3299:
  - el WM dice por la serie que rasterizó DejaVu Sans Mono a 13,3 px con celda de 8 px a 1024×768;
  - `printf` con «ñandú ¿sí? 5 € — →» en la Terminal vuelve por la serie igual, con la flecha
    como `?`.
- **Capturas** (`notas/t227/capturar.py` con BIOS; a 1920×1080, QEMU directo con OVMF y
  `-global VGA.xres=1920 -global VGA.yres=1080`). En las tres se ve el mismo `printf`:
  «¿Qué? ñandú, pingüino ¡sí! Árbol, Éxito, Ñu: áéíóú ü ç “comillas” — 5 €».

| | Escritorio | Terminal | Menú |
|---|---|---|---|
| Antes, 1024×768 | [antes-1024-escritorio.png](antes-1024-escritorio.png) | [antes-1024-terminal.png](antes-1024-terminal.png) | [antes-1024-menu.png](antes-1024-menu.png) |
| Después, 1024×768 | [despues-1024-escritorio.png](despues-1024-escritorio.png) | [despues-1024-terminal.png](despues-1024-terminal.png) | [despues-1024-menu.png](despues-1024-menu.png) |
| Después, 1920×1080 | [despues-1920-escritorio.png](despues-1920-escritorio.png) | [despues-1920-terminal.png](despues-1920-terminal.png) | [despues-1920-menu.png](despues-1920-menu.png) |

Serie de cada arranque:

```
antes     (sin línea [T-227]; la Terminal muestra «?Qu?? ?and?, ping?ino ?s?! ?rbol»)
1024x768  [PORTIX-WM] [T-227] fuente DejaVu Sans Mono a 13.3 px: celda de 8 px, línea de 15 px, pantalla 1024x768
1920x1080 [PORTIX-WM] [T-227] fuente DejaVu Sans Mono a 14.7 px: celda de 9 px, línea de 17 px, pantalla 1920x1080
```

## Lo que queda fuera

- La consola de texto del núcleo y su editor siguen con la fuente de 8×8 y solo ASCII.
- Las filas de la Ayuda (16 px) y del editor (18 px) no cambian con el tamaño grande. A 14,7 px la
  línea de la fuente (ascendente más descendente) es de 17 px, pero ninguna letra de la Ayuda llega
  a la vez arriba y abajo: en la captura de 1920×1080 las filas no se tocan.

## Certificación

Suite completa en la CI: **3299/3299/0**, run 50697563537, `216b9dd`, con todos los jobs en verde.
