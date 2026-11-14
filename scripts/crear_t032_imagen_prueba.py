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
    from .rutas_imagenes import dentro_de_dist
else:
    from rutas_imagenes import dentro_de_dist

SECTOR = 512
P2_LBA = 8192
P2_SECTORES = 33 * 2048
P3_LBA = P2_LBA + P2_SECTORES
P3_SECTORES = 64 * 2048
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
        for bloque in iter(lambda: f.read(8 * 1024 * 1024), b""):
            h.update(bloque)
    return h.hexdigest()


def sha256_region(path, offset, cantidad):
    if offset < 0 or cantidad < 0:
        raise ValueError("rango SHA inválido")
    h = hashlib.sha256()
    with Path(path).open("rb") as f:
        f.seek(offset)
        while cantidad:
            bloque = f.read(min(cantidad, 8 * 1024 * 1024))
            if not bloque:
                raise ValueError("rango SHA excede la imagen")
            h.update(bloque)
            cantidad -= len(bloque)
    return h.hexdigest()


def comprobar_archivo(path, esperado):
    if not re.fullmatch(r"[0-9a-f]{64}", esperado) or not Path(path).is_file():
        raise ValueError(f"archivo o SHA inválido: {path}")
    actual = sha256(path)
    if actual != esperado:
        raise ValueError(f"SHA incorrecto para {path}: {actual}")
    return actual


def crear_mbr(boot, p3_sectores=P3_SECTORES):
    """Conserva código y firma; reemplaza exclusivamente la tabla de particiones."""
    if len(boot) != SECTOR or boot[510:] != b"\x55\xaa":
        raise ValueError("MBR de 512 bytes o firma inválidos")
    if p3_sectores not in (64 * 2048, 2048 * 2048):
        raise ValueError("tamaño ext2 no permitido")
    mbr = bytearray(boot)
    mbr[446:510] = bytes(64)
    for indice, tipo, inicio, sectores in (
        (0, 0x83, 1, P2_LBA - 1),
        (1, 0x0C, P2_LBA, P2_SECTORES),
        (2, 0x83, P3_LBA, p3_sectores),
    ):
        pos = 446 + indice * 16
        mbr[pos + 4] = tipo
        struct.pack_into("<II", mbr, pos + 8, inicio, sectores)
    return bytes(mbr)


def encontrar(*nombres):
    for nombre in nombres:
        ruta = shutil.which(nombre)
        if ruta:
            return ruta
        for base in ("/usr/sbin", "/sbin"):
            candidato = Path(base) / nombre
            if candidato.is_file() and os.access(candidato, os.X_OK):
                return str(candidato)
    raise FileNotFoundError(f"herramienta ausente: {nombres}")


def ejecutar(argv):
    print("[CMD]", " ".join(map(str, argv)), flush=True)
    subprocess.run(list(map(str, argv)), check=True)


def volcar(imagen, origen, lba):
    """Vuelca en una región nueva a cero; si SEEK_HOLE no funciona, copia todo."""
    with imagen.open("r+b", buffering=0) as f, origen.open("rb", buffering=0) as g:
        tamano = os.fstat(g.fileno()).st_size
        inicio = lba * SECTOR
        pos = 0
        try:
            while pos < tamano:
                try:
                    datos = os.lseek(g.fileno(), pos, os.SEEK_DATA)
                except OSError as e:
                    if e.errno == errno.ENXIO:
                        break
                    raise
                if datos >= tamano:
                    break
                fin = min(os.lseek(g.fileno(), datos, os.SEEK_HOLE), tamano)
                if fin <= datos:
                    raise OSError("SEEK_HOLE no avanzó")
                f.seek(inicio + datos)
                g.seek(datos)
                restantes = fin - datos
                while restantes:
                    bloque = g.read(min(restantes, 8 * 1024 * 1024))
                    if not bloque:
                        raise OSError("archivo de origen truncado")
                    f.write(bloque)
                    restantes -= len(bloque)
                pos = fin
        except OSError as e:
            # Si el sistema de archivos no admite SEEK_DATA/HOLE, reconstruir
            # todo el rango desde el inicio. No se ignoran errores de lectura.
            if e.errno not in (errno.EINVAL, errno.ENOTSUP, errno.ENOSYS):
                raise
            f.seek(inicio)
            g.seek(0)
            shutil.copyfileobj(g, f, 8 * 1024 * 1024)


