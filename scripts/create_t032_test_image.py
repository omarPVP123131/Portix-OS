#!/usr/bin/env python3
"""Crea una imagen BIOS de diagnóstico T-032, NO la imagen histórica v52.

Utiliza el boot/stage2/kernel v52 archivado y un rootfs ext2 nuevo con los
binarios de init y sh proporcionados. No se usa para distribuir Portix ni
para certificar otras pruebas. Requiere e2fsprogs y dosfstools en el host.
"""
import argparse
import errno
import hashlib
import os
import re
import shutil
import struct
import subprocess
import tempfile
from pathlib import Path

if __package__:
    from .image_paths import inside_dist
else:
    from image_paths import inside_dist

SECTOR = 512
P2_LBA = 8192
P2_SECTORS = 33 * 2048
P3_LBA = P2_LBA + P2_SECTORS
P3_SECTORS = 64 * 2048
KERNEL_LBA = 68
PAYLOAD = {
    "boot.bin": "f9beccbbf86f2763e805eb2265bafe19837c3a3acaf1d9bd43b7bc6912285a8c",
    "stage2.bin": "0c96c670c34060684fe953a3dea19ea3a77d81b5cebbefa057351d73df590433",
    "kernel.bin": "d4d0bd9d9dc65e48682d8826f29d756ae4ac5fa6410d5e5001e834fe6214ac7b",
}
ROOT = Path(__file__).resolve().parents[1]


