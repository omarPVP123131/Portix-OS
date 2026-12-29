# Portix OS — Sistema de Build

> **Estado:** vigente · **Depende de:** [RFC-0024](plan/rfc/RFC-0024-reglas-de-ingenieria.md) · **Revisado:** `c60afd4`

## Uso

```sh
python3 scripts/build.py [--no-run] [--no-iso] [--no-vm] [--no-base] [--mode=MODO] [--vga=TIPO] [--display=MODO]
python3 scripts/build.py --help     # ayuda completa, sin construir
```

Una ejecución construye **siempre** el kernel, el userland y todas las
imágenes en `build/dist/`; `--mode` sólo elige qué imagen arranca QEMU al
final (si no se pasa `--no-run`).

| Opción | Efecto |
|---|---|
| `--no-run` | Construye sin arrancar QEMU (lo que usa la CI) |
| `--no-iso` | Omite `portix.iso` |
| `--no-vm` | Omite las conversiones VDI/VMDK |
| `--no-base` | No inyecta GNU bash/nano de Debian en la raíz ext2 |
| `--no-silicon` | No añade a QEMU los discos NVMe/AHCI/xHCI ni el audio HDA |
| `--mode=MODO` | `raw` (defecto: `portix.img` en BIOS), `uefi` (`portix.img` con OVMF), `iso` (`portix.iso` en BIOS) o `iso-uefi` |
| `--vga=TIPO` | Valor de `-vga` que se pasa a QEMU tal cual (`std` por defecto; p. ej. `virtio`) |
| `--display=MODO` | Display de QEMU; `none`/`headless` para sólo consola serie |
| `--persistence[=MB]` | Crea o reutiliza `build/dist/portix-persistent.img` (disco de persistencia de la ISO, 2304 MB por defecto) y lo conecta a QEMU |
| `--clean` | Elimina `build/` y sale |

Variables de entorno:

| Variable | Efecto |
|---|---|
| `PORTIX_JOBS` | trabajos paralelos de cargo para el userland (defecto 2) |
| `PORTIX_REQUIRE_BASE=1` | si la inyección de bash/nano falla, la build falla |
| `PORTIX_REQUIRE_SIGNATURE=1` | exige `gpgv` y firma válida del `InRelease` de Debian |
| `PORTIX_CACHE_BASE` | caché de `.deb` del sistema base (defecto `build/cache-base/`) |

---

## Flujo de build

```
1.  check_tools()            obligatorias: nasm, cargo, qemu-system-x86_64,
                             openssl (>= 3.4), objcopy, pyfatfs; avisa si faltan
                             qemu-img, xorriso / genisoimage y OVMF. mke2fs/debugfs
                             y zstd no se comprueban aquí: sin los primeros falla
                             create_raw(); sin zstd la imagen sale sin el sistema
                             base (con PORTIX_REQUIRE_BASE=1, falla)
2.  assemble_boot()          nasm boot.asm / isr.asm
3.  build_kernel_y_stage2()  cargo +<nightly fijado> -Z build-std --target x86_64-portix.json
                             -> kernel.elf (con símbolos) y kernel.bin; nasm stage2.asm
                             El target tiene "stack-probes": {"kind": "inline"}: un marco
                             de más de 4 KiB toca cada página al bajar y no se salta la
                             guarda de la pila de núcleo (T-251).
                             check_kernel_stack_budgets(): scripts/stack_frames.py mide con
                             objdump la pila más honda de cada raíz contra su presupuesto
                             (entradas de syscall 15 KiB, #PF y #GP 13 KiB, disco en RAM
                             6 KiB) y la suma syscall + fallo contra los 28 KiB
                             utilizables; si una se pasa, la build falla antes de las
                             imágenes
4.  build_efi_loader()       cargo para x86_64-unknown-uefi -> BOOTX64.EFI
5.  create_raw()             un solo disco para BIOS y UEFI:
                               LBA 0-67  boot + stage2 + kernel (BIOS)
                               P2 0xEF   FAT32: ESP (BOOTX64.EFI, /PORTIX/KERNEL.BIN)
                               P3 0x83   raíz ext2 de 2 GiB (userland Rust + sistema
                                         base de Debian: bash, nano, coreutils, grep...)
                             -> portix.img; además rootfs.pxr (la raíz para la ISO)
6.  create_all_isos()        xorriso: portix.iso híbrida BIOS+UEFI con la raíz en
                             RAM; la Boot Information Table se escribe tras xorriso
                             (_parchear_bit). Si xorriso falla, prueba genisoimage/
                             mkisofs y después xorriso sólo BIOS; si nada sirve, la
                             build falla (no hay respaldo con el disco crudo).
7.  create_vdi/vmdk()        qemu-img convert de portix.img
8.  run_qemu()               sólo sin --no-run
```

