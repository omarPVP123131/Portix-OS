#!/usr/bin/env python3
"""Arranque REAL de las imágenes publicadas en QEMU, como lo haría un usuario.

Para cada medio y firmware (portix.img y portix.iso, BIOS y UEFI) arranca QEMU
sin pantalla, con 1 GiB de RAM y el puerto serie a un fichero, y exige en el
log del núcleo:

  * la raíz ext2 montada  — «[EXT2] montado en / (raiz)»
  * PID 1 desde esa raíz   — «init process PID=1 registered»

Falla si el núcleo entra en pánico, declara [DEGRADED MODE], QEMU termina
antes de tiempo (triple fallo con -no-reboot) o no se llega a PID 1 dentro del
plazo. Las imágenes se abren con -snapshot: no se modifican.

[T-276] Los casos `vbox-bios` y `vbox-uefi` arrancan portix.img como la VM de
VirtualBox del informe (3.5 GiB, 6 CPU, PCnet): las tablas ACPI quedan por
encima del mapa directo y en BIOS el log tiene que decir que se leyeron así.

[T-238] Antes de los casos `inst-bios` e `inst-uefi`, la ISO se arranca con un
disco vacío y se ejecuta `install N confirm` por el puerto serie
(scripts/install_check.py); la zona de arranque del disco tiene que ser la de
portix.img, y después ese disco arranca en BIOS y en UEFI como los demás casos.

[T-294] El caso `inst-persist` (scripts/install_persist_check.py) va más
lejos: instala con `pkg` y ficheros de /home ya presentes en el origen,
reinicia en el disco instalado y comprueba que siguen ahí, y reinstala sin
petición expresa de borrado comprobando que el /home no se destruye.

    python3 scripts/ci_boot.py                  # todos los casos
    python3 scripts/ci_boot.py --case iso-uefi  # uno solo
    python3 scripts/ci_boot.py --timeout 600      # sin KVM (TCG) va más lento

Lo usa la CI (.github/workflows/build.yml) tras construir; en local sirve igual
después de `python3 scripts/build.py --no-run`. Los logs quedan en
build/logs/arranque-<caso>.log.
"""
from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import iso_rootfs  # noqa: E402  [T-236]
import install_check  # noqa: E402  [T-238]
import install_persist_check  # noqa: E402  [T-294]

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "build" / "dist"
LOGS = ROOT / "build" / "logs"
INSTALLED_DISK = ROOT / "build" / "instalado.img"     # [T-238] disco donde `install` escribe
PERSIST_DISK = ROOT / "build" / "instalado-persist.img"  # [T-294] disco de la instalación permanente

SUCCESS = ("[EXT2] montado en / (raiz)", "init process PID=1 registered")
# [T-276] Casos vbox-*: portix.img con la memoria de la VM de VirtualBox del informe
# (3.5 GiB y 6 CPU, PCnet). El firmware deja las tablas ACPI al final de la RAM baja
# (0xDFxx_xxxx), fuera del mapa directo de 1 GiB: con 1 GiB de RAM ese camino no se
# ejercita. El arranque tiene que pasar por él y decirlo.
VBOX_RAM = "3583M"
VBOX_CPUS = 6
ACPI_OUTSIDE_MAP = "[SMP] tablas ACPI leidas fuera del mapa directo: "
# [T-278] En UEFI el núcleo usa el framebuffer de GOP tal cual: el cargador lo encuentra
# («EFI:fb Y») y, en img-uefi, con la VGA anunciando 1920x1080 el escritorio sale a ese
# tamaño (antes GOP no se encontraba y el núcleo forzaba Bochs VBE a 1024x768).
GOP_FOUND = "EFI:fb Y"
GOP_1080 = "[VBE] framebuffer activo 1920x1080x32"
FAILURE = ("=== KERNEL PANIC ===", "[DEGRADED MODE]", "EXCEPCION NO RECUPERABLE")

OVMF = (
    "/usr/share/OVMF/OVMF_CODE_4M.fd",
    "/usr/share/OVMF/OVMF_CODE.fd",
    "/usr/share/ovmf/OVMF.fd",
    "/usr/share/edk2/ovmf/OVMF_CODE.fd",
    "/usr/share/qemu/OVMF.fd",
)


def ovmf() -> str | None:
    for c in OVMF:
        if Path(c).is_file():
            return c
    return None


def accelerator() -> list[str]:
    if os.access("/dev/kvm", os.R_OK | os.W_OK):
        return ["-accel", "kvm", "-cpu", "host"]
    return ["-accel", "tcg", "-cpu", "max"]


def qemu_base(memory: str, cpu: str | None = None, smp: int = 2) -> list[str]:
    acel = accelerator()
    if cpu:
        acel = acel[:-1] + [cpu]
    return ["qemu-system-x86_64", *acel, "-m", memory, "-smp", str(smp),
            "-display", "none", "-vga", "std", "-no-reboot", "-monitor", "none"]


