#!/usr/bin/env python3
"""Ubicación y aislamiento de imágenes del anfitrión (T-030)."""

import os
import shutil
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "build" / "dist"
RUN = DIST / "pruebas" / "run"
DISKS_SILICON = (
    ("nvme0", DIST / "pruebas" / "nvme.img", 64, b"PORTIX-NVME-SILICON-LBA0"),
    ("sata0", DIST / "pruebas" / "sata.img", 64, b"PORTIX-AHCI-SATA-LBA0"),
    ("usb0", DIST / "pruebas" / "usb.img", 16, b"PORTIX-XHCI-USB-LBA0"),
)


def inside_dist(path):
    """Sólo rutas reales bajo dist; rechaza escapes por '..' o enlaces."""
    try:
        # Si build o dist redirigen fuera del proyecto, no se crean imágenes allí.
        if DIST.resolve() != DIST:
            return False
        Path(path).expanduser().resolve().relative_to(DIST)
        return True
    except (ValueError, OSError, RuntimeError):
        return False


def copy_sparse(origin, destination, chunk=1 << 20):
    """[2.1.1] Copia byte a byte equivalente, pero sin escribir los trozos de
    ceros: quedan como huecos del sistema de archivos, que al leerse devuelven
    ceros. portix.img mide 2,1 GB y sólo ~60 MB no son ceros; la copia de cada
    pasada de la suite baja de ~7 s a ~3 s y el fsync posterior casi desaparece."""
    zero = bytes(chunk)
    with open(origin, "rb") as f, open(destination, "wb") as g:
        while True:
            b = f.read(chunk)
            if not b:
                break
            if b == zero[:len(b)]:
                g.seek(len(b), os.SEEK_CUR)
            else:
                g.write(b)
        g.truncate()  # fija el tamaño aunque la imagen acabe en ceros


def clone_file_range(origin, destination):
    """Clon byte a byte con copy_file_range: donde el sistema de archivos lo
    resuelve en servidor (JuiceFS) es un clon CoW instantáneo; donde copia de
    verdad o no lo soporta, devuelve False y el llamador usa copy_sparse."""
    if not hasattr(os, "copy_file_range"):
        return False
    try:
        with open(origin, "rb") as source, open(destination, "wb") as output:
            total = os.fstat(source.fileno()).st_size
            done = 0
            while done < total:
                written = os.copy_file_range(source.fileno(), output.fileno(), total - done)
                if written <= 0:
                    break
                done += written
            return done == total
    except OSError:
        return False


def private_copy(origin):
    """Copia aislada única en dist; si falla, elimina sólo el archivo creado."""
    origin = Path(origin)
    if not origin.is_file():
        raise FileNotFoundError(f"no existe la imagen de origen: {origin}")
    if not inside_dist(RUN):
        raise ValueError("el directorio de copia escapa de build/dist")
    RUN.mkdir(parents=True, exist_ok=True)
    fd, name = tempfile.mkstemp(prefix=f"portix-run-{os.getpid()}-", suffix=".img", dir=RUN)
    os.close(fd)
    try:
        copy_sparse(origin, name)
        return Path(name)
    except BaseException:
        try:
            os.unlink(name)
        except OSError:
            pass
        raise


def keep_exclusive(origin, destination):
    """Conserva una imagen sin sobrescribir un destino ya existente."""
    if not inside_dist(destination):
        raise ValueError("el destino debe estar dentro de build/dist")
    destination = Path(destination).expanduser().resolve()
    created = False
    try:
        with open(origin, "rb") as source, open(destination, "xb") as output:
            created = True
            shutil.copyfileobj(source, output, 8 * 1024 * 1024)
    except BaseException:
        if created:
            try:
                destination.unlink()
            except OSError:
                pass
        raise


