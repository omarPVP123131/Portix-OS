"""El disco portix.img (MBR, zona de arranque y particiones) y sus conversiones VDI/VMDK.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import math, shutil, struct, sys
from .config import (BOOTBIN, BOOT_PART_IMG, QUEUE_AB_SECTORS, DATA_PART_MB, DISK_IMG, DISK_MIN_MB,
                     EXT2_PART_IMG, EXT2_PART_MB, EXT2_STAGING, KERNELBIN, KERNEL_LBA_START, KERNEL_MARGIN,
                     RAW_COPY, STAGE2BIN, VDI_IMG, VMDK_IMG, boot_zone)
from .common import find_tool, human, log, run_safe, step
from .partitions import _build_boot_part, _build_data_part
from .ext2 import _build_ext2_part


def _inject_pt(img_path, data_lba_start, data_sectors, ext2_lba_start=0, ext2_sectors=0):
    # [T-003] solo se toca el MBR: leer la imagen entera (cientos de MB) agotaba la RAM del anfitrion.
    tam_img = img_path.stat().st_size
    with open(img_path, "rb") as _f: data = bytearray(_f.read(512))
    # Partition 1: boot area (LBA 1 to just before data partition, type 0x83 Linux)
    part1 = bytearray(16)
    part1[0] = 0x00           # not bootable
    part1[4] = 0x83           # Linux native (skipped by FAT32 mount)
    struct.pack_into('<I', part1, 8, 1)
    struct.pack_into('<I', part1, 12, data_lba_start - 1)
    data[0x1BE:0x1BE+16] = part1

    # Partition 2: FAT32 de arranque = partición de sistema EFI (0xEF): el
    # firmware UEFI la reconoce y arranca \EFI\BOOT\BOOTX64.EFI; el núcleo la
    # monta en /boot (fat32::find_fat32_partition acepta 0xEF).
    ts = tam_img // 512
    part2 = bytearray(16)
    part2[0] = 0x00
    part2[4] = 0xEF           # EFI System Partition
    ss = data_lba_start
    el = min(ts - 1, data_lba_start + data_sectors - 1)
    if ss <= el:
        struct.pack_into('<I', part2, 8, ss)
        struct.pack_into('<I', part2, 12, el - ss + 1)
    data[0x1CE:0x1CE+16] = part2

    # Partition 3: ext2 (/usr/local), tipo 0x83
    if ext2_sectors > 0 and ext2_lba_start + ext2_sectors <= ts:
        part3 = bytearray(16)
        part3[4] = 0x83
        struct.pack_into('<I', part3, 8, ext2_lba_start)
        struct.pack_into('<I', part3, 12, ext2_sectors)
        data[0x1DE:0x1DE+16] = part3

    with open(img_path, "r+b") as _f: _f.write(bytes(data))
    log(f"  Tabla de particiones: P1@1-{data_lba_start-1} (boot) P2@{data_lba_start}+{data_sectors}s (FAT32) "
        f"P3@{ext2_lba_start}+{ext2_sectors}s (ext2)  [P2 tipo 0xEF: arranque UEFI]")

def _write_boot_zone_for_install(zone, boot_fat_offset):
    """[T-238] La zona de arranque de `install`, en la raíz y sin copias del núcleo.

    `arranque.img` lleva ceros donde va el núcleo (en la ext2 son huecos), el núcleo
    va una vez en /usr/lib/portix/kernel.bin y `arranque.piezas` dice dónde lo
    escribe `install`. `boot_zone.split_boot_zone` comprueba que zona + piezas es,
    byte a byte, el principio de portix.img."""
    kernel = KERNELBIN.read_bytes()
    template, pieces = boot_zone.split_boot_zone(zone, kernel, KERNEL_LBA_START, boot_fat_offset)
    for path, data in ((boot_zone.BOOT_ZONE_IN_ROOT, template),
                       (boot_zone.KERNEL_IN_ROOT, kernel),
                       (boot_zone.BOOT_PIECES_IN_ROOT, boot_zone.render_manifest(pieces).encode())):
        target = EXT2_STAGING / path.lstrip("/")
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    stored = sum(1 for i in range(0, len(template), 4096) if any(template[i:i + 4096])) * 4096
    log(f"  [T-238] Zona de arranque para `install`: {boot_zone.BOOT_ZONE_IN_ROOT} ({len(zone) // 1048576} MB, "
        f"{stored} B con datos) + el núcleo una vez ({len(kernel)} B) en {len(pieces)} posiciones "
        f"({', '.join(str(p.offset) for p in pieces)})")


def create_raw(ks):
    step("CREANDO IMAGEN RAW + FAT32")
    total = KERNEL_LBA_START + ks + KERNEL_MARGIN
    # Align kernel end to 1 MB boundary
    kernel_end_lba = (total + 2047) // 2048 * 2048  # round up to 1 MB
    data_image_size = DATA_PART_MB * 1048576
    total_mb = max(math.ceil((kernel_end_lba * 512 + data_image_size) / 1048576), DISK_MIN_MB + DATA_PART_MB)

    log(f"  Layout: Boot@0 Stage2@1-{KERNEL_LBA_START-1} "
        f"Kernel@{KERNEL_LBA_START}-{KERNEL_LBA_START+ks-1} "
        f"gap@{kernel_end_lba}+ (FAT32 {DATA_PART_MB} MB)")

    with open(DISK_IMG, "wb") as f:
        f.truncate(total_mb * 1048576)

    def wa(src, lba):
        d = src.read_bytes()
        with open(DISK_IMG, "r+b") as f:
            f.seek(lba * 512)
            f.write(d)
        log(f"  {src.name} -> LBA {lba}")

    wa(BOOTBIN, 0)
    wa(STAGE2BIN, 1)
    wa(KERNELBIN, KERNEL_LBA_START)

    # [L3] El arbol completo se construye en una FAT TEMPORAL (portix-data-part.img)
    # solo para exportarlo a build/rootfs-ext2; en el disco, P2 es una FAT32 de
    # ARRANQUE pequena (/boot) y P3 la raiz ext2.
    _build_data_part(ks)
    part_sectors = _build_boot_part()
    part_data = BOOT_PART_IMG.read_bytes()
    with open(DISK_IMG, "r+b") as f:
        f.seek(kernel_end_lba * 512)
        f.write(part_data)

    # [CICLO 51] particion ext2 a continuacion de la FAT32, alineada a 1 MB.
    # [2.1.0] La tabla de particiones se escribe ANTES de crear la ext2: el área
    # de arranque completa (MBR con la tabla, stage2, núcleo, FAT/EFI) viaja
    # dentro de la raíz para que `install` la copie tal cual.
    ext2_lba = (kernel_end_lba + part_sectors + 2047) // 2048 * 2048
    ext2_sectors = EXT2_PART_MB * 2048
    # [2.1.1] 1 MiB libre detras de P3: el registro A/B (ab_slot.rs) vive en
    # los ultimos sectores del disco y antes caia DENTRO de la raiz ext2. El
    # nucleo no escribe el registro si alguna particion llega a esa zona.
    with open(DISK_IMG, "r+b") as f:
        f.truncate((ext2_lba + ext2_sectors + QUEUE_AB_SECTORS) * 512)
    _inject_pt(DISK_IMG, kernel_end_lba, part_sectors, ext2_lba, ext2_sectors)
    with open(DISK_IMG, "rb") as f:
        _write_boot_zone_for_install(f.read(ext2_lba * 512), kernel_end_lba * 512)
    if _build_ext2_part() != ext2_sectors:
        log("[ERROR] sin particion ext2 (mke2fs): portix.img no tendria raiz"); sys.exit(1)
    with open(DISK_IMG, "r+b") as f, open(EXT2_PART_IMG, "rb") as g:
        f.seek(ext2_lba * 512)
        shutil.copyfileobj(g, f, 8 * 1048576)
    shutil.copy2(DISK_IMG, RAW_COPY)
    total_mb = len(part_data) // 1048576
    log(f"[OK]    portix.img — {human(DISK_IMG)} (BIOS+UEFI: MBR, stage2, nucleo, FAT/EFI {total_mb} MB, raiz ext2)")

def create_vdi():
    step("CREANDO VDI")
    qi = find_tool("qemu-img")
    if not qi: log("[WARN] qemu-img no disponible"); return
    if VDI_IMG.exists(): VDI_IMG.unlink()
    if run_safe([qi,"convert","-U","-f","raw","-O","vdi",str(DISK_IMG),str(VDI_IMG)]) and VDI_IMG.exists():
        log(f"[OK]    portix.vdi — {human(VDI_IMG)} (VirtualBox, BIOS o EFI)")

def create_vmdk():
    step("CREANDO VMDK")
    qi = find_tool("qemu-img")
    if not qi: log("[WARN] qemu-img no disponible"); return
    if VMDK_IMG.exists(): VMDK_IMG.unlink()
    if run_safe([qi,"convert","-U","-f","raw","-O","vmdk",str(DISK_IMG),str(VMDK_IMG)]) and VMDK_IMG.exists():
        log(f"[OK]    portix.vmdk — {human(VMDK_IMG)} (VMware/VirtualBox, BIOS o EFI)")
