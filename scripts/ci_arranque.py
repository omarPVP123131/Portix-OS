#!/usr/bin/env python3
"""Arranque REAL de las imágenes publicadas en QEMU, como lo haría un usuario.

Para cada medio y firmware (portix.img y portix.iso, BIOS y UEFI) arranca QEMU
sin pantalla, con 1 GiB de RAM y el puerto serie a un fichero, y exige en el
log del núcleo:

  * la raíz ext2 montada  — «[EXT2] montado en / (raiz)»
  * PID 1 desde esa raíz   — «init process PID=1 registered»

Falla si el núcleo entra en pánico, declara [MODO DEGRADADO], QEMU termina
antes de tiempo (triple fallo con -no-reboot) o no se llega a PID 1 dentro del
plazo. Las imágenes se abren con -snapshot: no se modifican.

[T-276] Los casos `vbox-bios` y `vbox-uefi` arrancan portix.img como la VM de
VirtualBox del informe (3.5 GiB, 6 CPU, PCnet): las tablas ACPI quedan por
encima del mapa directo y en BIOS el log tiene que decir que se leyeron así.

[T-238] Antes de los casos `inst-bios` e `inst-uefi`, la ISO se arranca con un
disco vacío y se ejecuta `install N confirmar` por el puerto serie
(scripts/install_check.py); la zona de arranque del disco tiene que ser la de
portix.img, y después ese disco arranca en BIOS y en UEFI como los demás casos.

    python3 scripts/ci_arranque.py                  # los ocho casos
    python3 scripts/ci_arranque.py --caso iso-uefi  # uno solo
    python3 scripts/ci_arranque.py --plazo 600      # sin KVM (TCG) va más lento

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

RAIZ = Path(__file__).resolve().parents[1]
DIST = RAIZ / "build" / "dist"
LOGS = RAIZ / "build" / "logs"
INSTALLED_DISK = RAIZ / "build" / "instalado.img"     # [T-238] disco donde `install` escribe

EXITO = ("[EXT2] montado en / (raiz)", "init process PID=1 registered")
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
FALLO = ("=== KERNEL PANIC ===", "[MODO DEGRADADO]", "EXCEPCION NO RECUPERABLE")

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


def acelerador() -> list[str]:
    if os.access("/dev/kvm", os.R_OK | os.W_OK):
        return ["-accel", "kvm", "-cpu", "host"]
    return ["-accel", "tcg", "-cpu", "max"]


def qemu_base(memoria: str, cpu: str | None = None, smp: int = 2) -> list[str]:
    acel = acelerador()
    if cpu:
        acel = acel[:-1] + [cpu]
    return ["qemu-system-x86_64", *acel, "-m", memoria, "-smp", str(smp),
            "-display", "none", "-vga", "std", "-no-reboot", "-monitor", "none"]


def comando(caso: str, log: Path, memoria: str, cpu: str | None = None) -> list[str]:
    img, iso = DIST / "portix.img", DIST / "portix.iso"
    medio, firmware = caso.split("-")
    if medio == "vbox":
        memoria, smp = VBOX_RAM, VBOX_CPUS
    else:
        smp = 2
    base = [*qemu_base(memoria, cpu, smp), "-snapshot", "-serial", f"file:{log}"]
    if medio == "vbox":
        base += ["-drive", f"format=raw,file={img},if=ide,index=0,media=disk", "-nic", "user,model=pcnet"]
    elif medio == "img":
        base += ["-drive", f"format=raw,file={img},if=ide,index=0,media=disk"]
    elif medio == "inst":
        base += ["-drive", f"format=raw,file={INSTALLED_DISK},if=ide,index=0,media=disk"]
    else:
        base += ["-drive", f"format=raw,file={iso},media=cdrom", "-boot", "order=d"]
    if firmware == "uefi":
        fw = ovmf()
        if not fw:
            raise SystemExit("[ARRANQUE] OVMF no encontrado (apt install ovmf)")
        base += ["-drive", f"if=pflash,format=raw,readonly=on,file={fw}"]
        if medio == "img":
            base += ["-global", "VGA.xres=1920", "-global", "VGA.yres=1080"]
    return base


def probar(caso: str, plazo: float, memoria: str, cpu: str | None = None, sufijo: str = "") -> tuple[bool, str, float]:
    LOGS.mkdir(parents=True, exist_ok=True)
    log = LOGS / f"arranque-{caso}{sufijo}.log"
    log.unlink(missing_ok=True)
    cmd = comando(caso, log, memoria, cpu)
    print(f"[ARRANQUE] {caso}: {' '.join(cmd)}", flush=True)
    t0 = time.monotonic()
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    motivo = "plazo agotado sin llegar a PID 1"
    ok = False
    try:
        while time.monotonic() - t0 < plazo:
            texto = log.read_text(errors="replace") if log.exists() else ""
            malo = next((m for m in FALLO if m in texto), None)
            if malo:
                motivo = f"el núcleo registró «{malo}»"
                break
            if all(m in texto for m in EXITO):
                if caso.startswith("vbox") and firmware_bios(caso) and ACPI_OUTSIDE_MAP not in texto:
                    motivo = "PID 1 sin pasar por las tablas ACPI fuera del mapa directo (T-276)"
                    break
                gop = gop_problem(caso, texto)
                if gop:
                    motivo = gop
                    break
                ok, motivo = True, "raíz ext2 montada y PID 1 registrado"
                break
            if proc.poll() is not None:
                salida = proc.stdout.read().decode(errors="replace").strip() if proc.stdout else ""
                motivo = f"QEMU terminó (código {proc.returncode}) antes de PID 1" + (f": {salida[-300:]}" if salida else "")
                break
            time.sleep(1)
    finally:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(10)
            except subprocess.TimeoutExpired:
                proc.kill()
    return ok, motivo, time.monotonic() - t0


def gop_problem(caso: str, texto: str) -> str | None:
    """[T-278] Qué falta del framebuffer de GOP en un caso UEFI (None si nada)."""
    if firmware_bios(caso):
        return None
    if GOP_FOUND not in texto:
        return "el cargador UEFI no encontró GOP (T-278)"
    if caso == "img-uefi" and GOP_1080 not in texto:
        return "con GOP a 1920x1080 el núcleo no usa ese modo (T-278)"
    return None


def firmware_bios(caso: str) -> bool:
    """[T-276] En UEFI el cargador mapea toda la memoria: el aviso de ACPI solo sale en BIOS."""
    return caso.endswith("-bios")


def check_single_rootfs_copy(iso: Path) -> bool:
    """[T-236] La ISO lleva la raíz (PXRDISK1) una sola vez, dentro de efi.img; con dos falla."""
    with open(iso, "rb") as f:
        copies = iso_rootfs.rootfs_copies(f)
    if len(copies) == 1:
        print(f"[ARRANQUE] {iso.name}: una sola copia de la raíz (LBA {copies[0]})", flush=True)
        return True
    print(f"::error title=raíz de la ISO::{iso.name} lleva {len(copies)} copias de la raíz "
          f"(LBA {copies}); tiene que ser una (T-236)")
    return False


def install_from_iso(plazo: float, memoria: str) -> install_check.InstallResult:
    """[T-238] `install` desde la ISO (BIOS) a un disco vacío; lo arrancan los casos inst-*."""
    LOGS.mkdir(parents=True, exist_ok=True)
    result = install_check.install_from_iso(qemu_base(memoria), DIST / "portix.iso", DIST / "portix.img",
                                            INSTALLED_DISK, LOGS / "arranque-instalar.log", plazo, FALLO)
    print(f"[ARRANQUE] {'OK  ' if result.ok else 'FALLO'} instalar desde la ISO en {result.seconds:.0f} s: "
          f"{result.reason}", flush=True)
    if not result.ok:
        print(f"::error title=install desde la ISO::{result.reason}")
    return result


def main() -> int:
    casos = ["img-bios", "img-uefi", "iso-bios", "iso-uefi", "inst-bios", "inst-uefi", "vbox-bios", "vbox-uefi"]
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--caso", action="append", choices=casos, help="caso a probar (repetible; defecto: todos)")
    ap.add_argument("--plazo", type=float, default=None, help="segundos por caso (defecto: 240 con KVM, 600 sin)")
    ap.add_argument("--memoria", default="1G", help="RAM de la VM (defecto 1G)")
    a = ap.parse_args()
    if not shutil.which("qemu-system-x86_64"):
        print("[ARRANQUE] falta qemu-system-x86_64", file=sys.stderr)
        return 2
    if any(c.startswith("iso") for c in a.caso or casos) and not check_single_rootfs_copy(DIST / "portix.iso"):
        return 1
    plazo = a.plazo or (240.0 if "kvm" in acelerador() else 600.0)
    print(f"[ARRANQUE] acelerador: {acelerador()[1]}, plazo {plazo:.0f} s, RAM {a.memoria}", flush=True)
    resultados = []
    instalacion = None
    for caso in a.caso or casos:
        if caso.startswith("inst"):
            instalacion = instalacion or install_from_iso(plazo, a.memoria)
            if not instalacion.ok:
                resultados.append((caso, False, f"sin disco instalado: {instalacion.reason}", 0.0))
                continue
        ok, motivo, t = probar(caso, plazo, a.memoria)
        resultados.append((caso, ok, motivo, t))
        print(f"[ARRANQUE] {'OK  ' if ok else 'FALLO'} {caso} en {t:.0f} s: {motivo}", flush=True)
        # [T-025] Núcleos y DMA de cada caso como aviso (la API pública lee
        # anotaciones, no logs): con KVM dice si el AP arrancó o no, y si los
        # fallos de T-025 en la suite son reales o una cascada.
        log_c = LOGS / f"arranque-{caso}.log"
        if log_c.exists():
            claves = ("[SMP]", "[ATA-DMA]")
            vistas = [l.strip().replace("\r", "")[:220] for l in log_c.read_text(errors="replace").splitlines()
                      if any(k in l for k in claves)][:16]
            if vistas:
                print(f"::notice title=smp {caso}::" + "%0A".join(v.replace("%", "%25") for v in vistas))
        if not ok:
            log = LOGS / f"arranque-{caso}.log"
            if log.exists():
                print(f"── últimas 40 líneas de {log} ──")
                print("\n".join(log.read_text(errors="replace").splitlines()[-40:]))
            # Anotaciones: se leen por la API pública sin token (los logs no).
            # GitHub admite 10 por nivel y paso: UNA por caso, con el motivo y
            # las últimas líneas del serie unidas por %0A (antes una por línea:
            # se perdían justo las últimas y los demás casos).
            lineas = [motivo]
            if log.exists():
                lineas += [l.strip().replace("\r", "")[:200]
                           for l in log.read_text(errors="replace").splitlines()[-30:] if l.strip()]
            msg = "%0A".join(l.replace("%", "%25") for l in lineas)
            print(f"::error title=arranque {caso}::{msg[:6000]}")
    # [2.1.1] Clasificación (sólo informa): si un caso falla con KVM, se repite
    # con menos RAM (la suite usa 512M) y sin XSAVE. Un solo run dice de qué
    # depende el fallo, sin esperar a otra vuelta de la CI.
    sin_disco = instalacion is not None and not instalacion.ok    # [T-238] no hay disco que repetir
    fallido = next((c for c, ok, _, _ in resultados if not ok and not (sin_disco and c.startswith("inst"))), None)
    if fallido and "kvm" in acelerador():
        for etiqueta, mem, cpu in (("512M", "512M", None), ("sin-xsave", a.memoria, "host,-xsave")):
            ok, motivo, t = probar(fallido, min(plazo, 120.0), mem, cpu, f"-{etiqueta}")
            ultimas = ""
            log_v = LOGS / f"arranque-{fallido}-{etiqueta}.log"
            if not ok and log_v.exists():
                ultimas = "%0A" + "%0A".join(l.strip().replace("\r", "")[:200].replace("%", "%25")
                                             for l in log_v.read_text(errors="replace").splitlines()[-6:] if l.strip())
            print(f"::notice title=variante {fallido} {etiqueta}::{'OK' if ok else 'FALLO'} en {t:.0f} s: {motivo}{ultimas}")
    resumen = ["| Caso | Resultado | Tiempo | Detalle |", "|---|---|---|---|"]
    resumen += [f"| {c} | {'✅' if ok else '❌'} | {t:.0f} s | {m} |" for c, ok, m, t in resultados]
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write("\n## Arranque real en QEMU\n\n" + "\n".join(resumen) + "\n")
    print("\n".join(resumen))
    return 0 if all(ok for _, ok, _, _ in resultados) else 1


if __name__ == "__main__":
    raise SystemExit(main())