def create_disk_pattern(path, mib, signature):
    """Crea el periférico sólo si no existe; nunca pisa datos desconocidos."""
    path = Path(path)
    if not inside_dist(path) or path.is_symlink():
        raise ValueError(f"disco fuera de build/dist o enlace: {path}")
    size = mib * 1024 * 1024
    if path.exists():
        if path.is_file() and path.stat().st_size == size:
            with path.open("rb") as f:
                if f.read(len(signature)) == signature:
                    return False
        raise FileExistsError(f"disco existente con contenido inesperado; no se sobrescribe: {path}")
    path.parent.mkdir(parents=True, exist_ok=True)
    sector = bytearray(512)
    sector[:len(signature)] = signature
    for i in range(64, 512):
        sector[i] = (i * 7 + 3) & 0xFF
    created = False
    try:
        with path.open("xb") as f:
            created = True
            f.write(sector)
            f.truncate(size)
    except BaseException:
        if created:
            try:
                path.unlink()
            except OSError:
                pass
        raise
    return True


# [T-090] Disco de prueba de mount(2): MBR con tres particiones, cada una con
# un mke2fs real del anfitrión. p1 ext2 «normal» (etiqueta y UUID fijos, con
# arbol/hola.txt), p2 ext4 (extents: EINVAL), p3 ext2 con huge_file, una
# ro_compat que el ext2 de Portix no mantiene (solo lectura automático).
T090_UUID = "0f9a3c1e-5b7d-4e21-9c4a-7d2e1b6f8a90"
T090_HELLO = "hola desde la ext2 de T-090\n"
T090_PARTITIONS = (
    # (lba, sectores, opciones de mke2fs)
    (2048, 16384, ["-t", "ext2", "-O", "none,sparse_super,large_file,filetype",
                   "-L", "PORTIX_T090", "-U", T090_UUID]),
    (18432, 8192, ["-t", "ext4", "-L", "PORTIX_T090_EXT4"]),
    (26624, 8192, ["-t", "ext2", "-O", "none,sparse_super,large_file,filetype,huge_file",
                   "-L", "PORTIX_T090_RO"]),
)
T090_MIB = 20


# [T-209] Namespace NVMe de 4096 B: MBR con las cuentas en bloques de 4096
# (como la deja una herramienta en un disco 4Kn) y en la partición 1 una ext2
# de bloques de 1 KiB, que Linux no monta en ese disco y Portix sí (el driver
# traduce a sectores de 512). Nuevo en cada pasada: las pruebas escriben.
T209_UUID = "2d09a7c4-1e3b-4f5a-8c6d-9b0e7f1a2c34"
T209_HELLO = "hola desde la ext2 de 1 KiB en un NVMe de 4 KiB (T-209)\n"
T209_MIB = 16
T209_BLOCK = 4096
T209_PARTITION = (256, 3840)  # (primer bloque de 4096, bloques): 1 MiB … 16 MiB

def search_mke2fs():
    return shutil.which("mke2fs") or next(
        (p for p in ("/sbin/mke2fs", "/usr/sbin/mke2fs") if os.path.exists(p)), None)


