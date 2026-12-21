"""Rutas, tamaños y constantes de la construcción, y el entorno (PATH, salida UTF-8).

Parte de scripts/build.py (T-271).
"""
import os, sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import toolchain as _toolchain  # noqa: E402  [T-219] nightly fijado en rust-toolchain.toml
import iso_rootfs  # noqa: E402  [T-236] una sola copia de la raíz en la ISO
import boot_zone  # noqa: E402  [T-238] zona de arranque de `install` sin copias del núcleo
import rootfs_pack  # noqa: E402  [T-239] raíz de la ISO comprimida con zstd (PXRDISK1 v2)
import portix_note  # noqa: E402  [T-058] la build rechaza nativos sin la nota ELF Portix
sys.path.pop(0)
TOOLCHAIN = _toolchain.mas()      # "+" y el canal de rust-toolchain.toml

if __package__.startswith("scripts."):
    from ..rutas_imagenes import DISCOS_SILICIO, crear_disco_patron, dentro_de_dist
else:
    from rutas_imagenes import DISCOS_SILICIO, crear_disco_patron, dentro_de_dist

cargo_bin = Path.home() / ".cargo" / "bin"
if cargo_bin.exists():
    os.environ["PATH"] = f"{cargo_bin}{os.pathsep}{os.environ.get('PATH', '')}"

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

ROOT       = Path(__file__).resolve().parents[2]
BOOT_DIR   = ROOT / "boot"
EFI_DIR    = BOOT_DIR / "efi"
KERNEL_DIR = ROOT / "kernel"
BUILD      = ROOT / "build"
LOGS       = BUILD / "logs"
DIST       = BUILD / "dist"
IMAGENES_TRABAJO = DIST / ".trabajo"

# La imagen base de construcción y la copia distribuible son diferentes:
# create_raw() copia entre ellas; ambas permanecen dentro de build/dist/.
DISK_IMG   = IMAGENES_TRABAJO / "portix-base.img"
BOOTBIN    = BUILD / "boot.bin"
STAGE2BIN  = BUILD / "stage2.bin"
KERNELBIN  = BUILD / "kernel.bin"
ISROBJ     = BUILD / "isr.o"
TRAMPOLINBIN = BUILD / "smp_trampoline.bin"
EFIBIN     = BUILD / "BOOTX64.EFI"

PERSISTENT_DISK = DIST / "portix-persistent.img"
PERSISTENT_MB   = 2304   # raíz ext2 de 2048 MiB + cabecera y margen (persistence.rs)

# ── Imágenes de distribución (2.1.0: cuatro, todas BIOS+UEFI) ────────────────
# portix.img arranca en BIOS (MBR + stage2) y en UEFI (la FAT de arranque es
# una partición de sistema EFI, tipo 0xEF, con \EFI\BOOT\BOOTX64.EFI); la
# ISO es híbrida con la raíz en RAM; VDI y VMDK son portix.img convertida.
# Hasta 2.0.0 había además portix-uefi.{img,iso,vdi,vmdk}, portix-dual.img y
# portix-ventoy-sim.img: copias o variantes que el disco único hace innecesarias.
ISO_IMG      = DIST / "portix.iso"          # ISO híbrida BIOS+UEFI, raíz en RAM
VDI_IMG      = DIST / "portix.vdi"
VMDK_IMG     = DIST / "portix.vmdk"
RAW_COPY     = DIST / "portix.img"          # disco BIOS+UEFI
KERNEL_ELF   = DIST / "kernel.elf"          # núcleo con símbolos (gdb / addr2line)

BUILD_LOG  = LOGS / "build.log"
SERIAL_LOG = LOGS / "serial.log"
DEBUG_LOG  = LOGS / "debug.log"

STAGE2_SECTORS     = 64
KERNEL_LBA_START   = 68
KERNEL_PHYS_ADDR   = 0x00200000
KERNEL_MARGIN      = 64
DISK_MIN_MB        = 8
# ISO_BOOT_LOAD_SIZE ahora es dinámico basado en portix.img en _make_boot_cd_img()

