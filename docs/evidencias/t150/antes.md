# T-150 · estado ANTES de la revisión

Árbol de `99a44b4`, con la única diferencia de marcar T-150 como «Hecho» en `docs/plan/TICKETS.md`.
Ejecutado con `python3 scripts/verificar_semantica.py`, 2026-11-28. Código de salida 1:

```
[FAIL] docs/BASH_Y_TERMINAL.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/BOOT.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/BUILD.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/COMPILACION_GUI_LINUX.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/ESCRITORIO.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/GRAPHICS.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/GUIA_INSTALACION_BAREMETAL.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/LINEA_BASE.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/METODOLOGIA_DEPURACION.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/PORTIX_SDK_GUIDE.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/STORAGE.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] docs/UI.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] QUICKSTART.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] PREREQUISITES.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] CONTRIBUTING.md: sigue «Revisado: pendiente (T-150)» y T-150 está «Hecho»
[FAIL] 15 incoherencias entre los documentos vigentes y el plan
```

La comprobación sólo mira la cabecera. Lo que la cabecera tapaba es lo que encontró la lectura
de los 15 documentos contra el código de `99a44b4`. Cada hallazgo lleva su `fichero:línea`; los
marcados «OK» se comprobaron y no cambian.

## Errores de hecho

| Documento | Decía | El código |
|---|---|---|
| `CONTRIBUTING.md` | convención `tipo(alcance): …` en minúsculas | ninguno de los últimos 200 commits la sigue; se usa «T-NNN: … [suite completa]» |
| `CONTRIBUTING.md`, `PREREQUISITES.md` | la salida serie sale en la terminal por `-serial stdio` | sólo con `--display=none/headless`; con `sdl`, la salida va a `serial.log` (`scripts/build.py:2888-2899`) |
| `QUICKSTART.md` | genera «las imágenes raw BIOS y UEFI» | desde 2.1.0 es un único `portix.img` BIOS+UEFI |
| `QUICKSTART.md`, `PREREQUISITES.md`, `BUILD.md` | lista de apt sin `zstd` (y casi siempre sin e2fsprogs) | `scripts/paquetes_base.py:297` exige `zstd` para `data.tar.zst`; la CI lo instala (`.github/actions/preparar/action.yml:23`); sin `mke2fs`/`debugfs` no hay raíz ext2 |
| `PREREQUISITES.md` | «Probado en» Windows, Fedora, Arch, macOS… | la CI sólo construye en `ubuntu-26.04`; en Windows no hay `mke2fs` ni `debugfs` |
| `PREREQUISITES.md`, `BASH_Y_TERMINAL.md` | base: bash, nano, glibc, ncurses, «unos 16 MB» | 25 paquetes con coreutils, grep, sed, findutils, diffutils y less (`scripts/paquetes_base.py:67-69`); medido: 15,6 MB de `.deb`, 62 870 KiB instalados |
| `BASH_Y_TERMINAL.md` | el `ls` de bash es el nativo hasta instalar coreutils | coreutils ya va en la base y el `PATH` de bash antepone `/usr/bin` (`scripts/paquetes_base.py:14-16`) |
| `BOOT.md` | BootInfo en `0x600000`, tamaño `0x1A00` | `0xE00000` (`boot/stage2.asm:85`, `boot/efi/src/main.rs:54`; T-025), `0x1B00`, con módulos en `0x1A80` |
| `BOOT.md` | tabla de campos con el mapa de memoria en `0xA8`, `reserved_ranges` de 64 B, 16 tablas de firmware | `0xA8` es `memory_map_offset` (el mapa va en `0x100`, 128×48), 8×32 B, 5×24 B; faltaban `cpu_caps`, `firmware_caps`, `loader_caps` y `memory_map_generation` (`kernel/src/bootinfo.rs:86-143`) |
| `BOOT.md` | E820 en `0x9100` | `0x5100` (`BINFO_E820`) |
| `BOOT.md` | UEFI salta tras `ExitBootServices` | antes construye tablas de páginas identidad de 8 GB (`boot/efi/src/main.rs:905`) |
| `BOOT.md` | VESA: 1024×768, si no 640×480 | cinco modos en orden (`boot/stage2.asm:530-545`) |
| `GRAPHICS.md` | punteros heredados en `0x9004+` | `0x5004+` (`BINFO_BASE` = `0x5000`) |
| `GRAPHICS.md` | backbuffer en una dirección fija sin más | físico `0x5000000` (`BACKBUF_PHYS`), usado por la mitad alta |
| `GRAPHICS.md` | `PORTIX_BG` = `#01080F` | `#0F1E30` |
| `GRAPHICS.md` | el escritorio sirve para cualquier modo VESA | fija `ANCHO=1024`, `ALTO=768` (`kernel/src/ui/window/types.rs:150-153`) |
| `ESCRITORIO.md` | `verification.rs` pendiente del diseño nuevo | ya lo usa, con 15 pasos en `PASOS_UI` (`kernel/src/ui/window/verification.rs:23`) |
| `PORTIX_SDK_GUIDE.md` | «`KernelMessage` de 40 bytes» | 64 bytes: pids de origen y destino, tipo y 40 bytes de datos |
| `LINEA_BASE.md` | caché, crear/borrar con `fsync` y fork/hilos como pendientes | ya arreglados y medidos en CHANGELOG [Sin publicar] |
| `STORAGE.md` | Shell → vfs → fat32 → ATA PIO; «no existe `fs/`»; formato en el primer arranque | VFS con `SistemaDeFicheros` (`kernel/src/fs/mod.rs`), ext2 en `/`, FAT32 sólo en `/boot`, DMA, `mkfs` como orden; desfasado de raíz |
| `COMPILACION_GUI_LINUX.md` | paso 1-2: `pkg install busybox-static` | sólo funciona con el repositorio del runner; `compilar.sh` era `#!/bin/busybox sh` |
| `GUIA_INSTALACION_BAREMETAL.md` | escritorio listo en «~45 s» | medido en QEMU: unos 40 s, como dice `QUICKSTART.md` |

Ninguna ruta citada estaba rota.
