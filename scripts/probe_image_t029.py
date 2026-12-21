#!/usr/bin/env python3
"""Comprueba sin modificar la imagen BIOS construida (T-029/T-030).

Contrasta por SHA-256 la partición ext2 temporal con la P3 de la imagen final,
y consulta inodos reales con debugfs. No constituye un arranque QEMU.
"""
import hashlib
import os
import re
import shutil
import struct
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DISK = ROOT / "build/dist/portix.img"
PARTITION = ROOT / "build/dist/.trabajo/portix-ext2-part.img"
PRESENT = ("/bin/hello", "/bin/calc", "/bin/pkg")
ABSENT = ("/bin/hello_c", "/bin/calc_c", "/bin/doom", "/bin/gcc", "/bin/cc",
            "/bin/rustc", "/bin/cargo", "/bin/portix-cc", "/usr/bin/gcc", "/usr/bin/cc",
            "/usr/bin/rustc", "/usr/bin/cargo", "/usr/bin/tcc", "/usr/lib/libc.a")


def locate_ext2(mbr, size_disk):
    if len(mbr) != 512 or mbr[510:512] != b"\x55\xaa":
        raise ValueError("firma MBR inválida")
    entry = mbr[0x1BE + 2 * 16:0x1BE + 3 * 16]
    start, sectors = struct.unpack_from("<II", entry, 8)
    if entry[4] != 0x83 or not start or not sectors:
        raise ValueError("P3 no es una partición Linux válida")
    offset, size = start * 512, sectors * 512
    if offset + size > size_disk:
        raise ValueError("P3 excede el tamaño del disco")
    return offset, size


def fingerprint_in_flow(path, offset, size):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        f.seek(offset)
        remaining = size
        while remaining:
            block = f.read(min(remaining, 8 * 1024 * 1024))
            if not block:
                raise ValueError(f"imagen truncada: {path}")
            h.update(block)
            remaining -= len(block)
    return h.hexdigest()


def state_inode(code, text, path):
    if code != 0:
        return "error"
    if re.search(r"^Inode:\s*[1-9]\d*\s+Type:\s*regular\b", text, re.MULTILINE):
        return "regular"
    if f"{path}: File not found by ext2_lookup" in text:
        return "ausente"
    return "error"


def main():
    debugfs = shutil.which("debugfs") or next((p for p in ("/usr/sbin/debugfs", "/sbin/debugfs") if Path(p).is_file()), None)
    if not debugfs or not DISK.is_file() or not PARTITION.is_file():
        print(f"[FAIL] debugfs={debugfs} disco={DISK.is_file()} particion={PARTITION.is_file()}")
        return 1
    failures = 0
    try:
        with DISK.open("rb") as f:
            offset, size = locate_ext2(f.read(512), DISK.stat().st_size)
        if PARTITION.stat().st_size != size:
            raise ValueError("el tamaño de la P3 no coincide con la partición temporal")
        h_part = fingerprint_in_flow(PARTITION, 0, size)
        h_disk = fingerprint_in_flow(DISK, offset, size)
        equal = h_part == h_disk
        print(f"[{'PASS' if equal else 'FAIL'}] P3 del disco final y ext2 temporal: SHA-256 {h_part} / {h_disk}")
        if not equal:
            failures += 1
    except (OSError, ValueError) as e:
        print(f"[FAIL] No se pudo comparar P3: {e}")
        return 1
    env = dict(os.environ, LC_ALL="C")
    for path, expected in [(p, "regular") for p in PRESENT] + [(p, "ausente") for p in ABSENT]:
        try:
            p = subprocess.run([debugfs, "-R", f"stat {path}", str(PARTITION)],
                               capture_output=True, text=True, timeout=10, env=env)
            observed = state_inode(p.returncode, p.stdout + p.stderr, path)
        except (OSError, subprocess.TimeoutExpired) as e:
            observed = f"error ({e})"
        ok = observed == expected
        print(f"[{'PASS' if ok else 'FAIL'}] {path}: esperado={expected}, observado={observed}")
        if not ok:
            failures += 1
    print(f"SONDA IMAGEN T-029: {len(PRESENT) + len(ABSENT) + 1 - failures}/{len(PRESENT) + len(ABSENT) + 1} PASS; fallos={failures}")
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
