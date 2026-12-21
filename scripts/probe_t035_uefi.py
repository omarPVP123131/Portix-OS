#!/usr/bin/env python3
"""T-035 bajo UEFI real (QEMU + OVMF), con el fixture inyectado en el ext2.

Complementa a `uefi_probe.py` (sólo arranque). Arranca `portix.img` en UEFI con
OVMF, ejecuta los modos del fixture por la consola serie y los valida con los
MISMOS predicados que la sonda BIOS. El ELF se escribe en la partición GPT+ext2
con `debugfs` sobre una COPIA PRIVADA (nunca sobre la imagen de build/dist).

Transporte por defecto: inyección directa. `--transport network` usa `curl` dentro
del invitado, que es una ruta distinta y puede fallar por defecto propios.

Si falta OVMF o la imagen, FALLA: no se finge una prueba UEFI.
"""
import argparse
import hashlib
import os
import re
import shutil
import struct
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "scripts"))
from image_paths import private_copy, inside_dist  # noqa: E402
from probe_ata_b203 import sha256  # noqa: E402
from checks_t035_memory import MODES, NAME, result_vm  # noqa: E402

BINARY = ROOT / "build/packages/t035_memory"
SOURCE = ROOT / "scripts/guest_probes/t035_memory.rs"
UEFI = ROOT / "build/dist/portix.img"
BIOS = ROOT / "build/dist/portix.img"
# Etiqueta del firmware en curso: la misma batería se ejecuta en ambos.
ETQ = "UEFI"
DEBUGFS = shutil.which("debugfs") or next(
    (p for p in ("/usr/sbin/debugfs", "/sbin/debugfs") if Path(p).is_file()), None)


def ovmf():
    for c in ("/usr/share/ovmf/OVMF.fd", "/usr/share/OVMF/OVMF.fd",
              "/usr/share/qemu/OVMF.fd", "/usr/share/edk2/ovmf/OVMF_CODE.fd"):
        if Path(c).is_file():
            return c
    return None


def ext2_gpt(image):
    """(offset, tamaño) de la partición ext2 en una imagen GPT. Exige magic."""
    with open(image, "rb") as f:
        f.seek(512)
        hdr = f.read(92)
        if hdr[:8] != b"EFI PART":
            raise ValueError("cabecera GPT ausente")
        lba = struct.unpack_from("<Q", hdr, 72)[0]
        n, sz = struct.unpack_from("<I", hdr, 80)[0], struct.unpack_from("<I", hdr, 84)[0]
        f.seek(lba * 512)
        table = f.read(n * sz)
    best = None
    for i in range(n):
        e = table[i * sz:(i + 1) * sz]
        if e[0:16] == bytes(16):
            continue
        start, end = struct.unpack_from("<QQ", e, 32)
        if start and end >= start:
            best = (start * 512, (end - start + 1) * 512)
    if best is None:
        raise ValueError("GPT sin partición de datos")
    with open(image, "rb") as f:
        f.seek(best[0] + 1024 + 56)
        if f.read(2) != b"\x53\xef":
            raise ValueError("la partición de datos no es ext2")
    return best


def ext2_debugfs(image, offset, *commands):
    destination = f"{image}?offset={offset}"
    for command in commands:
        r = subprocess.run([DEBUGFS, "-w", "-R", command, destination],
                           capture_output=True, text=True, timeout=60,
                           env=dict(os.environ, LC_ALL="C"))
        if r.returncode != 0:
            raise RuntimeError(f"debugfs {command}: {r.stdout}{r.stderr}")


