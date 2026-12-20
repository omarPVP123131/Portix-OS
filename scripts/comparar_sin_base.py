#!/usr/bin/env python3
"""T-248: la imagen sin base (`build.py --sin-base`) es la completa menos bash y nano, byte a byte.

Las dos imágenes salen del mismo commit en el mismo job de la CI (la sin base sólo la
construye la CI). Se exige:

  1. Todo lo que va antes de la raíz ext2 (zona de arranque, FAT32 con el núcleo y la
     tabla de particiones) es idéntico byte a byte.
  2. La raíz de la imagen completa es la de la sin base más el sistema base: el árbol de la
     sin base, con `paquetes_base.inyectar` aplicado en el anfitrión (lo mismo que hace
     build.py sin --sin-base), tiene los mismos ficheros, enlaces y directorios que el de la
     completa, y cada fichero tiene los mismos bytes y el mismo modo.

    python3 scripts/comparar_sin_base.py --completa build/completa.img --sin-base build/dist/portix.img

Sale con != 0 y dice la primera diferencia si algo no cuadra.
"""
from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import stat
import struct
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

SECTOR = 512
CHUNK = 1 << 20


def partitions(img: Path) -> list[tuple[int, int, int]]:
    """(tipo, LBA inicial, sectores) de las cuatro entradas de la MBR."""
    mbr = img.open("rb").read(SECTOR)
    out = []
    for i in range(4):
        e = mbr[0x1BE + 16 * i:0x1BE + 16 * (i + 1)]
        lba, n = struct.unpack("<II", e[8:16])
        out.append((e[4], lba, n))
    return out


def ext2_start(img: Path) -> int:
    p3 = partitions(img)[2]
    if p3[0] != 0x83 or p3[1] == 0:
        raise SystemExit(f"[SIN-BASE] {img}: la partición 3 no es la raíz ext2 ({p3})")
    return p3[1] * SECTOR


def compare_prefix(a: Path, b: Path, end: int) -> tuple[bool, str]:
    with a.open("rb") as fa, b.open("rb") as fb:
        pos = 0
        while pos < end:
            n = min(CHUNK, end - pos)
            xa, xb = fa.read(n), fb.read(n)
            if xa != xb:
                k = next(i for i in range(min(len(xa), len(xb))) if xa[i] != xb[i])
                return False, f"primer byte distinto en {pos + k:#x}"
            pos += n
    return True, f"{end} bytes iguales"


def dump_ext2(img: Path, dest: Path) -> None:
    """rdump de «/» deja el contenido de la raíz directamente en `destino`."""
    debugfs = shutil.which("debugfs") or next(
        (p for p in ("/sbin/debugfs", "/usr/sbin/debugfs") if os.path.exists(p)), None)
    if not debugfs:
        raise SystemExit("[SIN-BASE] falta debugfs (e2fsprogs)")
    dest.mkdir(parents=True)
    device = f"{img}?offset={ext2_start(img)}"
    r = subprocess.run([debugfs, "-R", f"rdump / {dest}", device], capture_output=True, text=True)
    if r.returncode != 0 or not any(dest.iterdir()):
        raise SystemExit(f"[SIN-BASE] debugfs no pudo volcar {img}: {r.stderr[-600:]}")


def fingerprint(root: Path) -> dict[str, tuple[str, int, str]]:
    """ruta relativa -> (tipo, modo, sha256 o destino del enlace)."""
    out: dict[str, tuple[str, int, str]] = {}
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        for name in dirnames + filenames:
            p = Path(dirpath) / name
            rel = str(p.relative_to(root))
            st = p.lstat()
            if stat.S_ISLNK(st.st_mode):
                out[rel] = ("enlace", 0, os.readlink(p))
            elif stat.S_ISDIR(st.st_mode):
                out[rel] = ("dir", stat.S_IMODE(st.st_mode), "")
            else:
                out[rel] = ("fichero", stat.S_IMODE(st.st_mode), hashlib.sha256(p.read_bytes()).hexdigest())
    return out


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--completa", dest="full", type=Path, required=True)
    ap.add_argument("--sin-base", dest="without_base", type=Path, required=True)
    a = ap.parse_args()
    ok = True

    start = ext2_start(a.full)
    if ext2_start(a.without_base) != start:
        print(f"[SIN-BASE] FALLO la raíz ext2 empieza en {ext2_start(a.without_base)} y no en {start}")
        return 1
    same, detail = compare_prefix(a.full, a.without_base, start)
    print(f"[SIN-BASE] {'OK   ' if same else 'FALLO'} antes de la raíz (arranque, FAT32, núcleo): {detail}")
    ok &= same

    with tempfile.TemporaryDirectory(prefix="sin-base-") as tmp:
        tmp = Path(tmp)
        dump_ext2(a.full, tmp / "completa")
        dump_ext2(a.without_base, tmp / "sin-base")
        import paquetes_base
        installed = paquetes_base.inyectar(tmp / "sin-base")
        print(f"[SIN-BASE] sistema base aplicado a la sin base en el anfitrión: {' '.join(installed)}")
        hc, hs = fingerprint(tmp / "completa"), fingerprint(tmp / "sin-base")
        only_full = sorted(set(hc) - set(hs))
        only_other = sorted(set(hs) - set(hc))
        differing = sorted(k for k in set(hc) & set(hs) if hc[k] != hs[k])
        print(f"[SIN-BASE] raíz: {len(hc)} entradas en la completa, {len(hs)} en la sin base + sistema base; "
              f"solo en la completa {len(only_full)}, solo en la otra {len(only_other)}, distintas {len(differing)}")
        for title, items in (("solo en la completa", only_full), ("solo en la sin base + base", only_other),
                              ("distintas", differing)):
            for k in items[:15]:
                print(f"[SIN-BASE]   {title}: /{k} {hc.get(k)} {hs.get(k)}")
        ok &= not (only_full or only_other or differing)
    print(f"[SIN-BASE] {'PASS' if ok else 'FAIL'}: la sin base es la completa menos el sistema base, byte a byte")
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
