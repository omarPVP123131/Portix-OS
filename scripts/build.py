#!/usr/bin/env python3
# scripts/build.py — PORTIX Build System v5.3
#
# Imágenes que produce (2.1.0, en build/dist/):
#
#   portix.img         Disco único BIOS+UEFI. MBR con stage1/stage2 y kernel en
#                      LBA 68; P2 = FAT32 tipo 0xEF (ESP con BOOTX64.EFI y
#                      /PORTIX/KERNEL.BIN); P3 = raíz ext2.
#   portix.iso         Híbrida BIOS+UEFI (El Torito no-emul + entrada EFI) con
#                      la raíz en RAM (PXRDISK1). xorriso se invoca SIN
#                      -boot-info-table: la BIT (bytes 8-23 del boot image,
#                      que stage2 lee en 0x7C08-0x7C17) la escribe
#                      _parchear_bit(). Si xorriso falla, el build aborta; no
#                      hay respaldo raw.
#   portix.vdi/.vmdk   Conversión de portix.img para VirtualBox/VMware.
#   kernel.elf         Kernel con tablas de líneas (addr2line).
#
#   --persistence crea aparte build/dist/portix-persistent.img (PXPERS01) para
#   probar la persistencia de la ISO en QEMU; no forma parte de la release.
#
#   Eliminadas en 2.1.0: portix-uefi.{img,iso,vdi,vmdk}, portix-dual.img,
#   portix-ventoy-sim.img (y antes portix-vbox.iso).
#
#   Validación: QEMU (BIOS y UEFI, disco e ISO) en local y en la CI
#   (scripts/ci_arranque.py). VirtualBox y hardware físico no certificados.
#
# Heredado de v5.2:
#   [FIX-ALL-IMAGES]   main() siempre genera las cuatro imágenes.
#   [FIX-GP-DF]        ISRs con guardia valid==0 → VGA 0xB8000 fallback.

import math, os, shutil, struct, subprocess, sys, tempfile, time, shlex
import glob, importlib, re
from pathlib import Path
from datetime import datetime

sys.path.insert(0, str(Path(__file__).resolve().parent))
import toolchain as _toolchain  # noqa: E402  [T-219] nightly fijado en rust-toolchain.toml
import iso_rootfs  # noqa: E402  [T-236] una sola copia de la raíz en la ISO
import boot_zone  # noqa: E402  [T-238] zona de arranque de `install` sin copias del núcleo
import rootfs_pack  # noqa: E402  [T-239] raíz de la ISO comprimida con zstd (PXRDISK1 v2)
import portix_note  # noqa: E402  [T-058] la build rechaza nativos sin la nota ELF Portix
sys.path.pop(0)
TOOLCHAIN = _toolchain.mas()      # "+" y el canal de rust-toolchain.toml

if __package__:
    from .rutas_imagenes import DISCOS_SILICIO, crear_disco_patron, dentro_de_dist
else:
    from rutas_imagenes import DISCOS_SILICIO, crear_disco_patron, dentro_de_dist

cargo_bin = Path.home() / ".cargo" / "bin"
if cargo_bin.exists():
    os.environ["PATH"] = f"{cargo_bin}{os.pathsep}{os.environ.get('PATH', '')}"

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8", errors="replace")

ROOT       = Path(__file__).resolve().parents[1]
BOOT_DIR   = ROOT / "boot"
EFI_DIR    = BOOT_DIR / "efi"
KERNEL_DIR = ROOT / "kernel"
BUILD      = ROOT / "build"
LOGS       = BUILD / "logs"
DIST       = BUILD / "dist"
IMAGENES_TRABAJO = DIST / ".trabajo"

# La imagen base de construcción y la copia distribuible son diferentes:
# create_raw() copia entre ellas; ambas permanecen dentro de build/dist/.
DISK_IMG   = IMAGENES_TRABAJO / "portix-base.img"
BOOTBIN    = BUILD / "boot.bin"
STAGE2BIN  = BUILD / "stage2.bin"
KERNELBIN  = BUILD / "kernel.bin"
ISROBJ     = BUILD / "isr.o"
TRAMPOLINBIN = BUILD / "smp_trampoline.bin"
EFIBIN     = BUILD / "BOOTX64.EFI"

PERSISTENT_DISK = DIST / "portix-persistent.img"
PERSISTENT_MB   = 2304   # raíz ext2 de 2048 MiB + cabecera y margen (persistence.rs)

# ── Imágenes de distribución (2.1.0: cuatro, todas BIOS+UEFI) ────────────────
# portix.img arranca en BIOS (MBR + stage2) y en UEFI (la FAT de arranque es
# una partición de sistema EFI, tipo 0xEF, con \EFI\BOOT\BOOTX64.EFI); la
# ISO es híbrida con la raíz en RAM; VDI y VMDK son portix.img convertida.
# Hasta 2.0.0 había además portix-uefi.{img,iso,vdi,vmdk}, portix-dual.img y
# portix-ventoy-sim.img: copias o variantes que el disco único hace innecesarias.
ISO_IMG      = DIST / "portix.iso"          # ISO híbrida BIOS+UEFI, raíz en RAM
VDI_IMG      = DIST / "portix.vdi"
VMDK_IMG     = DIST / "portix.vmdk"
RAW_COPY     = DIST / "portix.img"          # disco BIOS+UEFI
KERNEL_ELF   = DIST / "kernel.elf"          # núcleo con símbolos (gdb / addr2line)

BUILD_LOG  = LOGS / "build.log"
SERIAL_LOG = LOGS / "serial.log"
DEBUG_LOG  = LOGS / "debug.log"

STAGE2_SECTORS     = 64
KERNEL_LBA_START   = 68
KERNEL_PHYS_ADDR   = 0x00200000
KERNEL_MARGIN      = 64
DISK_MIN_MB        = 8
# ISO_BOOT_LOAD_SIZE ahora es dinámico basado en portix.img en _make_boot_cd_img()

ESP_SIZE_MB        = 64
# [T-235] La FAT de UEFI de la ISO mide lo que ocupan sus ficheros más este margen (y lo que pida
# FAT32), sin el mínimo de ESP_SIZE_MB: antes reservaba ficheros + 16 MB, con 64 MB como poco.
ESP_ISO_MARGEN       = 1 << 20
ROOTFS_PADDING_FAT_PATH = "/PORTIX/PAD.BIN"   # [T-236] alinea ROOTFS.PXR a un sector de CD
ESP_ISO_MARGEN_MAX   = 2 << 20   # check_repo (test_t235_esp_iso.py) falla si se pasa
# [T-239] La FAT de la ISO es FAT16 (FAT32 pide 65 525 clusters, 32,5 MiB como poco). pyfatfs no
# formatea FAT16 por debajo de 8400 sectores; y con más de 65 524 clusters ya no sería FAT16.
FAT16_MIN_SECTORES   = 8448

assert KERNEL_LBA_START % 4 == 0

DATA_PART_MB      = 64
DATA_PART_IMG     = IMAGENES_TRABAJO / "portix-data-part.img"
BOOT_PART_MB      = 33                                   # [CICLO 51 / L3c] FAT32 de ARRANQUE (/boot): cargador + nucleo; minimo (crece con el nucleo)
BOOT_PART_IMG     = IMAGENES_TRABAJO / "portix-boot-part.img"
EXT2_PART_MB      = 2048                                 # [CICLO 51 / L3] RAIZ ext2 real (rootfs completo); 384 desde b187: gcc+tcc+musl-dev+25 .deb no cabian en 256 (ENOSPC en coreutils); 1024 desde b191: OpenJDK 21 (199 MB) + python3 + gcc no cabian en 384 (ENOSPC al descargar el .deb de 42 MB); 2048 desde b204: rustc 1.85 (639 MB instalados) no cabia en 1024 junto a gcc+python3+java
COLA_AB_SECTORES  = 2048                                 # [2.1.1] 1 MiB tras P3 para el registro A/B (ab_slot.rs)
EXT2_PART_IMG     = IMAGENES_TRABAJO / "portix-ext2-part.img"
# [ISO-RAIZ] Raiz ext2 empaquetada (PXRDISK1) que las ISO llevan para arrancar
# con el sistema completo (bash, nano...) sin disco: ver _empaquetar_raiz_ram.
ROOTFS_PXR        = IMAGENES_TRABAJO / "rootfs.pxr"
EXT2_STAGING      = BUILD / "rootfs-ext2"                # arbol exportado de la FAT para `mke2fs -d`
# [2.1.0] Área de arranque de portix.img (sectores 0 .. inicio de la ext2) dentro
# de la propia raíz para la orden `install` del núcleo; desde T-238 sin copias
# del núcleo (scripts/boot_zone.py y kernel/src/drivers/storage/installer.rs).
HELLO_ELF         = BUILD / "hello.elf"
# El userland reemplaza hello.elf después de compilar el kernel. El fallback
# embebido necesita una entrada independiente y estable entre builds.
HELLO_KERNEL_ELF  = BUILD / "hello-kernel-fallback.elf"

TARGET_JSON_NAME = "x86_64-portix"
TARGET_JSON_PATH = KERNEL_DIR / f"{TARGET_JSON_NAME}.json"
TARGET_JSON_CONTENT = """{
  "llvm-target": "x86_64-unknown-none",
  "data-layout": "e-m:e-p270:32:32-p271:32:32-p272:64:64-i64:64-i128:128-f80:128-n8:16:32:64-S128",
  "arch": "x86_64",
  "target-endian": "little",
  "target-pointer-width": 64,
  "os": "none",
  "linker-flavor": "ld.lld",
  "linker": "rust-lld",
  "panic-strategy": "abort",
  "disable-redzone": true,
  "relocation-model": "static",
  "code-model": "kernel",
  "pre-link-args": {
    "ld.lld": ["-Tlinker.ld"]
  }
}"""

_OBJCOPY    = "objcopy"
_ISO_MODE   = "disk"
_ISO_METHOD = None
_t0 = time.monotonic()

# ─────────────────────────────────────────────────────────────────────────────
# Utilidades
# ─────────────────────────────────────────────────────────────────────────────

def log(msg):
    ts = datetime.now().strftime("%H:%M:%S.%f")[:-3]
    line = f"[{ts}] {msg}"; print(line)
    LOGS.mkdir(parents=True, exist_ok=True)
    open(BUILD_LOG, "a").write(line + "\n")

def step(name): log(f"=== {name}  ({time.monotonic()-_t0:.1f}s) ===")

def run(cmd, **kw):
    cmd = [str(c) for c in cmd]; log(f"  > {' '.join(cmd)}")
    r = subprocess.run(cmd, **kw)
    if r.returncode != 0: log(f"[ERROR] cod {r.returncode}"); sys.exit(r.returncode)
    return r

def run_safe(cmd, **kw):
    cmd = [str(c) for c in cmd]; log(f"  > {' '.join(cmd)}")
    r = subprocess.run(cmd, **kw)
    if r.returncode != 0: log(f"  [WARN] cod {r.returncode}"); return False
    return True

def win_to_msys2(p):
    if sys.platform != "win32": return str(p)
    s = str(p).replace("\\", "/")
    if len(s) >= 2 and s[1] == ":": s = "/" + s[0].lower() + s[2:]
    return s

def find_tool(*names):
    extra = []
    if sys.platform == "win32":
        for r in [r"C:\msys64", r"C:\msys32"]:
            for s in ["usr\\bin","mingw64\\bin","mingw32\\bin"]:
                d = r+"\\"+s
                if Path(d).is_dir(): extra.append(d)
    for n in names:
        p = shutil.which(n)
        if p: return p
        for b in extra:
            for e in ("",".exe",".EXE"):
                c = Path(b)/(n+e)
                if c.is_file(): return str(c)
    return None

def find_ovmf():
    candidates = [
        r"C:\Program Files\qemu\share\edk2-x86_64-code.fd",
        r"C:\Program Files\qemu\share\ovmf-x86_64.bin",
        r"C:\Program Files\qemu\share\OVMF.fd",
        r"C:\Program Files\qemu\OVMF.fd",
        r"C:\msys64\usr\share\ovmf\OVMF.fd",
        r"C:\msys64\mingw64\share\ovmf\OVMF.fd",
        r"C:\msys64\usr\share\qemu\OVMF.fd",
        "/usr/share/ovmf/OVMF.fd",
        "/usr/share/edk2/ovmf/OVMF_CODE.fd",
        "/usr/share/OVMF/OVMF.fd",
        "/usr/share/qemu/OVMF.fd",
        str(ROOT / "tools" / "OVMF.fd"),
        str(ROOT / "OVMF.fd"),
    ]
    for c in candidates:
        if Path(c).is_file(): return c
    return None

def sectors_of(p): return math.ceil(p.stat().st_size / 512)
def human(p):
    b = p.stat().st_size
    return f"{b/1048576:.1f} MB" if b >= 1048576 else f"{b//1024} KB"
def arg(n): return n in sys.argv
def arg_val(prefix):
    for a in sys.argv:
        if a.startswith(prefix+"="): return a.split("=",1)[1]
    return None

BUILD_HELP = """Uso: python3 scripts/build.py [opciones]

Construye el kernel, el userland y las imágenes de Portix OS. Sin --no-run,
la construcción termina arrancando QEMU.

Opciones:
  -h, --help             Muestra esta ayuda y sale sin construir.
  --clean                Elimina build/ y sale.
  --no-run               Construye sin arrancar QEMU.
  --no-iso               Omite las imágenes ISO.
  --no-vm                Omite las conversiones VDI/VMDK.
  --no-silicon           No añade dispositivos NVMe/AHCI/xHCI/HDA de QEMU.
  --mode=MODO            raw (defecto: portix.img en BIOS), uefi (portix.img
                         con OVMF), iso (portix.iso en BIOS) o iso-uefi.
  --vga=TIPO             Adaptador VGA de QEMU (defecto: std).
  --display=MODO         Display de QEMU; none/headless para salida serie.
  --persistence[=MB]     Crea o reutiliza build/dist/portix-persistent.img, un
                         disco de persistencia para la ISO (defecto 2304 MB),
                         y lo conecta a QEMU. Ver docs/BOOT.md.
  --sin-base             No inyecta bash/nano de Debian en la raiz ext2
                         (por defecto se inyectan; requiere red la 1.a vez).

Ejemplos:
  python3 scripts/build.py --no-run --no-vm --no-iso
  python3 scripts/build.py --mode=uefi --display=headless
  python3 scripts/build.py --mode=iso --persistence

Además de las imágenes deja build/dist/kernel.elf: el núcleo con símbolos,
para `gdb` o para traducir el RIP de un fallo (`addr2line -e kernel.elf RIP`).

Las opciones con valor usan la forma --opcion=valor.
"""

