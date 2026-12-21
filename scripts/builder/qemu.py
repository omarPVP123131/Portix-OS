"""Arranque de la imagen construida en QEMU.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import subprocess
from pathlib import Path
from .config import DEBUG_LOG, DISKS_SILICON, DISK_IMG, ISO_IMG, PERSISTENT_DISK, ROOT, create_disk_pattern
from .common import arg, arg_val, find_ovmf, log, step
from . import state


# ─────────────────────────────────────────────────────────────────────────────
# run_qemu
# ─────────────────────────────────────────────────────────────────────────────

def run_qemu():
    mode = arg_val("--mode") or "raw"
    step(f"EJECUTANDO QEMU (modo: {mode})")
    vga_type = arg_val("--vga") or "std"
    display_mode = arg_val("--display")
    if display_mode is None:
        display_mode = "sdl"  # interactive by default

    net_args = ["-netdev", "user,id=u1", "-device", "e1000,netdev=u1"]

    # ── SILICIO REAL: discos con patrón conocido y controladoras reales ─────
    # Sin estos dispositivos el kernel imprime [SILICIO-AUSENTE] y el ensayo de
    # hardware no tiene nada que medir; con ellos lee su identidad por MMIO/DMA
    # y hace ensayos de ida y vuelta sobre bloques de verdad.
    silicon_args = []
    if not arg("--no-silicon") and arg_val("--no-silicon") is None:
        for qid, path, mib, signature in DISKS_SILICON:
            if create_disk_pattern(path, mib, signature):
                log(f"  Disco de silicio creado: {path} ({mib} MiB)")
            silicon_args += ["-drive", f"file={path},format=raw,if=none,id=drive-{qid}"]
        silicon_args += [
            "-device", "nvme,serial=PORTIXNVME01,drive=drive-nvme0",
            "-device", "ich9-ahci,id=ahci",
            "-device", "ide-hd,bus=ahci.0,drive=drive-sata0",
            "-device", "qemu-xhci,id=xhci",
            "-device", "usb-storage,bus=xhci.0,drive=drive-usb0",
            "-audiodev", "none,id=snd0",
            "-device", "intel-hda,id=hda",
            "-device", "hda-duplex,bus=hda.0,audiodev=snd0",
        ]
        log("  Silicio: NVMe + AHCI/SATA + xHCI/USB + HDA (QEMU)")
    else:
        log("  Silicio: desactivado (--no-silicon): el kernel debe reportar [SILICIO-AUSENTE]")

    if display_mode == "none" or display_mode == "headless":
        base = ["-cpu","max","-m","256M","-vga",vga_type,"-serial","stdio",
                "-no-reboot","-d","int,guest_errors","-D",str(DEBUG_LOG)] + net_args + silicon_args
        serial_log = "stdio"
    else:
        base = ["-cpu","max","-m","256M","-vga",vga_type,
                "-display", display_mode,
                "-serial","file:serial.log",
                "-no-reboot","-d","int,guest_errors","-D",str(DEBUG_LOG)] + net_args + silicon_args
        serial_log = str(Path.cwd() / "serial.log")
        log(f"  Display: {display_mode}")
        log(f"  Serial:  {serial_log}")

    persist_drive = []
    if arg_val("--persistence") is not None and PERSISTENT_DISK.exists():
        persist_drive = ["-drive", f"format=raw,file={PERSISTENT_DISK},if=ide,index=1,media=disk"]
        log(f"  Disco persistente: {PERSISTENT_DISK} ({PERSISTENT_DISK.stat().st_size // 1048576} MB)")

    def raw():
        subprocess.run(["qemu-system-x86_64",
            "-drive", f"format=raw,file={DISK_IMG},if=ide,index=0,media=disk"
        ] + persist_drive + base)

    def iso():
        tgt = ISO_IMG if ISO_IMG.exists() else DISK_IMG
        if state.ISO_MODE == "cdrom":
            subprocess.run(["qemu-system-x86_64",
                "-drive", f"format=raw,file={tgt},media=cdrom", "-boot","order=d"
            ] + persist_drive + base)
        else:
            subprocess.run(["qemu-system-x86_64",
                "-drive", f"format=raw,file={tgt},if=ide,index=0,media=disk"
            ] + persist_drive + base)

    def iso_uefi():
        ovmf = find_ovmf()
        if not ovmf:
            log("[ERROR] OVMF no encontrado."); return
        tgt = ISO_IMG if ISO_IMG.exists() else DISK_IMG
        log(f"  OVMF:  {ovmf}")
        log(f"  ISO:   {tgt}")
        subprocess.run(["qemu-system-x86_64"] + base + [
            "-drive", f"if=pflash,format=raw,readonly=on,file={ovmf}",
            "-drive", f"format=raw,file={tgt},media=cdrom",
            "-boot",  "order=d",
        ] + persist_drive)

    def uefi():
        ovmf = find_ovmf()
        if not ovmf:
            log("[ERROR] OVMF no encontrado.")
            log(f"        Copiar a: {ROOT / 'OVMF.fd'}")
            log("        Linux: apt install ovmf"); return
        tgt = DISK_IMG   # el mismo disco que en BIOS: arranca por la partición 0xEF
        log(f"  OVMF:  {ovmf}")
        log(f"  Disco: {tgt}")
        subprocess.run(["qemu-system-x86_64"] + base + [
            "-drive", f"if=pflash,format=raw,readonly=on,file={ovmf}",
            "-drive", f"format=raw,file={tgt},if=ide,index=0,media=disk",
        ] + persist_drive)

    dispatch = {
        "raw":        raw,
        "iso":        iso,
        "iso-uefi":   iso_uefi,
        "uefi":       uefi,
    }
    if mode not in dispatch:
        log(f"[ERROR] --mode={mode} no existe (raw, uefi, iso, iso-uefi). Los modos dual,")
        log("        ventoy-sim y both desaparecieron en 2.1.0: portix.img ya es BIOS+UEFI.")
        return
    dispatch[mode]()