def command(case: str, log: Path, memory: str, cpu: str | None = None) -> list[str]:
    img, iso = DIST / "portix.img", DIST / "portix.iso"
    middle, firmware = case.split("-")
    if middle == "vbox":
        memory, smp = VBOX_RAM, VBOX_CPUS
    else:
        smp = 2
    base = [*qemu_base(memory, cpu, smp), "-snapshot", "-serial", f"file:{log}"]
    if middle == "vbox":
        base += ["-drive", f"format=raw,file={img},if=ide,index=0,media=disk", "-nic", "user,model=pcnet"]
    elif middle == "img":
        base += ["-drive", f"format=raw,file={img},if=ide,index=0,media=disk"]
    elif middle == "inst":
        base += ["-drive", f"format=raw,file={INSTALLED_DISK},if=ide,index=0,media=disk"]
    else:
        base += ["-drive", f"format=raw,file={iso},media=cdrom", "-boot", "order=d"]
    if firmware == "uefi":
        fw = ovmf()
        if not fw:
            raise SystemExit("[BOOT] OVMF no encontrado (apt install ovmf)")
        base += ["-drive", f"if=pflash,format=raw,readonly=on,file={fw}"]
        if middle == "img":
            base += ["-global", "VGA.xres=1920", "-global", "VGA.yres=1080"]
    return base


def try_it(case: str, deadline: float, memory: str, cpu: str | None = None, suffix: str = "") -> tuple[bool, str, float]:
    LOGS.mkdir(parents=True, exist_ok=True)
    log = LOGS / f"arranque-{case}{suffix}.log"
    log.unlink(missing_ok=True)
    cmd = command(case, log, memory, cpu)
    print(f"[BOOT] {case}: {' '.join(cmd)}", flush=True)
    t0 = time.monotonic()
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    reason = "plazo agotado sin llegar a PID 1"
    ok = False
    try:
        while time.monotonic() - t0 < deadline:
            text = log.read_text(errors="replace") if log.exists() else ""
            bad = next((m for m in FAILURE if m in text), None)
            if bad:
                reason = f"el núcleo registró «{bad}»"
                break
            if all(m in text for m in SUCCESS):
                if case.startswith("vbox") and firmware_bios(case) and ACPI_OUTSIDE_MAP not in text:
                    reason = "PID 1 sin pasar por las tablas ACPI fuera del mapa directo (T-276)"
                    break
                gop = gop_problem(case, text)
                if gop:
                    reason = gop
                    break
                ok, reason = True, "raíz ext2 montada y PID 1 registrado"
                break
            if proc.poll() is not None:
                output = proc.stdout.read().decode(errors="replace").strip() if proc.stdout else ""
                reason = f"QEMU terminó (código {proc.returncode}) antes de PID 1" + (f": {output[-300:]}" if output else "")
                break
            time.sleep(1)
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(10)
            except subprocess.TimeoutExpired:
                proc.kill()
    return ok, reason, time.monotonic() - t0


def gop_problem(case: str, text: str) -> str | None:
    """[T-278] Qué falta del framebuffer de GOP en un caso UEFI (None si nada)."""
    if firmware_bios(case):
        return None
    if GOP_FOUND not in text:
        return "el cargador UEFI no encontró GOP (T-278)"
    if case == "img-uefi" and GOP_1080 not in text:
        return "con GOP a 1920x1080 el núcleo no usa ese modo (T-278)"
    return None


def firmware_bios(case: str) -> bool:
    """[T-276] En UEFI el cargador mapea toda la memoria: el aviso de ACPI solo sale en BIOS."""
    return case.endswith("-bios")


def check_single_rootfs_copy(iso: Path) -> bool:
    """[T-236] La ISO lleva la raíz (PXRDISK1) una sola vez, dentro de efi.img; con dos falla."""
    with open(iso, "rb") as f:
        copies = iso_rootfs.rootfs_copies(f)
    if len(copies) == 1:
        print(f"[BOOT] {iso.name}: una sola copia de la raíz (LBA {copies[0]})", flush=True)
        return True
    print(f"::error title=raíz de la ISO::{iso.name} lleva {len(copies)} copias de la raíz "
          f"(LBA {copies}); tiene que ser una (T-236)")
    return False


def install_from_iso(deadline: float, memory: str) -> install_check.InstallResult:
    """[T-238] `install` desde la ISO (BIOS) a un disco vacío; lo arrancan los casos inst-*."""
    LOGS.mkdir(parents=True, exist_ok=True)
    result = install_check.install_from_iso(qemu_base(memory), DIST / "portix.iso", DIST / "portix.img",
                                            INSTALLED_DISK, LOGS / "arranque-instalar.log", deadline, FAILURE)
    print(f"[BOOT] {'OK  ' if result.ok else 'FALLO'} instalar desde la ISO en {result.seconds:.0f} s: "
          f"{result.reason}", flush=True)
    if not result.ok:
        print(f"::error title=install desde la ISO::{result.reason}")
    return result


