"""[FIX-SINGLE-ISO] Una sola ISO dual BIOS+UEFI para todos los entornos.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import shutil, struct, sys
from pathlib import Path
from .config import (DISK_IMG, EFIBIN, IMAGENES_TRABAJO, ISO_IMG, KERNELBIN, KERNEL_LBA_START, ROOTFS_PXR,
                     iso_rootfs)
from .common import find_tool, human, log, run_safe, sectors_of, step, win_to_msys2
from .fat import _build_esp_fat32, _empaquetar_raiz_ram
from . import state


def _make_boot_cd_img(include_rootfs=True):
    """Boot image para El Torito no-emul: portix.img LBA 0 hasta fin de kernel.

    Incluye boot.bin (LBA 0), stage2.bin (LBA 1-64), gap (LBA 65-67),
    y kernel.bin (LBA 68+). Esto asegura que stage2 pueda leer el kernel
    desde CD via INT 13h/42h con LDA = BIT_BOOT_LBA + KERNEL_LBA/4,
    ya que los datos del kernel están en sectores CD consecutivos tras la
    boot image.

    [ISO-RAIZ] Tras el kernel, alineado a sector de CD (4 sectores de 512),
    va el blob PXRDISK1 con la raiz ext2: stage2 (`load_ramdisk_cd`) lo lee
    justo a continuacion del kernel y lo entrega al nucleo como modulo.

    [T-236] Solo en la ISO sin UEFI (`include_rootfs`): la dual lleva la raíz una
    vez, dentro de efi.img, y stage2 la lee de ahí (`_point_stage2_to_efi_rootfs`).
    """
    if not DISK_IMG.exists():
        log("[ERROR] portix.img no existe, no se puede crear boot_cd.img")
        sys.exit(1)
    ks = sectors_of(KERNELBIN)
    total_sectors = KERNEL_LBA_START + ks
    total_bytes = total_sectors * 512
    with open(DISK_IMG, "rb") as _f: raw = bytearray(_f.read(total_bytes))
    if include_rootfs and ROOTFS_PXR.exists():
        # El kernel se lee en sectores de CD de 2048 B: el blob empieza en el
        # siguiente sector de CD completo tras el kernel.
        alineado = (KERNEL_LBA_START + (ks + 3) // 4 * 4) * 512
        raw.extend(b"\0" * (alineado - len(raw)))
        raw.extend(ROOTFS_PXR.read_bytes())
        log(f"  Boot CD img: raiz ext2 PXRDISK1 en el byte {alineado} ({human(ROOTFS_PXR)})")
    log(f"  Boot CD img: {len(raw)}B (kernel en LBA {KERNEL_LBA_START}-{total_sectors-1})")
    return bytes(raw), total_sectors

# ─────────────────────────────────────────────────────────────────────────────
# [FIX-SINGLE-ISO]  Una sola ISO dual BIOS+UEFI para todos los entornos
# ─────────────────────────────────────────────────────────────────────────────

def _parchear_bit(iso, boot_len):
    """Escribe la El Torito Boot Information Table en el boot image de la ISO.

    stage2 lee en ella (0x7C0C, bi_file) el LBA del boot image para cargar el
    núcleo y la raíz en RAM que van detrás. `-boot-info-table` de xorriso la
    escribe, pero libisofs se niega con boot images de más de 32 MiB («Boot
    image to large to buffer») y la raíz con coreutils ya los supera: se escribe
    aquí, leyendo el LBA del catálogo de arranque. Formato (offset 8 del boot
    image): bi_pvd=16, bi_file, bi_length, bi_csum = suma u32 desde el byte 64.
    """
    with open(iso, "r+b") as f:
        f.seek(17 * 2048)
        brvd = f.read(2048)
        if brvd[0] != 0 or brvd[1:6] != b"CD001" or not brvd[7:30].startswith(b"EL TORITO"):
            raise RuntimeError("ISO sin descriptor El Torito")
        cat_lba = struct.unpack_from("<I", brvd, 0x47)[0]
        f.seek(cat_lba * 2048)
        cat = f.read(64)
        if cat[0] != 1 or cat[30:32] != b"\x55\xAA" or cat[32] != 0x88:
            raise RuntimeError("catalogo El Torito invalido")
        boot_lba = struct.unpack_from("<I", cat, 32 + 8)[0]
        f.seek(boot_lba * 2048)
        img = bytearray(f.read(boot_len))
        if len(img) < 64:
            raise RuntimeError("boot image truncado en la ISO")
        cola = img[64:] + b"\0" * (-len(img[64:]) % 4)
        csum = sum(struct.unpack_from(f"<{len(cola) // 4}I", cola)) & 0xFFFFFFFF
        f.seek(boot_lba * 2048 + 8)
        f.write(struct.pack("<IIII", 16, boot_lba, boot_len, csum))
    log(f"  Boot Information Table: boot image en LBA {boot_lba} ({boot_len} B), csum={csum:#010x}")


def _point_stage2_to_efi_rootfs(iso, boot_len):
    """[T-236] stage2 lee la raíz de dentro de efi.img y la ISO la lleva una sola vez.

    Va antes de `_parchear_bit`: la Boot Information Table suma los bytes que se
    parchean aquí."""
    with open(ROOTFS_PXR, "rb") as f:
        header = f.read(iso_rootfs.ROOTFS_HEADER_SIZE)
    placement = iso_rootfs.point_stage2_to_efi_rootfs(iso, boot_len, header)
    log(f"  [T-236] stage2 lee ROOTFS.PXR de efi.img: LBA {placement.rootfs_lba} "
        f"({placement.relative_sectors} sectores de CD tras la imagen de arranque)")


def _check_single_rootfs_copy(iso):
    """[T-236] La ISO dual lleva la raíz (PXRDISK1) una vez; dos copias paran el build."""
    with open(iso, "rb") as f:
        copies = iso_rootfs.rootfs_copies(f)
    if len(copies) != 1:
        raise RuntimeError(f"[T-236] la ISO lleva {len(copies)} copias de la raíz (LBA {copies}); tiene que ser una")
    log(f"  [T-236] una sola copia de la raíz en la ISO (LBA {copies[0]})")


def _xorriso_path():
    return find_tool("xorriso")

def _genisoimage_path():
    return find_tool("genisoimage","mkisofs")

def _try_xorriso_dual():
    t = _xorriso_path()
    if not t: return False
    if not EFIBIN.exists():
        log("  [ISO-DUAL] BOOTX64.EFI no existe, solo entrada BIOS")
        return _try_xorriso_bios_only()

    log("  [ISO-DUAL] xorriso ISO dual BIOS+UEFI...")
    tree = IMAGENES_TRABAJO / "_isotree_dual"
    if tree.exists(): shutil.rmtree(tree)
    (tree / "boot").mkdir(parents=True, exist_ok=True)

    bc = tree / "boot" / "boot_cd.img"
    rootfs = _raiz_iso()
    ib, boot_sectors = _make_boot_cd_img(include_rootfs=rootfs is None)
    bc.write_bytes(ib)

    esp_tmp = IMAGENES_TRABAJO / "portix-iso-dual-esp.img"
    _build_esp_fat32(esp_tmp, raiz_ram=rootfs)
    efi_in_tree = tree / "efi.img"
    shutil.copy2(esp_tmp, efi_in_tree)

    ok = run_safe([t, "-as", "mkisofs",
        "-o",    win_to_msys2(ISO_IMG),
        "-V",    "PORTIX",
        "-J",    "-r",
        "-c",    "boot/boot.cat",
        "-b",    "boot/boot_cd.img",
        "-no-emul-boot",
        "-boot-load-size", "4",
        "-eltorito-alt-boot",
        "-e",    "efi.img",
        "-no-emul-boot",
        win_to_msys2(tree)])

    shutil.rmtree(tree, ignore_errors=True)
    esp_tmp.unlink(missing_ok=True)

    if not (ok and ISO_IMG.exists() and ISO_IMG.stat().st_size > 0):
        log("  [WARN] xorriso dual ISO falló"); return False
    if rootfs is not None:
        _point_stage2_to_efi_rootfs(ISO_IMG, len(ib))
    _parchear_bit(ISO_IMG, len(ib))
    if rootfs is not None:
        _check_single_rootfs_copy(ISO_IMG)

    state.ISO_METHOD = "xorriso-dual"
    log(f"[OK]    portix.iso — {human(ISO_IMG)} (dual BIOS+UEFI, boot={boot_sectors}s)")
    return True

def _try_xorriso_bios_only():
    t = _xorriso_path()
    if not t: return False
    log("  [ISO-BIOS] xorriso BIOS-only...")
    tree = IMAGENES_TRABAJO / "_isotree_bios"
    if tree.exists(): shutil.rmtree(tree)
    (tree / "boot").mkdir(parents=True, exist_ok=True)
    bc = tree / "boot" / "boot_cd.img"
    ib, boot_sectors = _make_boot_cd_img()
    bc.write_bytes(ib)
    ok = run_safe([t, "-as", "mkisofs",
        "-o",  win_to_msys2(ISO_IMG),
        "-V",  "PORTIX", "-J", "-r",
        "-c",  "boot/boot.cat",
        "-b",  "boot/boot_cd.img",
        "-no-emul-boot",
        "-boot-load-size", "4",
        win_to_msys2(tree)])
    shutil.rmtree(tree, ignore_errors=True)
    if not (ok and ISO_IMG.exists() and ISO_IMG.stat().st_size > 0):
        log("  [WARN] xorriso BIOS-only falló"); return False
    _parchear_bit(ISO_IMG, len(ib))
    state.ISO_METHOD = "xorriso"
    log(f"[OK]    portix.iso — {human(ISO_IMG)} (BIOS only, boot={boot_sectors}s)")
    return True

def _try_genisoimage_dual():
    t = _genisoimage_path()
    if not t: return False
    if not EFIBIN.exists(): return False
    tn = Path(t).name
    log(f"  [ISO-DUAL] {tn} ISO dual...")
    tree = IMAGENES_TRABAJO / "_isotree_dual"
    if tree.exists(): shutil.rmtree(tree)
    (tree / "boot").mkdir(parents=True, exist_ok=True)
    bc = tree / "boot" / "boot_cd.img"
    rootfs = _raiz_iso()
    ib, boot_sectors = _make_boot_cd_img(include_rootfs=rootfs is None)
    bc.write_bytes(ib)
    esp_tmp = IMAGENES_TRABAJO / "portix-iso-dual-esp.img"
    _build_esp_fat32(esp_tmp, raiz_ram=rootfs)
    efi_in_tree = tree / "efi.img"
    shutil.copy2(esp_tmp, efi_in_tree)
    ok = run_safe([t,
        "-o",  str(ISO_IMG),
        "-V",  "PORTIX", "-J", "-r",
        "-c",  "boot/boot.cat",
        "-b",  "boot/boot_cd.img",
        "-no-emul-boot",
        "-boot-load-size", "4",
        "-eltorito-alt-boot",
        "-e",  "efi.img",
        "-no-emul-boot",
        str(tree)])
    shutil.rmtree(tree, ignore_errors=True)
    esp_tmp.unlink(missing_ok=True)
    if not (ok and ISO_IMG.exists() and ISO_IMG.stat().st_size > 0):
        log(f"  [WARN] {tn} dual ISO falló"); return False
    if rootfs is not None:
        _point_stage2_to_efi_rootfs(ISO_IMG, len(ib))
    _parchear_bit(ISO_IMG, len(ib))
    if rootfs is not None:
        _check_single_rootfs_copy(ISO_IMG)
    state.ISO_METHOD = "genisoimage-dual"
    log(f"[OK]    portix.iso — {human(ISO_IMG)} ({tn}, dual BIOS+UEFI, boot={boot_sectors}s)")
    return True

def _iso_fallback(out, label):
    # [2.1.0] Antes se copiaba portix.img con el nombre portix.iso: un disco
    # crudo que no arranca como CD y que la CI publicaba como si fuera la ISO.
    log(f"[ERROR] no se pudo crear {out.name} (xorriso/genisoimage fallaron; ver el log)")
    sys.exit(1)

def _raiz_iso():
    return ROOTFS_PXR if ROOTFS_PXR.exists() else None

def create_all_isos():
    step("CREANDO ISO DUAL BIOS+UEFI")
    # [ISO-RAIZ] La ISO arranca con la misma raiz ext2 que portix.img.
    _empaquetar_raiz_ram()
    made_dual = (
        _try_xorriso_dual() or
        _try_genisoimage_dual()
    )
    if not made_dual:
        if not _try_xorriso_bios_only():
            state.ISO_MODE = "disk"
            _iso_fallback(ISO_IMG, "PORTIX")
        else:
            state.ISO_MODE = "cdrom"
    else:
        state.ISO_MODE = "cdrom"

    ROOTFS_PXR.unlink(missing_ok=True)
