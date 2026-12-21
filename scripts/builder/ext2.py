"""La raíz ext2: dueños, modos, fechas del superbloque y el sistema base.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import os, shutil, subprocess, sys
from pathlib import Path
from .config import BUILD, EXT2_PART_IMG, EXT2_PART_MB, EXT2_STAGING, ROOT
from .common import arg, log, run_safe, step
from .reproducible import _normalizar_mtimes, _source_date_epoch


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
    el icono Terminal del escritorio abra bash. Ver scripts/base_packages.py.

    --sin-base lo omite. Sin red el build sigue (aviso) salvo con
    PORTIX_EXIGIR_BASE=1, que la CI activa para no publicar imagenes sin bash."""
    if arg("--sin-base"):
        log("[INFO]  --sin-base: la raiz ext2 NO lleva bash/nano")
        return
    step("SISTEMA BASE (bash + nano de Debian trixie)")
    sys.path.insert(0, str(ROOT / "scripts"))
    try:
        import base_packages
        base_packages.inyectar(EXT2_STAGING)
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