ESP_SIZE_MB        = 64
# [T-235] La FAT de UEFI de la ISO mide lo que ocupan sus ficheros más este margen (y lo que pida
# FAT32), sin el mínimo de ESP_SIZE_MB: antes reservaba ficheros + 16 MB, con 64 MB como poco.
ESP_ISO_MARGEN       = 1 << 20
ROOTFS_PADDING_FAT_PATH = "/PORTIX/PAD.BIN"   # [T-236] alinea ROOTFS.PXR a un sector de CD
ESP_ISO_MARGEN_MAX   = 2 << 20   # check_repo (test_t235_esp_iso.py) falla si se pasa
# [T-239] La FAT de la ISO es FAT16 (FAT32 pide 65 525 clusters, 32,5 MiB como poco). pyfatfs no
# formatea FAT16 por debajo de 8400 sectores; y con más de 65 524 clusters ya no sería FAT16.
FAT16_MIN_SECTORES   = 8448

assert KERNEL_LBA_START % 4 == 0

DATA_PART_MB      = 64
DATA_PART_IMG     = IMAGENES_TRABAJO / "portix-data-part.img"
BOOT_PART_MB      = 33                                   # [CICLO 51 / L3c] FAT32 de ARRANQUE (/boot): cargador + nucleo; minimo (crece con el nucleo)
BOOT_PART_IMG     = IMAGENES_TRABAJO / "portix-boot-part.img"
EXT2_PART_MB      = 2048                                 # [CICLO 51 / L3] RAIZ ext2 real (rootfs completo); 384 desde b187: gcc+tcc+musl-dev+25 .deb no cabian en 256 (ENOSPC en coreutils); 1024 desde b191: OpenJDK 21 (199 MB) + python3 + gcc no cabian en 384 (ENOSPC al descargar el .deb de 42 MB); 2048 desde b204: rustc 1.85 (639 MB instalados) no cabia en 1024 junto a gcc+python3+java
COLA_AB_SECTORES  = 2048                                 # [2.1.1] 1 MiB tras P3 para el registro A/B (ab_slot.rs)
EXT2_PART_IMG     = IMAGENES_TRABAJO / "portix-ext2-part.img"
# [ISO-RAIZ] Raiz ext2 empaquetada (PXRDISK1) que las ISO llevan para arrancar
# con el sistema completo (bash, nano...) sin disco: ver _empaquetar_raiz_ram.
ROOTFS_PXR        = IMAGENES_TRABAJO / "rootfs.pxr"
EXT2_STAGING      = BUILD / "rootfs-ext2"                # arbol exportado de la FAT para `mke2fs -d`
# [2.1.0] Área de arranque de portix.img (sectores 0 .. inicio de la ext2) dentro
# de la propia raíz para la orden `install` del núcleo; desde T-238 sin copias
# del núcleo (scripts/boot_zone.py y kernel/src/drivers/storage/installer.rs).
HELLO_ELF         = BUILD / "hello.elf"
# El userland reemplaza hello.elf después de compilar el kernel. El fallback
# embebido necesita una entrada independiente y estable entre builds.
HELLO_KERNEL_ELF  = BUILD / "hello-kernel-fallback.elf"

TARGET_JSON_NAME = "x86_64-portix"
TARGET_JSON_PATH = KERNEL_DIR / f"{TARGET_JSON_NAME}.json"
TARGET_JSON_CONTENT = """{
  "llvm-target": "x86_64-unknown-none",
  "data-layout": "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128",
  "arch": "x86_64",
  "target-endian": "little",
  "target-pointer-width": 64,
  "os": "none",
  "linker-flavor": "ld.lld",
  "linker": "rust-lld",
  "panic-strategy": "abort",
  "disable-redzone": true,
  "relocation-model": "static",
  "code-model": "kernel",
  "pre-link-args": {
    "ld.lld": ["-Tlinker.ld"]
  }
}"""