class Vm:
    def __init__(self, image, firmware):
        boot = ["-bios", firmware] if firmware else []   # sin firmware = BIOS legacy
        self.proc = subprocess.Popen(
            ["qemu-system-x86_64", *boot, "-m", "512M", "-smp", "2",
             "-drive", f"file={image},format=raw,if=ide,index=0,media=disk",
             "-display", "none", "-serial", "stdio", "-no-reboot",
             "-netdev", "user,id=u1", "-device", "e1000,netdev=u1"],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        os.set_blocking(self.proc.stdout.fileno(), False)
        self.log = b""

    def read(self, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            try:
                chunk = self.proc.stdout.read(65536)
            except (BlockingIOError, TypeError):
                chunk = None
            if chunk:
                self.log += chunk
                end = time.monotonic() + 0.4
            elif self.proc.poll() is not None:
                return
            else:
                time.sleep(0.05)

    def wait(self, patron, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            if re.search(patron.encode(), self.log):
                return True
            self.read(0.5)
        return bool(re.search(patron.encode(), self.log))

    def send(self, line):
        self.proc.stdin.write((line + "\n").encode())
        self.proc.stdin.flush()

    def stop(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.proc.kill()
                self.proc.wait(timeout=3)


def try_it(vm, mode, limit):
    start = len(vm.log)
    vm.send(f"run {NAME} {mode}")
    end = time.monotonic() + limit
    while time.monotonic() < end:
        vm.read(0.5)
        text = vm.log[start:].decode("utf-8", "replace")
        if "PROC: exit PID=" in text and "root@portix:" in text.split("PROC: exit PID=", 1)[1]:
            break
    text = vm.log[start:].decode("utf-8", "replace")
    ok, stages_ok, detail = result_vm(text, mode)
    print(f"[{'PASS' if ok else 'FAIL'}] T-035 {ETQ} {mode}: "
          f"código y etapas {'exactos' if stages_ok else 'distintos'}; {detail}", flush=True)
    if not ok:
        print(text[-3000:], flush=True)
    return ok


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--modes", default="guarded-materialized,guarded-stack,fork,"
                                       "lazy,control-lazy-unmapped,growing-stack")
    ap.add_argument("--limit", type=int, default=25)
    ap.add_argument("--transport", choices=("injection", "network"), default="injection")
    ap.add_argument("--firmware", choices=("uefi", "bios"), default="uefi",
                    help="misma batería sobre OVMF (uefi) o BIOS legacy (bios)")
    args = ap.parse_args()
    modes = tuple(args.modes.split(","))
    if not modes or len(set(modes)) != len(modes) or any(m not in MODES for m in modes):
        print("[FAIL] modos inválidos o duplicados", flush=True)
        return 2
    global ETQ
    es_uefi = args.firmware == "uefi"
    ETQ = "UEFI" if es_uefi else "BIOS"
    firmware = ovmf() if es_uefi else None
    image = UEFI if es_uefi else BIOS
    if (es_uefi and firmware is None) or not image.is_file() or DEBUGFS is None:
        print(f"[FAIL] firmware={ETQ}/{firmware} imagen={image.is_file()} debugfs={DEBUGFS}", flush=True)
        print(f"SONDA {ETQ} T-035: 0 casos PASS", flush=True)
        return 1
    print(f"[INFO] {ETQ}={image.name} SHA-256={sha256(image)}; OVMF={firmware}; "
          f"ELF={sha256(BINARY)}; fuente={sha256(SOURCE)}; transporte={args.transport}; "
          f"modos={','.join(modes)}", flush=True)

    copy = private_copy(image)
    if not inside_dist(copy):
        print("[FAIL] la copia privada quedó fuera de build/dist", flush=True)
        return 1
    if es_uefi:
        offset, _ = ext2_gpt(copy)
    else:
        from probe_image_t029 import locate_ext2
        # `locate_ext2` ya devuelve BYTES de desplazamiento.
        offset, _tam = locate_ext2(copy.open("rb").read(512), copy.stat().st_size)
    print(f"[INFO] ext2 {'GPT' if es_uefi else 'MBR'} en offset {offset} de la copia privada", flush=True)
    if args.transport == "injection":
        ext2_debugfs(copy, offset, f"write {BINARY} {NAME}")
        state = subprocess.run([DEBUGFS, "-R", f"stat {NAME}",
                                 f"{copy}?offset={offset}"],
                                capture_output=True, text=True, timeout=30).stdout
        if not re.search(r"^Inode:\s*[1-9]\d*\s+Type:\s*regular", state, re.MULTILINE):
            print("[FAIL] el fixture no quedó como fichero regular en el ext2", flush=True)
            return 1
        print(f"[PASS] T-035 {ETQ}: fixture inyectado en el ext2 {'GPT' if es_uefi else 'MBR'} (copia privada)", flush=True)

    vm = Vm(copy, firmware)
    try:
        if not vm.wait(r"\[HH\]", 90):
            print(f"[FAIL] {ETQ}: el núcleo no arrancó en la mitad superior", flush=True)
            return 1
        if not vm.wait("present done", 120):
            print(f"[FAIL] {ETQ} no llegó al escritorio", flush=True)
            return 1
        # Bajo UEFI el prompt no se reimprime hasta que llega entrada: se envía
        # una línea vacía. Su ausencia NO invalida la prueba; lo que cuenta es
        # que los comandos se ejecuten y la consola responda.
        vm.send("")
        if vm.wait(r"root@portix:", 40):
            print(f"[PASS] T-035 {ETQ}: núcleo en mitad superior, escritorio y consola", flush=True)
        else:
            print(f"[INFO] {ETQ}: el prompt no se reimprimió sin entrada; se sigue "
                  "enviando comandos por consola serie", flush=True)
        if args.transport == "network":
            vm.send(f"run curl -o {NAME} http://10.0.2.2:8000/{BINARY.name}")
            if not vm.wait(f"guardado exitosamente en '{NAME}' "
                              f"\\({BINARY.stat().st_size} bytes\\)", 90):
                print(f"[FAIL] {ETQ}: curl no descargó el fixture", flush=True)
                return 1
        results = [try_it(vm, m, args.limit) for m in modes]
    finally:
        vm.stop()

    r = subprocess.run([DEBUGFS, "-R", f"cat {NAME}", f"{copy}?offset={offset}"],
                       capture_output=True, timeout=30, env=dict(os.environ, LC_ALL="C"))
    expected = BINARY.read_bytes()
    found = hashlib.sha256(r.stdout).hexdigest()
    integrity = r.returncode == 0 and r.stdout == expected
    print(f"[{'PASS' if integrity else 'FAIL'}] ELF ext2 {ETQ} idéntico byte a byte; "
          f"SHA-256={found}; bytes={len(r.stdout)}", flush=True)
    approved = sum(results)
    print(f"SONDA {ETQ} T-035: {approved}/{len(modes)} casos PASS; "
          f"integridad_ext2={'PASS' if integrity else 'FAIL'}; no certifica b203", flush=True)
    copy.unlink(missing_ok=True)  # la copia privada no debe acumularse en build/dist
    return 0 if approved == len(modes) and integrity else 1


if __name__ == "__main__":
    sys.exit(main())