def create_disk_t090(directory=None):
    """Crea un disco nuevo (copia privada de cada pasada, en build/dist) y
    devuelve su ruta; None si no hay mke2fs. Las pruebas escriben en p1: cada
    pasada empieza del mismo estado."""
    import struct
    import subprocess
    mke2fs = search_mke2fs()
    if not mke2fs:
        return None
    directory = Path(directory or RUN)
    if not inside_dist(directory):
        raise ValueError("el disco de T-090 debe quedar dentro de build/dist")
    directory.mkdir(parents=True, exist_ok=True)
    fd, name = tempfile.mkstemp(prefix=f"t090-{os.getpid()}-", suffix=".img", dir=directory)
    os.close(fd)
    path = Path(name)
    try:
        with open(path, "r+b") as f:
            f.truncate(T090_MIB * 1024 * 1024)
            mbr = bytearray(512)
            mbr[:16] = b"PORTIX-T090-MBR\0"
            mbr[440:444] = b"T090"
            for i, (lba, n, _) in enumerate(T090_PARTITIONS):
                o = 0x1BE + 16 * i
                mbr[o + 4] = 0x83
                mbr[o + 8:o + 16] = struct.pack("<II", lba, n)
            mbr[510:512] = b"\x55\xaa"
            f.seek(0)
            f.write(mbr)
        with tempfile.TemporaryDirectory(prefix="t090-arbol-") as tree:
            os.makedirs(os.path.join(tree, "arbol"))
            with open(os.path.join(tree, "arbol", "hola.txt"), "w", encoding="utf-8") as h:
                h.write(T090_HELLO)
            for i, (lba, n, options) in enumerate(T090_PARTITIONS):
                extra = ["-d", tree] if i == 0 else []
                cmd = [mke2fs, "-q", "-F", "-b", "1024", "-I", "256", *options, *extra,
                       "-E", f"offset={lba * 512},root_owner=0:0", str(path), str(n // 2)]
                r = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
                if r.returncode != 0:
                    raise RuntimeError(f"mke2fs de la particion {i + 1} fallo: {r.stderr.strip()[:300]}")
        return path
    except BaseException:
        try:
            path.unlink()
        except OSError:
            pass
        raise


def create_disk_t209(directory=None):
    """Crea el disco del namespace de 4 KiB (copia privada en build/dist) y
    devuelve su ruta; None si no hay mke2fs."""
    import struct
    import subprocess
    mke2fs = search_mke2fs()
    if not mke2fs:
        return None
    directory = Path(directory or RUN)
    if not inside_dist(directory):
        raise ValueError("el disco de T-209 debe quedar dentro de build/dist")
    directory.mkdir(parents=True, exist_ok=True)
    fd, name = tempfile.mkstemp(prefix=f"t209-{os.getpid()}-", suffix=".img", dir=directory)
    os.close(fd)
    path = Path(name)
    ini, n = T209_PARTITION
    try:
        with open(path, "r+b") as f:
            f.truncate(T209_MIB * 1024 * 1024)
            mbr = bytearray(512)
            mbr[:16] = b"PORTIX-T209-4KN\0"
            mbr[440:444] = b"T209"
            mbr[0x1BE + 4] = 0x83
            mbr[0x1BE + 8:0x1BE + 16] = struct.pack("<II", ini, n)
            mbr[510:512] = b"\x55\xaa"
            f.seek(0)
            f.write(mbr)
        with tempfile.TemporaryDirectory(prefix="t209-arbol-") as tree:
            os.makedirs(os.path.join(tree, "arbol"))
            with open(os.path.join(tree, "arbol", "hola.txt"), "w", encoding="utf-8") as h:
                h.write(T209_HELLO)
            kib = n * T209_BLOCK // 1024
            cmd = [mke2fs, "-q", "-F", "-t", "ext2", "-b", "1024", "-I", "256",
                   "-O", "none,sparse_super,large_file,filetype", "-L", "PORTIX_T209", "-U", T209_UUID,
                   "-d", tree, "-E", f"offset={ini * T209_BLOCK},root_owner=0:0", str(path), str(kib)]
            r = subprocess.run(cmd, capture_output=True, text=True, timeout=60)
            if r.returncode != 0:
                raise RuntimeError(f"mke2fs del disco de T-209 fallo: {r.stderr.strip()[:300]}")
        return path
    except BaseException:
        try:
            path.unlink()
        except OSError:
            pass
        raise


# [T-105, lote 5] Disco GPT de prueba: el kernel lo ve como el namespace 3 del
# NVMe (/dev/nvme0n3). MBR protectora (una entrada 0xEE sobre todo el disco) y
# GPT primaria y de respaldo con sus CRC32, como las deja una herramienta. Se
# usan las entradas 1 y 5 y las 2-4 quedan vacías: una MBR no puede tener una
# primaria 5 y, si el kernel leyera la MBR en vez de la GPT, saldría una sola
# partición desde el LBA 1. Cada partición lleva una firma en su primer sector
# («…-START») y otra en el último («…-END»); justo detrás de la 5 hay una marca
# que su nodo no debe dejar ver. Solo se lee: no hace falta mke2fs.
T105_GPT_MIB = 4
T105_GPT_ENTRY_COUNT = 128
T105_GPT_ENTRY_SIZE = 128
# (índice de la entrada, primer LBA, sectores, firma)
T105_GPT_PARTITIONS = (
    (0, 2048, 2048, b"PORTIX-T105-GPT-P1"),
    (4, 4096, 128, b"PORTIX-T105-GPT-P5"),
)
T105_GPT_OUTSIDE = b"PORTIX-T105-GPT-OUTSIDE"
T105_GPT_DISK_GUID = "6c1f0d2e-7a3b-4c59-9e10-5b2d8f4a1c73"
LINUX_FILESYSTEM_GUID = "0fc63daf-8483-4772-8e79-3d69d8477de4"


def build_t105_gpt_image():
    """Bytes del disco GPT de prueba (determinista: mismos bytes en cada pasada)."""
    import struct
    import uuid
    import zlib
    sector = 512
    sectors = T105_GPT_MIB * 1024 * 1024 // sector
    entry_sectors = T105_GPT_ENTRY_COUNT * T105_GPT_ENTRY_SIZE // sector
    first_usable = 2 + entry_sectors
    last_usable = sectors - 2 - entry_sectors
    image = bytearray(sectors * sector)

    protective = bytearray(sector)
    o = 0x1BE
    protective[o + 1:o + 4] = b"\x00\x02\x00"          # CHS del LBA 1
    protective[o + 4] = 0xEE
    protective[o + 5:o + 8] = b"\xff\xff\xff"
    protective[o + 8:o + 16] = struct.pack("<II", 1, min(sectors - 1, 0xFFFFFFFF))
    protective[510:512] = b"\x55\xaa"
    image[0:sector] = protective

    entries = bytearray(T105_GPT_ENTRY_COUNT * T105_GPT_ENTRY_SIZE)
    for slot, first, count, signature in T105_GPT_PARTITIONS:
        o = slot * T105_GPT_ENTRY_SIZE
        entries[o:o + 16] = uuid.UUID(LINUX_FILESYSTEM_GUID).bytes_le
        entries[o + 16:o + 32] = uuid.uuid5(uuid.NAMESPACE_URL, f"portix-t105-gpt-{slot + 1}").bytes_le
        entries[o + 32:o + 48] = struct.pack("<QQ", first, first + count - 1)
        name = f"portix-t105-p{slot + 1}".encode("utf-16-le")
        entries[o + 56:o + 56 + len(name)] = name
        assert first_usable <= first and first + count - 1 <= last_usable
        # Escrituras de tamaño exacto: una asignación por slices de distinta longitud
        # cambiaría el tamaño del bytearray (y con él el disco entero).
        head = signature + b"-START"
        tail = signature + b"-END"
        image[first * sector:first * sector + len(head)] = head
        last = (first + count - 1) * sector
        image[last:last + len(tail)] = tail
    entries_crc = zlib.crc32(entries)

    def header(current, backup, entries_lba):
        h = bytearray(92)
        struct.pack_into("<8sIIIIQQQQ16sQIII", h, 0, b"EFI PART", 0x00010000, 92, 0, 0,
                         current, backup, first_usable, last_usable,
                         uuid.UUID(T105_GPT_DISK_GUID).bytes_le, entries_lba,
                         T105_GPT_ENTRY_COUNT, T105_GPT_ENTRY_SIZE, entries_crc)
        struct.pack_into("<I", h, 16, zlib.crc32(h))
        return bytes(h)

    backup_entries = sectors - 1 - entry_sectors
    image[sector:sector + 92] = header(1, sectors - 1, 2)
    image[2 * sector:2 * sector + len(entries)] = entries
    image[backup_entries * sector:backup_entries * sector + len(entries)] = entries
    image[(sectors - 1) * sector:(sectors - 1) * sector + 92] = header(sectors - 1, 1, backup_entries)

    slot, first, count, _ = T105_GPT_PARTITIONS[-1]
    outside = (first + count) * sector
    # La marca no puede crecer más allá del disco (el MBR protector cubre `sectors - 1`).
    assert outside + len(T105_GPT_OUTSIDE) <= len(image)
    image[outside:outside + len(T105_GPT_OUTSIDE)] = T105_GPT_OUTSIDE
    return bytes(image)


def create_t105_gpt_disk(directory=None):
    """Escribe el disco GPT de prueba (copia privada de la pasada, en build/dist)
    y devuelve su ruta."""
    directory = Path(directory or RUN)
    if not inside_dist(directory):
        raise ValueError("el disco GPT de T-105 debe quedar dentro de build/dist")
    directory.mkdir(parents=True, exist_ok=True)
    fd, name = tempfile.mkstemp(prefix=f"t105-gpt-{os.getpid()}-", suffix=".img", dir=directory)
    path = Path(name)
    try:
        with os.fdopen(fd, "wb") as f:
            f.write(build_t105_gpt_image())
        return path
    except BaseException:
        try:
            path.unlink()
        except OSError:
            pass
        raise
