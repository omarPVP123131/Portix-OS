"""Punto de entrada: ayuda, libportix, resumen final y main().

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import struct, sys, time
from pathlib import Path
from .config import (EXT2_PART_MB, ISO_IMG, KERNEL_ELF, PERSISTENT_DISK, PERSISTENT_MB, RAW_COPY, ROOT,
                     VDI_IMG, VMDK_IMG, dentro_de_dist)
from .common import arg, arg_val, find_ovmf, find_tool, human, log, run, step
from .preflight import check_tools, clean, reset_logs
from .kernel import assemble_boot, build_efi_loader, build_kernel_y_stage2
from .raw_image import create_raw, create_vdi, create_vmdk
from .iso import create_all_isos
from .qemu import run_qemu
from . import state


BUILD_HELP = """Uso: python3 scripts/build.py [opciones]

Construye el kernel, el userland y las imágenes de Portix OS. Sin --no-run,
la construcción termina arrancando QEMU.

Opciones:
  -h, --help             Muestra esta ayuda y sale sin construir.
  --clean                Elimina build/ y sale.
  --no-run               Construye sin arrancar QEMU.
  --no-iso               Omite las imágenes ISO.
  --no-vm                Omite las conversiones VDI/VMDK.
  --no-silicon           No añade dispositivos NVMe/AHCI/xHCI/HDA de QEMU.
  --mode=MODO            raw (defecto: portix.img en BIOS), uefi (portix.img
                         con OVMF), iso (portix.iso en BIOS) o iso-uefi.
  --vga=TIPO             Adaptador VGA de QEMU (defecto: std).
  --display=MODO         Display de QEMU; none/headless para salida serie.
  --persistence[=MB]     Crea o reutiliza build/dist/portix-persistent.img, un
                         disco de persistencia para la ISO (defecto 2304 MB),
                         y lo conecta a QEMU. Ver docs/BOOT.md.
  --sin-base             No inyecta bash/nano de Debian en la raiz ext2
                         (por defecto se inyectan; requiere red la 1.a vez).

Ejemplos:
  python3 scripts/build.py --no-run --no-vm --no-iso
  python3 scripts/build.py --mode=uefi --display=headless
  python3 scripts/build.py --mode=iso --persistence

Además de las imágenes deja build/dist/kernel.elf: el núcleo con símbolos,
para `gdb` o para traducir el RIP de un fallo (`addr2line -e kernel.elf RIP`).