Para publicar, `scripts/package_release.py --output DIR` comprime los
`.img` con xz, copia ISO/VDI/VMDK, añade el código fuente (`git archive`) y
`SHA256SUMS`. Lo ejecuta la CI (`.github/workflows/build.yml`) en cada push y
en cada tag `v*`.

---

## Prerrequisitos

Ver `PREREQUISITES.md` en la raíz del proyecto para las instrucciones de
instalación por sistema. Cada sección que dice «probada» la ejecuta tal cual el
job «Plataformas» (`.github/workflows/platforms.yml`, T-192) en un contenedor
limpio, o en un runner de macOS, hasta `build.py --no-run`. Windows nativo y
Gentoo se retiraron (en Windows, WSL 2 con la sección Debian/Ubuntu).

### Resumen rápido

| Herramienta          | Requerida    | Debian / Ubuntu            |
|----------------------|--------------|----------------------------|
| Python 3 (con `venv`) | Sí          | `apt install python3 python3-venv` |
| Rust nightly fijado (`rust-toolchain.toml`) | Sí | `rustup toolchain install` dentro del repo |
| Compilador de C (`cc`) | Sí (build scripts de cargo) | `apt install gcc libc6-dev` |
| NASM                 | Sí           | `apt install nasm`         |
| QEMU                 | Sí           | `apt install qemu-system-x86 qemu-utils` |
| objcopy (binutils)   | Sí           | `apt install binutils`     |
| xorriso              | Sí, salvo con `--no-iso` (o `genisoimage`/`mkisofs`) | `apt install xorriso` |
| pyfatfs y demás (`requirements-dev.txt`) | Sí | `pip install -r requirements-dev.txt` en un `.venv` |
| OVMF                 | Probar UEFI  | `apt install ovmf`         |
| e2fsprogs (`mke2fs`, `debugfs`) | Sí | `apt install e2fsprogs` |
| zstd                 | Para el sistema base (sin él, la imagen sale sin bash) | `apt install zstd` |
| gpgv                 | Para verificar la firma del sistema base (sin él sólo se avisa) | `apt install gpgv` |
| OpenSSL ≥ 3.4        | Sí           | `apt install openssl` (Debian 13, Ubuntu 26.04) |

> **Nota**: las ISO necesitan `xorriso` (o `genisoimage`/`mkisofs` como
> alternativa). La ISO lleva la raíz empaquetada (`rootfs.pxr`, sólo los
> bloques con datos de la ext2); el cargador la copia a RAM en 0x6000000 y el
> núcleo la monta como disco en RAM. Es escribible y, si hay un disco de
> persistencia (`persistence create N` o `--persistence`), los cambios se
> guardan en él. Desde la ISO, `install N` instala Portix en un disco.

---

## Archivos de salida

| Archivo (`build/dist/`) | Tamaño aprox. | Formato | Arranque | Uso |
|---|---|---|---|---|
| `portix.img` | 2,1 GB (disperso) | MBR + ESP FAT32 + raíz ext2 de 2 GiB | BIOS y UEFI | USB (`dd`), QEMU, disco persistente |
| `portix.iso` | ~21 MB | ISO9660 híbrida, El Torito BIOS + UEFI | BIOS y UEFI | sistema vivo con la raíz en RAM (≥ 256 MB), persistencia opcional, `install` |
| `portix.vdi` | — | VirtualBox (disperso), sacado de `portix.img` | BIOS y UEFI | VirtualBox |
| `portix.vmdk` | — | VMware (disperso), sacado de `portix.img` | BIOS y UEFI | VMware / QEMU |
| `kernel.elf` | — | ELF con tablas de líneas | — | depuración: `addr2line`, `gdb` |

Hasta 2.0.0 había además `portix-uefi.{img,iso,vdi,vmdk}`, `portix-dual.img`
y `portix-ventoy-sim.img`: copias o variantes que `portix.img` y `portix.iso`
ya cubren.

La ISO bajó de 132 MB a ~21 MB con T-235…T-239 (una sola copia de la raíz, comprimida con zstd); `portix.img` sale con 2,1 GB dispersos. El disco necesario para una build completa ronda los 8-9 GB (targets de cargo, raíz ext2 e imágenes).
