#!/usr/bin/env python3
"""[T-294] Instalación permanente de principio a fin, como lo haría un usuario.

Lo invoca `scripts/ci_boot.py` como caso `inst-persist` (tras `inst-uefi`);
también se puede correr a mano: `python3 scripts/install_persist_check.py`.
Si `build/dist/portix.iso` existe se arranca desde la ISO, como con
`install` de T-238; si no (máquinas sin xorriso) se usa `portix.img` como
origen con `snapshot=on` en ese único disco: el ejercicio para el núcleo es
el mismo (no distingue el origen) y la imagen del anfitrión no se toca.

Fases (serie interactiva por la consola del núcleo, como install_check):

  S1  Desde el origen, con el disco vacío adjunto: red y el repo HTTPS local
      del build (`pkg update`, `pkg install busybox-static`), dos ficheros
      de /home (uno directo y otro en /home/alice-t294/) e
      `install N confirm`.
  D1  Reinicio desde el disco instalado: llega a PID 1, `run busybox` corre
      (el paquete de `pkg` sigue) y los dos ficheros conservan su contenido.
  S2  Desde el origen otra vez: `install N confirm` (sin petición expresa
      de borrado) sobre el disco ya instalado; debe anunciar la restauración
      del /home anterior.
  D2  Reinicio desde el disco: arranca y el /home sigue intacto.

Y en el anfitrión, tras S1: la zona de arranque del disco es byte a byte la
de portix.img (install_check.boot_zone_mismatch).

El apagado entre fases es `poweroff` por la consola (ACPI), para que las
escrituras del invitado lleguen al disco antes de cerrar QEMU; si no
responde en 30 s, se termina el proceso como hace install_check.

Los logs quedan en build/logs/persist-{s1,d1,s2,d2}.log.
"""
from __future__ import annotations

import argparse
import http.server
import os
import socketserver
import ssl
import sys
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import install_check  # noqa: E402
from install_check import _SerialConsole, pick_target_disk  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "build" / "dist"
PKGS = ROOT / "build" / "packages"
LOGS = ROOT / "build" / "logs"
DISK = ROOT / "build" / "instalado-persist.img"

READY_MARKER = install_check.READY_MARKER
DONE_MARKER = install_check.DONE_MARKER
ERROR_MARKER = install_check.ERROR_MARKER
FAILURE = ("=== KERNEL PANIC ===", "[DEGRADED MODE]", "EXCEPCION NO RECUPERABLE")

HOME_FILE, HOME_TEXT = "/home/portix-t294.txt", "hola-portix-t294"
SUB_DIR = "/home/alice-t294"
SUB_FILE, SUB_TEXT = "/home/alice-t294/nota.txt", "nota-t294"
PKG_NAME = "busybox-static"


# ── Repo HTTPS local (el mismo que usa el arnés de la suite) ──────────────
class _QuietHandler(http.server.SimpleHTTPRequestHandler):
    timeout = 60

    def __init__(self, *args, **kwargs):
        super().__init__(*args, directory=str(PKGS), **kwargs)

    def log_message(self, *args):  # el serie ya habla de sobra
        pass


class _Server(socketserver.ThreadingMixIn, socketserver.TCPServer):
    daemon_threads = True
    allow_reuse_address = True


class HttpsRepo:
    """Sirve build/packages por HTTPS en 8443 con el certificado del build
    (SAN 10.0.2.2): es el repo que `pkg` consulta en 10.0.2.2:8443."""

    def __enter__(self):
        ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        ctx.load_cert_chain(str(PKGS / "tls" / "server.crt"), str(PKGS / "tls" / "server.key"))
        self.httpd = _Server(("0.0.0.0", 8443), _QuietHandler)
        self.httpd.socket = ctx.wrap_socket(self.httpd.socket, server_side=True)
        self.thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
        self.thread.start()
        return self

    def __exit__(self, *exc):
        self.httpd.shutdown()
        self.httpd.server_close()
        return False


# ── Comandos QEMU de cada sesión ──────────────────────────────────────────
def source_command(base: list[str], source: Path, use_iso: bool, disk: Path, nic: bool) -> list[str]:
    cmd = [*base, "-serial", "stdio"]
    if use_iso:
        cmd += ["-drive", f"format=raw,file={source},media=cdrom", "-boot", "order=d"]
    else:
        # Sólo el origen lleva snapshot: lo que `install` escriba en el disco
        # destino sí tiene que quedar en el fichero.
        cmd += ["-drive", f"format=raw,file={source},if=ide,index=0,media=disk,snapshot=on"]
    cmd += ["-drive", f"format=raw,file={disk},if=ide,index=1,media=disk"]
    if nic:
        cmd += ["-nic", "user,model=e1000"]
    return cmd


