#!/usr/bin/env python3
"""Sistema base usable: inyecta GNU bash, nano y sus dependencias en la raíz ext2.

Por qué existe
--------------
Hasta v2.0.0 la imagen arrancaba sin bash: había que instalarlo a mano con
`pkg deb-add bash` (21 .deb por la red del invitado). Para que el sistema sea
mínimamente usable desde el primer arranque, `scripts/build.py` llama a este
módulo antes de `mke2fs -d` y la raíz ext2 nace con:

  * GNU bash (`/bin/bash` -> `/usr/bin/bash`) como shell de root,
  * GNU nano como editor de terminal,
  * terminfo (`ncurses-base`) para que nano y readline sepan pintar,
  * desde 2.1.0, las herramientas GNU de uso diario (coreutils: cp, mv, rm,
    od, sort...; grep, sed, find, diff y less) en `/usr/bin`. El PATH de bash
    las antepone; la shell propia (`/bin/sh`) sigue usando `/bin` de Portix,
  * `/etc/bash.bashrc` de Portix (prompt, PATH y ayuda para instalar compiladores).

Los compiladores NO se meten en la imagen: desde bash se instalan con
`pkg deb-update` + `pkg deb-add tcc libc6-dev` (ver docs/BASH_Y_TERMINAL.md).

Origen e integridad
-------------------
Paquetes binarios oficiales de Debian 13 «trixie» (main, amd64), la misma
distribución que usa `pkg deb-add` dentro del sistema:

  1. `InRelease` se verifica con `gpgv` contra `userland/etc/deb-keys/` (las
     mismas claves que confía `pkg`). Sin `gpgv` sólo se avisa, salvo que
     `PORTIX_REQUIRE_SIGNATURE=1` (la CI lo activa) convierta el aviso en error.
  2. `Packages.xz` se comprueba contra el SHA-256 del `InRelease`.
  3. Cada `.deb` se comprueba contra el SHA-256 del índice antes de extraerse.

La extracción es Python puro (`ar` + `tarfile`), así que funciona igual en
Debian, Ubuntu (runners de GitHub) o cualquier anfitrión con Python 3.9+.
Los .deb quedan en `build/cache-base/` (regenerable, ignorado por git).

Uso directo (normalmente lo invoca build.py):
    python3 scripts/base_packages.py --dest build/rootfs-ext2
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import io
import lzma
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import urllib.request
from dataclasses import dataclass
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
CACHE = Path(os.environ.get("PORTIX_CACHE_BASE", RAIZ / "build" / "cache-base"))
CLAVES = RAIZ / "userland" / "etc" / "deb-keys"

ESPEJO = os.environ.get("PORTIX_DEBIAN_MIRROR", "https://deb.debian.org/debian")
SUITE = "trixie"
COMPONENTE = "main"
ARCH = "amd64"

# Lo que pide el usuario final. Las dependencias se resuelven solas.
PAQUETES = ["bash", "nano", "ncurses-base",
            # 2.1.0: sin cp/mv/rm/od la terminal bash no servía para trabajar.
            "coreutils", "grep", "sed", "findutils", "diffutils", "less"]

# Dependencias declaradas que no hacen falta para EJECUTAR bash/nano en
# Portix y que pisarían ficheros propios del sistema (os-release, which...).
EXCLUIDOS = {"base-files", "debianutils", "libc-bin", "dpkg", "install-info",
             "tzdata", "sensible-utils", "perl-base"}

# Árboles que no aportan nada en la imagen y sólo ocupan sitio. Excepción:
# `usr/share/doc/<paquete>/copyright` se conserva siempre (licencias GPL/LGPL
# de bash, nano, glibc y ncurses: deben viajar con los binarios).
PODAR = ("usr/share/doc/", "usr/share/man/", "usr/share/info/",
         "usr/share/locale/", "usr/share/lintian/", "usr/share/bug/",
         "usr/share/menu/")

# [T-237] Conversores de glibc (`gconv`). libc6 de trixie trae 253 módulos (8 MB: IBM, BIG5,
# CNS…); en la raíz llaman a `iconv_open` bash, diff, cmp, sdiff, diff3 y printf. Se queda el
# conjunto base que el propio glibc declara en `gconv-modules` (8 módulos, 165 KB: ISO-8859-1,
# ISO-8859-15, CP1252, ANSI_X3.110, UTF-16, UTF-32, UNICODE y UTF-7) y se quitan
# `gconv-modules.d/gconv-modules-extra.conf`, que declara el resto, sus módulos y
# `gconv-modules.cache`, que los nombraría (sin caché glibc lee `gconv-modules`). La suite
# completa no pierde comprobaciones con esto. Para recuperar el resto dentro de Portix:
# `pkg deb-add libc6` o cualquier paquete que dependa de él vuelve a desplegar libc6 entero (la
# base no lo registra como instalado); la suite lo prueba con `pkg deb-add hello` (T-004).
# Medida en docs/evidencias/t237/medida.md.
GCONV_DIR = "usr/lib/x86_64-linux-gnu/gconv"
GCONV_REQUIRED_MODULES = ("UTF-16", "ISO8859-1")


@dataclass(frozen=True)
class GconvPruneResult:
    """Lo que deja `prune_gconv`: módulos que quedan y bytes que quedan y que se quitaron."""
    kept_modules: list[str]
    kept_bytes: int
    removed_bytes: int


def declared_gconv_modules(config_text: str) -> set[str]:
    """Ficheros (sin `.so`) que nombran las líneas `module` de un `gconv-modules`."""
    modules = set()
    for line in config_text.splitlines():
        fields = line.split("#", 1)[0].split()
        if len(fields) >= 4 and fields[0] == "module":
            modules.add(fields[3])
    return modules


def _remove_file(path: Path) -> int:
    size = path.lstat().st_size
    path.unlink()
    return size


def _remove_extra_configs(gconv_dir: Path) -> int:
    """Quita `gconv-modules.d/` (declara los módulos que no quedan) y la caché, que los nombra."""
    removed = 0
    extra_dir = gconv_dir / "gconv-modules.d"
    if extra_dir.is_dir():
        for config in sorted(extra_dir.iterdir()):
            removed += _remove_file(config)
        extra_dir.rmdir()
    cache = gconv_dir / "gconv-modules.cache"
    if cache.exists():
        removed += _remove_file(cache)
    return removed


def _installed_modules(gconv_dir: Path) -> list[str]:
    return sorted(f.stem for f in gconv_dir.iterdir() if f.suffix == ".so")


def prune_gconv(root: Path) -> GconvPruneResult:
    """Deja en `GCONV_DIR` solo los módulos que declara `gconv-modules`."""
    gconv_dir = Path(root) / GCONV_DIR
    base_config = gconv_dir / "gconv-modules"
    if not base_config.is_file():
        raise SystemExit(f"[BASE] ERROR: no existe {GCONV_DIR}/gconv-modules (¿cambió libc6?)")
    declared = declared_gconv_modules(base_config.read_text(encoding="utf-8", errors="replace"))
    for required in GCONV_REQUIRED_MODULES:
        if required not in declared or not (gconv_dir / f"{required}.so").is_file():
            raise SystemExit(f"[BASE] ERROR: gconv-modules no declara {required} o falta su módulo")

    removed_bytes = _remove_extra_configs(gconv_dir)
    for module in _installed_modules(gconv_dir):
        if module not in declared:
            removed_bytes += _remove_file(gconv_dir / f"{module}.so")

    kept = _installed_modules(gconv_dir)
    if set(kept) != declared:
        raise SystemExit(f"[BASE] ERROR: gconv incoherente: módulos {kept}, declarados {sorted(declared)}")
    kept_bytes = sum(f.stat().st_size for f in gconv_dir.iterdir() if f.is_file())
    return GconvPruneResult(kept, kept_bytes, removed_bytes)


BASHRC_PORTIX = r"""# /etc/bash.bashrc — generado por scripts/base_packages.py (Portix OS)
# Se lee en cada bash interactivo. Para cambios personales usa ~/.bashrc.
[ -z "$PS1" ] && return

export PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
export TERM="${TERM:-xterm}"
export EDITOR=nano
export PAGER=less
shopt -s checkwinsize histappend
HISTSIZE=1000

PS1='\[\e[1;32m\]\u@portix\[\e[0m\]:\[\e[1;34m\]\w\[\e[0m\]\$ '

alias ll='ls -l'
alias la='ls -la'

portix_help() {
    cat <<'EOF'
Portix OS - terminal GNU bash
  nano archivo.c                editar (Ctrl+O guarda, Ctrl+X sale)
  pkg deb-update                descargar el indice firmado de Debian 13 (red)
  pkg deb-add tcc libc6-dev     compilador C (TinyCC) con cabeceras de glibc
  tcc -o hola hola.c && ./hola  compilar y ejecutar C aqui mismo
  pkg deb-add <paquete>         cualquier otro .deb: make, python3, git...
  cp mv rm od sort grep sed     herramientas GNU (coreutils, grep, sed, find, diff)
  exit                          cerrar la terminal y volver al escritorio
EOF
}
alias portix-help=portix_help

[ -r "$HOME/.bashrc" ] && [ "$HOME/.bashrc" != /etc/bash.bashrc ] && . "$HOME/.bashrc"
"""

PROFILE_PORTIX = """# /etc/profile — generado por scripts/base_packages.py (Portix OS)
export PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin
export EDITOR=nano
if [ -n "$BASH_VERSION" ] && [ -r /etc/bash.bashrc ]; then
    . /etc/bash.bashrc