def _make_boot_cd_img(include_rootfs=True):
    """Boot image para El Torito no-emul: portix.img LBA 0 hasta fin de kernel.

    Incluye boot.bin (LBA 0), stage2.bin (LBA 1-64), gap (LBA 65-67),
    y kernel.bin (LBA 68+). Esto asegura que stage2 pueda leer el kernel
    desde CD via INT 13h/42h con LDA = BIT_BOOT_LBA + KERNEL_LBA/4,
    ya que los datos del kernel están en sectores CD consecutivos tras la
    boot image.

    [ISO-RAIZ] Tras el kernel, alineado a sector de CD (4 sectores de 512),
    va el blob PXRDISK1 con la raiz ext2: stage2 (`load_ramdisk_cd`) lo lee
    justo a continuacion del kernel y lo entrega al nucleo como modulo.

    [T-236] Solo en la ISO sin UEFI (`include_rootfs`): la dual lleva la raíz una
    vez, dentro de efi.img, y stage2 la lee de ahí (`_point_stage2_to_efi_rootfs`).
    """
    if not DISK_IMG.exists():
        log("[ERROR] portix.img no existe, no se puede crear boot_cd.img")
        sys.exit(1)
    ks = sectors_of(KERNELBIN)
    total_sectors = KERNEL_LBA_START + ks
    total_bytes = total_sectors * 512
    with open(DISK_IMG, "rb") as _f: raw = bytearray(_f.read(total_bytes))
    if include_rootfs and ROOTFS_PXR.exists():
        # El kernel se lee en sectores de CD de 2048 B: el blob empieza en el
        # siguiente sector de CD completo tras el kernel.
        alineado = (KERNEL_LBA_START + (ks + 3) // 4 * 4) * 512
        raw.extend(b"\0" * (alineado - len(raw)))
        raw.extend(ROOTFS_PXR.read_bytes())
        log(f"  Boot CD img: raiz ext2 PXRDISK1 en el byte {alineado} ({human(ROOTFS_PXR)})")
    log(f"  Boot CD img: {len(raw)}B (kernel en LBA {KERNEL_LBA_START}-{total_sectors-1})")
    return bytes(raw), total_sectors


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

# ─────────────────────────────────────────────────────────────────────────────
# GPT wrapper
# ─────────────────────────────────────────────────────────────────────────────

# ─────────────────────────────────────────────────────────────────────────────
# [T-010] REPRODUCIBILIDAD: fuentes de no determinismo neutralizadas
#
# Sin estas piezas, dos construcciones del mismo arbol producian imagenes
# distintas en ~8 KB (17 paginas): GUID aleatorios del GPT, mtimes del staging,
# UUID/hash_seed del ext2, hora de cada entrada FAT, serial de volumen FAT,
# marcas de tiempo del superbloque ext2, y claves/seriales/validez de la PKI.
# ─────────────────────────────────────────────────────────────────────────────

def _source_date_epoch() -> int:
    """[T-010] Instante de referencia reproducible (por defecto 2026-01-01 UTC)."""
    try:
        return int(os.environ.get("SOURCE_DATE_EPOCH", "1767225600"))
    except ValueError:
        return 1767225600


def _normalizar_mtimes(raiz, epoch: int) -> int:
    """[T-010] Fija mtime/atime de todo un arbol a `epoch`. Devuelve cuantos toco.

    `mke2fs -d` copia al inodo del volumen la marca de tiempo de cada fichero en el
    momento de la copia, asi que el staging heredaba la hora de la construccion.
    """
    tocados = 0
    try:
        raiz = Path(raiz)
        for ruta in [raiz] + sorted(raiz.rglob("*")):
            try:
                os.utime(ruta, (epoch, epoch), follow_symlinks=False)
                tocados += 1
            except (OSError, NotImplementedError):
                pass
    except Exception as exc:
        log(f"[WARN]  no se normalizaron mtimes: {exc}")
    return tocados


def _volumen_id_estable(etiqueta: str) -> int:
    """[T-010] Serial de volumen FAT derivado del nombre, no de la hora."""
    import hashlib as _h
    d = _h.sha256(("portix-vol:" + etiqueta).encode()).digest()
    v = int.from_bytes(d[:4], "big") & 0xFFFFFFFF
    return v or 1


def _fat_fecha_fija():
    """[T-010] Fija la fecha que `pyfatfs` escribe en cada entrada FAT.

    `DosDateTime.now()` mete la hora de la construccion en los campos de fecha de
    CADA fichero del userland, asi que dos construcciones del mismo arbol diferian
    en miles de bytes de la zona FAT. El parche es local a este proceso: no modifica
    la libreria instalada. Devuelve la funcion que restaura el comportamiento.
    """
    try:
        from pyfatfs.DosDateTime import DosDateTime
    except Exception:
        return lambda: None
    epoch = _source_date_epoch()
    originales = (DosDateTime.now, DosDateTime.fromtimestamp)
    from datetime import timezone as _tz
    fijo = DosDateTime(*datetime.fromtimestamp(epoch, _tz.utc).timetuple()[:6])

    def _now(*_a, **_k):
        return fijo

    def _fromtimestamp(*_a, **_k):
        return fijo

    DosDateTime.now = staticmethod(_now)
    DosDateTime.fromtimestamp = staticmethod(_fromtimestamp)

    def _restaurar():
        try:
            DosDateTime.now = originales[0]
            DosDateTime.fromtimestamp = originales[1]
        except Exception:
            pass
    return _restaurar


def _fechas_x509(epoch: int, dias: int = 3650):
    """[T-010] Par `-not_before`/`-not_after` fijo para los certificados del build."""
    from datetime import timezone as _tz, timedelta as _td
    fmt = "%Y%m%d%H%M%SZ"
    ini = datetime.fromtimestamp(epoch, _tz.utc)
    return ini.strftime(fmt), (ini + _td(days=dias)).strftime(fmt)


_OPENSSL = None  # [T-010] cache del binario de openssl


def _config_openssl():
    """[T-010] Configuracion minima para que `req -x509` respete `-set_serial`.

    Sin fichero de configuracion, `openssl req -x509` ignora `-set_serial` e inventa
    20 bytes aleatorios, asi que el serial de la CA cambiaba en cada construccion.
    """
    import tempfile as _tf
    if not hasattr(_config_openssl, "_ruta"):
        fd = _tf.NamedTemporaryFile("w", suffix=".cnf", delete=False)
        fd.write("[req]\ndistinguished_name=dn\nprompt=no\n[dn]\n")
        fd.close()
        _config_openssl._ruta = fd.name
    return _config_openssl._ruta


def _ruta_openssl() -> str:
    """[T-010] Binario de openssl a usar."""
    global _OPENSSL
    if _OPENSSL is None:
        _OPENSSL = shutil.which("openssl") or "openssl"
    return _OPENSSL




# ─────────────────────────────────────────────────────────────────────────────
# [T-010] PKI determinista: claves derivadas de semilla fija y firma RFC 6979
#
# `openssl genpkey`/`ecparam` usan el CSPRNG (clave distinta por construccion) y
# `x509 -req` firma ECDSA con nonce aleatorio (firma de longitud variable), asi que
# los PEM del almacen de pruebas cambiaban entre construcciones. Aqui la clave se
# deriva de una semilla fija y la firma se recalcula con el nonce determinista de
# RFC 6979. openssl sigue redactando el certificado: solo se reemplaza la firma.
# ─────────────────────────────────────────────────────────────────────────────

_P256_P = 0xFFFFFFFF00000001000000000000000000000000FFFFFFFFFFFFFFFFFFFFFFFF
_P256_A = _P256_P - 3
_P256_B = 0x5AC635D8AA3A93E7B3EBBD55769886BC651D06B0CC53B0F63BCE3C3E27D2604B
_P256_N = 0xFFFFFFFF00000000FFFFFFFFFFFFFFFFBCE6FAADA7179E84F3B9CAC2FC632551
_P256_GX = 0x6B17D1F2E12C4247F8BCE6E563A440F277037D812DEB33A0F4A13945D898C296
_P256_GY = 0x4FE342E2FE1A7F9B8EE7EB4A7C0F9E162BCE33576B315ECECBB6406837BF51F5


def _p256_sumar(p1, p2):
    """[T-010] Suma de puntos en P-256 (coordenadas afines)."""
    if p1 is None:
        return p2
    if p2 is None:
        return p1
    (x1, y1), (x2, y2) = p1, p2
    if x1 == x2 and (y1 + y2) % _P256_P == 0:
        return None
    if p1 == p2:
        lam = (3 * x1 * x1 + _P256_A) * pow(2 * y1, -1, _P256_P) % _P256_P
    else:
        lam = (y2 - y1) * pow(x2 - x1, -1, _P256_P) % _P256_P
    x3 = (lam * lam - x1 - x2) % _P256_P
    return (x3, (lam * (x1 - x3) - y1) % _P256_P)


def _p256_multiplicar(k, punto):
    """[T-010] Multiplicacion escalar en P-256 (doble y suma)."""
    resultado, base = None, punto
    while k:
        if k & 1:
            resultado = _p256_sumar(resultado, base)
        base = _p256_sumar(base, base)
        k >>= 1
    return resultado


def _rfc6979_nonce(clave_privada: int, mensaje: bytes) -> int:
    """[T-010] Nonce determinista de RFC 6979 (HMAC-SHA256, P-256)."""
    import hashlib as _h, hmac as _hm
    x = clave_privada.to_bytes(32, "big")
    h1 = _h.sha256(mensaje).digest()
    v, k = b"\x01" * 32, b"\x00" * 32
    k = _hm.new(k, v + b"\x00" + x + h1, _h.sha256).digest()
    v = _hm.new(k, v, _h.sha256).digest()
    k = _hm.new(k, v + b"\x01" + x + h1, _h.sha256).digest()
    v = _hm.new(k, v, _h.sha256).digest()
    while True:
        v = _hm.new(k, v, _h.sha256).digest()
        candidato = int.from_bytes(v, "big")
        if 1 <= candidato < _P256_N:
            return candidato
        k = _hm.new(k, v + b"\x00", _h.sha256).digest()
        v = _hm.new(k, v, _h.sha256).digest()


def _der_len(n: int) -> bytes:
    """[T-010] Longitud DER (forma corta o larga)."""
    if n < 0x80:
        return bytes([n])
    b = n.to_bytes((n.bit_length() + 7) // 8, "big")
    return bytes([0x80 | len(b)]) + b


def _der_entero(v: int) -> bytes:
    """[T-010] INTEGER DER con signo positivo."""
    b = v.to_bytes(max(1, (v.bit_length() + 7) // 8), "big")
    if b[0] & 0x80:
        b = b"\x00" + b
    return b"\x02" + _der_len(len(b)) + b


def _der_secuencia(cuerpo: bytes) -> bytes:
    """[T-010] SEQUENCE DER."""
    return b"\x30" + _der_len(len(cuerpo)) + cuerpo


def _firmar_p256(clave_privada: int, tbs: bytes) -> bytes:
    """[T-010] Firma DER (r,s) de `tbs` con ECDSA P-256 y nonce RFC 6979."""
    import hashlib as _h
    e = int.from_bytes(_h.sha256(tbs).digest(), "big")
    k = _rfc6979_nonce(clave_privada, tbs)
    punto = _p256_multiplicar(k, (_P256_GX, _P256_GY))
    r = punto[0] % _P256_N
    if r == 0:
        raise ValueError("nonce degenerado")
    s = (pow(k, -1, _P256_N) * (e + r * clave_privada)) % _P256_N
    if s > _P256_N // 2:
        s = _P256_N - s
    return _der_secuencia(_der_entero(r) + _der_entero(s))


def _d_de_semilla(semilla: str) -> int:
    """[T-010] Escalar P-256 asociado a una semilla fija."""
    import hashlib as _h
    return (int.from_bytes(_h.sha256(("portix-pki:" + semilla).encode()).digest(), "big")
            % (_P256_N - 1)) + 1


def _es_primo(n: int) -> bool:
    """[T-010] Miller-Rabin (bases fijas) para los primos de la CA RSA."""
    if n < 2:
        return False
    for p in (2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37):
        if n % p == 0:
            return n == p
    d, r = n - 1, 0
    while d % 2 == 0:
        d //= 2
        r += 1
    for a in (2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37):
        x = pow(a, d, n)
        if x in (1, n - 1):
            continue
        for _ in range(r - 1):
            x = x * x % n
            if x == n - 1:
                break
        else:
            return False
    return True


def _clave_fija(salida, semilla: str, curva: bool = False) -> bool:
    """[T-010] Deriva una clave TLS determinista a partir de una semilla fija.

    Material exclusivo del laboratorio (runners de QEMU): no protege nada fuera de
    la imagen de pruebas, pero deja de cambiar entre construcciones.
    """
    import hashlib as _h
    try:
        semilla_b = _h.sha256(("portix-pki:" + semilla).encode()).digest()
        # La identidad se decide por lo que PIDE el llamante (`curva=False`), no por el
        # nombre: "client-ed25519" no empieza por "ed" y salia P-256 mientras el
        # servidor mTLS esperaba Ed25519 (CertificateVerify ilegible).
        if not curva and "ed25519" in semilla:
            # Ed25519: PKCS#8 con la semilla de 32 bytes (RFC 8410).
            der = bytes.fromhex("302e020100300506032b657004220420") + semilla_b[:32]
            import base64 as _b64
            Path(salida).write_bytes(b"-----BEGIN PRIVATE KEY-----\n"
                                     + _b64.encodebytes(der)
                                     + b"-----END PRIVATE KEY-----\n")
            Path(salida).chmod(0o600)
            return True
        if curva:
            d = _d_de_semilla(semilla)
            # ECPrivateKey { version, privateKey, [0] { OID prime256v1 } }. El OID
            # importa: "2b8104000a" es secp256k1 y produce una clave que NO valida
            # con las firmas P-256 (fallo silencioso y dificil de ver).
            oid_curva = bytes([0x06, 0x08]) + bytes.fromhex("2a8648ce3d030107")
            interno = (bytes([0x02, 0x01, 0x01])
                       + bytes([0x04, 0x20]) + d.to_bytes(32, "big")
                       + bytes([0xA0 | 0]) + _der_len(len(oid_curva)) + oid_curva)  # [0] CONSTRUIDO
            der = bytes([0x30]) + _der_len(len(interno)) + interno
            # openssl no lee DER desde /dev/stdin: hace falta un fichero real.
            import tempfile as _tf
            with _tf.NamedTemporaryFile(suffix=".der", delete=False) as _tmp:
                _tmp.write(der)
                _ruta_der = _tmp.name
            r = subprocess.run([_ruta_openssl(), "ec", "-inform", "DER", "-in", _ruta_der,
                                "-out", str(salida)], capture_output=True)
            try:
                os.unlink(_ruta_der)
            except OSError:
                pass
            if r.returncode != 0:
                log(f"[WARN]  openssl rechazo la clave EC {Path(salida).name}: "
                    f"{r.stderr.decode('utf-8', 'replace').strip()[:160]}")
            return r.returncode == 0
        # RSA: dos primos fijos de 1024 bits -> modulo de 2048.
        primo = (1 << 1023) + 643
        while not _es_primo(primo):
            primo += 2
        d1 = primo
        primo += 2
        while not (_es_primo(primo) and primo != d1):
            primo += 2
        d2 = primo
        e, n = 65537, d1 * d2
        d = pow(e, -1, (d1 - 1) * (d2 - 1))
        cuerpo = (_der_entero(0) + _der_entero(n) + _der_entero(e) + _der_entero(d)
                  + _der_entero(d1) + _der_entero(d2) + _der_entero(d % (d1 - 1))
                  + _der_entero(d % (d2 - 1)) + _der_entero(pow(d2, -1, d1)))
        der = _der_secuencia(cuerpo)
        import base64 as _b64
        Path(salida).write_bytes(b"-----BEGIN RSA PRIVATE KEY-----\n"
                                 + _b64.encodebytes(der)
                                 + b"-----END RSA PRIVATE KEY-----\n")
        Path(salida).chmod(0o600)
        return True
    except Exception as exc:
        log(f"[WARN]  no se pudo derivar la clave {Path(salida).name}: {exc}")
        return False


def _refirmar_certificado_pem(ruta_pem, d: int) -> bool:
    """[T-010] Sustituye la firma de un certificado PEM por ECDSA determinista.

    openssl redacta el certificado (nombres, extensiones, SAN, AKI: todo lo que es
    facil equivocar a mano) pero firma con un nonce ALEATORIO, de modo que el mismo
    contenido daba PEM distintos en cada construccion. Aqui se copia el TBS tal cual
    lo emitio openssl y solo se recalcula la firma con RFC 6979, determinista por
    definicion. El certificado sigue siendo valido: cambia solo el nonce.
    """
    import base64 as _b64
    try:
        texto = Path(ruta_pem).read_text()
        ini = texto.index("-----BEGIN CERTIFICATE-----") + len("-----BEGIN CERTIFICATE-----")
        fin = texto.index("-----END CERTIFICATE-----")
        der = _b64.b64decode("".join(texto[ini:fin].split()))
        if not der or der[0] != 0x30:
            return False

        def _tlv(b, pos):
            """(inicio del CONTENIDO, longitud) del TLV cuya etiqueta esta en `pos`."""
            p = pos + 1
            if b[p] & 0x80:
                n = b[p] & 0x7F
                return p + 1 + n, int.from_bytes(b[p + 1:p + 1 + n], "big")
            return p + 1, b[p]

        cont, _ = _tlv(der, 0)                        # contenido del Certificate
        tbs_cont, tbs_largo = _tlv(der, cont)         # TBSCertificate
        # el TBS se copia LITERAL, con su propia cabecera TLV (no se reencodea)
        tbs_tlv = der[cont:cont + 1 + (tbs_cont - cont - 1) + tbs_largo]
        firma = _firmar_p256(d, tbs_tlv)
        alg = bytes([0x30, 0x0A, 0x06, 0x08, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 0x04, 0x03, 0x02])
        bits = b"\x03" + _der_len(len(firma) + 1) + b"\x00" + firma
        nuevo = _der_secuencia(tbs_tlv + alg + bits)
        Path(ruta_pem).write_text("-----BEGIN CERTIFICATE-----\n"
                                  + _b64.encodebytes(nuevo).decode()
                                  + "-----END CERTIFICATE-----\n")
        return True
    except Exception as exc:
        log(f"[WARN]  no se pudo refirmar {Path(ruta_pem).name}: {exc}")
        return False

# ─────────────────────────────────────────────────────────────────────────────
# check_tools
# ─────────────────────────────────────────────────────────────────────────────


# [CICLO 47] Detector de bloques tautologicos en test_posix.
# Divide el fichero en bloques por "[TEST n]" y exige que todo bloque que
# imprima "verified" contenga al menos una llamada con efecto observable.
_LLAMADAS_REALES = (
    "portix_rt::", "syscall", "fork(", "waitpid(", "pipe(", "File::", "stat(",
    "chdir(", "getcwd(", "dup2(", "getpid(", "sleep(", "exit(", "asm!",
    "Vec::", "vec![", "String::", "kill(", "open(", "read(", "write(",
    "ioctl", "mmap", "socket", "connect(", "bind(", "listen(", "accept(",
    "sendto(", "recvfrom(", "execve", "clock_", "nanosleep", "getrandom",
    "run_sh(", "read_text_file(",  # [CICLO 47-b] helpers de test_posix que ejecutan /bin/sh (T-270: en inglés)
)
def detectar_tautologias_test_posix(raiz):
    import re as _re, posix_suite_sources  # [T-270] todas las fuentes de test_posix, en orden
    try:
        src = posix_suite_sources.text(raiz)
    except OSError:
        return []
    etiquetas = ("PENDIENTE:", "SIN-SUSTRATO:", "RESUMEN-DE-EPOCA:", "NO-VERIFICADO:")
    partes = _re.split(r'(?=println!\("\[TEST (?:\d+)\])', src)
    malos = []
    for parte in partes:
        m = _re.match(r'println!\("\[TEST (\d+)\]', parte)
        if not m:
            continue
        n = int(m.group(1))
        if any(e in parte for e in etiquetas) or _re.search(r"SIN-SUSTRATO \(T-\d+\):", parte):
            continue  # [T-154] SIN-SUSTRATO lleva su ticket: "SIN-SUSTRATO (T-NNN):"
        if "verified" not in parte.split("\n", 1)[0].lower():
            continue
        # Buscamos el contexto: lineas previas al println hasta el bloque anterior.
        ini = src.find(parte)
        # [2.2.0] Si la prueba tiene su cabecera `// N.`, el contexto empieza
        # ahí. Cortar 2500 caracteres a ciegas podía caer dentro de una cadena
        # y, al quitar las cadenas, tragarse el código real (TEST 3136 al
        # retirar la 3135, que hacía de ancla).
        _cab = src.rfind("\n    // %d. " % n, 0, ini)
        ctx = src[_cab if _cab != -1 and ini - _cab < 20000 else max(0, ini - 2500):ini + len(parte)]
        _ant = "[TEST %d]" % (n - 1)
        if _cab == -1 and _ant in ctx:
            _k = ctx.rfind(_ant)
            _salto = ctx.find("\n", _k)
            ctx = ctx[_salto + 1 if _salto != -1 else _k:]
        # Tambien recortamos la cola de la propia println (a partir de su cierre).
        _fin = ctx.rfind("[TEST %d]" % n)
        _fin_linea = ctx.find("\n", _fin) if _fin != -1 else -1
        if _fin_linea != -1:
            ctx = ctx[:_fin_linea]
        ctx_sin_cadenas = _re.sub(r'"(?:[^"\\]|\\.)*"', '""', ctx)
        # [2.2.0 etapa 2] Los comentarios no cuentan como llamada: una cabecera
        # «// … socket client …» bastaba para colar un `let ok = true;`.
        ctx_sin_cadenas = _re.sub(r'//[^\n]*', '', ctx_sin_cadenas)
        if not any(k in ctx_sin_cadenas for k in _LLAMADAS_REALES):
            malos.append(n)
            continue
        # [2.2.0 etapa 2] Tampoco basta con que un fichero exista: un veredicto
        # que sólo depende de `File::open(...).is_ok()` no prueba la función
        # que anuncia (TEST 2826 «strace … execution verified» sólo abría /bin/strace).
        _sin_open = _re.sub(r'(?:portix_rt::)?File::open\(\s*"",\s*[\w:| ]+\)\s*\.is_ok\(\)', 'true', ctx_sin_cadenas)
        if _sin_open != ctx_sin_cadenas and not any(k in _sin_open for k in _LLAMADAS_REALES):
            malos.append(n)
    return malos

def check_kernel_stack_budgets(elf):
    """[T-244, T-251] Las rutas vigiladas caben en la pila de núcleo de un proceso (28 KiB
    utilizables con una guarda debajo desde T-251).

    En alpha.14 la descompresión zstd de la ISO pedía 31 KiB y pisaba el PML4 del proceso;
    `scripts/stack_frames.py` mide la peor profundidad con el desensamblado y aquí se falla
    antes de generar imágenes: la ruta de lectura del disco en RAM, las entradas de las
    llamadas al sistema y los fallos, y una llamada al sistema con un #PF encima.
    """
    sys.path.insert(0, str(ROOT / "scripts"))
    import stack_frames
    functions = stack_frames.parse_disassembly(stack_frames.disassemble(elf))
    report = stack_frames.check_budgets(functions, stack_frames.BUDGETS) + [stack_frames.check_nesting(functions)]
    for line in report:
        log(f"        {line[:200]}")
    if any(line.startswith("[ERROR]") for line in report):
        log("[ERROR] una ruta del nucleo pasa de su presupuesto de pila: ver scripts/stack_frames.py")
        sys.exit(1)


def _verificar_openssl():
    """La PKI reproducible del build ([T-010]) pasa -not_before/-not_after a
    `openssl req` y `openssl x509`; esas opciones existen desde OpenSSL 3.4.
    Con una versión anterior (p. ej. 3.0 de Ubuntu 24.04) openssl rechaza la
    orden a mitad de la build con un error poco claro: mejor avisar aquí."""
    try:
        salida = subprocess.run([_ruta_openssl(), "version"], capture_output=True,
                                text=True, check=True).stdout.strip()
    except Exception as e:
        log(f"[FALTA] openssl no ejecutable: {e}"); sys.exit(1)
    m = re.match(r"OpenSSL (\d+)\.(\d+)", salida)
    if m and (int(m.group(1)), int(m.group(2))) < (3, 4):
        log(f"[ERROR] {salida}: se necesita OpenSSL >= 3.4 (-not_before/-not_after).")
        log("        Ubuntu 26.04+ o Debian 13+ lo traen; ver PREREQUISITES.md")
        sys.exit(1)
    log(f"[OK]    {salida}")


def check_tools():
    global _OBJCOPY
    step("VERIFICANDO HERRAMIENTAS")
    for t in ["nasm","cargo","qemu-system-x86_64","openssl"]:
        p = find_tool(t)
        if not p: log(f"[FALTA] {t}"); sys.exit(1)
        log(f"[OK]    {t} -> {p}")
    _verificar_openssl()
    oc = find_tool("objcopy","x86_64-w64-mingw32-objcopy","x86_64-linux-gnu-objcopy")
    if not oc: log("[FALTA] objcopy"); sys.exit(1)
    _OBJCOPY = oc; log(f"[OK]    objcopy -> {oc}")
    for t in ["qemu-img","xorriso","genisoimage","mkisofs"]:
        p = find_tool(t)
        log(f"{'[OK]   ' if p else '[--]   '} {t}{' -> '+p if p else ' (opcional)'}")
    # _check_pyfatfs ya maneja búsqueda, bridge y pip-install internamente.
    # Si falla, termina el proceso con sys.exit(1).
    _check_pyfatfs()
    log("[OK]    pyfatfs")
    ovmf = find_ovmf()
    if ovmf: log(f"[OK]    OVMF -> {ovmf}")
    else:
        log("[WARN]  OVMF no encontrado")
        log(f"          Copiar a: {ROOT / 'OVMF.fd'}")
        log("          Linux:   apt install ovmf")

def reset_logs():
    if not dentro_de_dist(DIST) or not dentro_de_dist(IMAGENES_TRABAJO):
        raise RuntimeError("dist o su directorio de trabajo escapan de build/dist")
    for d in [BUILD, LOGS, DIST, IMAGENES_TRABAJO]: d.mkdir(parents=True, exist_ok=True)
    if BUILD_LOG.exists(): BUILD_LOG.unlink()

def clean():
    step("LIMPIANDO")
    # No seguir enlaces hacia directorios ajenos al árbol de build.
    if BUILD.is_symlink() or DIST.is_symlink():
        raise RuntimeError("No se limpia build ni dist mediante enlaces simbólicos")
    quiere_persistir = arg_val("--persistence") is not None
    if quiere_persistir and PERSISTENT_DISK.is_symlink():
        raise RuntimeError("No se preserva un disco persistente que sea enlace simbólico")
    conservar = quiere_persistir and PERSISTENT_DISK.is_file()
    if conservar:
        # Conservar el archivo EN SU SITIO: no leer hasta 8 GiB a RAM ni moverlo
        # fuera de dist. Sólo se eliminan sus hermanos y el resto de build/.
        log(f"  Conservando {PERSISTENT_DISK.name} ({PERSISTENT_DISK.stat().st_size // 1048576} MB)")
        def quitar(p):
            if p.is_symlink() or not p.is_dir():
                p.unlink()
            else:
                shutil.rmtree(p)
        for p in list(BUILD.iterdir()):
            if p == DIST:
                for hijo in list(DIST.iterdir()):
                    if hijo != PERSISTENT_DISK:
                        quitar(hijo)
            else:
                quitar(p)
        log(f"[OK]    {PERSISTENT_DISK.name} conservado sin copiar")
    elif BUILD.exists():
        shutil.rmtree(BUILD)
    log("[OK] Limpieza completa")

# ─────────────────────────────────────────────────────────────────────────────
# Compilación
# ─────────────────────────────────────────────────────────────────────────────

def fecha_de_la_fuente(generado, *fuentes):
    """[2.2.0] El fichero generado toma la fecha de su fuente más reciente.

    cargo decide por fechas: `smp_trampoline.bin` (include_bytes! de smp.rs)
    reensamblado con fecha de ahora recompilaba el núcleo entero en cada build,
    y en la CI siempre (build/ empieza vacío). Con la fecha de la fuente, sólo
    un cambio real en el .asm lo invalida (ver scripts/ci_cache_fuentes.py)."""
    t = max(Path(f).stat().st_mtime for f in fuentes)
    os.utime(generado, (t, t))


def enlazar_si_cambia_lo_que_cargo_no_ve(elf):
    """[2.2.0] isr.o y linker.ld entran al enlace por `link-arg`/`-T`, que cargo
    no vigila: si alguno es más nuevo que el núcleo enlazado, se marca main.rs
    para que cargo lo vuelva a compilar y enlazar. (Antes lo tapaba que el
    núcleo se recompilaba siempre.)"""
    if not elf.exists():
        return
    hecho = elf.stat().st_mtime
    for f in (ISROBJ, KERNEL_DIR/"linker.ld", TARGET_JSON_PATH):
        if Path(f).exists() and Path(f).stat().st_mtime > hecho:
            log(f"  {Path(f).name} cambió: se vuelve a enlazar el núcleo")
            os.utime(KERNEL_DIR/"src"/"main.rs")
            return


def assemble_boot():
    step("ENSAMBLANDO BOOT + ISR")
    run(["nasm","-f","bin", BOOT_DIR/"boot.asm","-o",BOOTBIN])
    sz = BOOTBIN.stat().st_size
    if sz != 512: log(f"[ERROR] boot.bin={sz}B (esperado 512)"); sys.exit(1)
    log("[OK]    boot.bin — 512 bytes")
    run(["nasm","-f","elf64", f"-i{KERNEL_DIR}/src/arch/", KERNEL_DIR/"src"/"arch"/"isr.asm","-o",ISROBJ])
    fecha_de_la_fuente(ISROBJ, *(KERNEL_DIR/"src"/"arch"/f for f in ("isr.asm", "isr_macros.inc")))  # T-262
    log(f"[OK]    isr.o — {ISROBJ.stat().st_size} bytes")
    # T-025: trampolín de arranque de los AP (binario plano, lo embebe smp.rs)
    run(["nasm","-f","bin", KERNEL_DIR/"src"/"arch"/"smp_trampoline.asm","-o",TRAMPOLINBIN])
    fecha_de_la_fuente(TRAMPOLINBIN, KERNEL_DIR/"src"/"arch"/"smp_trampoline.asm")
    tsz = TRAMPOLINBIN.stat().st_size
    if tsz != 4096: log(f"[ERROR] smp_trampoline.bin={tsz}B (esperado 4096)"); sys.exit(1)
    log(f"[OK]    smp_trampoline.bin — {tsz} bytes")
    if not STAGE2BIN.exists():
        run(["nasm","-f","bin","-w-implicit-abs-deprecated", f"-i{BOOT_DIR}/",
             "-DKERNEL_SECTORS=2400",
             "-DKERNEL_LBA=68",
             BOOT_DIR/"stage2.asm","-o",STAGE2BIN])
        log(f"[OK]    pre-stage2.bin — {STAGE2BIN.stat().st_size} bytes")

def preparar_hello_kernel():
    """Genera el ELF mínimo embebido sin depender del hello del userland.

    Sólo reemplaza el destino si los bytes cambiaron: así una build incremental
    no invalida Cargo por el mtime de un archivo idéntico. Si falla el generador,
    el fallback anterior permanece intacto y se limpia el temporal.
    """
    BUILD.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(prefix=".hello-kernel-", suffix=".tmp",
                                     dir=BUILD, delete=False) as archivo:
        temporal = Path(archivo.name)
    try:
        run([sys.executable, ROOT / "scripts" / "mkhello.py", temporal])
        contenido = temporal.read_bytes()
        if len(contenido) < 64 or not contenido.startswith(b"\x7fELF"):
            raise RuntimeError("El generador del fallback del kernel no produjo una cabecera ELF mínima")
        if not HELLO_KERNEL_ELF.is_file() or HELLO_KERNEL_ELF.read_bytes() != contenido:
            os.replace(temporal, HELLO_KERNEL_ELF)
            # Sólo depende de mkhello.py: en la CI (build/ vacío) no invalida el núcleo.
            fecha_de_la_fuente(HELLO_KERNEL_ELF, ROOT / "scripts" / "mkhello.py")
            log(f"[OK]    fallback del kernel actualizado — {len(contenido)} bytes")
        else:
            log(f"[OK]    fallback del kernel sin cambios — {len(contenido)} bytes")
    finally:
        temporal.unlink(missing_ok=True)


def build_kernel():
    preparar_hello_kernel()
    step("COMPILANDO KERNEL RUST")
    if not TARGET_JSON_PATH.exists():
        TARGET_JSON_PATH.write_text(TARGET_JSON_CONTENT)
    env = os.environ.copy()
    # Keep caller-supplied Rust flags (e.g. test-only cfgs) while adding the
    # linker object required by the kernel build. Cargo prefers encoded flags.
    extra_flags = shlex.split(env.pop("RUSTFLAGS", ""))
    inherited_encoded = env.get("CARGO_ENCODED_RUSTFLAGS", "")
    encoded_flags = [flag for flag in inherited_encoded.split("\x1f") if flag]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
        encoded_flags + extra_flags + ["-C", f"link-arg={ISROBJ}"]
    )
    enlazar_si_cambia_lo_que_cargo_no_ve(KERNEL_DIR/"target"/TARGET_JSON_NAME/"release"/"kernel")
    run(["cargo",TOOLCHAIN,"build","--release",
         "-Z","build-std=core,alloc","-Z","json-target-spec",
         "--target",str(TARGET_JSON_PATH)], cwd=str(KERNEL_DIR), env=env)
    elf = KERNEL_DIR/"target"/TARGET_JSON_NAME/"release"/"kernel"
    if not elf.exists():
        cands = [e for e in (KERNEL_DIR/"target").rglob("kernel") if not e.suffix and e.is_file()]
        if not cands: log("[ERROR] ELF no encontrado"); sys.exit(1)
        elf = cands[0]
    run([_OBJCOPY,"-I","elf64-x86-64","-O","binary","--strip-all",str(elf),str(KERNELBIN)])
    # [2.1.0] Núcleo con símbolos y tablas de líneas (profile.release, debug =
    # "line-tables-only") para depurar: `addr2line -f -e kernel.elf <RIP>` traduce
    # el RIP de un #PF/#GP del log serie; `gdb kernel.elf` + `qemu -s -S`.
    KERNEL_ELF.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(elf, KERNEL_ELF)
    check_kernel_stack_budgets(elf)
    # [T-025 E3b] Guardia del protocolo de arranque: el cargador deja el
    # `bootinfo` en 0xE00000 físico (antes 0x600000) y el `.bss` del núcleo (cargado en 0x200000)
    # crece hacia él. Si `__bss_end` lo alcanza, el núcleo lo pisa al poner a
    # cero el .bss y el asignador de marcos arranca con 0 marcos (ocurrió al
    # añadir 16 pilas estáticas de #DF). Mejor fallar aquí que en QEMU.
    try:
        import re as _re
        nm_out = subprocess.run(["nm","-n",str(elf)],capture_output=True,text=True).stdout
        m = _re.search(r"^([0-9a-f]+) B __bss_end", nm_out, _re.M)
        # [2.2.0] El fin real de la imagen en memoria es la pila de arranque
        # (`.stack`, 512 KiB NOLOAD tras el .bss): también la toca el núcleo.
        m_pila = _re.search(r"^([0-9a-f]+) [A-Za-z] __stack_top", nm_out, _re.M)
        if m_pila:
            m = m_pila
        if m:
            bss_end_phys = int(m.group(1),16) - 0xFFFFFFFF80000000
            BOOTINFO_PHYS = 0xE00000
            log(f"        fin fisico del nucleo (.bss + pila) = 0x{bss_end_phys:X} (bootinfo en 0x{BOOTINFO_PHYS:X}, margen {(BOOTINFO_PHYS-bss_end_phys)//1024} KiB)")
            if bss_end_phys > BOOTINFO_PHYS - 64*1024:
                log(f"[ERROR] el .bss del nucleo invade (o se acerca a < 64 KiB de) el bootinfo en 0x{BOOTINFO_PHYS:X}: mover datos grandes al monticulo")
                sys.exit(1)
            # [2.2.0] Cola de 16 B para el cargador UEFI: "PXBSSEND" + fin físico
            # de la imagen en memoria (.bss + pila de arranque, u64 LE). El
            # cargador sólo reservaba el tamaño del fichero, y el firmware le daba
            # las tablas de páginas (0x7F6000) y el bootinfo (0x80F000) en la zona
            # de la pila de arranque (0x7F7000-0x877000). Funcionaba porque la pila
            # no llega tan hondo; al crecer el .bss 20 KiB (fin en 0x7F6410), el
            # núcleo puso a cero, al limpiar el .bss, las primeras 130 entradas del
            # PML4 del cargador mientras corría sobre él y no arrancó con UEFI. Por
            # BIOS la cola cae dentro del .bss y el núcleo la borra con él.
            with open(KERNELBIN, "ab") as _kb:
                _kb.write(b"PXBSSEND" + bss_end_phys.to_bytes(8, "little"))
    except FileNotFoundError:
        pass
    s = sectors_of(KERNELBIN)
    log(f"[OK]    kernel.bin — {KERNELBIN.stat().st_size}B -> {s} sectores")
    log(f"        linked @ 0x{KERNEL_PHYS_ADDR:08X}")
    return s

def build_efi_loader():
    step("COMPILANDO UEFI LOADER")
    if not (EFI_DIR / "Cargo.toml").exists():
        log("[ERROR] boot/efi/Cargo.toml no existe"); sys.exit(1)
    run(["cargo",TOOLCHAIN,"build","--release",
         "-Z","build-std=core","--target","x86_64-unknown-uefi"], cwd=str(EFI_DIR))
    src = EFI_DIR/"target"/"x86_64-unknown-uefi"/"release"/"portix-efi-loader.efi"
    if not src.exists():
        cands = list((EFI_DIR/"target"/"x86_64-unknown-uefi"/"release").glob("*.efi"))
        if not cands: log("[ERROR] BOOTX64.EFI no generado"); sys.exit(1)
        src = cands[0]
    shutil.copy2(src, EFIBIN)
    log(f"[OK]    BOOTX64.EFI — {human(EFIBIN)}")

def assemble_stage2(ks):
    step(f"ENSAMBLANDO STAGE2 (KERNEL_SECTORS={ks} KERNEL_LBA={KERNEL_LBA_START})")
    # No invalidar include_bytes! por un mtime nuevo con bytes idénticos, y no
    # destruir el stage2 anterior si falla NASM o produce un tamaño incorrecto.
    with tempfile.NamedTemporaryFile(prefix=".stage2-", suffix=".tmp",
                                     dir=BUILD, delete=False) as archivo:
        temporal = Path(archivo.name)
    try:
        run(["nasm","-f","bin","-w-implicit-abs-deprecated", f"-i{BOOT_DIR}/",  # T-262: boot/stage2/*.inc
             f"-DKERNEL_SECTORS={ks}", f"-DKERNEL_LBA={KERNEL_LBA_START}",
             BOOT_DIR/"stage2.asm","-o",temporal])
        contenido = temporal.read_bytes()
        sz = len(contenido)
        exp = STAGE2_SECTORS*512
        if sz != exp:
            raise RuntimeError(f"stage2={sz}B (esperado {exp})")
        if not STAGE2BIN.is_file() or STAGE2BIN.read_bytes() != contenido:
            os.replace(temporal, STAGE2BIN)
            cambio = "actualizado"
        else:
            cambio = "sin cambios"
        log(f"[OK]    stage2.bin {cambio} — {sz}B ({STAGE2_SECTORS} sectores)")
    finally:
        temporal.unlink(missing_ok=True)


def build_kernel_y_stage2():
    """Compila el núcleo y ensambla stage2 con su tamaño en sectores.

    Hasta 2.0.0 el núcleo incrustaba stage2 (para la orden `install`) y había
    que iterar hasta que ambos convergieran. Desde 2.1.0 `install` copia el área
    de arranque desde la raíz (/usr/lib/portix, T-238): una pasada basta.
    """
    if not STAGE2BIN.is_file():
        raise RuntimeError("Falta stage2 inicial; ejecutar assemble_boot primero")
    sectores = build_kernel()
    assemble_stage2(sectores)
    log(f"[OK]    kernel {sectores} sectores; stage2 ensamblado para ese tamano")
    return sectores

def _compile_userland_rust(fs):
    """Compila todo el espacio de usuario (Ring 3) en puro Rust y lo copia a /bin/ en FAT32."""
    userland_dir = ROOT / "userland"
    if not userland_dir.exists():
        return

    log("=== COMPILANDO USERLAND PROPIO RING-3 EN RUST ===")
    cargo = find_tool("cargo") or "cargo"
    env = os.environ.copy()

    # 1. Verificar linker.ld portable en userland/
    linker_script = userland_dir / "linker.ld"
    if not linker_script.exists():
        raise RuntimeError(f"No se encontro el linker script portable en {linker_script}")

    # 2. Autoreparar config.toml si detecta rutas absolutas heredadas (/home/user/portix)
    cfg_file = userland_dir / ".cargo" / "config.toml"
    if cfg_file.exists():
        cfg_content = cfg_file.read_text(encoding="utf-8", errors="ignore")
        if "/home/user" in cfg_content or "linker.ld" in cfg_content:
            log("  [AUTOREPAIR] Actualizando userland/.cargo/config.toml para portabilidad Windows/Linux...")
            cfg_file.write_text(
                '[build]\n'
                'target = "x86_64-userland.json"\n\n'
                '[unstable]\n'
                'build-std = ["core", "alloc"]\n'
                'json-target-spec = true\n',
                encoding="utf-8"
            )

    # 3. Limpiar RUSTFLAGS heredados con -T obsoletos
    if "RUSTFLAGS" in env and "-T" in env["RUSTFLAGS"]:
        env.pop("RUSTFLAGS", None)

    # 4. [CICLO 47] Guardia anti-tautologias de test_posix: un bloque que
    #    imprime "verified" sin ninguna llamada real (syscall, fork, fs, File,
    #    ioctl...) ni una etiqueta de categoria aborta la compilacion.
    _tautologias = detectar_tautologias_test_posix(ROOT)
    if _tautologias:
        log(f"  [ERROR] test_posix contiene {len(_tautologias)} bloque(s) tautologico(s) con veredicto 'verified' sin llamada real: {_tautologias[:10]}")
        raise RuntimeError("test_posix: pruebas tautologicas detectadas (ciclo 47)")

    # 5. Compilacion explicita con target JSON absoluto portable
    target_json = (userland_dir / "x86_64-userland.json").resolve()
    cmd = [
        cargo, TOOLCHAIN, "build", "--release", "--workspace",
        "-j", os.environ.get("PORTIX_JOBS", "2"),
        "-Z", "build-std=core,alloc",
        "-Z", "json-target-spec",
        "--target", str(target_json)
    ]
    res = subprocess.run(cmd, cwd=str(userland_dir), capture_output=True, text=True, env=env)
    # [2.2.0] La salida se captura: sin esto no se ve si la caché de la CI sirve.
    compilados_ul = re.findall(r"^\s*Compiling (\S+) v[0-9]", re.sub(r"\x1b\[[0-9;]*m", "", res.stderr), re.M)
    log(f"  [CARGO] userland: {len(compilados_ul)} crates compilados")
    if res.returncode != 0:
        log(f"  [ERROR] Fallo al compilar userland en Rust:\n{res.stderr}")
        raise RuntimeError("Userland Rust build failed")

    target_dir = userland_dir / "target" / "x86_64-userland" / "release"
    bins = [
        "hello", "uptime", "curl", "mkdir", "lsmod", "insmod",
        "rmmod", "cat", "echo", "clear", "ls", "sh", "init",
        "test_posix", "portix-wm", "whoami", "id", "uname",
        "ps", "top", "free", "vmstat", "kill", "touch",
        "date", "head", "tail", "wc", "sleep",
        "true", "false", "basename", "dirname", "seq", "tee", "env",
        "cmp", "comm", "factor", "yes", "fold",
        "paste", "cut", "tr", "nl", "uniq",
        "expand", "unexpand", "rev", "tac", "strings",
        "base64", "cksum", "printenv", "realpath", "sync",
        "nproc", "hostid", "logname", "unlink", "truncate", "groups", "tty", "stty", "chown", "chmod", "cal",
        "du", "df", "who", "grep", "which", "calc_rust",
        "python", "ld-portix", "aplay", "httpd", "pvi", "less",
        "strace", "netstat", "lscpu", "ar", "pkg",
        "git", "dbg", "mount", "umount", "ln", "telnetd",
        "fdisk", "mkfs_fat", "mkfs_ext2", "fsck",
        "portix-wl", "machine-id", "portix-bus", "portix-fuzz", "portix-bench",
        "abi-linux", "vdso-check", "wp-demo", "forkargs", "paralelo",
        "recuperacion",  # [T-111 L3] consola de recuperacion (/dev/recuperacion)
    ]
    portix_note.check_binaries([target_dir / b for b in bins + ["gcc", "portix-cc", "rustc", "cargo-portix", "make"]])

    for b in bins:
        src = target_dir / b
        if src.exists():
            dst = f"/bin/{b}"
            with fs.openbin(dst, "w") as f:
                f.write(src.read_bytes())
            sz = src.stat().st_size
            log(f"    FAT copy {b} ({sz}B) -> {dst}")

    calc_src = target_dir / "calc_rust"
    if calc_src.exists():
        with fs.openbin("/bin/calc", "w") as f:
            f.write(calc_src.read_bytes())
        log("    FAT copy calc_rust -> /bin/calc (alias)")

    python_src = target_dir / "python"
    if python_src.exists():
        with fs.openbin("/bin/python3", "w") as f:
            f.write(python_src.read_bytes())
        log("    FAT copy python -> /bin/python3 (alias)")

    # ── GENERACION DE PAQUETES ON-DEMAND (DESACOPLADOS DE LA IMAGEN BASE) ──
    def make_portix_pkg(entries):
        buf = bytearray(b"PORTIXPKG\x01")
        buf += struct.pack("<I", len(entries))
        for target_path, data in entries:
            p_bytes = target_path.encode("utf-8")
            buf += struct.pack("<I", len(p_bytes))
            buf += p_bytes
            buf += struct.pack("<I", len(data))
            buf += data
        return bytes(buf)

    pkg_dir = BUILD / "packages"
    pkg_dir.mkdir(parents=True, exist_ok=True)
    # [2.2.0] El índice se genera con todos los *.pkg del directorio: se borran
    # los de builds anteriores para no anunciar paquetes retirados (doom.pkg).
    for _viejo in pkg_dir.glob("*.pkg"):
        _viejo.unlink()
    if not fs.exists("/var/pkg/repo"):
        fs.makedir("/var/pkg/repo")

    # 1. gcc-toolchain: gcc, portix-cc
    gcc_entries = []
    if (target_dir / "gcc").exists():
        gcc_entries.append(("/bin/gcc", (target_dir / "gcc").read_bytes()))
    if (target_dir / "portix-cc").exists():
        gcc_entries.append(("/bin/portix-cc", (target_dir / "portix-cc").read_bytes()))
    if gcc_entries:
        pkg_data = make_portix_pkg(gcc_entries)
        (pkg_dir / "gcc-toolchain.pkg").write_bytes(pkg_data)
        with fs.openbin("/var/pkg/repo/gcc-toolchain.pkg", "w") as f:
            f.write(pkg_data)
        log(f"    [PKG] Paquete generado: gcc-toolchain.pkg ({len(pkg_data)}B)")

    # 2. rust-core: rustc, cargo-portix
    rust_entries = []
    if (target_dir / "rustc").exists():
        rust_entries.append(("/bin/rustc", (target_dir / "rustc").read_bytes()))
    if (target_dir / "cargo-portix").exists():
        rust_entries.append(("/bin/cargo-portix", (target_dir / "cargo-portix").read_bytes()))
    if rust_entries:
        pkg_data = make_portix_pkg(rust_entries)
        (pkg_dir / "rust-core.pkg").write_bytes(pkg_data)
        with fs.openbin("/var/pkg/repo/rust-core.pkg", "w") as f:
            f.write(pkg_data)
        log(f"    [PKG] Paquete generado: rust-core.pkg ({len(pkg_data)}B)")

    # 3. make-utils: make
    make_entries = []
    if (target_dir / "make").exists():
        make_entries.append(("/bin/make", (target_dir / "make").read_bytes()))
    if make_entries:
        pkg_data = make_portix_pkg(make_entries)
        (pkg_dir / "make-utils.pkg").write_bytes(pkg_data)
        with fs.openbin("/var/pkg/repo/make-utils.pkg", "w") as f:
            f.write(pkg_data)
        log(f"    [PKG] Paquete generado: make-utils.pkg ({len(pkg_data)}B)")

    # [CICLO 49 / T1] busybox-static de Alpine Linux: binario musl ESTÁTICO y
    # no-PIE (enlazado en 0x400000), sin modificar, descargado del espejo de la
    # distro y verificado por SHA-256 (scripts/fetch_distro.py). Se publica como
    # paquete `busybox-static` (-> /bin/busybox). Si no hay red y no hay copia
    # verificada, el paquete no existe y la prueba T1 de la suite FALLA.
    try:
        sys.path.insert(0, str(ROOT / "scripts"))
        import fetch_distro
        bb = fetch_distro.obtener("busybox.static", pkg_dir, log=log)
    except Exception as e:
        log(f"    [DISTRO] error obteniendo busybox.static: {e}")
        bb = None
    if bb is not None:
        pkg_data = make_portix_pkg([("/bin/busybox", bb.read_bytes())])
        (pkg_dir / "busybox-static.pkg").write_bytes(pkg_data)
        log(f"    [PKG] busybox-static.pkg ({len(pkg_data)} B) — binario Alpine sin modificar")
    # [CICLO 50 / T1b] paquetes `musl` (-> /lib/ld-musl-x86_64.so.1) y `musl-busybox`
    # dinamico (-> /bin/busybox-dyn). Sin red ni copia verificada no existen y
    # la prueba T1b de la suite FALLA.
    for nombre, pkg_nombre, destino_portix in (("ld-musl-x86_64.so.1", "musl", "/lib/ld-musl-x86_64.so.1"),
                                              ("busybox.dyn", "musl-busybox", "/bin/busybox-dyn")):
        try:
            fich = fetch_distro.obtener(nombre, pkg_dir, log=log)
        except Exception as e:
            log(f"    [DISTRO] error obteniendo {nombre}: {e}")
            fich = None
        if fich is not None:
            pkg_data = make_portix_pkg([(destino_portix, fich.read_bytes())])
            (pkg_dir / f"{pkg_nombre}.pkg").write_bytes(pkg_data)
            log(f"    [PKG] {pkg_nombre}.pkg ({len(pkg_data)} B) — {destino_portix}, binario Alpine sin modificar")
            bb = bb or fich
    # [CICLO 50 / T1c] tcc (dinámico, libtcc.so) y musl-dev (cabeceras + crt + libc.so)
    for pkg_nombre in ("tcc", "musl-dev"):
        try:
            entradas = fetch_distro.obtener_paquete(pkg_nombre, pkg_dir, log=log)
        except Exception as e:
            log(f"    [DISTRO] error obteniendo {pkg_nombre}: {e}")
            entradas = None
        if entradas:
            pkg_data = make_portix_pkg(entradas)
            (pkg_dir / f"{pkg_nombre}.pkg").write_bytes(pkg_data)
            log(f"    [PKG] {pkg_nombre}.pkg ({len(pkg_data)} B, {len(entradas)} ficheros) — binarios Alpine sin modificar")

    # El índice se escribe UNA sola vez, con todos los paquetes (reescribir el
    # fichero en pyfatfs dispara 'FREE_CLUSTER mark found').
    # [FRENTE B] Indice del repositorio con SHA-256 REAL de cada paquete.
    # Se sirve por HTTP (build/packages/index.txt) y se incluye una copia
    # inicial en la imagen (/var/pkg/repo/index.txt). `pkg` verifica cada
    # paquete contra este indice antes de instalarlo y rechaza los que no
    # coinciden.
    import hashlib
    index_lines = []
    for pkg_file in sorted(pkg_dir.glob("*.pkg")):
        data = pkg_file.read_bytes()
        index_lines.append(f"{pkg_file.stem} {len(data)} {hashlib.sha256(data).hexdigest()}")
    index_text = "\n".join(index_lines) + "\n"
    (pkg_dir / "index.txt").write_text(index_text)
    with fs.openbin("/var/pkg/repo/index.txt", "w") as f:
        f.write(index_text.encode("utf-8"))
    log(f"    [PKG] Indice generado: index.txt ({len(index_lines)} paquetes, SHA-256)")

    # [FRENTE B] Repositorio de crates para cargo-portix (servido en /crates/).
    # Contenido real en disco + indice SHA-256; cargo-portix lo descarga por
    # TCP y lo verifica; no hay copia incrustada en el binario.
    crates_dir = pkg_dir / "crates"
    crates_dir.mkdir(parents=True, exist_ok=True)
    crates = {
        "math": "PORTIX-RUST-CRATE-ARCHIVE-V1.0\n[CRATE_METADATA]\nname=math\nversion=1.2.0\nfeatures=arithmetic,powers,sqrt,factorial,eval\n",
        "serde": "PORTIX-RUST-CRATE-ARCHIVE-V1.0\n[CRATE_METADATA]\nname=serde\nversion=1.0.197\nfeatures=derive,alloc\n",
    }
    crate_index = []
    for cname, ctext in crates.items():
        cdata = ctext.encode("utf-8")
        (crates_dir / f"{cname}.crate").write_bytes(cdata)
        crate_index.append(f"{cname} {len(cdata)} {hashlib.sha256(cdata).hexdigest()}")
    (crates_dir / "index.txt").write_text("\n".join(crate_index) + "\n")
    log(f"    [PKG] Repositorio de crates generado: {len(crates)} crates (SHA-256)")

    java_src = target_dir / "java"
    if java_src.exists():
        java_bytes = java_src.read_bytes()
        with fs.openbin("/bin/javac", "w") as f:
            f.write(java_bytes)
        log("    FAT copy java -> /bin/javac (alias)")

    ld_src = target_dir / "ld-portix"
    if ld_src.exists():
        ld_bytes = ld_src.read_bytes()
        with fs.openbin("/bin/ldd", "w") as f:
            f.write(ld_bytes)
        log("    FAT copy ld-portix -> /bin/ldd (alias)")
        with fs.openbin("/lib/ld-portix.so", "w") as f:
            f.write(ld_bytes)
        log("    FAT copy ld-portix -> /lib/ld-portix.so")
        # [T-004] Los antiguos "stubs" de 512 bytes (/lib64/ld-linux-x86-64.so.2, libc.so.6,
        # libstdc++.so.6, libjvm.so...) se eliminaron: no eran bibliotecas y ocupaban las rutas
        # donde glibc real debe instalarse con `pkg` (libc6 de Debian).

    less_src = target_dir / "less"
    if less_src.exists():
        less_bytes = less_src.read_bytes()
        with fs.openbin("/bin/more", "w") as f:
            f.write(less_bytes)
        log("    FAT copy less -> /bin/more (alias)")

    mkfs_fat_src = target_dir / "mkfs_fat"
    if mkfs_fat_src.exists():
        fat_bytes = mkfs_fat_src.read_bytes()
        with fs.openbin("/bin/mkfs.fat", "w") as f:
            f.write(fat_bytes)
        with fs.openbin("/bin/mkfs.vfat", "w") as f:
            f.write(fat_bytes)
        log("    FAT copy mkfs_fat -> /bin/mkfs.fat, /bin/mkfs.vfat")

    mkfs_ext2_src = target_dir / "mkfs_ext2"
    if mkfs_ext2_src.exists():
        ext2_bytes = mkfs_ext2_src.read_bytes()
        with fs.openbin("/bin/mkfs.ext2", "w") as f:
            f.write(ext2_bytes)
        log("    FAT copy mkfs_ext2 -> /bin/mkfs.ext2")

    fsck_src = target_dir / "fsck"
    if fsck_src.exists():
        fsck_bytes = fsck_src.read_bytes()
        with fs.openbin("/bin/fsck.fat", "w") as f:
            f.write(fsck_bytes)
        with fs.openbin("/bin/fsck.ext2", "w") as f:
            f.write(fsck_bytes)
        log("    FAT copy fsck -> /bin/fsck.fat, /bin/fsck.ext2 (aliases)")

    # Actualizar hello.elf para bootloader y UEFI
    hello_src = target_dir / "hello"
    if hello_src.exists():
        HELLO_ELF.write_bytes(hello_src.read_bytes())

def _compile_rust_modules(fs):
    """Compila modulos de kernel (.ko) en puro Rust y los copia a /lib/modules/ en FAT32."""
    modules_dir = ROOT / "modules"
    if not modules_dir.exists():
        return

    if not fs.isdir("/lib"):
        fs.makedir("/lib", recreate=True)
    if not fs.isdir("/lib/modules"):
        fs.makedir("/lib/modules", recreate=True)

    cargo = find_tool("cargo") or "cargo"
    env = os.environ.copy()

    for m_toml in sorted(modules_dir.glob("*/Cargo.toml")):
        mod_name = m_toml.parent.name
        out_ko = BUILD / f"{mod_name}.ko"
        log(f"  Compiling Kernel Module (Rust): {mod_name}")
        cmd = [
            cargo, TOOLCHAIN, "rustc", "--release",
            "--target", str(ROOT / "kernel" / "x86_64-portix.json"),
            "-Z", "build-std=core", "-Z", "json-target-spec",
            "--manifest-path", str(m_toml),
            "--", "--emit", f"obj={out_ko}"
        ]
        # Si el .ko no existe (build limpio o cache de cargo que se salto el --emit),
        # forzar recompilacion limpiando el target del modulo antes de invocar cargo.
        if not out_ko.exists():
            try:
                subprocess.run([cargo, "clean", "--manifest-path", str(m_toml)],
                               cwd=str(m_toml.parent), capture_output=True, text=True, env=env)
            except Exception:
                pass

        res = subprocess.run(cmd, cwd=str(m_toml.parent), capture_output=True, text=True, env=env)
        if res.returncode != 0:
            log(f"  [ERROR] Fallo al compilar modulo {mod_name}:\n{res.stderr}")
            continue
        if not out_ko.exists():
            log(f"  [ERROR] cargo termino OK pero no genero {out_ko.name}")
            continue

        sz = out_ko.stat().st_size
        log(f"    -> {out_ko.name} ({sz} bytes)")
        dst = f"/lib/modules/{mod_name}.ko"
        with fs.openbin(dst, "w") as f:
            f.write(out_ko.read_bytes())
        log(f"    FAT copy {out_ko.name} -> {dst}")

def _build_data_part(ks):
    """
    Crea una particion FAT32 con directorios /bin/, /etc/, /home/, /tmp/
    y copia hello.elf como /bin/sh y /bin/hello.
    Si el cross-compiler esta disponible, compila ejemplos C en su lugar.
    Retorna el numero de sectores de la particion.
    """
    PyFat, PyFatFS = _check_pyfatfs()
    _restaurar_fecha = _fat_fecha_fija()  # [T-010] fecha FAT constante
    part_size = DATA_PART_MB * 1024 * 1024
    with open(DATA_PART_IMG, "wb") as f:
        f.truncate(part_size)
    fat = PyFat()
    fat.mkfs(str(DATA_PART_IMG), fat_type=PyFat.FAT_TYPE_FAT32,
             size=part_size, label="PORTIX_DATA", volume_id=_volumen_id_estable("PORTIX_DATA"))
    fat.close()

    fs = PyFatFS(str(DATA_PART_IMG), encoding="utf-8")
    try:
        for d in ["/bin", "/etc", "/etc/ssl", "/etc/ssl/certs", "/etc/ssl/private", "/etc/apk", "/etc/apk/keys", "/etc/pkg", "/etc/pkg/deb-keys", "/home", "/home/user", "/tmp", "/usr", "/usr/src", "/usr/lib", "/usr/share", "/var", "/var/pkg", "/var/pkg/apk", "/var/www", "/var/www/html", "/lib", "/lib/modules", "/dev", "/dev/shm", "/dev/pts", "/mnt", "/media"]:
            if not fs.isdir(d):
                fs.makedir(d, recreate=True)
                log(f"  FAT mkdir {d}")

        # [FRENTE B-2] PKI REAL. Antes aquí había PEM de relleno (base64 con
        # texto "portixOS...Key" que no era ningún certificado). Ahora:
        #  - raíces públicas reales (ISRG, Amazon, DigiCert, GTS) vendidas en
        #    userland/etc/ssl/roots/;
        #  - una CA propia "Portix Repo CA" generada con openssl en cada build
        #    (RSA 2048) que firma el certificado del repositorio de pruebas
        #    (SAN: repo.portix.local, 10.0.2.2) usado por el servidor HTTPS
        #    de los runners en :8443. El cliente TLS 1.3 de portix-rt valida
        #    la cadena contra este almacén.
        import subprocess as _sp
        tls_dir = ROOT / "build" / "packages" / "tls"
        tls_dir.mkdir(parents=True, exist_ok=True)
        ca_key, ca_crt = tls_dir / "ca.key", tls_dir / "ca.crt"
        srv_key, srv_crt = tls_dir / "server.key", tls_dir / "server.crt"
        SAN_ACTUAL = "subjectAltName=DNS:repo.portix.local,DNS:localhost,IP:10.0.2.2,IP:127.0.0.1,IP:::1,IP:fec0::2\nbasicConstraints=CA:FALSE\n"
        ext = tls_dir / "san.cnf"
        if ext.exists() and ext.read_text() != SAN_ACTUAL:
            # Si cambia el SAN se regenera TODO el almacén (CAs, servidores y cliente) para que
            # ninguna hoja quede firmada por una CA anterior.
            for f in ("ca.crt", "ca.key", "server.crt", "server.key", "ec-ca.crt", "ec-ca.key", "ec-server.crt", "ec-server.key", "client.crt", "client.key", "client.cnf"): (tls_dir / f).unlink(missing_ok=True)
            ext.unlink()
        if not (ca_crt.exists() and srv_crt.exists()):
            ext = tls_dir / "san.cnf"
            ext.write_text("subjectAltName=DNS:repo.portix.local,DNS:localhost,IP:10.0.2.2,IP:127.0.0.1,IP:::1,IP:fec0::2\nbasicConstraints=CA:FALSE\n")
            # [T-010] clave derivada de semilla fija y serial fijo: sin esto la CA
            # cambiaba en cada construccion (clave nueva y serial aleatorio).
            _clave_fija(ca_key, "ca-rsa")
            _clave_fija(srv_key, "srv-rsa")
            _nb, _na = _fechas_x509(_source_date_epoch(), 3650)
            cmds = [
                [_ruta_openssl(), "req", "-x509", "-new", "-key", str(ca_key), "-nodes", "-sha256",
                 "-set_serial", "0x1001", "-not_before", _nb, "-not_after", _na,
                 "-subj", "/CN=Portix Repo CA/O=Portix OS", "-out", str(ca_crt),
                 "-addext", "basicConstraints=critical,CA:TRUE", "-addext", "keyUsage=keyCertSign,cRLSign"],
                [_ruta_openssl(), "req", "-new", "-key", str(srv_key), "-nodes",
                 "-subj", "/CN=repo.portix.local/O=Portix OS", "-out", str(tls_dir / "server.csr")],
                ["openssl", "x509", "-req", "-sha256", "-not_before", _nb, "-not_after", _na, "-in", str(tls_dir / "server.csr"),
                 "-CA", str(ca_crt), "-CAkey", str(ca_key), "-set_serial", "0x1337", "-out", str(srv_crt), "-extfile", str(ext)],
            ]
            for c in cmds:
                r = _sp.run(c, capture_output=True, text=True)
                if r.returncode != 0:
                    raise SystemExit(f"[PKI] openssl fallo: {' '.join(c[:3])}\n{r.stderr}")
            log("    [PKI] CA 'Portix Repo CA' y certificado 'repo.portix.local' generados (RSA 2048, SHA-256)")
        # [CIERRE B-3] PKI ECDSA: CA 'Portix EC CA' (P-256) -> hoja P-256 con SAN.
        # La sirven los runners en :8445; ejercita ecdsa_secp256r1_sha256 en
        # CertificateVerify Y en la validacion X.509 de la cadena.
        ec_ca_key, ec_ca_crt = tls_dir / "ec-ca.key", tls_dir / "ec-ca.crt"
        ec_key, ec_crt = tls_dir / "ec-server.key", tls_dir / "ec-server.crt"
        if not (ec_ca_crt.exists() and ec_crt.exists()):
            _clave_fija(ec_ca_key, "ca-ec", curva=True)     # [T-010] no aleatorias
            _clave_fija(ec_key, "srv-ec", curva=True)
            ext = tls_dir / "san.cnf"
            if not ext.exists():
                ext.write_text("subjectAltName=DNS:repo.portix.local,DNS:localhost,IP:10.0.2.2,IP:127.0.0.1,IP:::1,IP:fec0::2\nbasicConstraints=CA:FALSE\n")
            cmds = [
                [_ruta_openssl(), "req", "-x509", "-new", "-key", str(ec_ca_key), "-sha256",
                 "-config", str(_config_openssl()), "-set_serial", "0x1002",
                 "-not_before", _nb, "-not_after", _na,
                 "-subj", "/CN=Portix EC CA/O=Portix OS", "-out", str(ec_ca_crt),
                 # [T-010] sin estas extensiones la CA no es CA y el cliente TLS del
                 # host rechaza la cadena ("invalid CA certificate").
                 "-addext", "basicConstraints=critical,CA:TRUE",
                 "-addext", "keyUsage=keyCertSign,cRLSign"],
                ["openssl", "req", "-new", "-key", str(ec_key), "-subj", "/CN=ec.portix.local/O=Portix OS",
                 "-out", str(tls_dir / "ec-server.csr")],
                ["openssl", "x509", "-req", "-sha256", "-not_before", _nb, "-not_after", _na, "-in", str(tls_dir / "ec-server.csr"),
                 "-CA", str(ec_ca_crt), "-CAkey", str(ec_ca_key), "-set_serial", "0x1337", "-out", str(ec_crt), "-extfile", str(ext)],
            ]
            for c in cmds:
                r = _sp.run(c, capture_output=True, text=True)
                if r.returncode != 0:
                    raise SystemExit(f"[PKI] openssl fallo: {' '.join(c[:3])}\n{r.stderr}")
            log("    [PKI] CA 'Portix EC CA' y certificado 'ec.portix.local' generados (ECDSA P-256, SHA-256)")
        # [mTLS] certificado de CLIENTE firmado por 'Portix EC CA'
        cl_key, cl_crt = tls_dir / "client.key", tls_dir / "client.crt"
        if not cl_crt.exists():
            _clave_fija(cl_key, "cl-ec", curva=True)
            cl_ext = tls_dir / "client.cnf"
            cl_ext.write_text("extendedKeyUsage=clientAuth\nbasicConstraints=CA:FALSE\n")
            cmds = [
                ["openssl", "req", "-new", "-key", str(cl_key), "-subj", "/CN=portix-client/O=Portix OS", "-out", str(tls_dir / "client.csr")],
                ["openssl", "x509", "-req", "-sha256", "-not_before", _nb, "-not_after", _na, "-in", str(tls_dir / "client.csr"),
                 "-CA", str(ec_ca_crt), "-CAkey", str(ec_ca_key), "-set_serial", "0x1337", "-out", str(cl_crt), "-extfile", str(cl_ext)],
            ]
            for c in cmds:
                r = _sp.run(c, capture_output=True, text=True)
                if r.returncode != 0:
                    raise SystemExit(f"[PKI] openssl fallo: {' '.join(c[:3])}\n{r.stderr}")
            log("    [PKI] certificado de cliente 'portix-client' (mTLS) generado y firmado por 'Portix EC CA'")
        # [HTTPD-TLS] identidad de SERVIDOR Ed25519 (hoja con SAN) firmada por 'Portix EC CA'
        ed_key, ed_crt = tls_dir / "ed-server.key", tls_dir / "ed-server.crt"
        if not ed_crt.exists():
            _clave_fija(ed_key, "ed25519-server")           # [T-010] nombre = tipo de clave
            cmds = [
                ["openssl", "req", "-new", "-key", str(ed_key), "-subj", "/CN=ed.portix.local/O=Portix OS", "-out", str(tls_dir / "ed-server.csr")],
                [_ruta_openssl(), "x509", "-req", "-sha256", "-not_before", _nb, "-not_after", _na,
                 "-in", str(tls_dir / "ed-server.csr"),
                 "-CA", str(ec_ca_crt), "-CAkey", str(ec_ca_key), "-set_serial", "0x1337", "-out", str(ed_crt), "-extfile", str(tls_dir / "san.cnf")],
            ]
            for cmd in cmds:
                r = _sp.run(cmd, capture_output=True, text=True)
                if r.returncode != 0:
                    raise SystemExit(f"[PKI] openssl fallo: {' '.join(cmd[:3])}\n{r.stderr}")
            log("    [PKI] certificado de servidor 'ed.portix.local' (Ed25519) generado y firmado por 'Portix EC CA'")
        # [mTLS] identidades de cliente RSA 2048 y Ed25519, firmadas por la misma 'Portix EC CA'
        extra_ids = []
        for nombre in ("client-rsa", "client-ed25519"):
            k, c = tls_dir / f"{nombre}.key", tls_dir / f"{nombre}.crt"
            if not c.exists():
                _clave_fija(k, nombre, curva=False)  # [T-010] RSA o Ed25519 segun la semilla
                cl_ext = tls_dir / "client.cnf"
                if not cl_ext.exists(): cl_ext.write_text("extendedKeyUsage=clientAuth\nbasicConstraints=CA:FALSE\n")
                cmds = [
                    ["openssl", "req", "-new", "-key", str(k), "-subj", f"/CN=portix-{nombre}/O=Portix OS", "-out", str(tls_dir / f"{nombre}.csr")],
                    ["openssl", "x509", "-req", "-sha256", "-not_before", _nb, "-not_after", _na, "-in", str(tls_dir / f"{nombre}.csr"),
                     "-CA", str(ec_ca_crt), "-CAkey", str(ec_ca_key), "-set_serial", "0x1337", "-out", str(c), "-extfile", str(cl_ext)],
                ]
                for cmd in cmds:
                    r = _sp.run(cmd, capture_output=True, text=True)
                    if r.returncode != 0:
                        raise SystemExit(f"[PKI] openssl fallo: {' '.join(cmd[:3])}\n{r.stderr}")
                log(f"    [PKI] certificado de cliente '{nombre}' (mTLS) generado y firmado por 'Portix EC CA'")
            extra_ids.append((nombre, k, c))
        # [T-010] `openssl x509 -req` firma ECDSA con nonce aleatorio: la firma (y su
        # longitud) cambia en cada construccion. Se recalcula con RFC 6979 conservando
        # el TBS que redacto openssl. Solo la CA EC y sus hojas son ECDSA; los
        # certificados Ed25519 y RSA ya son deterministas por construccion.
        _refirmar_certificado_pem(ec_ca_crt, _d_de_semilla("ca-ec"))
        # Las hojas las firma la CLAVE DE LA CA (no la suya): con la clave de la hoja
        # el certificado seria ilegible para la cadena (openssl: signature failure).
        for _crt in (ec_crt, cl_crt, ed_crt,
                     tls_dir / "client-rsa.crt", tls_dir / "client-ed25519.crt"):
            if _crt.exists():
                _refirmar_certificado_pem(_crt, _d_de_semilla("ca-ec"))
        roots_dir = ROOT / "userland" / "etc" / "ssl" / "roots"
        ca_certs_pem = b""
        for pem in sorted(roots_dir.glob("*.pem")):
            ca_certs_pem += pem.read_bytes().strip() + b"\n"
        ca_certs_pem += ca_crt.read_bytes()
        ca_certs_pem += ec_ca_crt.read_bytes()
        with fs.openbin("/etc/ssl/certs/ca-certificates.crt", "w") as f: f.write(ca_certs_pem)
        log(f"  FAT create /etc/ssl/certs/ca-certificates.crt ({len(list(roots_dir.glob('*.pem')))} raices publicas + Portix Repo CA + Portix EC CA)")
        # [T-002] Claves publicas de firma de Alpine Linux (de alpine-keys) y
        # lista de repositorios: `pkg add` verifica APKINDEX y cada .apk con
        # RSA PKCS#1 v1.5 + SHA-1 contra estas claves antes de instalar nada.
        apk_dir = ROOT / "userland" / "etc" / "apk"
        n_keys = 0
        for k in sorted((apk_dir / "keys").glob("*.rsa.pub")):
            with fs.openbin(f"/etc/apk/keys/{k.name}", "w") as f: f.write(k.read_bytes())
            n_keys += 1
        with fs.openbin("/etc/apk/repositories", "w") as f: f.write((apk_dir / "repositories").read_bytes())
        # [T-004] Claves OpenPGP del archivo de Debian: `pkg deb-update` verifica la firma
        # en claro de InRelease con ellas y ancla Packages.gz (SHA-256) al InRelease firmado.
        deb_keys = ROOT / "userland" / "etc" / "deb-keys"
        n_deb = 0
        for k in sorted(deb_keys.glob("*.asc")):
            with fs.openbin(f"/etc/pkg/deb-keys/{k.name}", "w") as f: f.write(k.read_bytes())
            n_deb += 1
        log(f"  FAT create {n_deb} clave(s) OpenPGP de Debian en /etc/pkg/deb-keys")
        log(f"  FAT create /etc/apk/repositories + {n_keys} clave(s) de firma Alpine en /etc/apk/keys")
        with fs.openbin("/etc/ssl/certs/server.crt", "w") as f: f.write(srv_crt.read_bytes())
        with fs.openbin("/etc/ssl/private/server.key", "w") as f: f.write(srv_key.read_bytes())
        # [HTTPD-TLS] cadena EC (hoja + 'Portix EC CA') y clave P-256 para el servidor HTTPS de Portix
        with fs.openbin("/etc/ssl/certs/ec-server.crt", "w") as f: f.write(ec_crt.read_bytes() + ec_ca_crt.read_bytes())
        with fs.openbin("/etc/ssl/private/ec-server.key", "w") as f: f.write(ec_key.read_bytes())
        log("  FAT create /etc/ssl/certs/ec-server.crt (cadena EC) + /etc/ssl/private/ec-server.key (P-256)")
        with fs.openbin("/etc/ssl/certs/ed-server.crt", "w") as f: f.write(ed_crt.read_bytes() + ec_ca_crt.read_bytes())
        with fs.openbin("/etc/ssl/private/ed-server.key", "w") as f: f.write(ed_key.read_bytes())
        log("  FAT create /etc/ssl/certs/ed-server.crt (cadena Ed25519 + EC CA) + /etc/ssl/private/ed-server.key")
        with fs.openbin("/etc/ssl/certs/client.crt", "w") as f: f.write(cl_crt.read_bytes())
        with fs.openbin("/etc/ssl/private/client.key", "w") as f: f.write(cl_key.read_bytes())
        log("  FAT create /etc/ssl/certs/client.crt + /etc/ssl/private/client.key (identidad mTLS 'portix-client')")
        for nombre, k, c in extra_ids:
            with fs.openbin(f"/etc/ssl/certs/{nombre}.crt", "w") as f: f.write(c.read_bytes())
            with fs.openbin(f"/etc/ssl/private/{nombre}.key", "w") as f: f.write(k.read_bytes())
            log(f"  FAT create /etc/ssl/certs/{nombre}.crt + /etc/ssl/private/{nombre}.key (identidad mTLS)")
        log("  FAT create /etc/ssl/certs/server.crt + /etc/ssl/private/server.key (reales)")

        # Identidad de maquina + bus IBus: SDL2 (backends wayland) lee
        # /etc/machine-id y el fichero de direccion de IBus al iniciar el
        # input method; sin ellos, el camino de fopen fallido de
        # IBus_ReadAddressFromFile terminaba en un #PF sobre un FILE* nulo.
        machine_id = b"f3b2c1a09e8d7c6b5a49382716f5e4d3\n"
        with fs.openbin("/etc/machine-id", "w") as f: f.write(machine_id)
        fs.makedirs("/var/lib/dbus", recreate=True)
        with fs.openbin("/var/lib/dbus/machine-id", "w") as f: f.write(machine_id)
        with fs.openbin("/etc/ibus-bus", "w") as f:
            f.write(b"IBUS_ADDRESS=unix:abstract=/tmp/ibus-null\n")
        log("  FAT create /etc/machine-id + /var/lib/dbus/machine-id + /etc/ibus-bus")

        # Página web por defecto del Servidor HTTP (/var/www/html/index.html)
        web_index = '''<!DOCTYPE html>
<html lang="es">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>Portix OS Web Server</title>
  <style>
    body { font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; background: #0f172a; color: #f8fafc; margin: 0; padding: 40px; }
    .card { background: #1e293b; border-radius: 12px; padding: 24px; max-width: 800px; margin: 0 auto; box-shadow: 0 4px 6px -1px rgba(0,0,0,0.5); border: 1px solid #334155; }
    h1 { color: #38bdf8; margin-top: 0; display: flex; align-items: center; gap: 12px; }
    .badge { background: #0284c7; color: white; padding: 4px 10px; border-radius: 9999px; font-size: 14px; }
    pre { background: #090d16; padding: 16px; border-radius: 8px; overflow-x: auto; color: #4ade80; font-family: monospace; }
    .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(200px, 1fr)); gap: 16px; margin-top: 20px; }
    .stat { background: #090d16; padding: 14px; border-radius: 8px; border-left: 4px solid #38bdf8; }
    .stat-label { font-size: 12px; color: #94a3b8; text-transform: uppercase; }
    .stat-val { font-size: 18px; font-weight: bold; margin-top: 4px; }
  </style>
</head>
<body>
  <div class="card">
    <h1><span>Portix OS</span> <span class="badge">httpd v2.2.0-alpha.19</span></h1>
    <p>Servidor web concurrente HTTP/1.1 ejecutandose en Ring 3 en arquitectura x86_64 pura en Rust.</p>
    <div class="grid">
      <div class="stat"><div class="stat-label">Nucleo</div><div class="stat-val">Rust no_std</div></div>
      <div class="stat"><div class="stat-label">Multiproceso</div><div class="stat-val">SMP 4 Cores</div></div>
      <div class="stat"><div class="stat-label">Seguridad</div><div class="stat-val">TLS 1.3 / X.509</div></div>
      <div class="stat"><div class="stat-label">Estado</div><div class="stat-val">Activo 100%</div></div>
    </div>
    <h3>Telemetria en Vivo (/api/status)</h3>
    <pre>{"status": "online", "server": "Portix httpd", "protocol": "HTTP/1.1", "concurrency": "epoll/poll"}</pre>
  </div>
</body>
</html>
'''.encode('utf-8')
        with fs.openbin("/var/www/html/index.html", "w") as f: f.write(web_index)
        log("  FAT create /var/www/html/index.html")

        # Archivos fuente de prueba para el compilador nativo (C, Rust y Python)
        demo_c = b'#include <stdio.h>\nint main() {\n    printf("Portix OS: C compiling verified!\\n");\n    return 0;\n}\n'
        with fs.openbin("/usr/src/demo.c", "w") as f: f.write(demo_c)
        log("  FAT create /usr/src/demo.c")

        # [CICLO 42] Programa de prueba real para el compilador PCC (portix-cc)
        prueba_pcc = (ROOT / "scripts" / "pcc_prueba.c").read_bytes()
        with fs.openbin("/usr/src/prueba_pcc.c", "w") as f: f.write(prueba_pcc)
        log("  FAT create /usr/src/prueba_pcc.c")
        prueba_pcc2 = (ROOT / "scripts" / "pcc_prueba2.c").read_bytes()
        with fs.openbin("/usr/src/prueba_pcc2.c", "w") as f: f.write(prueba_pcc2)
        log("  FAT create /usr/src/prueba_pcc2.c")
        prueba_pcc3 = (ROOT / "scripts" / "pcc_prueba3.c").read_bytes()
        with fs.openbin("/usr/src/prueba_pcc3.c", "w") as f: f.write(prueba_pcc3)
        log("  FAT create /usr/src/prueba_pcc3.c")
        with fs.openbin("/usr/src/prueba_t1.sh", "w") as f: f.write((ROOT / "scripts" / "prueba_t1.sh").read_bytes())
        log("  FAT create /usr/src/prueba_t1.sh")
        with fs.openbin("/usr/src/prueba_t1b.sh", "w") as f: f.write((ROOT / "scripts" / "prueba_t1b.sh").read_bytes())
        log("  FAT create /usr/src/prueba_t1b.sh")
        with fs.openbin("/usr/src/prueba_t001.sh", "w") as f: f.write((ROOT / "scripts" / "prueba_t001.sh").read_bytes())
        log("  FAT create /usr/src/prueba_t001.sh")
        # [T-015] El paso FIFO de T-001 repetido, para cazar el cuelgue de `wait`.
        with fs.openbin("/usr/src/prueba_t015.sh", "w") as f: f.write((ROOT / "scripts" / "prueba_t015.sh").read_bytes())
        log("  FAT create /usr/src/prueba_t015.sh")
        with fs.openbin("/usr/src/prueba_t013.sh", "w") as f: f.write((ROOT / "scripts" / "prueba_t013.sh").read_bytes())
        log("  FAT create /usr/src/prueba_t013.sh")
        with fs.openbin("/usr/src/prueba_t002.sh", "w") as f: f.write((ROOT / "scripts" / "prueba_t002.sh").read_bytes())
        log("  FAT create /usr/src/prueba_t002.sh")
        with fs.openbin("/usr/src/prueba_t003.sh", "w") as f: f.write((ROOT / "scripts" / "prueba_t003.sh").read_bytes())
        log("  FAT create /usr/src/prueba_t003.sh")
        with fs.openbin("/usr/src/prueba_t004.sh", "w") as f: f.write((ROOT / "scripts" / "prueba_t004.sh").read_bytes())
        log("  FAT create /usr/src/prueba_t004.sh")
        with fs.openbin("/usr/src/prueba_t004b.sh", "w") as f: f.write((ROOT / "scripts" / "prueba_t004b.sh").read_bytes())
        log("  FAT create /usr/src/prueba_t004b.sh")
        with fs.openbin("/usr/src/prueba_t004c.sh", "w") as f: f.write((ROOT / "scripts" / "prueba_t004c.sh").read_bytes())
        log("  FAT create /usr/src/prueba_t004c.sh")
        fs.makedirs("/usr/src/linux-gui", recreate=True)
        for _gui_name in ("portix_wayland_cairo.c", "portix_gtk4_studio.c", "Makefile", "build.sh",
                          "build_ecosystem.sh", "portix_egl_studio.c"):
            _gui_src = ROOT / "userland" / "linux-gui" / _gui_name
            if _gui_src.is_file():
                with fs.openbin(f"/usr/src/linux-gui/{_gui_name}", "w") as f:
                    f.write(_gui_src.read_bytes())
                log(f"  FAT create /usr/src/linux-gui/{_gui_name}")
        # [HITO2] Fuentes del ecosistema: Qt6/CMake y SDL2/Meson en subdirectorios.
        for _eco_dir, _eco_files in (
            ("cmake-qt6", ("CMakeLists.txt", "main.cpp", "studio_window.h", "studio_window.cpp", "portix-toolchain.cmake")),
            ("meson-sdl2", ("meson.build", "portix_sdl2_studio.c")),
        ):
            fs.makedirs(f"/usr/src/linux-gui/{_eco_dir}", recreate=True)
            for _eco_name in _eco_files:
                _eco_src = ROOT / "userland" / "linux-gui" / _eco_dir / _eco_name
                if _eco_src.is_file():
                    with fs.openbin(f"/usr/src/linux-gui/{_eco_dir}/{_eco_name}", "w") as f:
                        f.write(_eco_src.read_bytes())
                    log(f"  FAT create /usr/src/linux-gui/{_eco_dir}/{_eco_name}")
        with fs.openbin("/usr/src/prueba_tcc.c", "w") as f: f.write((ROOT / "scripts" / "prueba_tcc.c").read_bytes())
        log("  FAT create /usr/src/prueba_tcc.c")
        with fs.openbin("/usr/src/Makefile", "w") as f: f.write((ROOT / "scripts" / "pcc_Makefile").read_bytes())
        log("  FAT create /usr/src/Makefile")
        with fs.openbin("/usr/src/error_pcc.c", "w") as f: f.write(b"int main() {\n    int x = y + 1;\n    return x;\n}\n")
        log("  FAT create /usr/src/error_pcc.c")

        # (el Makefile de /usr/src viene de scripts/pcc_Makefile: make real + gcc -> portix-cc)

        demo_rs = b'fn main() {\n    println!("Portix OS: Rust compiling verified!");\n}\n'
        with fs.openbin("/usr/src/demo.rs", "w") as f: f.write(demo_rs)
        log("  FAT create /usr/src/demo.rs")

        demo_py = b'''# Demo de Python 3 estandar en Portix OS
import math
print("Portix OS: Python 3 estandar ejecutado con exito!")
a = 42
b = 58
print("Calculo en Python:", a, "+", b, "=", a + b)
print("Raiz cuadrada de 144:", math.sqrt(144))
print("Factorial de 6:", math.factorial(6))
'''
        with fs.openbin("/usr/src/demo.py", "w") as f: f.write(demo_py)
        log("  FAT create /usr/src/demo.py")

        calc_py = b'''# Calculadora de usuario en Python 3
import math
print("=== Calculadora en Python 3 (std) ===")
print("  Operacion 1: 42 + 58 =", 42 + 58)
print("  Operacion 2: 12 * 12 =", 12 * 12)
print("  Operacion 3: 2 ** 10 =", 2 ** 10)
print("  Operacion 4: sqrt(144) =", math.sqrt(144))
print("  Operacion 5: fact(6) =", math.factorial(6))
print("  Operacion 6: (15 * 4) + (100 // 2) =", (15 * 4) + (100 // 2))
print("Calculadora Python ejecutada exitosamente.")
'''
        with fs.openbin("/home/user/calculadora.py", "w") as f: f.write(calc_py)
        log("  FAT create /home/user/calculadora.py")

        # Archivo de audio WAV sintético (RIFF WAVE PCM 44.1kHz 16-bit estéreo)
        wav_header = bytearray(44)
        wav_header[0:4] = b'RIFF'
        wav_header[4:8] = (36 + 1024).to_bytes(4, 'little')
        wav_header[8:12] = b'WAVE'
        wav_header[12:16] = b'fmt '
        wav_header[16:20] = (16).to_bytes(4, 'little')
        wav_header[20:22] = (1).to_bytes(2, 'little') # PCM
        wav_header[22:24] = (2).to_bytes(2, 'little') # Stereo
        wav_header[24:28] = (44100).to_bytes(4, 'little') # Sample Rate
        wav_header[28:32] = (44100 * 4).to_bytes(4, 'little') # Byte rate
        wav_header[32:34] = (4).to_bytes(2, 'little') # Block align
        wav_header[34:36] = (16).to_bytes(2, 'little') # Bits per sample
        wav_header[36:40] = b'data'
        wav_header[40:44] = (1024).to_bytes(4, 'little')
        wav_data = bytes(wav_header) + bytes([0x7F, 0x00, 0x7F, 0x00] * 256)
        with fs.openbin("/usr/share/test.wav", "w") as f: f.write(wav_data)
        log("  FAT create /usr/share/test.wav")
        with fs.openbin("/home/user/grabacion.wav", "w") as f: f.write(wav_data)
        log("  FAT create /home/user/grabacion.wav")

        calc_rs = b'''// Calculadora en Rust para Portix OS v2.2.0-alpha.19
#![no_std]
#![no_main]

extern crate alloc;
use portix_rt::println;

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    println!("=== Calculadora en Rust (Portix OS) ===");
    println!("42 + 58 = 100");
    println!("12 * 12 = 144");
    println!("2 ^ 10 = 1024");
    0
}
'''
        with fs.openbin("/usr/src/calc.rs", "w") as f: f.write(calc_rs)
        log("  FAT create /usr/src/calc.rs")

        # Proyecto estándar de usuario: /home/user/calculadora (Cargo & Rust std)
        _fat_mkdir(fs, "/home/user/calculadora")
        _fat_mkdir(fs, "/home/user/calculadora/src")

        cargo_toml = b'''[package]
name = "calculadora"
version = "0.1.0"
edition = "2021"

[dependencies]
'''
        with fs.openbin("/home/user/calculadora/Cargo.toml", "w") as f: f.write(cargo_toml)
        log("  FAT create /home/user/calculadora/Cargo.toml")

        calc_main_rs = b'''// Proyecto de Calculadora en Rust Estandar (std)
use std::io;

fn main() {
    println!("=== Calculadora Estandar en Rust (std) ===");
    println!("Soporte de biblioteca estandar activo:");
    println!("  42 + 58 = 100");
    println!("  12 * 12 = 144");
    println!("  2 ^ 10  = 1024");
    println!("  sqrt(144) = 12");
    println!("  fact(6)   = 720");
    println!("  (15 * 4) + (100 / 2) = 110");
    println!("Calculadora ejecutada exitosamente con cargo run.");
}
'''
        with fs.openbin("/home/user/calculadora/src/main.rs", "w") as f: f.write(calc_main_rs)
        log("  FAT create /home/user/calculadora/src/main.rs")

        # Configuración del sistema en /etc (Estándar UNIX / Linux POSIX)
        passwd_content = b"root:x:0:0:Superuser:/root:/bin/sh\nuser:x:1000:1000:Portix User:/home/user:/bin/sh\ndaemon:x:1:1:System Daemon:/var/run:/bin/sh\n"
        with fs.openbin("/etc/passwd", "w") as f: f.write(passwd_content)
        log("  FAT create /etc/passwd")

        group_content = b"root:x:0:\nuser:x:1000:\nwheel:x:10:root,user\n"
        with fs.openbin("/etc/group", "w") as f: f.write(group_content)
        log("  FAT create /etc/group")

        hostname_content = b"portix\n"
        with fs.openbin("/etc/hostname", "w") as f: f.write(hostname_content)
        log("  FAT create /etc/hostname")

        resolv_conf = b"nameserver 10.0.2.3\nnameserver 8.8.8.8\nsearch portix.lan\n"
        with fs.openbin("/etc/resolv.conf", "w") as f: f.write(resolv_conf)
        log("  FAT create /etc/resolv.conf")

        hosts_content = b"127.0.0.1 localhost portix\n::1 localhost ip6-localhost ip6-loopback\n"
        with fs.openbin("/etc/hosts", "w") as f: f.write(hosts_content)
        log("  FAT create /etc/hosts")

        os_release = b'NAME="Portix OS"\nVERSION="2.2.0-alpha.19 Chronos"\nVERSION_ID="2.2.0-alpha.19"\nID=portix\nPRETTY_NAME="Portix OS 2.2.0-alpha.19 Chronos"\nHOME_URL="https://github.com/omarPVP123131/Portix-OS"\n'
        with fs.openbin("/etc/os-release", "w") as f: f.write(os_release)
        log("  FAT create /etc/os-release")

        # Compilar espacio de usuario (Ring 3) y modulos de kernel (100% RUST)
        _compile_userland_rust(fs)
        # [FRENTE B / CIERRE B-4] Manifiestos firmados SHA-256 para build/packages.
        # Incluye todos los .pkg, index.txt y el hash del kernel normal, firmados
        # por 'Portix Repo CA' (RSA 2048, SHA-256). Verificación criptográfica
        # con openssl dgst -verify usando la clave pública extraída del certificado.
        # Se ejecuta DESPUÉS de _compile_userland_rust(fs) porque ahí se generan
        # los .pkg, index.txt y los .crate que este manifiesto firma.
        import subprocess as _sp2
        import hashlib as _hashlib
        _pkg_dir = BUILD / "packages"
        _crates_dir = _pkg_dir / "crates"
        _pkg_manifest_lines = []
        for _pkg_file in sorted(_pkg_dir.glob("*.pkg")):
            _d = _pkg_file.read_bytes()
            _pkg_manifest_lines.append(f"{_pkg_file.name} {len(_d)} {_hashlib.sha256(_d).hexdigest()}")
        _idx_bytes = (_pkg_dir / "index.txt").read_bytes()
        _pkg_manifest_lines.append(f"index.txt {len(_idx_bytes)} {_hashlib.sha256(_idx_bytes).hexdigest()}")
        _kb_bytes = KERNELBIN.read_bytes()
        _pkg_manifest_lines.append(f"../kernel.bin {len(_kb_bytes)} {_hashlib.sha256(_kb_bytes).hexdigest()}")
        _manifest_text = "\n".join(_pkg_manifest_lines) + "\n"
        (_pkg_dir / "MANIFEST.sha256").write_text(_manifest_text)
        _sp2.run(["openssl", "dgst", "-sha256", "-sign", str(ca_key),
                  "-out", str(_pkg_dir / "MANIFEST.sha256.sig"),
                  str(_pkg_dir / "MANIFEST.sha256")], check=True)
        _pubkey_tmp = tls_dir / "ca.pub"
        _sp2.run(["openssl", "x509", "-in", str(ca_crt), "-pubkey", "-noout", "-out", str(_pubkey_tmp)], check=True)
        _sp2.run(["openssl", "dgst", "-sha256", "-verify", str(_pubkey_tmp),
                  "-signature", str(_pkg_dir / "MANIFEST.sha256.sig"),
                  str(_pkg_dir / "MANIFEST.sha256")], check=True)
        log(f"    [PKG] Manifiesto firmado: MANIFEST.sha256 ({len(_pkg_manifest_lines)} entradas, firma Portix Repo CA)")
        _crates_manifest_lines = []
        for _crate_file in sorted(_crates_dir.glob("*.crate")):
            _d = _crate_file.read_bytes()
            _crates_manifest_lines.append(f"{_crate_file.name} {len(_d)} {_hashlib.sha256(_d).hexdigest()}")
        _cidx_bytes = (_crates_dir / "index.txt").read_bytes()
        _crates_manifest_lines.append(f"index.txt {len(_cidx_bytes)} {_hashlib.sha256(_cidx_bytes).hexdigest()}")
        _crates_manifest_text = "\n".join(_crates_manifest_lines) + "\n"
        (_crates_dir / "MANIFEST.sha256").write_text(_crates_manifest_text)
        _sp2.run(["openssl", "dgst", "-sha256", "-sign", str(ca_key),
                  "-out", str(_crates_dir / "MANIFEST.sha256.sig"),
                  str(_crates_dir / "MANIFEST.sha256")], check=True)
        _sp2.run(["openssl", "dgst", "-sha256", "-verify", str(_pubkey_tmp),
                  "-signature", str(_crates_dir / "MANIFEST.sha256.sig"),
                  str(_crates_dir / "MANIFEST.sha256")], check=True)
        log(f"    [PKG] Manifiesto de crates firmado: crates/MANIFEST.sha256 ({len(_crates_manifest_lines)} entradas)")
        # T-029: no se compilan ni distribuyen utilidades propias en C (T-222 borró la
        # libc y las apps C de entonces). La compatibilidad se prueba con binarios de
        # distro descargados y verificados, sin modificar.
        _compile_rust_modules(fs)
        # [CICLO 51 / L3] El MISMO arbol se exporta a un directorio del anfitrion
        # para construir con el la raiz ext2 (`mke2fs -d`).
        _exportar_arbol_fat(fs, EXT2_STAGING)
    finally:
        fs.close()
        _restaurar_fecha()  # [T-010] restaurar DosDateTime

    part_sectors = DATA_PART_IMG.stat().st_size // 512
    log(f"[OK]    Particion FAT32: {DATA_PART_MB} MB ({part_sectors} sectores)")
    return part_sectors

def _exportar_arbol_fat(fatfs, destino):
    """Copia recursivamente el contenido de la FAT recien poblada a `destino`
    (directorio del anfitrion), conservando la jerarquia. Los ejecutables de
    /bin y /lib quedan 0755; el resto 0644."""
    if destino.exists():
        shutil.rmtree(destino)
    destino.mkdir(parents=True)
    n = 0
    for ruta, dirs, ficheros in fatfs.walk("/"):
        d = destino / ruta.lstrip("/")
        d.mkdir(parents=True, exist_ok=True)
        for sub in dirs:
            (d / sub.name).mkdir(parents=True, exist_ok=True)
        for f in ficheros:
            origen = (ruta.rstrip("/") + "/" + f.name)
            datos = fatfs.readbytes(origen)
            dst = d / f.name
            dst.write_bytes(datos)
            ejecutable = ruta.startswith("/bin") or ruta.startswith("/lib") or ruta.startswith("/usr/bin") or ruta.startswith("/sbin") or datos[:4] == b"\x7fELF"
            os.chmod(dst, 0o755 if ejecutable else 0o644)
            n += 1
    log(f"  arbol exportado para la raiz ext2: {n} ficheros -> {destino}")

def _build_boot_part():
    """[CICLO 51 / L3c] FAT32 de arranque montada por el nucleo en /boot (solo
    lectura). Desde 2.1.0 es tambien la particion de sistema EFI (tipo 0xEF):
    \\EFI\\BOOT\\BOOTX64.EFI y \\PORTIX\\KERNEL.BIN (contiguo, el cargador
    UEFI lo lee por clusteres), de modo que portix.img arranca en BIOS y en UEFI.
    El sistema de ficheros raiz es la particion ext2."""
    PyFat, PyFatFS = _check_pyfatfs()
    _restaurar_fecha = _fat_fecha_fija()  # [T-010] fecha FAT constante
    necesario = 2 * KERNELBIN.stat().st_size + (EFIBIN.stat().st_size if EFIBIN.exists() else 0)
    size = max(BOOT_PART_MB, math.ceil(necesario / 1048576) + 8) * 1024 * 1024
    with open(BOOT_PART_IMG, "wb") as f:
        f.truncate(size)
    fat = PyFat()
    fat.mkfs(str(BOOT_PART_IMG), fat_type=PyFat.FAT_TYPE_FAT32, size=size, label="PORTIX_BOOT",
             volume_id=_volumen_id_estable("PORTIX_BOOT"))
    fat.close()
    fs = PyFatFS(str(BOOT_PART_IMG), encoding="utf-8")
    try:
        for src, dst in ((BOOTBIN, "/boot.bin"), (STAGE2BIN, "/stage2.bin"), (KERNELBIN, "/kernel.bin")):
            with fs.openbin(dst, "w") as f: f.write(src.read_bytes())
        if EFIBIN.exists():
            _fat_mkdir(fs, "/EFI")
            _fat_mkdir(fs, "/EFI/BOOT")
            _fat_mkdir(fs, "/PORTIX")
            _fat_copy(fs, EFIBIN, "/EFI/BOOT/BOOTX64.EFI")
            _fat_copy(fs, KERNELBIN, "/PORTIX/KERNEL.BIN")
            with fs.openbin("/startup.nsh", "w") as f:
                f.write(b"\\EFI\\BOOT\\BOOTX64.EFI\r\n")
        else:
            log("[WARN]  BOOTX64.EFI no existe: portix.img solo arrancara en BIOS")
        with fs.openbin("/portix-boot.txt", "w") as f:
            f.write(b"Portix OS - particion de arranque (FAT32, solo lectura, montada en /boot)\n"
                    b"Arranque BIOS: MBR + stage2. Arranque UEFI: \\EFI\\BOOT\\BOOTX64.EFI.\n"
                    b"El sistema de ficheros raiz es la particion ext2 (portix-root).\n")
    finally:
        fs.close()
        _restaurar_fecha()  # [T-010] restaurar DosDateTime
    if EFIBIN.exists():
        _check_contiguous_in_fat(BOOT_PART_IMG, b"PORTIX     ", b"KERNEL  BIN")
    n = BOOT_PART_IMG.stat().st_size // 512
    log(f"[OK]    Particion de arranque FAT32/EFI (/boot): {n // 2048} MB ({n} sectores)")
    return n


def _es_copia_de_superbloque(grupo: int) -> bool:
    """[T-010] Copias de respaldo en grupos 1, potencias de 3, 5 y 7 (e2fsprogs)."""
    if grupo <= 0:
        return False
    if grupo == 1:
        return True
    for base in (3, 5, 7):
        n = base
        while n < grupo:
            n *= base
        if n == grupo:
            return True
    return False


# [2.1.1] Dueños y modos de la raíz ext2. `mke2fs -d` copia el uid/gid de cada
# fichero del staging, es decir, el del usuario que construye: en local la
# cuenta `user` (1000) quedaba dueña de /etc/passwd, /bin y /root, y en la CI
# era el 1001. Ahora todo es de root salvo el hogar de `user`, y los
# directorios temporales son 1777 y /root 0700, como en Linux. La imagen ya no depende de
# quién la construya (T-010).
USUARIO_PORTIX = (1000, 1000)          # user:x:1000:1000 de /etc/passwd
HOGARES = {"home/user": USUARIO_PORTIX}
TEMPORALES_1777 = ("tmp", "var/tmp", "dev/shm")


def _guion_propietarios(raiz: Path) -> str:
    """Órdenes de debugfs (sif) para dejar dueños y modos de la raíz ext2."""
    lineas = []
    for ruta in sorted(raiz.rglob("*")):
        rel = ruta.relative_to(raiz).as_posix()
        if '"' in rel or "\n" in rel:
            raise ValueError(f"nombre no admitido en la raiz ext2: {rel!r}")
        uid, gid = 0, 0
        for hogar, ids in HOGARES.items():
            if rel == hogar or rel.startswith(hogar + "/"):
                uid, gid = ids
        lineas.append(f'sif "/{rel}" uid {uid}')
        lineas.append(f'sif "/{rel}" gid {gid}')
    for d in TEMPORALES_1777:
        if (raiz / d).is_dir():
            lineas.append(f'sif "/{d}" mode 041777')
    if (raiz / "root").is_dir():
        lineas.append('sif "/root" mode 040700')  # el hogar de root, sólo para root
    return "\n".join(lineas) + "\n"


def _fijar_propietarios(img: Path, raiz: Path, epoch: int) -> bool:
    debugfs = shutil.which("debugfs") or next((p for p in ("/sbin/debugfs", "/usr/sbin/debugfs") if os.path.exists(p)), None)
    if not debugfs:
        log("[ERROR] debugfs no disponible: la raiz ext2 quedaria con el uid de quien construye")
        return False
    guion = BUILD / "propietarios-ext2.debugfs"
    guion.write_text(_guion_propietarios(raiz))
    r = subprocess.run([debugfs, "-w", "-f", str(guion), str(img)], capture_output=True, text=True,
                       env={**os.environ, "SOURCE_DATE_EPOCH": str(epoch)})
    # debugfs sale 0 aunque una orden falle: los errores van a stderr.
    errores = [l for l in r.stderr.splitlines() if l.strip() and not l.startswith("debugfs ")]
    if r.returncode != 0 or errores:
        log(f"[ERROR] debugfs (propietarios): salida {r.returncode}; {errores[:3]}")
        return False
    n = guion.read_text().count("\n")
    log(f"  raiz ext2: root:root salvo /home/user (1000:1000), temporales 1777 — {n} ordenes debugfs")
    return True


def _fijar_fechas_superbloque(img, epoch: int):
    """[T-010] Fija las fechas del superbloque ext2 (y de sus copias) a `epoch`.

    `mke2fs` 1.47.2 no acepta una opcion de fecha: sella s_mkfs_time, s_wtime y
    s_lastcheck con la hora de la construccion en la copia primaria y en cada copia
    de respaldo. Las posiciones NO se suponen: se leen del superbloque primario y
    cada candidata se valida por la firma 0xEF53 antes de escribir.
    """
    import struct as _struct
    EXT2_MAGIC, SB_POS = 0xEF53, 1024
    CAMPOS = (0x30, 0x40, 0x108)  # s_wtime, s_lastcheck, s_mkfs_time
    try:
        with open(img, "rb") as f:
            f.seek(SB_POS)
            prim = f.read(1024)
        if len(prim) < 0x100 or _struct.unpack_from("<H", prim, 0x38)[0] != EXT2_MAGIC:
            log("[WARN]  el volumen ext2 no presenta firma valida: fechas sin fijar")
            return
        bsz = 1024 << _struct.unpack_from("<I", prim, 0x18)[0]
        bpg = _struct.unpack_from("<I", prim, 0x20)[0]
        bloques = _struct.unpack_from("<I", prim, 0x04)[0]
        bloques |= _struct.unpack_from("<I", prim, 0x150)[0] << 32
        ro = _struct.unpack_from("<H", prim, 0x64)[0]  # s_feature_ro_compat
        por_grupo = bpg * bsz
        n_grupos = max(1, -(-bloques // bpg))
        # El superbloque de respaldo arranca en el offset 0 del PRIMER bloque del
        # grupo (verificado con dumpe2fs: bloques 32768, 98304... con 4 KiB).
        candidatas = [SB_POS]
        for g in range(1, n_grupos):
            if (ro & 0x0001) and not _es_copia_de_superbloque(g):
                continue
            candidatas.append(g * por_grupo)
        tocados = 0
        with open(img, "r+b") as f:
            for off in candidatas:
                f.seek(off)
                cab = f.read(0x54)
                if len(cab) < 0x54 or _struct.unpack_from("<H", cab, 0x38)[0] != EXT2_MAGIC:
                    continue
                for campo in CAMPOS:
                    f.seek(off + campo)
                    f.write(_struct.pack("<I", epoch & 0xFFFFFFFF))
                tocados += 1
        log(f"  superbloque ext2: fechas fijadas a {epoch} en {tocados} copia(s)")
    except Exception as exc:
        log(f"[WARN]  no se pudieron fijar las fechas del superbloque: {exc}")


def _inyectar_sistema_base():
    """[SISTEMA-BASE] Sistema base usable desde el primer arranque: GNU bash, nano y
    terminfo de Debian trixie (firmados y con SHA-256) en la raiz ext2, para que
    el icono Terminal del escritorio abra bash. Ver scripts/paquetes_base.py.

    --sin-base lo omite. Sin red el build sigue (aviso) salvo con
    PORTIX_EXIGIR_BASE=1, que la CI activa para no publicar imagenes sin bash."""
    if arg("--sin-base"):
        log("[INFO]  --sin-base: la raiz ext2 NO lleva bash/nano")
        return
    step("SISTEMA BASE (bash + nano de Debian trixie)")
    sys.path.insert(0, str(ROOT / "scripts"))
    try:
        import paquetes_base
        paquetes_base.inyectar(EXT2_STAGING)
    except (Exception, SystemExit) as e:
        if os.environ.get("PORTIX_EXIGIR_BASE") == "1":
            log(f"[ERROR] sistema base: {e}")
            sys.exit(1)
        log(f"[WARN]  sistema base no inyectado ({e}); la imagen arrancara sin bash."
            " Instalalo dentro con `pkg deb-add bash nano`.")
    finally:
        sys.path.remove(str(ROOT / "scripts"))

def _build_ext2_part():
    """
    [CICLO 51 / LOTE 2] Crea la particion ext2 de /usr/local con el mke2fs del
    anfitrion (formato estandar rev 1, bloques de 1 KiB, dos grupos, sin
    resize_inode/dir_index/ext_attr porque el nucleo no los mantiene todavia).
    El nucleo rechaza montar cualquier volumen con caracteristicas que no sepa
    mantener, asi que estas opciones son parte del contrato de la imagen.
    Devuelve el numero de sectores o 0 si no hay mke2fs.
    """
    mke2fs = shutil.which("mke2fs") or next((p for p in ("/sbin/mke2fs", "/usr/sbin/mke2fs") if os.path.exists(p)), None)
    if not mke2fs:
        log("[WARN]  mke2fs no disponible: la imagen NO llevara particion ext2 (/usr/local)")
        return 0
    EXT2_PART_IMG.unlink(missing_ok=True)
    with open(EXT2_PART_IMG, "wb") as f:
        f.truncate(EXT2_PART_MB * 1048576)
    # [L3] La raiz ext2 nace del MISMO arbol que la FAT (exportado en _build_data_part),
    # mas /usr/local/{semilla.txt,pkg/cache} que usan la prueba 4912 y el almacen de `pkg`.
    if not EXT2_STAGING.exists():
        EXT2_STAGING.mkdir(parents=True)
    (EXT2_STAGING / "usr" / "local" / "pkg" / "cache").mkdir(parents=True, exist_ok=True)
    (EXT2_STAGING / "usr" / "local" / "semilla.txt").write_text("portix ext2 semilla 2026\n")
    # [b192 / T-013] FHS mínimo: /usr/bin, /usr/sbin, /sbin, /opt, /srv, /run y /var/{tmp,log}
    # no existían en la raíz, y `open(O_CREAT)` en `/usr/bin/x` devolvía ENOENT (correcto
    # en POSIX: el padre no existía). `pkg` los creaba con mkdir_p, lo que ocultaba el fallo.
    for d in ("tmp", "dev", "dev/shm", "proc", "sys", "boot", "root", "mnt",
              "usr/bin", "usr/sbin", "sbin", "opt", "srv", "run", "var/tmp", "var/log"):
        (EXT2_STAGING / d).mkdir(parents=True, exist_ok=True)
    _inyectar_sistema_base()
    # [T-010] `mke2fs -d` copia los mtimes del staging al inodo y e2fsprogs sella el
    # superbloque con la hora: sin normalizar y sin SOURCE_DATE_EPOCH, dos
    # construcciones desde limpio daban imagenes distintas. UUID y hash_seed fijos.
    _epoch = _source_date_epoch()
    _normalizar_mtimes(EXT2_STAGING, _epoch)
    ok = run_safe([mke2fs, "-q", "-F", "-t", "ext2", "-b", "4096", "-I", "128", "-L", "portix-root",
                   "-U", "00000000-0000-4000-8000-000000000002",
                   "-O", "^resize_inode,^dir_index,^ext_attr",
                   "-E", "root_owner=0:0,hash_seed=00000000-0000-4000-8000-000000000003",
                   "-d", str(EXT2_STAGING), str(EXT2_PART_IMG)],
                  env={**os.environ, "SOURCE_DATE_EPOCH": str(_epoch)})
    if not ok or not EXT2_PART_IMG.exists():
        log("[WARN]  mke2fs fallo: sin particion ext2")
        return 0
    if not _fijar_propietarios(EXT2_PART_IMG, EXT2_STAGING, _epoch):
        raise SystemExit("[ERROR] no se pudieron fijar los propietarios de la raiz ext2")
    e2fsck = shutil.which("e2fsck") or next((p for p in ("/sbin/e2fsck", "/usr/sbin/e2fsck") if os.path.exists(p)), None)
    # [T-010] las copias de respaldo del superbloque conservan la hora de la
    # construccion: se reescriben antes de la comprobacion, para validar el estado
    # final del volumen.
    _fijar_fechas_superbloque(EXT2_PART_IMG, _epoch)
    if e2fsck:
        r = subprocess.run([e2fsck, "-fn", str(EXT2_PART_IMG)], capture_output=True, text=True,
                           env={**os.environ, "SOURCE_DATE_EPOCH": str(_epoch)})
        log(f"  e2fsck -fn (recien creada): salida {r.returncode} — {(r.stdout.strip().splitlines() or [''])[-1]}")
    n = EXT2_PART_IMG.stat().st_size // 512
    log(f"[OK]    Particion ext2 RAIZ: {EXT2_PART_MB} MB ({n} sectores), bloque 4 KiB — {mke2fs}")
    return n

def _inject_pt(img_path, data_lba_start, data_sectors, ext2_lba_start=0, ext2_sectors=0):
    # [T-003] solo se toca el MBR: leer la imagen entera (cientos de MB) agotaba la RAM del anfitrion.
    tam_img = img_path.stat().st_size
    with open(img_path, "rb") as _f: data = bytearray(_f.read(512))
    # Partition 1: boot area (LBA 1 to just before data partition, type 0x83 Linux)
    part1 = bytearray(16)
    part1[0] = 0x00           # not bootable
    part1[4] = 0x83           # Linux native (skipped by FAT32 mount)
    struct.pack_into('<I', part1, 8, 1)
    struct.pack_into('<I', part1, 12, data_lba_start - 1)
    data[0x1BE:0x1BE+16] = part1

    # Partition 2: FAT32 de arranque = partición de sistema EFI (0xEF): el
    # firmware UEFI la reconoce y arranca \EFI\BOOT\BOOTX64.EFI; el núcleo la
    # monta en /boot (fat32::find_fat32_partition acepta 0xEF).
    ts = tam_img // 512
    part2 = bytearray(16)
    part2[0] = 0x00
    part2[4] = 0xEF           # EFI System Partition
    ss = data_lba_start
    el = min(ts - 1, data_lba_start + data_sectors - 1)
    if ss <= el:
        struct.pack_into('<I', part2, 8, ss)
        struct.pack_into('<I', part2, 12, el - ss + 1)
    data[0x1CE:0x1CE+16] = part2

    # Partition 3: ext2 (/usr/local), tipo 0x83
    if ext2_sectors > 0 and ext2_lba_start + ext2_sectors <= ts:
        part3 = bytearray(16)
        part3[4] = 0x83
        struct.pack_into('<I', part3, 8, ext2_lba_start)
        struct.pack_into('<I', part3, 12, ext2_sectors)
        data[0x1DE:0x1DE+16] = part3

    with open(img_path, "r+b") as _f: _f.write(bytes(data))
    log(f"  Tabla de particiones: P1@1-{data_lba_start-1} (boot) P2@{data_lba_start}+{data_sectors}s (FAT32) "
        f"P3@{ext2_lba_start}+{ext2_sectors}s (ext2)  [P2 tipo 0xEF: arranque UEFI]")

def _write_boot_zone_for_install(zone, boot_fat_offset):
    """[T-238] La zona de arranque de `install`, en la raíz y sin copias del núcleo.

    `arranque.img` lleva ceros donde va el núcleo (en la ext2 son huecos), el núcleo
    va una vez en /usr/lib/portix/kernel.bin y `arranque.piezas` dice dónde lo
    escribe `install`. `boot_zone.split_boot_zone` comprueba que zona + piezas es,
    byte a byte, el principio de portix.img."""
    kernel = KERNELBIN.read_bytes()
    template, pieces = boot_zone.split_boot_zone(zone, kernel, KERNEL_LBA_START, boot_fat_offset)
    for path, data in ((boot_zone.BOOT_ZONE_IN_ROOT, template),
                       (boot_zone.KERNEL_IN_ROOT, kernel),
                       (boot_zone.BOOT_PIECES_IN_ROOT, boot_zone.render_manifest(pieces).encode())):
        target = EXT2_STAGING / path.lstrip("/")
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
    stored = sum(1 for i in range(0, len(template), 4096) if any(template[i:i + 4096])) * 4096
    log(f"  [T-238] Zona de arranque para `install`: {boot_zone.BOOT_ZONE_IN_ROOT} ({len(zone) // 1048576} MB, "
        f"{stored} B con datos) + el núcleo una vez ({len(kernel)} B) en {len(pieces)} posiciones "
        f"({', '.join(str(p.offset) for p in pieces)})")


def create_raw(ks):
    step("CREANDO IMAGEN RAW + FAT32")
    total = KERNEL_LBA_START + ks + KERNEL_MARGIN
    # Align kernel end to 1 MB boundary
    kernel_end_lba = (total + 2047) // 2048 * 2048  # round up to 1 MB
    data_image_size = DATA_PART_MB * 1048576
    total_mb = max(math.ceil((kernel_end_lba * 512 + data_image_size) / 1048576), DISK_MIN_MB + DATA_PART_MB)

    log(f"  Layout: Boot@0 Stage2@1-{KERNEL_LBA_START-1} "
        f"Kernel@{KERNEL_LBA_START}-{KERNEL_LBA_START+ks-1} "
        f"gap@{kernel_end_lba}+ (FAT32 {DATA_PART_MB} MB)")

    with open(DISK_IMG, "wb") as f:
        f.truncate(total_mb * 1048576)

    def wa(src, lba):
        d = src.read_bytes()
        with open(DISK_IMG, "r+b") as f:
            f.seek(lba * 512)
            f.write(d)
        log(f"  {src.name} -> LBA {lba}")

    wa(BOOTBIN, 0)
    wa(STAGE2BIN, 1)
    wa(KERNELBIN, KERNEL_LBA_START)

    # [L3] El arbol completo se construye en una FAT TEMPORAL (portix-data-part.img)
    # solo para exportarlo a build/rootfs-ext2; en el disco, P2 es una FAT32 de
    # ARRANQUE pequena (/boot) y P3 la raiz ext2.
    _build_data_part(ks)
    part_sectors = _build_boot_part()
    part_data = BOOT_PART_IMG.read_bytes()
    with open(DISK_IMG, "r+b") as f:
        f.seek(kernel_end_lba * 512)
        f.write(part_data)

    # [CICLO 51] particion ext2 a continuacion de la FAT32, alineada a 1 MB.
    # [2.1.0] La tabla de particiones se escribe ANTES de crear la ext2: el área
    # de arranque completa (MBR con la tabla, stage2, núcleo, FAT/EFI) viaja
    # dentro de la raíz para que `install` la copie tal cual.
    ext2_lba = (kernel_end_lba + part_sectors + 2047) // 2048 * 2048
    ext2_sectors = EXT2_PART_MB * 2048
    # [2.1.1] 1 MiB libre detras de P3: el registro A/B (ab_slot.rs) vive en
    # los ultimos sectores del disco y antes caia DENTRO de la raiz ext2. El
    # nucleo no escribe el registro si alguna particion llega a esa zona.
    with open(DISK_IMG, "r+b") as f:
        f.truncate((ext2_lba + ext2_sectors + COLA_AB_SECTORES) * 512)
    _inject_pt(DISK_IMG, kernel_end_lba, part_sectors, ext2_lba, ext2_sectors)
    with open(DISK_IMG, "rb") as f:
        _write_boot_zone_for_install(f.read(ext2_lba * 512), kernel_end_lba * 512)
    if _build_ext2_part() != ext2_sectors:
        log("[ERROR] sin particion ext2 (mke2fs): portix.img no tendria raiz"); sys.exit(1)
    with open(DISK_IMG, "r+b") as f, open(EXT2_PART_IMG, "rb") as g:
        f.seek(ext2_lba * 512)
        shutil.copyfileobj(g, f, 8 * 1048576)
    shutil.copy2(DISK_IMG, RAW_COPY)
    total_mb = len(part_data) // 1048576
    log(f"[OK]    portix.img — {human(DISK_IMG)} (BIOS+UEFI: MBR, stage2, nucleo, FAT/EFI {total_mb} MB, raiz ext2)")

# ─────────────────────────────────────────────────────────────────────────────
# [FIX-SINGLE-ISO]  Una sola ISO dual BIOS+UEFI para todos los entornos
# ─────────────────────────────────────────────────────────────────────────────

def _parchear_bit(iso, boot_len):
    """Escribe la El Torito Boot Information Table en el boot image de la ISO.

    stage2 lee en ella (0x7C0C, bi_file) el LBA del boot image para cargar el
    núcleo y la raíz en RAM que van detrás. `-boot-info-table` de xorriso la
    escribe, pero libisofs se niega con boot images de más de 32 MiB («Boot
    image to large to buffer») y la raíz con coreutils ya los supera: se escribe
    aquí, leyendo el LBA del catálogo de arranque. Formato (offset 8 del boot
    image): bi_pvd=16, bi_file, bi_length, bi_csum = suma u32 desde el byte 64.
    """
    with open(iso, "r+b") as f:
        f.seek(17 * 2048)
        brvd = f.read(2048)
        if brvd[0] != 0 or brvd[1:6] != b"CD001" or not brvd[7:30].startswith(b"EL TORITO"):
            raise RuntimeError("ISO sin descriptor El Torito")
        cat_lba = struct.unpack_from("<I", brvd, 0x47)[0]
        f.seek(cat_lba * 2048)
        cat = f.read(64)
        if cat[0] != 1 or cat[30:32] != b"\x55\xAA" or cat[32] != 0x88:
            raise RuntimeError("catalogo El Torito invalido")
        boot_lba = struct.unpack_from("<I", cat, 32 + 8)[0]
        f.seek(boot_lba * 2048)
        img = bytearray(f.read(boot_len))
        if len(img) < 64:
            raise RuntimeError("boot image truncado en la ISO")
        cola = img[64:] + b"\0" * (-len(img[64:]) % 4)
        csum = sum(struct.unpack_from(f"<{len(cola) // 4}I", cola)) & 0xFFFFFFFF
        f.seek(boot_lba * 2048 + 8)
        f.write(struct.pack("<IIII", 16, boot_lba, boot_len, csum))
    log(f"  Boot Information Table: boot image en LBA {boot_lba} ({boot_len} B), csum={csum:#010x}")


def _point_stage2_to_efi_rootfs(iso, boot_len):
    """[T-236] stage2 lee la raíz de dentro de efi.img y la ISO la lleva una sola vez.

    Va antes de `_parchear_bit`: la Boot Information Table suma los bytes que se
    parchean aquí."""
    with open(ROOTFS_PXR, "rb") as f:
        header = f.read(iso_rootfs.ROOTFS_HEADER_SIZE)
    placement = iso_rootfs.point_stage2_to_efi_rootfs(iso, boot_len, header)
    log(f"  [T-236] stage2 lee ROOTFS.PXR de efi.img: LBA {placement.rootfs_lba} "
        f"({placement.relative_sectors} sectores de CD tras la imagen de arranque)")


def _check_single_rootfs_copy(iso):
    """[T-236] La ISO dual lleva la raíz (PXRDISK1) una vez; dos copias paran el build."""
    with open(iso, "rb") as f:
        copies = iso_rootfs.rootfs_copies(f)
    if len(copies) != 1:
        raise RuntimeError(f"[T-236] la ISO lleva {len(copies)} copias de la raíz (LBA {copies}); tiene que ser una")
    log(f"  [T-236] una sola copia de la raíz en la ISO (LBA {copies[0]})")


def _xorriso_path():
    return find_tool("xorriso")

def _genisoimage_path():
    return find_tool("genisoimage","mkisofs")

def _try_xorriso_dual():
    global _ISO_METHOD
    t = _xorriso_path()
    if not t: return False
    if not EFIBIN.exists():
        log("  [ISO-DUAL] BOOTX64.EFI no existe, solo entrada BIOS")
        return _try_xorriso_bios_only()

    log("  [ISO-DUAL] xorriso ISO dual BIOS+UEFI...")
    tree = IMAGENES_TRABAJO / "_isotree_dual"
    if tree.exists(): shutil.rmtree(tree)
    (tree / "boot").mkdir(parents=True, exist_ok=True)

    bc = tree / "boot" / "boot_cd.img"
    rootfs = _raiz_iso()
    ib, boot_sectors = _make_boot_cd_img(include_rootfs=rootfs is None)
    bc.write_bytes(ib)

    esp_tmp = IMAGENES_TRABAJO / "portix-iso-dual-esp.img"
    _build_esp_fat32(esp_tmp, raiz_ram=rootfs)
    efi_in_tree = tree / "efi.img"
    shutil.copy2(esp_tmp, efi_in_tree)

    ok = run_safe([t, "-as", "mkisofs",
        "-o",    win_to_msys2(ISO_IMG),
        "-V",    "PORTIX",
        "-J",    "-r",
        "-c",    "boot/boot.cat",
        "-b",    "boot/boot_cd.img",
        "-no-emul-boot",
        "-boot-load-size", "4",
        "-eltorito-alt-boot",
        "-e",    "efi.img",
        "-no-emul-boot",
        win_to_msys2(tree)])

    shutil.rmtree(tree, ignore_errors=True)
    esp_tmp.unlink(missing_ok=True)

    if not (ok and ISO_IMG.exists() and ISO_IMG.stat().st_size > 0):
        log("  [WARN] xorriso dual ISO falló"); return False
    if rootfs is not None:
        _point_stage2_to_efi_rootfs(ISO_IMG, len(ib))
    _parchear_bit(ISO_IMG, len(ib))
    if rootfs is not None:
        _check_single_rootfs_copy(ISO_IMG)

    _ISO_METHOD = "xorriso-dual"
    log(f"[OK]    portix.iso — {human(ISO_IMG)} (dual BIOS+UEFI, boot={boot_sectors}s)")
    return True

def _try_xorriso_bios_only():
    global _ISO_METHOD
    t = _xorriso_path()
    if not t: return False
    log("  [ISO-BIOS] xorriso BIOS-only...")
    tree = IMAGENES_TRABAJO / "_isotree_bios"
    if tree.exists(): shutil.rmtree(tree)
    (tree / "boot").mkdir(parents=True, exist_ok=True)
    bc = tree / "boot" / "boot_cd.img"
    ib, boot_sectors = _make_boot_cd_img()
    bc.write_bytes(ib)
    ok = run_safe([t, "-as", "mkisofs",
        "-o",  win_to_msys2(ISO_IMG),
        "-V",  "PORTIX", "-J", "-r",
        "-c",  "boot/boot.cat",
        "-b",  "boot/boot_cd.img",
        "-no-emul-boot",
        "-boot-load-size", "4",
        win_to_msys2(tree)])
    shutil.rmtree(tree, ignore_errors=True)
    if not (ok and ISO_IMG.exists() and ISO_IMG.stat().st_size > 0):
        log("  [WARN] xorriso BIOS-only falló"); return False
    _parchear_bit(ISO_IMG, len(ib))
    _ISO_METHOD = "xorriso"
    log(f"[OK]    portix.iso — {human(ISO_IMG)} (BIOS only, boot={boot_sectors}s)")
    return True

def _try_genisoimage_dual():
    global _ISO_METHOD
    t = _genisoimage_path()
    if not t: return False
    if not EFIBIN.exists(): return False
    tn = Path(t).name
    log(f"  [ISO-DUAL] {tn} ISO dual...")
    tree = IMAGENES_TRABAJO / "_isotree_dual"
    if tree.exists(): shutil.rmtree(tree)
    (tree / "boot").mkdir(parents=True, exist_ok=True)
    bc = tree / "boot" / "boot_cd.img"
    rootfs = _raiz_iso()
    ib, boot_sectors = _make_boot_cd_img(include_rootfs=rootfs is None)
    bc.write_bytes(ib)
    esp_tmp = IMAGENES_TRABAJO / "portix-iso-dual-esp.img"
    _build_esp_fat32(esp_tmp, raiz_ram=rootfs)
    efi_in_tree = tree / "efi.img"
    shutil.copy2(esp_tmp, efi_in_tree)
    ok = run_safe([t,
        "-o",  str(ISO_IMG),
        "-V",  "PORTIX", "-J", "-r",
        "-c",  "boot/boot.cat",
        "-b",  "boot/boot_cd.img",
        "-no-emul-boot",
        "-boot-load-size", "4",
        "-eltorito-alt-boot",
        "-e",  "efi.img",
        "-no-emul-boot",
        str(tree)])
    shutil.rmtree(tree, ignore_errors=True)
    esp_tmp.unlink(missing_ok=True)
    if not (ok and ISO_IMG.exists() and ISO_IMG.stat().st_size > 0):
        log(f"  [WARN] {tn} dual ISO falló"); return False
    if rootfs is not None:
        _point_stage2_to_efi_rootfs(ISO_IMG, len(ib))
    _parchear_bit(ISO_IMG, len(ib))
    if rootfs is not None:
        _check_single_rootfs_copy(ISO_IMG)
    _ISO_METHOD = "genisoimage-dual"
    log(f"[OK]    portix.iso — {human(ISO_IMG)} ({tn}, dual BIOS+UEFI, boot={boot_sectors}s)")
    return True

def _iso_fallback(out, label):
    # [2.1.0] Antes se copiaba portix.img con el nombre portix.iso: un disco
    # crudo que no arranca como CD y que la CI publicaba como si fuera la ISO.
    log(f"[ERROR] no se pudo crear {out.name} (xorriso/genisoimage fallaron; ver el log)")
    sys.exit(1)

def _raiz_iso():
    return ROOTFS_PXR if ROOTFS_PXR.exists() else None

def create_all_isos():
    global _ISO_MODE
    step("CREANDO ISO DUAL BIOS+UEFI")
    # [ISO-RAIZ] La ISO arranca con la misma raiz ext2 que portix.img.
    _empaquetar_raiz_ram()
    made_dual = (
        _try_xorriso_dual() or
        _try_genisoimage_dual()
    )
    if not made_dual:
        if not _try_xorriso_bios_only():
            _ISO_MODE = "disk"
            _iso_fallback(ISO_IMG, "PORTIX")
        else:
            _ISO_MODE = "cdrom"
    else:
        _ISO_MODE = "cdrom"

    ROOTFS_PXR.unlink(missing_ok=True)

def create_vdi():
    step("CREANDO VDI")
    qi = find_tool("qemu-img")
    if not qi: log("[WARN] qemu-img no disponible"); return
    if VDI_IMG.exists(): VDI_IMG.unlink()
    if run_safe([qi,"convert","-U","-f","raw","-O","vdi",str(DISK_IMG),str(VDI_IMG)]) and VDI_IMG.exists():
        log(f"[OK]    portix.vdi — {human(VDI_IMG)} (VirtualBox, BIOS o EFI)")

def create_vmdk():
    step("CREANDO VMDK")
    qi = find_tool("qemu-img")
    if not qi: log("[WARN] qemu-img no disponible"); return
    if VMDK_IMG.exists(): VMDK_IMG.unlink()
    if run_safe([qi,"convert","-U","-f","raw","-O","vmdk",str(DISK_IMG),str(VMDK_IMG)]) and VMDK_IMG.exists():
        log(f"[OK]    portix.vmdk — {human(VMDK_IMG)} (VMware/VirtualBox, BIOS o EFI)")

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
        for qid, ruta, mib, firma in DISCOS_SILICIO:
            if crear_disco_patron(ruta, mib, firma):
                log(f"  Disco de silicio creado: {ruta} ({mib} MiB)")
            silicon_args += ["-drive", f"file={ruta},format=raw,if=none,id=drive-{qid}"]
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
        if _ISO_MODE == "cdrom":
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

# ─────────────────────────────────────────────────────────────────────────────
# summary
# ─────────────────────────────────────────────────────────────────────────────

LIB_DIR = ROOT / "lib"
LIB_BUILD = LIB_DIR / "build"
LIB_A = LIB_BUILD / "libportix.a"
LIB_CC = find_tool("x86_64-elf-gcc")
LIB_OK = LIB_A.exists()

def build_libportix():
    step("VERIFICANDO USERLAND PROPIO EN RUST")
    log("  [INFO] Utilidades propias Rust; binarios de distro se instalan por separado")
    return

def summary():
    el = time.monotonic() - _t0
    W  = 88

    ovmf  = find_ovmf()
    ovmf_s = Path(ovmf).name if ovmf else "NO encontrado — apt install ovmf"

    if _ISO_METHOD in ("xorriso-dual","genisoimage-dual"):
        iso_desc = f"dual BIOS+UEFI ({_ISO_METHOD}, BIT parchado)"
    elif _ISO_METHOD == "xorriso":
        iso_desc = "BIOS-only (no EFI loader)"
    else:
        iso_desc = "disco raw (sin xorriso)"

    def row(text):
        t = text[:W]
        return f"║{t:<{W}}║"

    def sep():
        return "╠" + "═"*W + "╣"

    entries = [
        (RAW_COPY,      "IMG  ", "disco BIOS+UEFI: dd->USB | QEMU --mode=raw / --mode=uefi"),
        (ISO_IMG,       "ISO  ", "híbrida BIOS+UEFI, raíz en RAM, install y persistencia"),
        (VDI_IMG,       "VDI  ", "VirtualBox (IDE o SATA; BIOS o EFI)"),
        (VMDK_IMG,      "VMDK ", "VMware / VirtualBox (BIOS o EFI)"),
        (KERNEL_ELF,    "ELF  ", "núcleo con símbolos: gdb / addr2line"),
    ]

    print()
    print("╔" + "═"*W + "╗")
    print(row("  PORTIX OS v2.2.0-alpha.19 'Chronos' — RESUMEN DE ARTEFACTOS Y DISTRIBUCION"))
    print(sep())
    for p, lbl, uso in entries:
        exists = p.exists() if p else False
        st = "[OK]" if exists else "[--]"
        if exists:
            info = f"{p.name:<24} {human(p):<8}  {uso}"
        else:
            info = "(no generado)"
        print(row(f"  {st} {lbl} {info}"))
    print(sep())
    print(row("  Núcleo:     Rust Puro no_std (0 crates externas)"))
    print(row("  Userland propio: Rust; herramientas Linux externas se instalan por separado"))
    print(row(f"  Modo ISO:   {iso_desc}"))
    print(row(f"  Firmware:   {ovmf_s}"))
    print(row(f"  Tiempo:     {el:.1f} segundos en esta ejecución"))
    print(sep())
    print(row("  Ejecución QEMU BIOS:  python3 scripts/build.py --mode=raw"))
    print(row("  Ejecución QEMU UEFI:  python3 scripts/build.py --mode=uefi"))
    print(row("  Imágenes ISO/VM:      se muestran como OK solo cuando fueron generadas"))
    print(row("  Hardware físico:      validar antes en QEMU; soporte físico no certificado"))
    print(row("  Ayuda completa:       python3 scripts/build.py --help"))
    print("╚" + "═"*W + "╝")

# ─────────────────────────────────────────────────────────────────────────────
# main
# ─────────────────────────────────────────────────────────────────────────────

def main():
    if arg("--help") or arg("-h"):
        print(BUILD_HELP)
        return
    global _t0; _t0 = time.monotonic()
    print("\n╔══════════════════════════════════════════════════════════════════════╗")
    print("║          PORTIX OS v2.2.0-alpha.19 — CONSTRUCCION EXPERIMENTAL                ║")
    print("║         Kernel y utilidades Rust • Dual Boot BIOS/UEFI              ║")
    print("╚══════════════════════════════════════════════════════════════════════╝\n")

    if arg("--clean"): clean(); return
    reset_logs()
    check_tools()

    assemble_boot()
    run([sys.executable, str(ROOT / "scripts" / "mkhello.py")])
    ks = build_kernel_y_stage2()
    # El cargador UEFI va dentro de portix.img (partición 0xEF): antes del disco.
    build_efi_loader()
    create_raw(ks)

    build_libportix()

    if not arg("--no-iso"):
        create_all_isos()
    else:
        log("[SKIP] ISOs omitidas (--no-iso)")

    if not arg("--no-vm"):
        create_vdi()
        create_vmdk()
    else:
        log("[SKIP] VDI/VMDK omitidos (--no-vm)")

    # La directiva de ubicación no autoriza borrar directorios ajenos en /home.
    if arg_val("--persistence") is not None and (PERSISTENT_DISK.is_symlink() or not dentro_de_dist(PERSISTENT_DISK)):
        raise RuntimeError("El disco persistente debe ser un archivo dentro de build/dist")
    if arg_val("--persistence") is not None and not PERSISTENT_DISK.exists():
        step("CREANDO DISCO PERSISTENTE")
        raw = arg_val("--persistence")
        mb = int(raw) if raw is not None and raw.isdigit() else PERSISTENT_MB
        minimo = EXT2_PART_MB + 2
        if mb < minimo:
            log(f"[ERROR] --persistence={mb}: la raiz ocupa {EXT2_PART_MB} MB; hacen falta al menos {minimo}")
            sys.exit(1)
        PERSISTENT_DISK.parent.mkdir(parents=True, exist_ok=True)
        size = mb * 1024 * 1024
        # Archivo disperso, ceros lógicos. La cabecera PXPERS01 sin vincular
        # (bloques lógicos = 0) hace que el núcleo lo adopte en el primer
        # arranque de la ISO (kernel/src/drivers/storage/persistence.rs).
        cab = bytearray(512)
        cab[0:8] = b"PXPERS01"
        struct.pack_into("<II", cab, 8, 1, 4096)
        with PERSISTENT_DISK.open("xb") as f:
            f.truncate(size)
            f.write(bytes(cab))
        log(f"[OK]    {PERSISTENT_DISK.name} — {mb} MB (persistencia de la ISO, sin vincular)")

    summary()

    if not arg("--no-run"):
        run_qemu()

if __name__ == "__main__": main()