def crear(payload, init, sha_init, shell, sha_shell, destino, raiz_mib=64):
    payload, init, shell, destino = map(Path, (payload, init, shell, destino))
    destino = destino.resolve()
    if raiz_mib not in (64, 2048):
        raise ValueError("raíz debe ser 64 o 2048 MiB")
    p3_sectores = raiz_mib * 2048
    if not dentro_de_dist(destino) or destino.exists():
        raise ValueError("el destino debe ser nuevo y estar dentro de build/dist")
    for name, esperado in PAYLOAD.items():
        comprobar_archivo(payload / name, esperado)
    comprobar_archivo(init, sha_init)
    comprobar_archivo(shell, sha_shell)
    if (payload / "stage2.bin").stat().st_size != 64 * SECTOR:
        raise ValueError("stage2 debe ocupar 64 sectores")
    if (payload / "kernel.bin").stat().st_size > (P2_LBA - KERNEL_LBA) * SECTOR:
        raise ValueError("kernel invade la partición FAT")
    mkfs_ext2 = encontrar("mke2fs")
    e2fsck = encontrar("e2fsck")
    debugfs = encontrar("debugfs")
    mkfs_fat = encontrar("mkfs.fat", "mkfs.vfat")
    fsck_fat = encontrar("fsck.fat", "fsck.vfat")
    destino.parent.mkdir(parents=True, exist_ok=True)
    creada = False
    try:
        with tempfile.TemporaryDirectory(prefix="t032-root-", dir=destino.parent) as tmp:
            tmp = Path(tmp)
            arbol = tmp / "root"
            for ruta in ("bin", "tmp", "dev/shm", "proc", "sys", "boot", "root", "mnt",
                         "usr/bin", "usr/sbin", "usr/local/pkg/cache", "sbin", "opt", "srv",
                         "run", "var/tmp", "var/log"):
                (arbol / ruta).mkdir(parents=True, exist_ok=True)
            shutil.copyfile(init, arbol / "bin/init")
            shutil.copyfile(shell, arbol / "bin/sh")
            (arbol / "bin/init").chmod(0o755)
            (arbol / "bin/sh").chmod(0o755)
            (arbol / "usr/local/semilla.txt").write_text("raiz minima nueva para T-032; no es v52 historica\n")
            fat, ext2 = tmp / "boot-fat32.img", tmp / "root-ext2.img"
            for path, sectores in ((fat, P2_SECTORES), (ext2, p3_sectores)):
                with path.open("xb") as f:
                    f.truncate(sectores * SECTOR)
            ejecutar([mkfs_fat, "-F", "32", "-n", "PORTIXBOOT", fat])
            ejecutar([fsck_fat, "-n", fat])
            ejecutar([mkfs_ext2, "-q", "-F", "-t", "ext2", "-b", "4096", "-I", "128",
                      "-L", "portix-root", "-O", "^resize_inode,^dir_index,^ext_attr",
                      "-E", "root_owner=0:0", "-d", arbol, ext2])
            ejecutar([e2fsck, "-fn", ext2])
            for nombre, esperado in (("init", sha_init), ("sh", sha_shell)):
                prueba = tmp / (nombre + ".extraido")
                print(f"[CMD] {debugfs} -R 'cat /bin/{nombre}' {ext2}", flush=True)
                with prueba.open("xb") as f:
                    subprocess.run([debugfs, "-R", f"cat /bin/{nombre}", str(ext2)], stdout=f, check=True)
                comprobar_archivo(prueba, esperado)
                print(f"[PASS] /bin/{nombre} ext2 idéntico: {esperado}", flush=True)
            with destino.open("xb") as f:
                creada = True
                f.truncate((P3_LBA + p3_sectores) * SECTOR)
                f.seek(0)
                f.write(crear_mbr((payload / "boot.bin").read_bytes(), p3_sectores))
            volcar(destino, payload / "stage2.bin", 1)
            volcar(destino, payload / "kernel.bin", KERNEL_LBA)
            volcar(destino, fat, P2_LBA)
            volcar(destino, ext2, P3_LBA)
            for nombre, origen, lba in (("FAT32", fat, P2_LBA), ("ext2", ext2, P3_LBA)):
                hash_fuente = sha256(origen)
                hash_destino = sha256_region(destino, lba * SECTOR, origen.stat().st_size)
                if hash_fuente != hash_destino:
                    raise RuntimeError(f"partición {nombre} no coincide byte a byte")
                print(f"[PASS] {nombre} copiado íntegro: {hash_fuente}", flush=True)
        with destino.open("rb") as f:
            mbr = f.read(SECTOR)
            boot = (payload / "boot.bin").read_bytes()
            if mbr[:446] != boot[:446] or mbr[510:] != boot[510:]:
                raise RuntimeError("el código o firma del MBR fueron modificados")
            for nombre, lba in (("stage2.bin", 1), ("kernel.bin", KERNEL_LBA)):
                fuente = (payload / nombre).read_bytes()
                f.seek(lba * SECTOR)
                if f.read(len(fuente)) != fuente:
                    raise RuntimeError(f"payload alterado: {nombre}")
        print(f"[PASS] MBR, stage2 y kernel v52 exactos; FAT32 y ext2 nuevos", flush=True)
        print(f"[RESULTADO] {destino} bytes={destino.stat().st_size} sha256={sha256(destino)}", flush=True)
        print("[AVISO] Rootfs e imagen nuevos, NO son la imagen histórica v52; no certifican b203.", flush=True)
    except BaseException:
        if creada:
            destino.unlink(missing_ok=True)
        raise


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--payload", type=Path, required=True)
    ap.add_argument("--init", type=Path, required=True)
    ap.add_argument("--sha-init", required=True)
    ap.add_argument("--sh", type=Path, required=True)
    ap.add_argument("--sha-sh", required=True)
    ap.add_argument("--output", type=Path, required=True)
    ap.add_argument("--raiz-mib", type=int, choices=(64, 2048), default=64,
                    help="64 MiB para control ligero; 2048 MiB iguala la geometría v52, no su contenido")
    args = ap.parse_args()
    try:
        crear(args.payload, args.init, args.sha_init, args.sh, args.sha_sh, args.output, args.raiz_mib)
    except (ValueError, OSError, RuntimeError, subprocess.CalledProcessError) as e:
        print(f"[FAIL] {type(e).__name__}: {e}", flush=True)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
