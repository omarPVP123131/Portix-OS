"""[T-010] Reproducibilidad: fechas fijas, identificadores estables y openssl.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import os, shutil
from pathlib import Path
from datetime import datetime
from .common import log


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