def disk_command(base: list[str], disk: Path) -> list[str]:
    return [*base, "-serial", "stdio",
            "-drive", f"format=raw,file={disk},if=ide,index=0,media=disk"]


# ── Diálogo con la consola ────────────────────────────────────────────────
def _ready(console: _SerialConsole, deadline: float, failures: tuple[str, ...]) -> bool:
    if console.wait_for((READY_MARKER, *failures), deadline) == READY_MARKER:
        time.sleep(2)   # como install_check: deja respirar a la consola
        return True
    return False


def _run(console: _SerialConsole, line: str, markers: tuple[str, ...],
         deadline: float, settle: float = 2.0) -> str | None:
    start = console.send(line)
    found = console.wait_for(markers, deadline, start) if markers else None
    time.sleep(settle)
    return found


def _poweroff(console: _SerialConsole, wait: float = 30.0):
    try:
        console.send("poweroff")
    except (BrokenPipeError, OSError):
        pass
    t0 = time.monotonic()
    while time.monotonic() - t0 < wait and console.process.poll() is None:
        time.sleep(0.5)
    console.close()


def _install_via_console(console: _SerialConsole, deadline: float,
                         failures: tuple[str, ...], extra: str = "") -> tuple[bool, str]:
    """`install`, elegir el único disco libre y confirmar. (ok, texto del tramo)."""
    start = console.send("install")
    console.wait_for(("Discos:",), deadline, start)
    time.sleep(2)
    target = pick_target_disk(console.text(start))
    if target is None:
        return False, "`install` no lista un único disco libre"
    line = f"install {target} confirm" + (f" {extra}" if extra else "")
    start = console.send(line)
    found = console.wait_for((DONE_MARKER, ERROR_MARKER, *failures), deadline, start)
    if found != DONE_MARKER:
        detail = next((l.strip() for l in console.text(start).splitlines()
                       if ERROR_MARKER in l), found)
        return False, f"{line} no terminó: {detail or 'plazo agotado'}"
    return True, console.text(start)


# ── Sesiones ──────────────────────────────────────────────────────────────
def session_source(base: list[str], source: Path, use_iso: bool, disk: Path, log: Path,
                   deadline: float, prepare: bool, failures: tuple[str, ...]) -> tuple[bool, str]:
    """Sesión desde el origen. Con prepare: pkg + ficheros de /home e instala;
    sin prepare (reinstalación): sólo instala y exige el anuncio de restauración."""
    cmd = source_command(base, source, use_iso, disk, nic=prepare)
    print(f"[PERSIST] {'preparar e instalar' if prepare else 'reinstalar'}: {' '.join(cmd)}", flush=True)
    console = _SerialConsole(cmd, log)
    try:
        if not _ready(console, deadline, failures):
            return False, "el origen no llegó a PID 1"
        if prepare:
            if _run(console, "run pkg update", ("[PKG-UPDATE-OK]",), deadline) != "[PKG-UPDATE-OK]":
                return False, "pkg update no llegó a [PKG-UPDATE-OK] (¿repo HTTPS local en 8443?)"
            if _run(console, f"run pkg install {PKG_NAME}",
                    (f"[OK] Paquete '{PKG_NAME}'",), deadline) is None:
                return False, f"pkg install {PKG_NAME} no confirmó la instalación"
            # La consola del núcleo no crea carpetas en la ext2 raíz (su mkdir
            # va a la FAT); busybox sí, por syscalls.
            _run(console, f"run busybox mkdir {SUB_DIR}", (), deadline, settle=3.0)
            for path, text in ((HOME_FILE, HOME_TEXT), (SUB_FILE, SUB_TEXT)):
                if _run(console, f"write {path} {text}", ("[OK] Escrito",), deadline) is None:
                    return False, f"write {path} no confirmó"
        ok, text = _install_via_console(console, deadline, failures)
        if not ok:
            return False, text
        if prepare:
            return True, "instalado con paquetes y /home"
        if "restaurado:" not in text:
            return False, "install no anunció la restauración del /home anterior"
        return True, "reinstalado conservando el /home"
    finally:
        _poweroff(console)