def main() -> int:
    cases = ["img-bios", "img-uefi", "iso-bios", "iso-uefi", "inst-bios", "inst-uefi", "inst-persist", "vbox-bios", "vbox-uefi"]
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--case", action="append", choices=cases, help="caso a probar (repetible; defecto: todos)")
    ap.add_argument("--timeout", type=float, default=None, help="segundos por caso (defecto: 240 con KVM, 600 sin)")
    ap.add_argument("--memory", default="1G", help="RAM de la VM (defecto 1G)")
    a = ap.parse_args()
    if not shutil.which("qemu-system-x86_64"):
        print("[BOOT] falta qemu-system-x86_64", file=sys.stderr)
        return 2
    if any(c.startswith("iso") for c in a.case or cases) and not check_single_rootfs_copy(DIST / "portix.iso"):
        return 1
    deadline = a.timeout or (240.0 if "kvm" in accelerator() else 600.0)
    print(f"[BOOT] acelerador: {accelerator()[1]}, plazo {deadline:.0f} s, RAM {a.memory}", flush=True)
    results = []
    installation = None
    for case in a.case or cases:
        if case == "inst-persist":
            # [T-294] Instalación permanente completa, con su propio disco
            # (el de T-238 no se toca). El presupuesto es el doble del plazo
            # por caso: son cuatro sesiones de QEMU.
            pr = install_persist_check.check_persist(
                qemu_base(a.memory), DIST / "portix.iso", DIST / "portix.img",
                PERSIST_DISK, LOGS, deadline * 2, FAILURE)
            results.append((case, pr.ok, pr.reason, pr.seconds))
            print(f"[BOOT] {'OK  ' if pr.ok else 'FALLO'} {case} en {pr.seconds:.0f} s: {pr.reason}", flush=True)
            if not pr.ok:
                print(f"::error title=instalación permanente::{pr.reason}")
            continue
        if case.startswith("inst"):
            installation = installation or install_from_iso(deadline, a.memory)
            if not installation.ok:
                results.append((case, False, f"sin disco instalado: {installation.reason}", 0.0))
                continue
        ok, reason, t = try_it(case, deadline, a.memory)
        results.append((case, ok, reason, t))
        print(f"[BOOT] {'OK  ' if ok else 'FALLO'} {case} en {t:.0f} s: {reason}", flush=True)
        # [T-025] Núcleos y DMA de cada caso como aviso (la API pública lee
        # anotaciones, no logs): con KVM dice si el AP arrancó o no, y si los
        # fallos de T-025 en la suite son reales o una cascada.
        log_c = LOGS / f"arranque-{case}.log"
        if log_c.exists():
            keys = ("[SMP]", "[ATA-DMA]")
            views = [l.strip().replace("\r", "")[:220] for l in log_c.read_text(errors="replace").splitlines()
                      if any(k in l for k in keys)][:16]
            if views:
                print(f"::notice title=smp {case}::" + "%0A".join(v.replace("%", "%25") for v in views))
        if not ok:
            log = LOGS / f"arranque-{case}.log"
            if log.exists():
                print(f"── últimas 40 líneas de {log} ──")
                print("\n".join(log.read_text(errors="replace").splitlines()[-40:]))
            # Anotaciones: se leen por la API pública sin token (los logs no).
            # GitHub admite 10 por nivel y paso: UNA por caso, con el motivo y
            # las últimas líneas del serie unidas por %0A (antes una por línea:
            # se perdían justo las últimas y los demás casos).
            lines = [reason]
            if log.exists():
                lines += [l.strip().replace("\r", "")[:200]
                           for l in log.read_text(errors="replace").splitlines()[-30:] if l.strip()]
            msg = "%0A".join(l.replace("%", "%25") for l in lines)
            print(f"::error title=arranque {case}::{msg[:6000]}")
    # [2.1.1] Clasificación (sólo informa): si un caso falla con KVM, se repite
    # con menos RAM (la suite usa 512M) y sin XSAVE. Un solo run dice de qué
    # depende el fallo, sin esperar a otra vuelta de la CI.
    without_disk = installation is not None and not installation.ok    # [T-238] no hay disco que repetir
    failed = next((c for c, ok, _, _ in results if not ok and c != "inst-persist" and not (without_disk and c.startswith("inst"))), None)
    if failed and "kvm" in accelerator():
        for label, mem, cpu in (("512M", "512M", None), ("sin-xsave", a.memory, "host,-xsave")):
            ok, reason, t = try_it(failed, min(deadline, 120.0), mem, cpu, f"-{label}")
            last = ""
            log_v = LOGS / f"arranque-{failed}-{label}.log"
            if not ok and log_v.exists():
                last = "%0A" + "%0A".join(l.strip().replace("\r", "")[:200].replace("%", "%25")
                                             for l in log_v.read_text(errors="replace").splitlines()[-6:] if l.strip())
            print(f"::notice title=variante {failed} {label}::{'OK' if ok else 'FALLO'} en {t:.0f} s: {reason}{last}")
    summary = ["| Caso | Resultado | Tiempo | Detalle |", "|---|---|---|---|"]
    summary += [f"| {c} | {'✅' if ok else '❌'} | {t:.0f} s | {m} |" for c, ok, m, t in results]
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write("\n## Arranque real en QEMU\n\n" + "\n".join(summary) + "\n")
    print("\n".join(summary))
    return 0 if all(ok for _, ok, _, _ in results) else 1


if __name__ == "__main__":
    raise SystemExit(main())
