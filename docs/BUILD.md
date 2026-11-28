# Portix OS — Sistema de Build

## Uso

```sh
python3 scripts/build.py [--no-run] [--no-iso] [--no-vm] [--sin-base] [--mode=MODO] [--vga=TIPO] [--display=MODO]
python3 scripts/build.py --help     # ayuda completa, sin construir
```

Una ejecución construye **siempre** el kernel, el userland y todas las
imágenes en `build/dist/`; `--mode` sólo elige qué imagen arranca QEMU al
final (si no se pasa `--no-run`).

| Opción | Efecto |
|---|---|
| `--no-run` | Construye sin arrancar QEMU (lo que usa la CI) |
| `--no-iso` | Omite `portix.iso` y `portix-uefi.iso` |
| `--no-vm` | Omite las conversiones VDI/VMDK |
| `--sin-base` | No inyecta GNU bash/nano de Debian en la raíz ext2 |
| `--no-silicon` | No añade a QEMU los discos NVMe/AHCI/xHCI ni el audio HDA |
| `--mode=MODO` | `raw` (defecto), `dual`, `uefi`, `iso`, `iso-uefi`, `ventoy-sim` o `both` |
| `--vga=TIPO` | Valor de `-vga` que se pasa a QEMU tal cual (`std` por defecto; p. ej. `virtio`) |
| `--display=MODO` | Display de QEMU; `none`/`headless` para sólo consola serie |
| `--persistence=MB` | Crea o reutiliza un disco persistente en `build/dist/` |
| `--clean` | Elimina `build/` y sale |

Variables de entorno:

| Variable | Efecto |
|---|---|
| `PORTIX_JOBS` | trabajos paralelos de cargo para el userland (defecto 2) |
| `PORTIX_EXIGIR_BASE=1` | si la inyección de bash/nano falla, la build falla |
| `PORTIX_EXIGIR_FIRMA=1` | exige `gpgv` y firma válida del `InRelease` de Debian |
| `PORTIX_CACHE_BASE` | caché de `.deb` del sistema base (defecto `build/cache-base/`) |

---

## Flujo de build

```
1.  check_tools()            obligatorias: nasm, cargo, qemu-system-x86_64,
                             openssl (>= 3.4), objcopy; opcionales: qemu-img,
                             xorriso / genisoimage, OVMF
2.  assemble_boot()          nasm boot.asm / isr.asm
3.  build_kernel_y_stage2()  cargo +nightly -Z build-std --target x86_64-portix.json
                             objcopy -> kernel.bin; nasm stage2.asm
4.  create_raw()             partición FAT32 con el userland Rust (portix-rt +
                             /bin, compilado en _build_data_part); raíz ext2 de
                             2 GiB desde build/rootfs-ext2 con el sistema base
                             de Debian (scripts/paquetes_base.py: bash, nano,
                             glibc, ncurses), mtimes normalizados, mke2fs -d;
                             boot + stage2 + kernel + tabla MBR -> portix.img
5.  build_libportix()        sólo registra el paso (el userland ya está en 4)
6.  build_efi_loader()       cargo para x86_64-unknown-uefi
    create_uefi_image()      GPT + ESP (pyfatfs) + la misma raíz ext2
                             -> portix-uefi.img
7.  portix-dual.img          copia de portix.img (arranque BIOS del modo dual)
8.  create_all_isos()        xorriso: ISO híbrida BIOS+UEFI y solo-UEFI
9.  create_vdi/vmdk()        qemu-img convert (BIOS y UEFI)
10. create_ventoy_sim()      imagen de simulación de Ventoy
11. run_qemu()               sólo sin --no-run
```

Para publicar, `scripts/empaquetar_release.py --salida DIR` comprime los
`.img` con xz, copia ISO/VDI/VMDK, añade el código fuente (`git archive`) y
`SHA256SUMS`. Lo ejecuta la CI (`.github/workflows/build.yml`) en cada push y
en cada tag `v*`.

---

## Prerrequisitos

Ver `PREREQUISITES.md` en la raíz del proyecto para instrucciones completas
de instalación en Windows y Linux.

### Resumen rápido

| Herramienta          | Requerida    | Instalar (Windows)              | Instalar (Linux)           |
|----------------------|--------------|---------------------------------|----------------------------|
| Python 3             | Sí           | python.org                      | `apt install python3`      |
| Rust nightly         | Sí           | rustup.rs                       | `rustup`                   |
| NASM                 | Sí           | nasm.us                         | `apt install nasm`         |
| QEMU                 | Sí           | qemu.org                        | `apt install qemu-system-x86` |
| objcopy (binutils)   | Sí           | MSYS2 mingw64                   | `apt install binutils`     |
| xorriso              | Recomendada  | MSYS2: `pacman -S libisoburn`   | `apt install xorriso`      |
| pyfatfs              | Solo UEFI    | `pip install pyfatfs`           | `pip install pyfatfs`      |
| OVMF                 | Solo UEFI    | Carpeta share de QEMU (OVMF.fd) | `apt install ovmf`         |

> **Nota**: las ISO necesitan `xorriso` (o `genisoimage`/`mkisofs` como
> alternativa); sin ninguno se omiten y la build continúa. Las ISO llevan la
> raíz empaquetada (`rootfs.pxr`, sólo los bloques con datos de la ext2) y el
> cargador la copia a RAM en 0x6000000; el núcleo la monta como disco en RAM
> (escribible, no persistente). `--mode=dual`
> arranca `portix-dual.img` (BIOS), no una ISO.

---

## Archivos de salida

| Archivo (`build/dist/`) | Tamaño aprox. | Formato | Arranque | Bash/nano |
|---|---|---|---|---|
| `portix.img` | 2,1 GB (disperso) | MBR + FAT32 + raíz ext2 de 2 GiB | BIOS | sí |
| `portix-uefi.img` | 2,1 GB (disperso) | GPT + ESP FAT32 + raíz ext2 | UEFI | sí |
| `portix-dual.img` | 2,1 GB (disperso) | copia de `portix.img` | BIOS (modo dual) | sí |
| `portix.iso` | 92 MB | ISO9660 El Torito BIOS+UEFI | BIOS + UEFI | sí (raíz en RAM, ≥ 512 MB) |
| `portix-uefi.iso` | 64 MB | ISO9660 El Torito EFI | UEFI | sí (raíz en RAM, ≥ 512 MB) |
| `portix.vdi` / `portix-uefi.vdi` | 46-48 MB | VirtualBox (disperso) | BIOS / UEFI | sí |
| `portix.vmdk` / `portix-uefi.vmdk` | 28-30 MB | VMware (disperso) | BIOS / UEFI | sí |
| `portix-ventoy-sim.img` | 64 MB | simulación de Ventoy | BIOS | — |

Medido en la build del 2026-11-28. El disco necesario para una build completa
ronda los 8-9 GB (targets de cargo, raíz ext2 e imágenes).