def session_disk(base: list[str], disk: Path, log: Path, deadline: float,
                 check_pkg: bool, failures: tuple[str, ...]) -> tuple[bool, str]:
    """Reinicio desde el disco instalado: PID 1, (paquete) y /home intacto."""
    cmd = disk_command(base, disk)
    print(f"[PERSIST] verificar disco: {' '.join(cmd)}", flush=True)
    console = _SerialConsole(cmd, log)
    try:
        if not _ready(console, deadline, failures):
            return False, "el disco instalado no llegó a PID 1"
        if check_pkg and _run(console, "run busybox", ("BusyBox",), deadline) is None:
            return False, "busybox no corre desde el disco instalado (¿sigue el paquete de pkg?)"
        for path, text in ((HOME_FILE, HOME_TEXT), (SUB_FILE, SUB_TEXT)):
            if _run(console, f"cat {path}", (text,), deadline) is None:
                return False, f"{path} no conserva su contenido tras el reinicio"
        return True, "arranca y el /home está intacto"
    finally:
        _poweroff(console)


# ── Comprobación completa ─────────────────────────────────────────────────
def check_persist(base_command: list[str], iso: Path, image: Path, disk: Path,
                  logdir: Path, timeout: float,
                  failure_markers: tuple[str, ...] = FAILURE) -> install_check.InstallResult:
    """[T-294] Instalar en un disco vacío, reiniciar en él con paquetes de
    `pkg` y un fichero de /home conservados, reinstalar sin más petición y
    comprobar que el /home no se destruye. `timeout` es el presupuesto total."""
    started = time.monotonic()
    deadline = started + timeout
    logdir.mkdir(parents=True, exist_ok=True)
    use_iso = iso.is_file()
    source = iso if use_iso else image
    if not source.is_file():
        return install_check.InstallResult(
            False, f"falta el origen ({source.name}); construye antes", time.monotonic() - started)
    for needed in (PKGS / "index.txt", PKGS / f"{PKG_NAME}.pkg",
                   PKGS / "tls" / "server.crt", PKGS / "tls" / "server.key"):
        if not needed.is_file():
            return install_check.InstallResult(
                False, f"falta {needed.relative_to(ROOT)} (¿build.py sin completar?)",
                time.monotonic() - started)

    def fail(phase: str, why: str) -> install_check.InstallResult:
        return install_check.InstallResult(False, f"{phase}: {why}", time.monotonic() - started)

    disk.unlink(missing_ok=True)
    with open(disk, "wb") as f:
        f.truncate(install_check.required_disk_bytes(image))   # disperso, como install_check
    try:
        repo = HttpsRepo().__enter__()
    except OSError as e:
        return fail("repo", f"no se pudo servir build/packages por HTTPS en 8443: {e}")
    try:
        ok, why = session_source(base_command, source, use_iso, disk,
                                 logdir / "persist-s1.log", deadline, prepare=True,
                                 failures=failure_markers)
        if not ok:
            return fail("S1 instalar", why)
        mismatch = install_check.boot_zone_mismatch(disk, image)
        if mismatch:
            return fail("S1 instalar", mismatch)
        ok, why = session_disk(base_command, disk, logdir / "persist-d1.log",
                               deadline, check_pkg=True, failures=failure_markers)
        if not ok:
            return fail("D1 reinicio", why)
        ok, why = session_source(base_command, source, use_iso, disk,
                                 logdir / "persist-s2.log", deadline, prepare=False,
                                 failures=failure_markers)
        if not ok:
            return fail("S2 reinstalar", why)
        ok, why = session_disk(base_command, disk, logdir / "persist-d2.log",
                               deadline, check_pkg=False, failures=failure_markers)
        if not ok:
            return fail("D2 reinicio", why)
    finally:
        repo.__exit__()
    return install_check.InstallResult(
        True, "instalado, paquetes de pkg vivos tras el reinicio y /home conservado al reinstalar",
        time.monotonic() - started)


def _qemu_base(memory: str) -> tuple[list[str], float]:
    """Base mínima para el uso suelto; ci_boot.py pasa la suya (con su opción de CPU)."""
    if os.access("/dev/kvm", os.R_OK | os.W_OK):
        acel = ["-accel", "kvm", "-cpu", "host"]
        per_case = 240.0
    else:
        acel = ["-accel", "tcg", "-cpu", "max"]
        per_case = 600.0
    base = ["qemu-system-x86_64", *acel, "-m", memory, "-smp", "2",
            "-display", "none", "-vga", "std", "-no-reboot", "-monitor", "none"]
    return base, per_case


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--memory", default="1G")
    ap.add_argument("--timeout", type=float, default=None,
                    help="presupuesto total (defecto: el doble del plazo por caso de ci_boot)")
    args = ap.parse_args()
    base, per_case = _qemu_base(args.memory)
    budget = args.timeout or per_case * 2
    result = check_persist(base, DIST / "portix.iso", DIST / "portix.img", DISK, LOGS, budget)
    print(f"[PERSIST] {'OK  ' if result.ok else 'FALLO'} en {result.seconds:.0f} s: {result.reason}", flush=True)
    return 0 if result.ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