def sha256(path):
    h = hashlib.sha256()
    with Path(path).open("rb") as f:
        for block in iter(lambda: f.read(8 * 1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def sha256_region(path, offset, amount):
    if offset < 0 or amount < 0:
        raise ValueError("rango SHA inválido")
    h = hashlib.sha256()
    with Path(path).open("rb") as f:
        f.seek(offset)
        while amount:
            block = f.read(min(amount, 8 * 1024 * 1024))
            if not block:
                raise ValueError("rango SHA excede la imagen")
            h.update(block)
            amount -= len(block)
    return h.hexdigest()


def check_file(path, expected):
    if not re.fullmatch(r"[0-9a-f]{64}", expected) or not Path(path).is_file():
        raise ValueError(f"archivo o SHA inválido: {path}")
    actual = sha256(path)
    if actual != expected:
        raise ValueError(f"SHA incorrecto para {path}: {actual}")
    return actual


def create_mbr(boot, p3_sectors=P3_SECTORS):
    """Conserva código y firma; reemplaza exclusivamente la tabla de particiones."""
    if len(boot) != SECTOR or boot[510:] != b"\x55\xaa":
        raise ValueError("MBR de 512 bytes o firma inválidos")
    if p3_sectors not in (64 * 2048, 2048 * 2048):
        raise ValueError("tamaño ext2 no permitido")
    mbr = bytearray(boot)
    mbr[446:510] = bytes(64)
    for index, kind, start, sectors in (
        (0, 0x83, 1, P2_LBA - 1),
        (1, 0x0C, P2_LBA, P2_SECTORS),
        (2, 0x83, P3_LBA, p3_sectors),
    ):
        pos = 446 + index * 16
        mbr[pos + 4] = kind
        struct.pack_into("<II", mbr, pos + 8, start, sectors)
    return bytes(mbr)


def find(*names):
    for binary_name in names:
        rel_path = shutil.which(binary_name)
        if rel_path:
            return rel_path
        for base in ("/usr/sbin", "/sbin"):
            candidate = Path(base) / binary_name
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return str(candidate)
    raise FileNotFoundError(f"herramienta ausente: {names}")


def run(argv):
    print("[CMD]", " ".join(map(str, argv)), flush=True)
    subprocess.run(list(map(str, argv)), check=True)


def dump(image, origin, lba):
    """Vuelca en una región nueva a cero; si SEEK_HOLE no funciona, copia todo."""
    with image.open("r+b", buffering=0) as f, origin.open("rb", buffering=0) as g:
        size = os.fstat(g.fileno()).st_size
        start = lba * SECTOR
        pos = 0
        try:
            while pos < size:
                try:
                    data = os.lseek(g.fileno(), pos, os.SEEK_DATA)
                except OSError as e:
                    if e.errno == errno.ENXIO:
                        break
                    raise
                if data >= size:
                    break
                end = min(os.lseek(g.fileno(), data, os.SEEK_HOLE), size)
                if end <= data:
                    raise OSError("SEEK_HOLE no avanzó")
                f.seek(start + data)
                g.seek(data)
                remaining = end - data
                while remaining:
                    block = g.read(min(remaining, 8 * 1024 * 1024))
                    if not block:
                        raise OSError("archivo de origen truncado")
                    f.write(block)
                    remaining -= len(block)
                pos = end
        except OSError as e:
            # Si el sistema de archivos no admite SEEK_DATA/HOLE, reconstruir
            # todo el rango desde el inicio. No se ignoran errores de lectura.
            if e.errno not in (errno.EINVAL, errno.ENOTSUP, errno.ENOSYS):
                raise
            f.seek(start)
            g.seek(0)
            shutil.copyfileobj(g, f, 8 * 1024 * 1024)


def create(payload, init, sha_init, shell, sha_shell, destination, root_mib=64):
    payload, init, shell, destination = map(Path, (payload, init, shell, destination))
    destination = destination.resolve()
    if root_mib not in (64, 2048):
        raise ValueError("raíz debe ser 64 o 2048 MiB")
    p3_sectors = root_mib * 2048
    if not inside_dist(destination) or destination.exists():
        raise ValueError("el destino debe ser nuevo y estar dentro de build/dist")
    for name, expected in PAYLOAD.items():
        check_file(payload / name, expected)
    check_file(init, sha_init)
    check_file(shell, sha_shell)
    if (payload / "stage2.bin").stat().st_size != 64 * SECTOR:
        raise ValueError("stage2 debe ocupar 64 sectores")
    if (payload / "kernel.bin").stat().st_size > (P2_LBA - KERNEL_LBA) * SECTOR:
        raise ValueError("kernel invade la partición FAT")
    mkfs_ext2 = find("mke2fs")
    e2fsck = find("e2fsck")
    debugfs = find("debugfs")
    mkfs_fat = find("mkfs.fat", "mkfs.vfat")
    fsck_fat = find("fsck.fat", "fsck.vfat")
    destination.parent.mkdir(parents=True, exist_ok=True)
    created = False
    try:
        with tempfile.TemporaryDirectory(prefix="t032-root-", dir=destination.parent) as tmp:
            tmp = Path(tmp)
            tree = tmp / "root"
            for rel_path in ("bin", "tmp", "dev/shm", "proc", "sys", "boot", "root", "mnt",
                         "usr/bin", "usr/sbin", "usr/local/pkg/cache", "sbin", "opt", "srv",
                         "run", "var/tmp", "var/log"):
                (tree / rel_path).mkdir(parents=True, exist_ok=True)
            shutil.copyfile(init, tree / "bin/init")
            shutil.copyfile(shell, tree / "bin/sh")
            (tree / "bin/init").chmod(0o755)
            (tree / "bin/sh").chmod(0o755)
            (tree / "usr/local/semilla.txt").write_text("raiz minima nueva para T-032; no es v52 historica\n")
            fat, ext2 = tmp / "boot-fat32.img", tmp / "root-ext2.img"
            for path, sectors in ((fat, P2_SECTORS), (ext2, p3_sectors)):
                with path.open("xb") as f:
                    f.truncate(sectors * SECTOR)
            run([mkfs_fat, "-F", "32", "-n", "PORTIXBOOT", fat])
            run([fsck_fat, "-n", fat])
            run([mkfs_ext2, "-q", "-F", "-t", "ext2", "-b", "4096", "-I", "128",
                      "-L", "portix-root", "-O", "^resize_inode,^dir_index,^ext_attr",
                      "-E", "root_owner=0:0", "-d", tree, ext2])
            run([e2fsck, "-fn", ext2])
            for binary_name, expected in (("init", sha_init), ("sh", sha_shell)):
                test = tmp / (binary_name + ".extraido")
                print(f"[CMD] {debugfs} -R 'cat /bin/{binary_name}' {ext2}", flush=True)
                with test.open("xb") as f:
                    subprocess.run([debugfs, "-R", f"cat /bin/{binary_name}", str(ext2)], stdout=f, check=True)
                check_file(test, expected)
                print(f"[PASS] /bin/{binary_name} ext2 idéntico: {expected}", flush=True)
            with destination.open("xb") as f:
                created = True
                f.truncate((P3_LBA + p3_sectors) * SECTOR)
                f.seek(0)
                f.write(create_mbr((payload / "boot.bin").read_bytes(), p3_sectors))
            dump(destination, payload / "stage2.bin", 1)
            dump(destination, payload / "kernel.bin", KERNEL_LBA)
            dump(destination, fat, P2_LBA)
            dump(destination, ext2, P3_LBA)
            for binary_name, origin, lba in (("FAT32", fat, P2_LBA), ("ext2", ext2, P3_LBA)):
                hash_source = sha256(origin)
                hash_destination = sha256_region(destination, lba * SECTOR, origin.stat().st_size)
                if hash_source != hash_destination:
                    raise RuntimeError(f"partición {binary_name} no coincide byte a byte")
                print(f"[PASS] {binary_name} copiado íntegro: {hash_source}", flush=True)
        with destination.open("rb") as f:
            mbr = f.read(SECTOR)
            boot = (payload / "boot.bin").read_bytes()
            if mbr[:446] != boot[:446] or mbr[510:] != boot[510:]:
                raise RuntimeError("el código o firma del MBR fueron modificados")
            for binary_name, lba in (("stage2.bin", 1), ("kernel.bin", KERNEL_LBA)):
                source = (payload / binary_name).read_bytes()
                f.seek(lba * SECTOR)
                if f.read(len(source)) != source:
                    raise RuntimeError(f"payload alterado: {binary_name}")
        print(f"[PASS] MBR, stage2 y kernel v52 exactos; FAT32 y ext2 nuevos", flush=True)
        print(f"[RESULTADO] {destination} bytes={destination.stat().st_size} sha256={sha256(destination)}", flush=True)
        print("[AVISO] Rootfs e imagen nuevos, NO son la imagen histórica v52; no certifican b203.", flush=True)
    except BaseException:
        if created:
            destination.unlink(missing_ok=True)
        raise


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--payload", type=Path, required=True)
    ap.add_argument("--init", type=Path, required=True)
    ap.add_argument("--sha-init", required=True)
    ap.add_argument("--sh", type=Path, required=True)
    ap.add_argument("--sha-sh", required=True)
    ap.add_argument("--output", type=Path, required=True)
    ap.add_argument("--root-mib", type=int, choices=(64, 2048), default=64,
                    help="64 MiB para control ligero; 2048 MiB iguala la geometría v52, no su contenido")
    args = ap.parse_args()
    try:
        create(args.payload, args.init, args.sha_init, args.sh, args.sha_sh, args.output, args.root_mib)
    except (ValueError, OSError, RuntimeError, subprocess.CalledProcessError) as e:
        print(f"[FAIL] {type(e).__name__}: {e}", flush=True)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
