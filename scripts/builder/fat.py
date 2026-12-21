"""FAT32 en Python puro (pyfatfs): la ESP, la raíz en RAM y sus comprobaciones.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import os, shutil, struct, subprocess, sys, glob, importlib
from pathlib import Path
from .config import (EFIBIN, ESP_ISO_MARGEN, ESP_ISO_MARGEN_MAX, ESP_SIZE_MB, EXT2_PART_IMG,
                     FAT16_MIN_SECTORES, HELLO_ELF, KERNELBIN, ROOTFS_PADDING_FAT_PATH, ROOTFS_PXR,
                     iso_rootfs, rootfs_pack)
from .common import human, log
from .reproducible import _fat_fecha_fija, _volumen_id_estable


def _tramos_con_datos(f, tam):
    """Tramos [ini, fin) del fichero que no son huecos (SEEK_DATA/SEEK_HOLE)."""
    fd = f.fileno()
    if not hasattr(os, "SEEK_DATA"):
        return [(0, tam)]
    tramos, pos = [], 0
    try:
        while pos < tam:
            try:
                ini = os.lseek(fd, pos, os.SEEK_DATA)
            except OSError:
                break                       # ENXIO: no quedan datos
            fin = os.lseek(fd, ini, os.SEEK_HOLE)
            tramos.append((ini, min(fin, tam)))
            pos = fin
    except OSError:
        return [(0, tam)]
    return tramos


def _empaquetar_raiz_ram():
    """[ISO-RAIZ] Empaqueta la raiz ext2 final (con bash/nano) para las ISO.

    Al arrancar desde CD no hay disco con la raiz: sin esto la ISO arrancaba
    en MODO DEGRADADO, sin /bin/init ni bash. El cargador (stage2 o UEFI) deja
    este blob en RAM y el nucleo lo monta como raiz (drivers/storage/ramdisk.rs).

    Formato PXRDISK1: cabecera de 4 KiB, indice u32 de los bloques de 4 KiB que
    no son todo ceros y esos bloques; la raiz de 2 GiB ocupa asi lo que tiene
    escrito (~40 MiB) y el resto se lee como ceros. [T-239] Version 2: los
    bloques van en trozos comprimidos con zstd (~12 MiB); ver rootfs_pack.py.
    """
    if not EXT2_PART_IMG.exists():
        log("[WARN]  sin particion ext2: las ISO arrancaran sin raiz (modo degradado)")
        ROOTFS_PXR.unlink(missing_ok=True)
        return None
    BS = 4096
    cero = bytes(BS)
    tam = EXT2_PART_IMG.stat().st_size
    logicos = tam // BS
    indice, bloques = [], []
    with open(EXT2_PART_IMG, "rb") as f:
        for ini, fin in _tramos_con_datos(f, tam):
            b0, b1 = ini // BS, min((fin + BS - 1) // BS, logicos)
            f.seek(b0 * BS)
            for b in range(b0, b1):
                blk = f.read(BS)
                if len(blk) == BS and blk != cero:
                    indice.append(b)
                    bloques.append(blk)
    n = len(indice)
    blob = rootfs_pack.pack(logicos, indice, bloques)
    ROOTFS_PXR.write_bytes(blob)
    log(f"[OK]    rootfs.pxr — raiz ext2 para las ISO: {tam // 1048576} MiB logicos, "
        f"{n} bloques con datos ({n * BS // 1048576} MiB), zstd {rootfs_pack.ZSTD_LEVEL} en trozos "
        f"de {rootfs_pack.BLOCKS_PER_CHUNK * BS // 1024} KiB ({human(ROOTFS_PXR)})")
    return ROOTFS_PXR


def _check_contiguous_in_fat(img, directory83, name83):
    """[ISO-RAIZ] El cargador UEFI lee KERNEL.BIN y ROOTFS.PXR como un tramo
    contiguo desde su primer cluster: se verifica la cadena FAT de verdad.
    [T-239] FAT16 (ESP de la ISO) o FAT32 (ESP de portix.img): iso_rootfs.fat_file_extent."""
    with open(img, "rb") as f:
        try:
            extent = iso_rootfs.fat_file_extent(f, 0, directory83, name83)
        except RuntimeError as error:
            raise RuntimeError(f"{name83!r} no encontrado en el ESP {img}: {error}") from error
    if not extent.contiguous:
        raise RuntimeError(f"{name83.decode()} no es contiguo en {img}: el cargador UEFI no podria leerlo")


# ─────────────────────────────────────────────────────────────────────────────
# FAT32 Python-puro  (pyfatfs)
# ─────────────────────────────────────────────────────────────────────────────

def _pyfatfs_pip_install():
    """Intenta instalar pyfatfs con pip probando distintos flag sets.

    Orden de intentos:
      1. Sin flags         — funciona en Windows y venvs.
      2. --user            — funciona en Linux sin externally-managed.
      3. --break-system-packages          — necesario en Debian/Ubuntu/Fedora
                                            modernos (PEP 668).
      4. --break-system-packages --user   — último recurso.

    Devuelve True si algún intento tuvo éxito.
    """
    base = [sys.executable, "-m", "pip", "install", "pyfatfs", "setuptools<70",
            "--quiet", "--disable-pip-version-check"]
    flag_sets = [
        [],
        ["--user"],
        ["--break-system-packages"],
        ["--break-system-packages", "--user"],
    ]
    for flags in flag_sets:
        try:
            r = subprocess.run(base + flags, capture_output=True, text=True, timeout=300)
            if r.returncode == 0:
                return True
            log(f"  [DEPS] pip {' '.join(flags) or '(sin flags)'} -> rc={r.returncode}")
        except Exception as e:
            log(f"  [DEPS] pip error ({flags}): {e}")
    return False


def _pyfatfs_try_import():
    """Intenta el import directo. Devuelve (PyFat, PyFatFS) o None."""
    try:
        from pyfatfs.PyFat import PyFat
        from pyfatfs.PyFatFS import PyFatFS
        return PyFat, PyFatFS
    except (ImportError, ModuleNotFoundError):
        return None


def _pyfatfs_bridge_search():
    """Busca pyfatfs en otros intérpretes Python del sistema.

    Si lo encuentra, agrega su site-packages a sys.path (bridge) e intenta
    el import. Devuelve (PyFat, PyFatFS) o None.
    """
    candidates = []

    def add(p):
        if p and p not in candidates and Path(p).is_file():
            candidates.append(p)

    # PATH: nombres comunes
    for name in ("python3", "python", "py"):
        add(shutil.which(name))

    # Windows: py launcher
    if sys.platform == "win32":
        py = shutil.which("py")
        if py:
            try:
                out = subprocess.run([py, "-0p"], capture_output=True, text=True, timeout=10)
                for line in out.stdout.splitlines():
                    for tok in line.split():
                        if tok.lower().endswith("python.exe") and Path(tok).is_file():
                            add(tok)
            except Exception:
                pass
        for pat in [
            r"C:\Python*\python.exe",
            r"C:\Program Files\Python*\python.exe",
            r"C:\Program Files (x86)\Python*\python.exe",
            os.path.expandvars(r"%LOCALAPPDATA%\Programs\Python\Python*\python.exe"),
        ]:
            for m in glob.glob(pat):
                add(m)

    # Linux/Mac: rutas típicas
    for pat in ["/usr/bin/python3*", "/usr/local/bin/python3*",
                "/opt/*/bin/python3*",
                str(Path.home() / ".pyenv/versions/*/bin/python3*")]:
        for m in glob.glob(pat):
            add(m)

    for exe in candidates:
        # No probar el intérprete actual (ya falló)
        try:
            if Path(exe).resolve() == Path(sys.executable).resolve():
                continue
        except Exception:
            pass

        try:
            probe = [exe, "-c",
                     "import pyfatfs, os; "
                     "print(os.path.abspath("
                     "os.path.join(os.path.dirname(pyfatfs.__file__), os.pardir)))"]
            r = subprocess.run(probe, capture_output=True, text=True, timeout=20)
            if r.returncode != 0:
                continue
            site_dir = r.stdout.strip().splitlines()[-1]
            if not site_dir or not Path(site_dir).is_dir():
                continue
            if site_dir not in sys.path:
                sys.path.insert(0, site_dir)
            importlib.invalidate_caches()
            result = _pyfatfs_try_import()
            if result:
                log(f"  [DEPS] pyfatfs localizado en {exe} -> {site_dir}")
                return result
            # Si el import sigue fallando, deshacer para no contaminar sys.path
            sys.path.remove(site_dir)
        except Exception:
            continue

    return None


def _check_pyfatfs():
    """Garantiza que PyFat y PyFatFS sean importables. Siempre devuelve
    (PyFat, PyFatFS) o termina el proceso con sys.exit(1).

    Estrategia:
      1. Import directo  — pyfatfs ya instalado en el intérprete actual.
      2. Bridge search   — busca en otros Pythons del sistema y hace
                           sys.path bridge si lo encuentra.
      3. pip install     — intenta instalar con 4 combinaciones de flags
                           (cubre Windows, venvs, Linux con PEP 668).
      4. Fallo explícito — mensaje claro con instrucción manual.
    """
    # 1. Import directo
    result = _pyfatfs_try_import()
    if result:
        return result

    log("[WARN]  pyfatfs no disponible en el intérprete actual, buscando alternativas...")

    # 2. Bridge: otro Python del sistema que ya lo tenga
    result = _pyfatfs_bridge_search()
    if result:
        return result

    # 3. pip install con fallback de flags
    log("[INFO]  Instalando pyfatfs con pip...")
    if _pyfatfs_pip_install():
        importlib.invalidate_caches()
        result = _pyfatfs_try_import()
        if result:
            log("[OK]    pyfatfs instalado correctamente")
            return result

    # 4. Fallo
    log("[ERROR] pyfatfs no disponible y no se pudo instalar/localizar.")
    log("        Instala manualmente:")
    log("          python3 -m pip install -r requirements-dev.txt")
    log("          python3 -m pip install -r requirements-dev.txt --break-system-packages   (Linux moderno)")
    sys.exit(1)


def _fat_mkdir(fs, path):
    parts = [p for p in path.strip("/").split("/") if p]
    current = "/"
    for part in parts:
        current = current.rstrip("/") + "/" + part
        if not fs.isdir(current):
            fs.makedir(current, recreate=True)
            log(f"  FAT mkdir {current}")

def _fat_copy(fs, src, dst):
    data = src.read_bytes()
    with fs.openbin(dst, "w") as f: f.write(data)
    log(f"  FAT copy {src.name} -> {dst}  ({len(data)} bytes)")

def _fat_usage(img):
    """[T-235] (bytes por cluster, clusters de datos, clusters libres) de una FAT16 o FAT32, leídos
    del BPB y de la primera FAT, no de lo que diga la biblioteca."""
    with open(img, "rb") as f:
        geometry = iso_rootfs.read_fat_geometry(f.read(512))
        f.seek(geometry.fat_offset)
        entries = iso_rootfs.fat_entries(geometry, f.read(geometry.fat_size))
    free = sum(1 for entry in entries[2:geometry.cluster_count + 2] if entry == 0)
    return geometry.cluster_size, geometry.cluster_count, free


def _mkfs_esp(PyFat, out_img, size_bytes, fat16=False):
    """FAT32 para la ESP de portix.img; [T-239] FAT16 para la de la ISO (ver `_align_fat16_data`)."""
    with open(out_img, "wb") as f: f.truncate(size_bytes)
    fat = PyFat()
    fat.mkfs(str(out_img), fat_type=PyFat.FAT_TYPE_FAT16 if fat16 else PyFat.FAT_TYPE_FAT32, size=size_bytes,
             label="EFI", volume_id=_volumen_id_estable("EFI"))
    fat.close()
    if fat16:
        _align_fat16_data(out_img)


def _align_fat16_data(img):
    """[T-239] La ESP de la ISO es FAT16: FAT32 exige 65 525 clusters (32,5 MiB como poco) y, con
    la raíz comprimida, la mitad de la imagen serían ceros. El arranque BIOS lee ROOTFS.PXR por
    sectores de CD (T-236), pero pyfatfs deja la región de datos de una FAT16 512 bytes después de
    un sector de CD (1 reservado + 2 FAT + 32 de directorio raíz), con clusters de 1 o 2 KiB: no
    habría relleno que la alineara. Con el volumen recién formateado (vacío), se suben los
    sectores reservados lo justo y se desplazan las FAT y el directorio raíz detrás."""
    with open(img, "r+b") as f:
        boot = bytearray(f.read(512))
        geometry = iso_rootfs.read_fat_geometry(bytes(boot))
        if geometry.bits != 16:
            raise RuntimeError(f"[T-239] la ESP de la ISO salió FAT{geometry.bits}, no FAT16")
        shift = -geometry.data_offset % iso_rootfs.CD_SECTOR
        if shift == 0:
            return
        f.seek(geometry.fat_offset)
        metadata = f.read(geometry.data_offset - geometry.fat_offset)
        reserved = struct.unpack_from("<H", boot, 14)[0] + shift // geometry.bytes_per_sector
        struct.pack_into("<H", boot, 14, reserved)
        f.seek(0)
        f.write(boot)
        f.write(bytes(geometry.data_offset + shift - 512))
        f.seek(geometry.fat_offset + shift)
        f.write(metadata)
    with open(img, "rb") as f:
        aligned = iso_rootfs.read_fat_geometry(f.read(512))
    if aligned.bits != 16 or aligned.data_offset % iso_rootfs.CD_SECTOR:
        raise RuntimeError("[T-239] no se pudo alinear la región de datos de la FAT16 a un sector de CD")


def _tam_esp_iso(PyFat, out_img, tamanos):
    """[T-235] Tamaño de la FAT de la ISO: el menor número de MiB en el que caben los ficheros
    (cada uno redondeado a clusters, más los directorios) con ESP_ISO_MARGEN libre, y al menos
    lo que FAT32 exige. Se formatea de prueba (solo escribe el BPB y las FAT) y se mide; no se
    estima a partir de la fórmula de la biblioteca."""
    mib = 1 << 20
    minimo = FAT16_MIN_SECTORES * 512
    size = max(minimo, -(-(sum(tamanos) + ESP_ISO_MARGEN) // mib) * mib)
    for _ in range(16):
        _mkfs_esp(PyFat, out_img, size, fat16=True)
        csize, clusters, _libres = _fat_usage(out_img)
        # 4 directorios (raíz, EFI, EFI/BOOT, PORTIX) de 2 clusters como mucho cada uno
        necesarios = sum(-(-t // csize) for t in tamanos) + 8
        libre = (clusters - necesarios) * csize
        if libre < ESP_ISO_MARGEN:
            size += -(-(ESP_ISO_MARGEN - libre) // mib) * mib
        elif libre >= ESP_ISO_MARGEN + mib and size - mib >= minimo:
            size -= ((libre - ESP_ISO_MARGEN) // mib) * mib
        else:
            return size
    raise RuntimeError("[T-235] no se encontró un tamaño estable para la FAT de la ISO")


def _rootfs_offset_in_esp(esp_img):
    with open(esp_img, "rb") as f:
        return iso_rootfs.fat_file_extent(f, 0, iso_rootfs.FAT_ROOTFS_DIR, iso_rootfs.FAT_ROOTFS_NAME).offset


ROOTFS_ALIGNMENT_ATTEMPTS = 4


def _build_esp_fat32(out_img, raiz_ram=None):
    """ESP FAT32 con BOOTX64.EFI y el kernel. Con `raiz_ram` (solo las ISO)
    lleva tambien \\PORTIX\\ROOTFS.PXR, la raiz ext2 que carga el cargador UEFI.

    [T-236] ROOTFS.PXR tiene que empezar en un sector de CD (2048 B) de efi.img:
    el arranque BIOS de la ISO la lee de ahí con INT 13h. Los clusters son de
    512 B, así que si cae a mitad de sector se rehace la FAT con un fichero de
    relleno (`ROOTFS_PADDING_FAT_PATH`) delante, del tamaño que falta."""
    if raiz_ram is None:
        _write_esp_fat32(out_img, None, 0)
        return
    padding = 0
    for _attempt in range(ROOTFS_ALIGNMENT_ATTEMPTS):
        _write_esp_fat32(out_img, raiz_ram, padding)
        misalignment = _rootfs_offset_in_esp(out_img) % iso_rootfs.CD_SECTOR
        if misalignment == 0:
            log(f"  [T-236] ROOTFS.PXR empieza en un sector de CD de efi.img (relleno: {padding} bytes)")
            return
        padding = (padding + iso_rootfs.CD_SECTOR - misalignment) % iso_rootfs.CD_SECTOR
        log(f"  [T-236] ROOTFS.PXR empieza {misalignment} bytes después de un sector de CD: "
            f"se rehace la FAT con {padding} bytes de relleno delante")
    raise RuntimeError("[T-236] no se pudo alinear ROOTFS.PXR a un sector de CD en efi.img")


def _write_esp_fat32(out_img, raiz_ram, rootfs_padding):
    PyFat, PyFatFS = _check_pyfatfs()
    _restaurar_fecha = _fat_fecha_fija()  # [T-010] fecha FAT constante
    size_bytes = ESP_SIZE_MB * 1024 * 1024
    if raiz_ram is not None:
        tamanos = [EFIBIN.stat().st_size, KERNELBIN.stat().st_size, raiz_ram.stat().st_size,
                   len(b"\\EFI\\BOOT\\BOOTX64.EFI\r\n")] + [HELLO_ELF.stat().st_size] * 4
        if rootfs_padding:
            tamanos.append(rootfs_padding)
        size_bytes = _tam_esp_iso(PyFat, out_img, tamanos)
    _mkfs_esp(PyFat, out_img, size_bytes, fat16=raiz_ram is not None)
    log(f"  FAT{16 if raiz_ram is not None else 32} formateada (label=EFI, {size_bytes / 1048576:.0f} MB)")
    fs = PyFatFS(str(out_img), encoding="utf-8")
    try:
        _fat_mkdir(fs, "/EFI")
        _fat_mkdir(fs, "/EFI/BOOT")
        _fat_mkdir(fs, "/PORTIX")
        _fat_copy(fs, EFIBIN,    "/EFI/BOOT/BOOTX64.EFI")
        _fat_copy(fs, KERNELBIN, "/PORTIX/KERNEL.BIN")
        for dst in ["/sh", "/hello", "/echo", "/ls"]:
            _fat_copy(fs, HELLO_ELF, f"/PORTIX{dst}")
        with fs.open("/startup.nsh", "wb") as f:
            f.write(b"\\EFI\\BOOT\\BOOTX64.EFI\r\n")
        if rootfs_padding:
            with fs.openbin(ROOTFS_PADDING_FAT_PATH, "w") as f:
                f.write(b"\0" * rootfs_padding)
        if raiz_ram is not None:
            _fat_copy(fs, raiz_ram, "/PORTIX/ROOTFS.PXR")
    finally:
        fs.close()
        _restaurar_fecha()  # [T-010] devuelve DosDateTime a la libreria original
    _check_contiguous_in_fat(out_img, b"PORTIX     ", b"KERNEL  BIN")
    if raiz_ram is not None:
        _check_contiguous_in_fat(out_img, b"PORTIX     ", b"ROOTFS  PXR")
        log("  ESP: KERNEL.BIN y ROOTFS.PXR contiguos (verificado en la FAT)")
        csize, _clusters, libres = _fat_usage(out_img)
        libre = libres * csize
        if not ESP_ISO_MARGEN <= libre <= ESP_ISO_MARGEN_MAX:
            raise RuntimeError(f"[T-235] la FAT de la ISO deja {libre} bytes libres; tienen que ser "
                               f"entre {ESP_ISO_MARGEN} y {ESP_ISO_MARGEN_MAX}")
        log(f"  ESP de la ISO: {size_bytes} bytes, {libre} libres (margen de T-235)")
