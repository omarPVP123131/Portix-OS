# T-278: el cargador UEFI encuentra GOP y el escritorio usa su modo

**Ticket:** T-278 (P1, RFC-0014). Hallado en T-227: para las capturas a 1920×1080, OVMF con
`-global VGA.xres=1920 -global VGA.yres=1080` seguía dando un escritorio de 1024×768.

## Antes

Tres fallos encadenados:

1. **`boot/efi/src/main.rs`**: `GOP_GUID` era `A531EB5E-…`, que no es el GUID de
   `EFI_GRAPHICS_OUTPUT_PROTOCOL`. `LocateHandleBuffer` respondía `EFI_NOT_FOUND` y la serie decía
   `GOP=14 N` y `EFI:fb N`: el núcleo no recibía el framebuffer del firmware.
2. **`kernel/src/graphics/driver/framebuffer.rs`**: solo respetaba el framebuffer de stage2
   (`source=1`, BIOS). Con cualquier otro programaba Bochs VBE a 1024×768, algo que solo existe en
   QEMU y VirtualBox; en un PC real, sin Bochs, esas escrituras a puertos no son de nadie.
3. **`kernel/src/syscall/portix/hardware.rs`**: `SYS_MMAP_DEVICE` solo deja mapear ventanas fijas
   (0xA0000, 0xE000_0000 en adelante, 0xFC00_0000…). Con GOP bajo OVMF la BAR de la VGA está en
   0x8000_0000 y `portix-wm` no podía mapear la pantalla («No se pudo mapear el framebuffer»).
   Este solo se ve una vez arreglados los dos anteriores.

## Cambio

1. `GOP_GUID` = `9042A9DE-23DC-4A38-96FB-7ADED080516A` (especificación UEFI, 12.9).
2. El núcleo respeta también el framebuffer de GOP (`source=2`) con base y ancho distintos de 0.
3. `SYS_MMAP_DEVICE` acepta además el framebuffer que publica el núcleo (`FB_MODE`), esté donde
   esté (`is_linear_framebuffer`).
4. **CI** (`scripts/ci_arranque.py`): todos los casos UEFI exigen `EFI:fb Y`; `img-uefi` arranca con
   la VGA anunciando 1920×1080 y exige `[VBE] framebuffer activo 1920x1080x32`.

## Prueba

- `python3 scripts/ci_arranque.py --caso img-uefi --caso iso-uefi` (TCG, local): los dos llegan a
  PID 1. Serie:

  ```
  img-uefi  EFI:fb Y / GOP=00 Y / [VBE] framebuffer activo 1920x1080x32 pitch_bytes=7680
  iso-uefi  EFI:fb Y / GOP=00 Y / [VBE] framebuffer activo 1280x800x32 pitch_bytes=5120
  ```

  (1280×800 es el modo que OVMF elige por defecto con la VGA de QEMU.)
- Con QEMU directo, OVMF y 1920×1080: `[MMAP_DEV] phys 0x0000000080000000 … pages=2025` y el
  escritorio completo a 1920×1080 (capturas en [../t227/](../t227/fuente-truetype.md)).
- Con BIOS nada cambia: la suite y las capturas de T-227 siguen a 1024×768 desde stage2.

## Certificación

Suite completa en la CI: **3299/3299/0**, run 50697563537, `216b9dd`, con todos los jobs en verde.