Las opciones con valor usan la forma --opcion=valor.
"""

# ─────────────────────────────────────────────────────────────────────────────
# summary
# ─────────────────────────────────────────────────────────────────────────────

LIB_DIR = ROOT / "lib"
LIB_BUILD = LIB_DIR / "build"
LIB_A = LIB_BUILD / "libportix.a"
LIB_CC = find_tool("x86_64-elf-gcc")
LIB_OK = LIB_A.exists()

def build_libportix():
    step("VERIFICANDO USERLAND PROPIO EN RUST")
    log("  [INFO] Utilidades propias Rust; binarios de distro se instalan por separado")
    return

def summary():
    el = time.monotonic() - state.T0
    W  = 88

    ovmf  = find_ovmf()
    ovmf_s = Path(ovmf).name if ovmf else "NO encontrado — apt install ovmf"

    if state.ISO_METHOD in ("xorriso-dual","genisoimage-dual"):
        iso_desc = f"dual BIOS+UEFI ({state.ISO_METHOD}, BIT parchado)"
    elif state.ISO_METHOD == "xorriso":
        iso_desc = "BIOS-only (no EFI loader)"
    else:
        iso_desc = "disco raw (sin xorriso)"

    def row(text):
        t = text[:W]
        return f"║{t:<{W}}║"

    def sep():
        return "╠" + "═"*W + "╣"

    entries = [
        (RAW_COPY,      "IMG  ", "disco BIOS+UEFI: dd->USB | QEMU --mode=raw / --mode=uefi"),
        (ISO_IMG,       "ISO  ", "híbrida BIOS+UEFI, raíz en RAM, install y persistencia"),
        (VDI_IMG,       "VDI  ", "VirtualBox (IDE o SATA; BIOS o EFI)"),
        (VMDK_IMG,      "VMDK ", "VMware / VirtualBox (BIOS o EFI)"),
        (KERNEL_ELF,    "ELF  ", "núcleo con símbolos: gdb / addr2line"),
    ]

    print()
    print("╔" + "═"*W + "╗")
    print(row("  PORTIX OS v2.2.0-alpha.19 'Chronos' — RESUMEN DE ARTEFACTOS Y DISTRIBUCION"))
    print(sep())
    for p, lbl, uso in entries:
        exists = p.exists() if p else False
        st = "[OK]" if exists else "[--]"
        if exists:
            info = f"{p.name:<24} {human(p):<8}  {uso}"
        else:
            info = "(no generado)"
        print(row(f"  {st} {lbl} {info}"))
    print(sep())
    print(row("  Núcleo:     Rust Puro no_std (0 crates externas)"))
    print(row("  Userland propio: Rust; herramientas Linux externas se instalan por separado"))
    print(row(f"  Modo ISO:   {iso_desc}"))
    print(row(f"  Firmware:   {ovmf_s}"))
    print(row(f"  Tiempo:     {el:.1f} segundos en esta ejecución"))
    print(sep())
    print(row("  Ejecución QEMU BIOS:  python3 scripts/build.py --mode=raw"))
    print(row("  Ejecución QEMU UEFI:  python3 scripts/build.py --mode=uefi"))
    print(row("  Imágenes ISO/VM:      se muestran como OK solo cuando fueron generadas"))
    print(row("  Hardware físico:      validar antes en QEMU; soporte físico no certificado"))
    print(row("  Ayuda completa:       python3 scripts/build.py --help"))
    print("╚" + "═"*W + "╝")

# ─────────────────────────────────────────────────────────────────────────────
# main
# ─────────────────────────────────────────────────────────────────────────────

def main():
    if arg("--help") or arg("-h"):
        print(BUILD_HELP)
        return
    state.T0 = time.monotonic()
    print("\n╔══════════════════════════════════════════════════════════════════════╗")
    print("║          PORTIX OS v2.2.0-alpha.19 — CONSTRUCCION EXPERIMENTAL                ║")
    print("║         Kernel y utilidades Rust • Dual Boot BIOS/UEFI              ║")
    print("╚══════════════════════════════════════════════════════════════════════╝\n")

    if arg("--clean"): clean(); return
    reset_logs()
    check_tools()

    assemble_boot()
    run([sys.executable, str(ROOT / "scripts" / "mkhello.py")])
    ks = build_kernel_y_stage2()
    # El cargador UEFI va dentro de portix.img (partición 0xEF): antes del disco.
    build_efi_loader()
    create_raw(ks)

    build_libportix()

    if not arg("--no-iso"):
        create_all_isos()
    else:
        log("[SKIP] ISOs omitidas (--no-iso)")

    if not arg("--no-vm"):
        create_vdi()
        create_vmdk()
    else:
        log("[SKIP] VDI/VMDK omitidos (--no-vm)")

    # La directiva de ubicación no autoriza borrar directorios ajenos en /home.
    if arg_val("--persistence") is not None and (PERSISTENT_DISK.is_symlink() or not dentro_de_dist(PERSISTENT_DISK)):
        raise RuntimeError("El disco persistente debe ser un archivo dentro de build/dist")
    if arg_val("--persistence") is not None and not PERSISTENT_DISK.exists():
        step("CREANDO DISCO PERSISTENTE")
        raw = arg_val("--persistence")
        mb = int(raw) if raw is not None and raw.isdigit() else PERSISTENT_MB
        minimo = EXT2_PART_MB + 2
        if mb < minimo:
            log(f"[ERROR] --persistence={mb}: la raiz ocupa {EXT2_PART_MB} MB; hacen falta al menos {minimo}")
            sys.exit(1)
        PERSISTENT_DISK.parent.mkdir(parents=True, exist_ok=True)
        size = mb * 1024 * 1024
        # Archivo disperso, ceros lógicos. La cabecera PXPERS01 sin vincular
        # (bloques lógicos = 0) hace que el núcleo lo adopte en el primer
        # arranque de la ISO (kernel/src/drivers/storage/persistence.rs).
        cab = bytearray(512)
        cab[0:8] = b"PXPERS01"
        struct.pack_into("<II", cab, 8, 1, 4096)
        with PERSISTENT_DISK.open("xb") as f:
            f.truncate(size)
            f.write(bytes(cab))
        log(f"[OK]    {PERSISTENT_DISK.name} — {mb} MB (persistencia de la ISO, sin vincular)")

    summary()

    if not arg("--no-run"):
        run_qemu()