fi
"""


def log(msg: str) -> None:
    print(f"[BASE] {msg}", flush=True)


# ── Descargas ────────────────────────────────────────────────────────────────

def descargar(url: str, intentos: int = 4) -> bytes:
    ultimo = None
    for i in range(intentos):
        try:
            req = urllib.request.Request(url, headers={"User-Agent": "portix-build/1"})
            with urllib.request.urlopen(req, timeout=60) as r:
                return r.read()
        except Exception as e:  # red inestable en CI: reintentar con espera
            ultimo = e
            time.sleep(2 * (i + 1))
    raise RuntimeError(f"no se pudo descargar {url}: {ultimo}")


def sha256(datos: bytes) -> str:
    return hashlib.sha256(datos).hexdigest()


# ── Firma del InRelease ──────────────────────────────────────────────────────

def _desarmar(asc: str) -> bytes:
    """Bloque OpenPGP ASCII-armored -> binario (lo que entiende gpgv)."""
    salida = b""
    for bloque in asc.split("-----BEGIN PGP PUBLIC KEY BLOCK-----")[1:]:
        cuerpo = bloque.split("-----END PGP PUBLIC KEY BLOCK-----")[0]
        lineas = cuerpo.strip().splitlines()
        # cabeceras opcionales hasta la primera línea vacía
        if "" in [l.strip() for l in lineas]:
            idx = [l.strip() for l in lineas].index("")
            if any(":" in l for l in lineas[:idx]):
                lineas = lineas[idx + 1:]
        datos = "".join(l.strip() for l in lineas if l.strip() and not l.startswith("="))
        salida += base64.b64decode(datos)
    return salida


def verificar_inrelease(inrelease: bytes) -> None:
    exigir = os.environ.get("PORTIX_REQUIRE_SIGNATURE") == "1"
    gpgv = shutil.which("gpgv")
    claves = sorted(CLAVES.glob("*.asc"))
    if not gpgv or not claves:
        msg = "gpgv o claves ausentes: InRelease SIN verificar (sólo SHA-256 por paquete)"
        if exigir:
            raise SystemExit(f"[BASE] ERROR: {msg} y PORTIX_REQUIRE_SIGNATURE=1")
        log(f"AVISO: {msg}")
        return
    with tempfile.TemporaryDirectory(prefix="portix-gpgv-") as tmp:
        anillo = Path(tmp) / "debian.gpg"
        anillo.write_bytes(b"".join(_desarmar(c.read_text()) for c in claves))
        rel = Path(tmp) / "InRelease"
        rel.write_bytes(inrelease)
        r = subprocess.run([gpgv, "--status-fd", "1", "--keyring", str(anillo), str(rel)],
                           capture_output=True, text=True)
    # InRelease lleva varias firmas (claves de trixie y de otras ramas). gpgv
    # devuelve != 0 si falta CUALQUIERA de las públicas; basta con que una
    # firma de una clave confiada sea válida y ninguna sea mala.
    estado = r.stdout.splitlines()
    buenas = [l.split()[2] for l in estado if l.startswith("[GNUPG:] VALIDSIG")]
    malas = [l for l in estado if l.startswith(("[GNUPG:] BADSIG", "[GNUPG:] ERRSIG")) and "NO_PUBKEY" not in l]
    malas = [l for l in malas if not l.startswith("[GNUPG:] ERRSIG") or not l.rstrip().endswith(" 9")]
    if not buenas or any(l.startswith("[GNUPG:] BADSIG") for l in malas):
        raise SystemExit(f"[BASE] ERROR: firma de InRelease RECHAZADA por gpgv:\n{r.stderr[-1500:]}")
    log(f"InRelease de {SUITE}: firma OpenPGP válida de {buenas[0]} (gpgv)")


def sha_de_release(texto: str, ruta: str) -> tuple[str, int]:
    en_sha = False
    for linea in texto.splitlines():
        if linea.startswith("SHA256:"):
            en_sha = True
            continue
        if en_sha:
            if not linea.startswith(" "):
                break
            partes = linea.split()
            if len(partes) == 3 and partes[2] == ruta:
                return partes[0], int(partes[1])
    raise SystemExit(f"[BASE] ERROR: InRelease no lista {ruta}")


# ── Índice y dependencias ────────────────────────────────────────────────────

def leer_indice() -> dict[str, dict]:
    CACHE.mkdir(parents=True, exist_ok=True)
    inrelease = descargar(f"{ESPEJO}/dists/{SUITE}/InRelease")
    verificar_inrelease(inrelease)
    texto = inrelease.decode("utf-8", "replace")
    ruta = f"{COMPONENTE}/binary-{ARCH}/Packages.xz"
    esperado, tam = sha_de_release(texto, ruta)
    comprimido = descargar(f"{ESPEJO}/dists/{SUITE}/{ruta}")
    if len(comprimido) != tam or sha256(comprimido) != esperado:
        raise SystemExit("[BASE] ERROR: Packages.xz no coincide con el InRelease firmado")
    log(f"índice {SUITE}/{COMPONENTE}/{ARCH}: {tam} bytes, SHA-256 verificado")
    paquetes: dict[str, dict] = {}
    proveedores: dict[str, list[str]] = {}
    for estrofa in lzma.decompress(comprimido).decode("utf-8", "replace").split("\n\n"):
        campos: dict[str, str] = {}
        clave = None
        for linea in estrofa.splitlines():
            if linea.startswith((" ", "\t")) and clave:
                campos[clave] += "\n" + linea.strip()
            elif ":" in linea:
                clave, valor = linea.split(":", 1)
                campos[clave] = valor.strip()
        nombre = campos.get("Package")
        if not nombre:
            continue
        paquetes[nombre] = campos
        for prov in campos.get("Provides", "").split(","):
            prov = prov.split("(")[0].strip()
            if prov:
                proveedores.setdefault(prov, []).append(nombre)
    paquetes["__proveedores__"] = proveedores  # type: ignore[assignment]
    return paquetes


def _deps(campos: dict) -> list[str]:
    salida = []
    for campo in ("Pre-Depends", "Depends"):
        for clausula in campos.get(campo, "").split(","):
            clausula = clausula.strip()
            if not clausula:
                continue
            alternativa = clausula.split("|")[0]
            nombre = alternativa.split("(")[0].split(":")[0].strip()
            if nombre:
                salida.append(nombre)
    return salida


def resolver(indice: dict, pedidos: list[str]) -> list[dict]:
    proveedores = indice["__proveedores__"]
    vistos: set[str] = set()
    orden: list[dict] = []
    pendientes = list(pedidos)
    while pendientes:
        nombre = pendientes.pop(0)
        if nombre in vistos or nombre in EXCLUIDOS:
            continue
        vistos.add(nombre)
        campos = indice.get(nombre)
        if campos is None:
            alternativas = proveedores.get(nombre, [])
            if not alternativas:
                raise SystemExit(f"[BASE] ERROR: '{nombre}' no está en {SUITE}")
            pendientes.insert(0, alternativas[0])
            continue
        orden.append(campos)
        pendientes.extend(d for d in _deps(campos) if d not in vistos)
    return orden


# ── Extracción de .deb (ar + tar) ────────────────────────────────────────────

def miembros_ar(datos: bytes):
    if not datos.startswith(b"!<arch>\n"):
        raise ValueError("no es un archivo ar")
    pos = 8
    while pos + 60 <= len(datos):
        cab = datos[pos:pos + 60]
        nombre = cab[:16].decode().strip().rstrip("/")
        tam = int(cab[48:58].decode().strip())
        pos += 60
        yield nombre, datos[pos:pos + tam]
        pos += tam + (tam & 1)


def abrir_data_tar(nombre: str, blob: bytes) -> tarfile.TarFile:
    if nombre.endswith(".zst"):
        zstd = shutil.which("zstd")
        if not zstd:
            raise SystemExit("[BASE] ERROR: paquete con data.tar.zst y sin `zstd` en el anfitrión")
        blob = subprocess.run([zstd, "-dc"], input=blob, capture_output=True, check=True).stdout
        return tarfile.open(fileobj=io.BytesIO(blob), mode="r:")
    return tarfile.open(fileobj=io.BytesIO(blob), mode="r:*")


def extraer_deb(deb: bytes, destino: Path) -> int:
    n = 0
    for nombre, blob in miembros_ar(deb):
        if not nombre.startswith("data.tar"):
            continue
        with abrir_data_tar(nombre, blob) as tar:
            for m in tar.getmembers():
                ruta = m.name.lstrip("./")
                licencia = ruta.startswith("usr/share/doc/") and ruta.endswith("/copyright")
                if not ruta or (ruta.startswith(PODAR) and not licencia) or ".." in Path(ruta).parts:
                    continue
                final = destino / ruta
                # `/bin` y `/sbin` de Portix son directorios reales con las
                # herramientas propias: un .deb nunca las sustituye.
                if ruta.split("/", 1)[0] in ("bin", "sbin") and not m.isdir() \
                        and (final.exists() or final.is_symlink()):
                    continue
                if m.isdir():
                    if final.is_symlink():
                        continue  # puente merged-/usr ya tendido
                    final.mkdir(parents=True, exist_ok=True)
                    continue
                final.parent.mkdir(parents=True, exist_ok=True)
                if final.is_symlink() or final.exists():
                    if final.is_dir() and not final.is_symlink():
                        continue
                    final.unlink()
                if m.issym():
                    os.symlink(m.linkname, final)
                elif m.islnk():
                    origen = destino / m.linkname.lstrip("./")
                    if origen.exists():
                        shutil.copy2(origen, final)
                elif m.isfile():
                    with tar.extractfile(m) as f:  # type: ignore[union-attr]
                        final.write_bytes(f.read())
                    os.chmod(final, m.mode & 0o7777)
                else:
                    continue
                n += 1
    return n


# ── Integración con la raíz ext2 ─────────────────────────────────────────────

def puentes_usr_merged(destino: Path) -> None:
    """Mismo contrato que `pkg deb-add`."""
    for ruta, objetivo in (("lib64", "usr/lib64"),
                           ("lib/x86_64-linux-gnu", "../usr/lib/x86_64-linux-gnu")):
        p = destino / ruta
        p.parent.mkdir(parents=True, exist_ok=True)
        if p.is_symlink():
            continue
        if p.is_dir():
            if any(p.iterdir()):
                log(f"aviso: {ruta} es un directorio con contenido; no se convierte en puente")
                continue
            p.rmdir()
        os.symlink(objetivo, p)
    (destino / "usr" / "lib64").mkdir(parents=True, exist_ok=True)
    (destino / "usr" / "lib" / "x86_64-linux-gnu").mkdir(parents=True, exist_ok=True)


def enlaces_bin(destino: Path) -> None:
    """`/bin` de Portix es un directorio real: se enlazan sólo los binarios nuevos."""
    for binario in ("bash", "nano", "rbash"):
        real = destino / "usr" / "bin" / binario
        enlace = destino / "bin" / binario
        if real.exists() and not enlace.exists() and not enlace.is_symlink():
            enlace.parent.mkdir(parents=True, exist_ok=True)
            os.symlink(f"/usr/bin/{binario}", enlace)


def configurar(destino: Path) -> None:
    etc = destino / "etc"
    etc.mkdir(parents=True, exist_ok=True)
    (etc / "bash.bashrc").write_text(BASHRC_PORTIX)
    (etc / "profile").write_text(PROFILE_PORTIX)
    shells = etc / "shells"
    actuales = shells.read_text().split() if shells.exists() else ["/bin/sh"]
    for s in ("/bin/sh", "/bin/bash", "/usr/bin/bash"):
        if s not in actuales:
            actuales.append(s)
    shells.write_text("\n".join(actuales) + "\n")
    passwd = etc / "passwd"
    if passwd.exists():
        lineas = []
        for l in passwd.read_text().splitlines():
            campos = l.split(":")
            if len(campos) == 7 and campos[0] in ("root", "user"):
                campos[6] = "/bin/bash"
            lineas.append(":".join(campos))
        passwd.write_text("\n".join(lineas) + "\n")
    for home in (destino / "root", destino / "home" / "user"):
        home.mkdir(parents=True, exist_ok=True)


def inyectar(destino: Path, paquetes: list[str] | None = None) -> list[str]:
    destino = Path(destino)
    indice = leer_indice()
    plan = resolver(indice, paquetes or PAQUETES)
    log(f"plan ({len(plan)} paquetes): " + " ".join(f"{p['Package']}_{p['Version']}" for p in plan))
    puentes_usr_merged(destino)
    hechos = []
    for campos in plan:
        fichero = campos["Filename"]
        local = CACHE / Path(fichero).name
        esperado = campos["SHA256"]
        datos = local.read_bytes() if local.exists() else b""
        if sha256(datos) != esperado:
            datos = descargar(f"{ESPEJO}/{fichero}")
            if sha256(datos) != esperado:
                raise SystemExit(f"[BASE] ERROR: SHA-256 de {fichero} no coincide con el índice")
            local.write_bytes(datos)
        n = extraer_deb(datos, destino)
        hechos.append(f"{campos['Package']}_{campos['Version']}")
        log(f"{campos['Package']} {campos['Version']}: {n} entradas")
    enlaces_bin(destino)
    configurar(destino)
    gconv = prune_gconv(destino)
    log(f"gconv: quedan {len(gconv.kept_modules)} módulos ({' '.join(gconv.kept_modules)}), "
        f"{gconv.kept_bytes} bytes; quitados {gconv.removed_bytes} bytes")
    for imprescindible in ("bash", "nano", "cp", "mv", "rm", "od", "grep", "sed"):
        if not (destino / "usr" / "bin" / imprescindible).exists():
            raise SystemExit(f"[BASE] ERROR: tras la extracción no existe usr/bin/{imprescindible}")
    log(f"[BASE-OK] {' '.join(hechos)}")
    return hechos


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--dest", required=True, help="árbol de la raíz ext2 (build/rootfs-ext2)")
    ap.add_argument("--package", action="append", help="paquete extra (repetible)")
    a = ap.parse_args()
    inyectar(Path(a.dest), PAQUETES + (a.package or []))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
