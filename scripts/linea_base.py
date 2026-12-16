#!/usr/bin/env python3
"""Línea base de rendimiento: Portix frente a Alpine y Debian en la misma VM.

Los tres sistemas arrancan en la MISMA máquina virtual (QEMU `pc`, 512 MiB,
2 vCPU, disco IDE, e1000 con red de usuario, consola serie; KVM si el anfitrión
lo ofrece y, si no, TCG) y ejecutan el MISMO binario estático, `px-banco`
(userland/c_linux/px-banco.c, ABI de Linux), compilado aquí con el gcc del
anfitrión. El binario no va en la imagen de Portix (T-029: Portix no distribuye
utilidades propias en C):
  * Portix lo descarga por HTTP del anfitrión (`curl`, 10.0.2.2) a /root, y lo
    ejecuta allí: la E/S de fichero va a su raíz ext2 en el disco IDE.
  * Alpine (ISO `virt`) y Debian (imagen `nocloud`) lo leen de un disco ext2
    aparte, en el mismo controlador IDE, y su E/S de fichero va a ese disco
    (también ext2).

Mide además el arranque (desde que arranca QEMU hasta que la consola acepta
órdenes: el prompt de Portix, el `login:` de Alpine y Debian) y la memoria en
reposo (/proc/meminfo, 15 s después de arrancar).

Las imágenes de Alpine y Debian van fijadas por versión y suma; Debian se
prepara una vez (sin el asistente de primer arranque y con la consola serie
entrando como root) con `debugfs`, sin montar nada.

Uso:
  python3 scripts/linea_base.py [--sistemas portix,portix-no-traces,alpine,debian] [--ms 300]
          [--reps 5] [--accel auto|kvm|tcg] [--img build/dist/portix.img]
Deja build/linea_base/resultados.json y la tabla en Markdown (también en
build/linea_base/tabla.md).

`portix-no-traces` es la misma imagen con `/proc/sys/portix/process_traces` a 0
antes de px-banco: las trazas de procesos ([FORK], PROC: exit, SCHED…) siguen
en dmesg pero no pasan por el UART, que con KVM cuesta una salida de la VM por
byte. La diferencia entre las dos columnas es lo que cuestan esas trazas.
"""
import argparse
import collections
import datetime
import functools
import hashlib
import http.server
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.request
from pathlib import Path

import qemu_console  # [2.2.0] consola de Portix por virtio-console
from c_del_repo import AVISOS as AVISOS_C  # [T-216] -Wall -Wextra -Werror

RAIZ = Path(__file__).resolve().parent.parent
FUENTE = RAIZ / "userland" / "c_linux" / "px-banco.c"
SALIDA = RAIZ / "build" / "linea_base"
CACHE = Path(os.environ.get("PORTIX_CACHE_BASE", "/var/tmp/cache-base")) / "linea-base"

ALPINE = {
    "nombre": "Alpine Linux 3.25.0 (virt)",
    "url": "https://dl-cdn.alpinelinux.org/alpine/v3.25/releases/x86_64/alpine-virt-3.25.0-x86_64.iso",
    "fichero": "alpine-virt-3.25.0-x86_64.iso",
    "sha256": "185c413aa9120a3a44caa6a63f8591fd4780f20a551fd3f9a7c96851f3c83360",
}
DEBIAN = {
    "nombre": "Debian 13 trixie (nocloud 20261130-2678)",
    "url": "https://cloud.debian.org/images/cloud/trixie/20261130-2678/debian-13-nocloud-amd64-20261130-2678.qcow2",
    "fichero": "debian-13-nocloud-amd64-20261130-2678.qcow2",
    "sha512": "b2afdb141b26bb461a6bb7afe7f31c6f41cbb70fa7c2728cbb10160e77e2eb08"
              "693bc7effe1e90977ae2c7df6efcdbb5b5651e1309243fde5eb4495eb98f4c02",
}

# Medidas de px-banco: (nombre, descripción, ¿más es mejor?)
MEDIDAS = [
    ("syscall_getppid", "syscall vacía (`getppid`)", False),
    ("cpuid", "instrucción `cpuid` desde Ring 3 (salida a la VM con KVM)", False),
    ("abrir_cerrar", "`open` + `close` de un fichero", False),
    ("stat", "`stat` de un fichero", False),
    ("leer_dev_zero_4k", "`read` de 4 KiB de /dev/zero", False),
    ("crear_borrar", "crear y borrar un fichero vacío", False),
    ("tuberia_ida_vuelta", "tubería: 1 byte de ida y vuelta entre dos procesos", False),
    ("fork_wait", "`fork` + `_exit` + `waitpid`", False),
    ("fork_exec_wait", "`fork` + `execve` (estático) + `waitpid`", False),
    ("hilo_crear_unir", "`pthread_create` + `pthread_join`", False),
    ("fallo_de_pagina", "fallo de página anónima (16 MiB, por página)", False),
    ("escribir_fichero_fsync", "escribir 16 MiB en bloques de 64 KiB + `fsync`", True),
    ("releer_fichero", "releer esos 16 MiB (en caché)", True),
]
_RE_BANCO = re.compile(r"BANCO (\w+) mediana=([\d.]+) min=([\d.]+) max=([\d.]+) unidad=(\S+) ops=(\d+)")
_RE_INFO = re.compile(r"BANCO-INFO reloj_res_ns=(\d+) reloj_paso_ns=(-?\d+) cpus=(-?\d+)")
_RE_MEMINFO = re.compile(r"^(MemTotal|MemFree|MemAvailable):\s+(\d+) kB", re.M)


def log(msg):
    print(f"[linea-base] {msg}", flush=True)


# ── análisis (probado en scripts/test_linea_base.py) ──────────────────────────

def analizar_banco(texto):
    """Medidas `BANCO …` de una salida de px-banco (la última de cada nombre)."""
    res = {}
    for m in _RE_BANCO.finditer(texto):
        res[m.group(1)] = {"mediana": float(m.group(2)), "min": float(m.group(3)),
                           "max": float(m.group(4)), "unidad": m.group(5), "ops": int(m.group(6))}
    return res


def analizar_info(texto):
    """Resolución declarada y paso real de CLOCK_MONOTONIC (ns), y CPUs en línea."""
    m = _RE_INFO.search(texto)
    if not m:
        return {}
    return {"reloj_res_ns": int(m.group(1)), "reloj_paso_ns": int(m.group(2)), "cpus": int(m.group(3))}


_RE_CLAVE_VALOR = re.compile(r"^([a-z][a-z0-9_]*) (\d+)\r*$", re.M)
# Campos de /sys/block/<dev>/stat (Documentation/block/stat.rst; 17 desde Linux 5.5).
CAMPOS_STAT_BLOQUE = ("lect_ios", "lect_fusiones", "lect_sectores", "lect_ms", "escr_ios", "escr_fusiones",
                      "escr_sectores", "escr_ms", "en_vuelo", "io_ms", "cola_ms", "desc_ios", "desc_fusiones",
                      "desc_sectores", "desc_ms", "vaciados", "vaciados_ms")


def analizar_perfil_disco(texto):
    """Contadores `clave valor` de /proc/perfil_disco de Portix."""
    return {k: int(v) for k, v in _RE_CLAVE_VALOR.findall(texto)}


_RE_FSYNC = re.compile(r"^fsync (\d+) (\d+) (\d+)\r*$", re.M)


def analizar_fsyncs(texto):
    """Líneas `fsync <tsc al entrar> <ciclos> <ciclos del vaciado>` de /proc/perfil_disco."""
    return [tuple(int(x) for x in m) for m in _RE_FSYNC.findall(texto)]


def ritmo_fsync(antes, despues, hz):
    """Ritmo del bucle de escribir + `fsync` con los `fsync` que hizo px-banco
    (los de `despues` que no estaban en `antes`): mediana y máximo, en ms, de
    lo que va de un `fsync` al siguiente (un ciclo), de lo que dura el `fsync`,
    de su vaciado y del hueco entre ellos (escribir, abrir, cerrar y usuario).
    Los intervalos de más de 4 veces la mediana (cambio de repetición o de
    fase) no cuentan. `None` sin datos."""
    if not hz:
        return None
    visto = max((t for t, _, _ in antes), default=0)
    f = [x for x in despues if x[0] > visto]
    if len(f) < 3:
        return None
    ms = lambda c: c / hz * 1000  # noqa: E731
    med = lambda v: sorted(v)[len(v) // 2]  # noqa: E731
    inter = [ms(b[0] - a[0]) for a, b in zip(f, f[1:])]
    m = med(inter)
    pares = [(i, ms(a[1])) for i, a in zip(inter, f) if i <= 4 * m]
    huecos = [i - d for i, d in pares]
    dur = [ms(x[1]) for x in f]
    vac = [ms(x[2]) for x in f]
    return {"n": len(f), "ciclo_med": med([i for i, _ in pares]), "ciclo_max": max(i for i, _ in pares),
            "fsync_med": med(dur), "fsync_max": max(dur), "vaciado_med": med(vac), "vaciado_max": max(vac),
            "hueco_med": med(huecos), "hueco_max": max(huecos),
            "primeros": [round(i) for i in inter[:12]]}


def analizar_stat_bloque(texto):
    """/sys/block/<dev>/stat de Linux: la última línea sólo de números (11 a 17).
    Sin secuencias de escape ni retornos de carro: el bash de Debian escribe
    `ESC[?2004l` y un `\r` (fin del pegado entre corchetes) delante de la salida."""
    texto = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", texto).replace("\r", "\n")
    lineas = re.findall(r"^[ \t]*((?:\d+[ \t]+){10,16}\d+)[ \t]*$", texto, re.M)
    if not lineas:
        return {}
    return dict(zip(CAMPOS_STAT_BLOQUE, (int(x) for x in lineas[-1].split())))


def diferencia(antes, despues):
    """Lo que subió cada contador entre dos lecturas (sólo los que están en ambas)."""
    return {k: despues[k] - antes[k] for k in despues if k in antes}


def disco_por_ciclo(r):
    """Lo que hizo el disco durante px-banco, por cada ciclo de «escribir 16 MiB
    + fsync» (casi toda la E/S de px-banco es ésa): vaciados de la caché del
    disco y lo que tardaron, y lo escrito y lo que tardó. Portix lo cuenta en
    /proc/perfil_disco; Linux, en /sys/block/<dev>/stat. `None` si no hay datos."""
    medida = r.get("banco", {}).get("escribir_fichero_fsync", {})
    ops = medida.get("ops", 0)
    ciclos = ops / 256 if ops else 0
    if not ciclos:
        return None
    # Lo que dura un ciclo según la mediana de px-banco (16 MiB a tantos MB/s).
    ciclo_ms = 16 / medida["mediana"] * 1000 if medida.get("mediana") else 0
    if r.get("perfil_disco"):
        d = r["perfil_disco"]
        hz = r.get("tsc_hz") or 0
        if not hz:
            return None
        ms = lambda c: c / hz * 1000 / ciclos  # noqa: E731
        return {"ciclos": ciclos, "ciclo_ms": ciclo_ms, "vaciados": d.get("ata_vaciados_cache", 0) / ciclos,
                "vaciado_ms": ms(d.get("ata_ciclos_vaciado_cache", 0)),
                "escrito_mib": d.get("ata_sectores_escritos", 0) * 512 / 2**20 / ciclos,
                "ordenes": d.get("ata_ordenes_escritura", 0) / ciclos,
                "escritura_ms": ms(d.get("ata_ciclos_orden", 0)),
                # Lado del ext2: `write`, truncados y volcados (fsync, sync, plazo).
                "ext2_escribir_ms": ms(d.get("ext2_ciclos_escritura", 0)),
                "ext2_truncar_ms": ms(d.get("ext2_ciclos_truncar", 0)),
                "ext2_volcados": d.get("ext2_volcados", 0) / ciclos,
                "ext2_volcado_ms": ms(d.get("ext2_ciclos_volcado", 0)),
                # El reloj frente al TSC durante px-banco (sin `tsc_ahora`, núcleo antiguo).
                "reloj_s": d.get("reloj_ns", 0) / 1e9, "tsc_s": d.get("tsc_ahora", 0) / hz,
                "ticks_perdidos": d.get("irq0_perdidos", 0), "ticks_reinyectados": d.get("irq0_reinyectados", 0)}
    if r.get("stat_bloque"):
        d = r["stat_bloque"]
        if "vaciados" not in d:
            return None
        return {"ciclos": ciclos, "ciclo_ms": ciclo_ms, "vaciados": d["vaciados"] / ciclos,
                "vaciado_ms": d["vaciados_ms"] / ciclos,
                "escrito_mib": d["escr_sectores"] * 512 / 2**20 / ciclos, "ordenes": d["escr_ios"] / ciclos,
                "escritura_ms": d["escr_ms"] / ciclos}
    return None


def texto_disco(resultados):
    """Una línea por sistema con `disco_por_ciclo`, o "" si ninguno tiene datos."""
    partes = []
    for r in resultados:
        c = disco_por_ciclo(r)
        if c:
            partes.append(f"{r.get('titulo', r.get('sistema'))}: {c['vaciados']:.2f} vaciados × "
                          f"{c['vaciado_ms'] / max(c['vaciados'], 1e-9):.1f} ms = {c['vaciado_ms']:.1f} ms; "
                          f"escrito {c['escrito_mib']:.1f} MiB en {c['ordenes']:.0f} órdenes, "
                          f"{c['escritura_ms']:.1f} ms; ciclo {c['ciclo_ms']:.1f} ms ({c['ciclos']:.0f} ciclos)"
                          + (f"; ext2: write {c['ext2_escribir_ms']:.1f} ms, truncar {c['ext2_truncar_ms']:.1f} ms, "
                             f"{c['ext2_volcados']:.2f} volcados = {c['ext2_volcado_ms']:.1f} ms"
                             if "ext2_escribir_ms" in c else ""))
        f = r.get("ritmo_fsync")
        if f:
            partes.append(f"  {r.get('titulo', r.get('sistema'))}, {f['n']} fsync: ciclo {f['ciclo_med']:.1f} ms "
                          f"(máx {f['ciclo_max']:.1f}), fsync {f['fsync_med']:.1f} (máx {f['fsync_max']:.1f}), "
                          f"vaciado {f['vaciado_med']:.1f} (máx {f['vaciado_max']:.1f}), entre fsync "
                          f"{f['hueco_med']:.1f} (máx {f['hueco_max']:.1f}); primeros ciclos {f['primeros']}")
        if c and c.get("tsc_s"):
            partes.append(f"  {r.get('titulo', r.get('sistema'))}, reloj durante px-banco: {c['reloj_s']:.3f} s "
                          f"frente a {c['tsc_s']:.3f} s del TSC ({(c['reloj_s'] - c['tsc_s']) * 1000:+.0f} ms); "
                          f"ticks compensados {c['ticks_perdidos']}, reinyectados descontados {c['ticks_reinyectados']}")
    if not partes:
        return ""
    return "Disco durante px-banco, por ciclo de escribir 16 MiB + fsync:\n" + "\n".join(partes) + "\n"


def analizar_meminfo(texto):
    """kB de MemTotal, MemFree y MemAvailable (la última aparición de cada uno)."""
    return {k: int(v) for k, v in _RE_MEMINFO.findall(texto)}


def _fmt(v, unidad):
    if v is None:
        return "—"
    if unidad == "s":
        return f"{v:.1f} s"
    if unidad == "MiB":
        return f"{v:.0f} MiB"
    if unidad in ("ns", "us"):
        ns = v * (1000 if unidad == "us" else 1)
        for div, nombre in ((1e9, "s"), (1e6, "ms"), (1e3, "µs")):
            if ns >= div:
                return f"{ns / div:.1f} {nombre}"
        return f"{ns:.1f} ns"
    return f"{v:.1f} {unidad}"


def relacion(portix, linux, mas_es_mejor):
    """Veces que Portix es más lento que el mejor Linux (>1 = más lento)."""
    vals = [v for v in linux if v]
    if not portix or not vals:
        return None
    mejor = max(vals) if mas_es_mejor else min(vals)
    return mejor / portix if mas_es_mejor else portix / mejor


def _fmt_relacion(q):
    if q is None:
        return "—"
    if q < 1:
        return f"×{q:.2f}"
    return f"×{q:.0f}" if q >= 100 else f"×{q:.1f}"


def tabla_markdown(resultados):
    """Tabla con una columna por sistema y la relación Portix / mejor Linux."""
    sistemas = [r for r in resultados if r.get("sistema")]
    nombres = [r["sistema"] for r in sistemas]
    por = {r["sistema"]: r for r in sistemas}
    linux = [n for n in nombres if not n.startswith("portix")]
    # Una columna de relación por cada variante de Portix medida (con y sin trazas).
    portix_variants = [n for n in nombres if n.startswith("portix")] if linux else []
    cab = "| Medida | " + " | ".join(por[n].get("titulo", n) for n in nombres)
    cab += "".join(f" | {por[n].get('titulo', n)} / mejor Linux" for n in portix_variants) + " |"
    lineas = [cab, "|" + "---|" * (len(nombres) + 1 + len(portix_variants))]

    def fila(desc, valores, unidad, mas_es_mejor):
        celdas = [_fmt(valores.get(n), unidad) for n in nombres]
        s = f"| {desc} | " + " | ".join(celdas)
        for variant in portix_variants:
            q = relacion(valores.get(variant), [valores.get(n) for n in linux], mas_es_mejor)
            s += " | " + _fmt_relacion(q)
        lineas.append(s + " |")

    fila("Resolución declarada de `CLOCK_MONOTONIC` (`clock_getres`)",
         {n: por[n].get("info", {}).get("reloj_res_ns") for n in nombres}, "ns", False)
    fila("Paso real de `CLOCK_MONOTONIC` (menor salto observado)",
         {n: por[n].get("info", {}).get("reloj_paso_ns") for n in nombres}, "ns", False)
    fila("Arranque hasta la consola", {n: por[n].get("arranque_s") for n in nombres}, "s", False)
    disp = {}
    for n in nombres:
        kb = por[n].get("meminfo", {}).get("MemAvailable")
        disp[n] = kb / 1024 if kb else None
    fila("Memoria disponible en reposo (MemAvailable)", disp, "MiB", True)
    for clave, desc, mas in MEDIDAS:
        vals, unidad = {}, None
        for n in nombres:
            b = por[n].get("banco", {}).get(clave)
            if b:
                vals[n], unidad = b["mediana"], b["unidad"]
        fila(desc, vals, unidad or "", mas)
    return "\n".join(lineas) + "\n"


# ── preparación en el anfitrión ───────────────────────────────────────────────

def suma(ruta, algo="sha256"):
    """Suma de un fichero leído a trozos (la imagen de Portix ocupa más que la RAM)."""
    h = hashlib.new(algo)
    with open(ruta, "rb") as f:
        for trozo in iter(lambda: f.read(1 << 20), b""):
            h.update(trozo)
    return h.hexdigest()


def compilar_banco(destino):
    gcc = shutil.which("gcc")
    if not gcc:
        raise SystemExit("[linea-base] hace falta gcc con libc estática (libc6-dev)")
    subprocess.run([gcc, "-static", "-O2", *AVISOS_C, "-o", str(destino), str(FUENTE), "-lpthread"],
                   check=True)
    version = subprocess.run([gcc, "--version"], capture_output=True, text=True).stdout.splitlines()[0]
    return suma(destino), version


def descargar(info, clave):
    CACHE.mkdir(parents=True, exist_ok=True)
    f = CACHE / info["fichero"]
    algo = "sha512" if clave == "sha512" else "sha256"
    if f.exists() and suma(f, algo) == info[clave]:
        return f
    log(f"descargando {info['url']}")
    tmp = f.with_suffix(".part")
    with urllib.request.urlopen(info["url"], timeout=60) as r, open(tmp, "wb") as o:
        shutil.copyfileobj(r, o, 1 << 20)
    h = suma(tmp, algo)
    if h != info[clave]:
        tmp.unlink()
        raise SystemExit(f"[linea-base] {info['fichero']}: {algo} {h} no coincide con el fijado")
    tmp.rename(f)
    return f


def _particion_raiz(raw):
    """(primer sector, sectores) de la partición 1 de una tabla GPT."""
    with open(raw, "rb") as f:
        f.seek(512)
        h = f.read(92)
        if h[:8] != b"EFI PART":
            raise SystemExit("[linea-base] la imagen de Debian no tiene GPT")
        lba, _, _ = struct.unpack_from("<QII", h, 72)
        f.seek(lba * 512)
        e = f.read(128)
        a, b = struct.unpack_from("<QQ", e, 32)
    return a, b - a + 1


def preparar_debian(qcow2):
    """Copia de Debian sin asistente de primer arranque y con root en la serie."""
    prep = CACHE / (qcow2.stem + "-preparada.qcow2")
    if prep.exists():
        return prep
    debugfs = shutil.which("debugfs") or "/sbin/debugfs"
    with tempfile.TemporaryDirectory(dir=CACHE) as d:
        d = Path(d)
        raw, raiz = d / "d.raw", d / "raiz.img"
        subprocess.run(["qemu-img", "convert", "-O", "raw", str(qcow2), str(raw)], check=True)
        ini, n = _particion_raiz(raw)
        subprocess.run(["dd", f"if={raw}", f"of={raiz}", "bs=512", f"skip={ini}", f"count={n}",
                        "conv=sparse", "status=none"], check=True)
        conf = d / "autologin.conf"
        conf.write_text("[Service]\nExecStart=\nExecStart=-/sbin/agetty --autologin root "
                        "--keep-baud 115200,57600,38400,9600 - $TERM\n")
        ordenes = ("symlink /etc/systemd/system/systemd-firstboot.service /dev/null\n"
                   "mkdir /etc/systemd/system/serial-getty@ttyS0.service.d\n"
                   f"write {conf} /etc/systemd/system/serial-getty@ttyS0.service.d/autologin.conf\n")
        subprocess.run([debugfs, "-w", "-f", "-", str(raiz)], input=ordenes, text=True, check=True,
                       capture_output=True)
        subprocess.run(["e2fsck", "-fn", str(raiz)], check=True, capture_output=True)
        subprocess.run(["dd", f"if={raiz}", f"of={raw}", "bs=512", f"seek={ini}", "conv=notrunc,sparse",
                        "status=none"], check=True)
        tmp = prep.with_suffix(".part")
        subprocess.run(["qemu-img", "convert", "-O", "qcow2", str(raw), str(tmp)], check=True)
        tmp.rename(prep)
    return prep


def disco_banco(binario, destino):
    """Disco ext2 de 64 MiB con px-banco en la raíz (para Alpine y Debian)."""
    with tempfile.TemporaryDirectory() as d:
        shutil.copy2(binario, Path(d) / "px-banco")
        os.chmod(Path(d) / "px-banco", 0o755)
        subprocess.run(["mke2fs", "-q", "-F", "-t", "ext2", "-L", "BANCO", "-d", d, str(destino), "64M"],
                       check=True)


# ── máquina virtual ───────────────────────────────────────────────────────────

def aceleracion(modo):
    if modo == "kvm" or (modo == "auto" and os.access("/dev/kvm", os.R_OK | os.W_OK)):
        return ["-accel", "kvm", "-cpu", "host"], "kvm"
    return ["-accel", "tcg"], "tcg"


class VM:
    """QEMU con la consola serie por stdio y un registro con marca de tiempo."""

    def __init__(self, discos, accel, extra=(), console=("-serial", "stdio"), registro=None):
        self.buf = bytearray()
        self.lock = threading.Lock()
        # [T-220] La consola se escribe según llega: si algo se cuelga, el registro dice dónde
        # (antes solo se guardaba al terminar, y un cuelgue no dejaba nada).
        self.registro = open(registro, "wb") if registro else None
        cmd = ["qemu-system-x86_64", "-m", "512M", "-smp", "2", *discos,
               "-netdev", "user,id=u1", "-device", "e1000,netdev=u1",
               "-display", "none", *console, "-monitor", "none", *accel, *extra]
        self.t0 = time.monotonic()
        # [2.2.0] (fin del trozo en `buf`, hora de reloj de pared al llegar): con la
        # consola por virtio, `--accesos` separa las fases por la hora de llegada
        # de cada línea BANCO (ver `horas_banco`).
        self.llegadas = []
        self.p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT, bufsize=0)
        threading.Thread(target=self._leer, daemon=True).start()

    def _leer(self):
        while True:
            b = self.p.stdout.read(4096)
            if not b:
                break
            with self.lock:
                self.buf.extend(b)
                self.llegadas.append((len(self.buf), time.time()))
            if self.registro:
                self.registro.write(b)
                self.registro.flush()

    def horas_banco(self, desde=0):
        """[(hora de llegada, medida, ops)] de cada línea BANCO desde `desde`."""
        with self.lock:
            buf, llegadas = bytes(self.buf), list(self.llegadas)
        marcas = []
        for m in re.finditer(rb"BANCO (\S+) mediana=\S+ min=\S+ max=\S+ unidad=\S+ ops=(\d+)", buf[desde:]):
            fin = desde + m.end()
            hora = next((h for f, h in llegadas if f >= fin), None)
            if hora is not None and int(m.group(2)) > 0:
                marcas.append((hora, m.group(1).decode(), int(m.group(2))))
        return marcas

    def largo(self):
        with self.lock:
            return len(self.buf)

    def texto(self, desde=0):
        with self.lock:
            return self.buf[desde:].decode(errors="replace")

    def esperar(self, patron, desde=0, timeout=60.0):
        """Espera `patron` (o cualquiera de una tupla de patrones) desde `desde`."""
        fin = time.monotonic() + timeout
        if LIMITE_FIN is not None:
            fin = min(fin, LIMITE_FIN)
        ps = [x.encode() for x in ((patron,) if isinstance(patron, str) else patron)]
        while time.monotonic() < fin:
            with self.lock:
                if any(p in self.buf[desde:] for p in ps):
                    return True
            if self.p.poll() is not None:
                return False
            time.sleep(0.05)
        return False

    def enviar(self, s, pausa=0.0):
        for c in s:
            self.p.stdin.write(c.encode())
            self.p.stdin.flush()
            if pausa:
                time.sleep(pausa)

    def orden(self, linea, timeout=120.0, fin=None):
        """Ejecuta `linea` en una consola Linux y espera su marca de fin."""
        marca = f"@@LB{int(time.monotonic() * 1000) % 10**8}@@"
        partida = marca[:4] + '""' + marca[4:]  # el eco escribe @@LB""…, la salida @@LB…
        desde = self.largo()
        self.enviar(f"{linea}; echo {partida}\r", pausa=0.002)
        ok = self.esperar(fin or marca, desde, timeout)
        return ok, self.texto(desde)

    def cerrar(self):
        try:
            self.p.kill()
            self.p.wait(timeout=10)
        except Exception:
            pass
        if self.registro:
            self.registro.close()


def registro_vivo(sistema):
    """[T-220] build/linea_base/<sistema>_consola.log, escrito según llega."""
    return (SALIDA_SERIE.parent / f"{sistema}_consola.log") if SALIDA_SERIE else None


def _linux_comun(vm, res, disco_dev, ms, reps, espera):
    time.sleep(espera)
    _, t = vm.orden("cat /proc/meminfo | head -3; uname -r", timeout=60)
    res["meminfo"] = analizar_meminfo(t)
    m = re.search(r"\n(\d+\.\d+\S*)\r?\n", t)
    res["nucleo"] = m.group(1) if m else ""
    # El controlador ext4 monta el ext2 del disco; en Alpine hay que cargarlo.
    # [T-220] El disco se busca por su etiqueta (BANCO, de disco_banco): Linux
    # sondea los discos en paralelo y sda/sdb pueden salir cambiados (Debian montó
    # su raíz como sdb1, y el mount de /dev/sdb falló). `disco_dev` queda de reserva.
    ok, t = vm.orden(f"modprobe ext4 2>/dev/null; d=$(findfs LABEL=BANCO 2>/dev/null || echo {disco_dev}); "
                     "echo DISCO=$d; mkdir -p /mnt/b && mount -t ext4 $d /mnt/b && sha256sum /mnt/b/px-banco",
                     timeout=60)
    m = re.search(r"DISCO=(/dev/\w+)", t)
    disco_dev = m.group(1) if m else disco_dev
    res["disco_banco"] = disco_dev
    res["sha256_invitado"] = (re.search(r"\b([0-9a-f]{64})\b", t) or [None, None])[1]
    if not res["sha256_invitado"]:
        res["error"] = f"no se montó el disco de px-banco ({disco_dev}): " + t[-300:]
        return
    dev = disco_dev.rsplit("/", 1)[-1]
    _, t0 = vm.orden(f"cat /sys/block/{dev}/stat", timeout=30)
    ok, t = vm.orden(f"/mnt/b/px-banco /mnt/b {ms} {reps}", timeout=1800)
    _, t1 = vm.orden(f"cat /sys/block/{dev}/stat", timeout=30)
    res["stat_bloque"] = diferencia(analizar_stat_bloque(t0), analizar_stat_bloque(t1))
    res["banco"] = analizar_banco(t)
    res["info"] = analizar_info(t)
    if "BANCO-FIN" not in t:
        res["error"] = "px-banco no terminó: " + (re.search(r"BANCO-ERROR.*", t) or [t[-300:]])[0]


def medir_alpine(iso, disco, accel, ms, reps, espera):
    res = {"sistema": "alpine", "titulo": "Alpine 3.25", "version": ALPINE["nombre"]}
    vm = VM(["-drive", f"file={disco},format=raw,if=ide,index=0,media=disk",
             "-drive", f"file={iso},format=raw,if=ide,index=2,media=cdrom,readonly=on", "-boot", "d"], accel,
            registro=registro_vivo("alpine"))
    try:
        if not vm.esperar("boot:", timeout=120):
            return {**res, "error": "sin prompt de syslinux"}
        vm.enviar("virt console=ttyS0,115200\r")
        if not vm.esperar("login:", timeout=600):
            return {**res, "error": "sin login:"}
        res["arranque_s"] = time.monotonic() - vm.t0
        desde = vm.largo()
        vm.enviar("root\r")
        if not vm.esperar(":~# ", desde, timeout=60):
            return {**res, "error": "sin shell tras login"}
        time.sleep(1)
        _linux_comun(vm, res, "/dev/sda", ms, reps, espera)
    finally:
        vm.cerrar()
    return res


def medir_debian(base, disco, accel, ms, reps, espera, tmp):
    res = {"sistema": "debian", "titulo": "Debian 13", "version": DEBIAN["nombre"]}
    capa = Path(tmp) / "debian-capa.qcow2"
    subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-b", str(base), "-F", "qcow2", str(capa)],
                   check=True)
    vm = VM(["-drive", f"file={capa},format=qcow2,if=ide,index=0,media=disk",
             "-drive", f"file={disco},format=raw,if=ide,index=1,media=disk"], accel,
            registro=registro_vivo("debian"))
    try:
        if not vm.esperar("login:", timeout=900):
            return {**res, "error": "sin login:"}
        res["arranque_s"] = time.monotonic() - vm.t0
        if not vm.esperar(":~# ", timeout=120):
            return {**res, "error": "sin shell tras el login automático"}
        time.sleep(1)
        _linux_comun(vm, res, "/dev/sdb", ms, reps, espera)
    finally:
        vm.cerrar()
    return res


# Registro serie de Portix durante px-banco (lo fija main con --salida).
SALIDA_SERIE = None
# --accesos: traza de QEMU con los accesos a dispositivos (sólo Portix; frena la VM).
ACCESOS = False
# [T-220] Límite global (time.monotonic() en que se acaba; None = sin límite). Toda
# espera de la consola se recorta a él: al agotarse, el sistema en curso sale con
# error, los que faltan se dan por no medidos y la tabla se publica igual.
LIMITE_FIN = None


def tiempo_agotado():
    return LIMITE_FIN is not None and time.monotonic() >= LIMITE_FIN


def serie_por_op(t):
    """Bytes de la consola serie que emite el núcleo por operación de cada
    medida: los que hay entre la línea BANCO anterior y la suya, entre `ops`.
    Con KVM cada byte es al menos una salida de la VM (`outb` al UART)."""
    out = {}
    previo = 0
    for m in re.finditer(r"BANCO (\S+) mediana=\S+ min=\S+ max=\S+ unidad=\S+ ops=(\d+)", t):
        ops = int(m.group(2))
        tramo = t[previo:m.start()].encode(errors="replace")
        if ops > 0:
            out[m.group(1)] = round(len(tramo) / ops, 1)
        previo = m.end()
    return out


_TRAZA_ACCESO = re.compile(r"(?:\d+@(\d+\.\d+):)?memory_region_ops_(read|write) cpu -?\d+ mr \S+ "
                           r"addr (0x[0-9a-f]+) value (0x[0-9a-f]+) size \d name '([^']*)'")


def accesos_por_op(lineas, marcas=None):
    """Accesos a dispositivos por operación de cada medida, a partir de la traza
    `memory_region_ops_read/write` de QEMU (``--accesos``). Con KVM cada acceso a
    un dispositivo emulado en QEMU es una salida de la VM, que es lo que cuesta.

    Las fases se separan por las líneas BANCO. Con `marcas` ([(hora, medida,
    ops)], de `VM.horas_banco`), por la hora: la traza lleva la de cada acceso
    (`-msg timestamp=on`) y una fase son los accesos hasta que llega su línea
    BANCO. Es lo necesario con la consola por virtio-console, cuyos datos no
    salen en la traza. Sin marcas, reconstruyendo las líneas de lo que el
    invitado escribe en el registro de datos de la UART (0x3f8)."""
    if marcas:
        return _accesos_por_hora(lineas, sorted(marcas))
    out = {}
    cuenta = collections.Counter()
    linea = bytearray()
    for l in lineas:
        m = _TRAZA_ACCESO.match(l)
        if not m:
            continue
        _hora, rw, addr, val, nombre = m.groups()
        cuenta[nombre] += 1
        if nombre == "serial" and rw == "write" and addr in ("0x0", "0x3f8"):
            b = int(val, 16) & 0xFF
            if b != 10:
                linea.append(b)
                continue
            mm = re.search(r"BANCO (\S+) mediana=\S+ min=\S+ max=\S+ unidad=\S+ ops=(\d+)",
                           linea.decode(errors="replace"))
            linea = bytearray()
            if mm and int(mm.group(2)) > 0:
                ops = int(mm.group(2))
                out[mm.group(1)] = {"total": round(sum(cuenta.values()) / ops, 1),
                                    **{k: round(v / ops, 1) for k, v in cuenta.most_common(4)}}
                cuenta = collections.Counter()
    return out


def _accesos_por_hora(lineas, marcas):
    """`accesos_por_op` con las fases separadas por hora (ver allí)."""
    out = {}
    cuenta = collections.Counter()
    fase = 0
    for l in lineas:
        m = _TRAZA_ACCESO.match(l)
        if not m or m.group(1) is None:
            continue
        hora = float(m.group(1))
        while fase < len(marcas) and hora > marcas[fase][0]:
            _, medida, ops = marcas[fase]
            out[medida] = {"total": round(sum(cuenta.values()) / ops, 1),
                           **{k: round(v / ops, 1) for k, v in cuenta.most_common(4)}}
            cuenta = collections.Counter()
            fase += 1
        if fase >= len(marcas):
            break
        cuenta[m.group(5)] += 1
    while fase < len(marcas):  # fases sin accesos después del último
        _, medida, ops = marcas[fase]
        out[medida] = {"total": round(sum(cuenta.values()) / ops, 1),
                       **{k: round(v / ops, 1) for k, v in cuenta.most_common(4)}}
        cuenta = collections.Counter()
        fase += 1
    return out


def medir_portix(img, binario, accel, ms, reps, espera, tmp, traces=True):
    res = ({"sistema": "portix", "titulo": "Portix"} if traces
           else {"sistema": "portix-no-traces", "titulo": "Portix sin trazas"})
    copia = Path(tmp) / "portix.img"
    subprocess.run(["cp", "--sparse=always", str(img), str(copia)], check=True)
    res["imagen_sha256"] = suma(img)
    try:
        res["version"] = "Portix " + subprocess.run(["git", "describe", "--always", "--dirty"], cwd=RAIZ,
                                                    capture_output=True, text=True).stdout.strip()
    except Exception:
        res["version"] = "Portix"
    # Servidor HTTP del anfitrión con sólo px-banco (10.0.2.2:<puerto> desde el invitado).
    servir = Path(tmp) / ("http" if traces else "http-no-traces")
    servir.mkdir()
    shutil.copy2(binario, servir / "px-banco")

    class Silencioso(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *a):
            pass
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Silencioso, directory=str(servir)))
    puerto = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    traza = Path(tmp) / ("accesos.log" if traces else "accesos_no_traces.log")
    if ACCESOS:
        accel = [*accel, "-trace", "memory_region_ops_read", "-trace", "memory_region_ops_write", "-D", str(traza),
                 "-msg", "timestamp=on"]  # hora en cada acceso: fases por hora (accesos_por_op)
    # [2.2.0] Portix con su consola por virtio-console, como en la suite (los
    # Linux, por ttyS0: su getty está ahí y no escriben trazas).
    res["consola"] = qemu_console.console_mode()
    marcas = None
    vm = VM(["-drive", f"file={copia},format=raw,if=ide,index=0,media=disk"], accel,
            console=qemu_console.console_args(), registro=registro_vivo(res["sistema"]))
    prompt = "root@portix:"
    try:
        # La consola serie de Portix dibuja el prompt al recibir entrada: tras
        # registrarse init, un retorno de carro cada 0,5 s hasta que aparece.
        log(f"{res['sistema']}: arrancando")
        if not vm.esperar("init process PID=1 registered", timeout=900):
            return {**res, "error": "init no arrancó; últimos bytes de la serie: " + vm.texto(max(0, vm.largo() - 400))}
        listo = False
        for _ in range(240):
            vm.enviar("\r")
            if vm.esperar(prompt, max(0, vm.largo() - 64), 0.5):
                listo = True
                break
        if not listo:
            return {**res, "error": "sin prompt"}
        res["arranque_s"] = time.monotonic() - vm.t0
        log(f"{res['sistema']}: prompt a los {res['arranque_s']:.0f} s")
        time.sleep(espera)

        def consola(linea, patron, timeout):
            desde = vm.largo()
            vm.enviar(linea + "\r", pausa=0.01)
            ok = vm.esperar(patron, desde + len(linea), timeout)
            if ok and patron != prompt:
                vm.esperar(prompt, desde + len(linea), 60)
            return ok, vm.texto(desde)
        _, t = consola("cat /proc/meminfo", "MemAvailable", 60)
        res["meminfo"] = analizar_meminfo(t)
        vm.esperar(prompt, vm.largo() - 200, 10)
        ok, t = consola(f"run curl -o /root/px-banco http://10.0.2.2:{puerto}/px-banco",
                        "guardado exitosamente", 600)
        if not ok:
            return {**res, "error": "no se pudo descargar px-banco: " + t[-300:]}
        # [T-220] curl lo guarda 0644 y, desde T-189, execve exige el permiso de
        # ejecución: sin esto, la medida fork+execve fallaba (EACCES en el hijo).
        consola("run chmod 755 /root/px-banco", prompt, 60)
        log(f"{res['sistema']}: px-banco descargado")
        if not traces:
            # Sólo dmesg para las trazas de procesos; se comprueba leyendo el nodo.
            # Se sincroniza con la línea de salida "\nTRAZAS", no con el eco de la orden
            # (como _comando_marcado del runner), y después con el prompt.
            desde = vm.largo()
            vm.enviar("run sh -c 'echo 0 > /proc/sys/portix/process_traces; echo TRAZAS; "
                      "cat /proc/sys/portix/process_traces'\r", pausa=0.01)
            if vm.esperar("\nTRAZAS", desde, 60):
                vm.esperar(prompt, desde + vm.texto(desde).find("\nTRAZAS") + 7, 30)
            t = vm.texto(desde)
            i = t.find("\nTRAZAS")
            # Entre la marca y el valor pueden ir trazas del núcleo ([PROCFS] OPEN …).
            if i < 0 or not re.search(r"^0\r*$", t[i + 7:], re.M) or re.search(r"^1\r*$", t[i + 7:], re.M):
                return {**res, "error": "no se pudo poner process_traces a 0: " + t[-300:]}
        _, t0 = consola("cat /proc/perfil_disco", "ext2_bloques_directos", 60)
        inicio_banco = vm.largo()
        log(f"{res['sistema']}: px-banco en marcha")
        # [T-220] También BANCO-ERROR: px-banco sale al primer fallo, y esperar sólo
        # BANCO-FIN colgaba la línea base una hora (el paso de CI se cortaba sin resultado).
        ok, t = consola(f"run /root/px-banco /root {ms} {reps}", ("BANCO-FIN", "BANCO-ERROR"), 3600)
        log(f"{res['sistema']}: px-banco " + ("terminó" if "BANCO-FIN" in t else "falló o no terminó"))
        if ok and "BANCO-FIN" in t:
            _, t1 = consola("cat /proc/perfil_disco", "ext2_bloques_directos", 60)
            antes, despues = analizar_perfil_disco(t0), analizar_perfil_disco(t1)
            res["tsc_hz"] = despues.get("tsc_hz", 0)
            res["perfil_disco"] = diferencia(antes, despues)
            res["ritmo_fsync"] = ritmo_fsync(analizar_fsyncs(t0), analizar_fsyncs(t1), res["tsc_hz"])
        marcas = vm.horas_banco(inicio_banco) if qemu_console.console_mode() == "virtio" else None
        res["banco"] = analizar_banco(t)
        res["info"] = analizar_info(t)
        res["trazas_serie_bytes"] = len(t.encode())
        res["serie_por_op"] = serie_por_op(t)
        if SALIDA_SERIE:
            serial_log = Path(SALIDA_SERIE)
            if not traces:
                serial_log = serial_log.with_name(serial_log.stem + "_no_traces" + serial_log.suffix)
            serial_log.write_text(t, errors="replace")
        if not ok:
            res["error"] = "px-banco no terminó: " + (re.search(r"BANCO-ERROR.*", t) or [t[-300:]])[0]
    finally:
        vm.cerrar()
        srv.shutdown()
    if ACCESOS and traza.exists():
        with open(traza, errors="replace") as f:
            res["accesos_por_op"] = accesos_por_op(f, marcas)
    return res


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--sistemas", default="portix,portix-no-traces,alpine,debian")
    ap.add_argument("--img", type=Path, default=RAIZ / "build" / "dist" / "portix.img")
    ap.add_argument("--ms", type=int, default=300, help="milisegundos por repetición de cada medida")
    ap.add_argument("--reps", type=int, default=5, help="repeticiones de cada medida (se da la mediana)")
    ap.add_argument("--accel", choices=["auto", "kvm", "tcg"], default="auto")
    ap.add_argument("--espera", type=float, default=15.0, help="segundos en reposo tras arrancar")
    ap.add_argument("--salida", type=Path, default=SALIDA)
    ap.add_argument("--ci", action="store_true",
                    help="GitHub Actions: tabla en el resumen del job y en una anotación; cada error, "
                         "una anotación ::error (sale 1 si alguno falla)")
    ap.add_argument("--accesos", action="store_true",
                    help="cuenta los accesos a dispositivos por operación (traza de QEMU; las medidas salen más lentas)")
    ap.add_argument("--tabla", type=Path, help="sólo redibuja la tabla de un resultados.json ya medido")
    ap.add_argument("--limite", type=float, default=0,
                    help="segundos para todo (0 = sin límite): al agotarse se corta lo que esté en "
                         "marcha, se publica lo medido y cada sistema sin terminar sale como error")
    args = ap.parse_args()
    if args.tabla:
        print(tabla_markdown(json.loads(args.tabla.read_text())["resultados"]), end="")
        return 0
    sistemas = [s.strip() for s in args.sistemas.split(",") if s.strip()]
    accel, nombre_accel = aceleracion(args.accel)
    args.salida.mkdir(parents=True, exist_ok=True)
    global SALIDA_SERIE, ACCESOS, LIMITE_FIN
    if args.limite > 0:
        LIMITE_FIN = time.monotonic() + args.limite
    SALIDA_SERIE = args.salida / "portix_serial.log"
    ACCESOS = args.accesos
    binario = args.salida / "px-banco"
    sha, gcc = compilar_banco(binario)
    log(f"px-banco {binario.stat().st_size} B sha256={sha[:16]}… ({gcc}); aceleración {nombre_accel}")
    resultados = []
    with tempfile.TemporaryDirectory(prefix="linea-base-") as tmp:
        disco = Path(tmp) / "banco.img"
        for s in sistemas:
            log(f"=== {s} ===")
            t0 = time.monotonic()
            if tiempo_agotado():
                r = {"sistema": s, "error": f"sin medir: límite global de {args.limite:.0f} s agotado"}
                log(f"{s}: {r['error']}")
                resultados.append(r)
                continue
            if s in ("portix", "portix-no-traces"):
                r = medir_portix(args.img, binario, accel, args.ms, args.reps, args.espera, tmp,
                                 traces=(s == "portix"))
            elif s == "alpine":
                disco_banco(binario, disco)
                r = medir_alpine(descargar(ALPINE, "sha256"), disco, accel, args.ms, args.reps, args.espera)
            elif s == "debian":
                disco_banco(binario, disco)
                base = preparar_debian(descargar(DEBIAN, "sha512"))
                r = medir_debian(base, disco, accel, args.ms, args.reps, args.espera, tmp)
            else:
                raise SystemExit(f"[linea-base] sistema desconocido: {s}")
            if r.get("sha256_invitado") and r["sha256_invitado"] != sha:
                r["error"] = f"el binario del invitado no es el compilado ({r['sha256_invitado'][:16]}…)"
            if tiempo_agotado():
                r["error"] = (f"límite global de {args.limite:.0f} s agotado durante la medida"
                              + (f" ({r['error']})" if r.get("error") else ""))
            r["duracion_s"] = round(time.monotonic() - t0, 1)
            log(f"{s}: arranque {r.get('arranque_s', 0):.1f} s, {len(r.get('banco', {}))} medidas"
                + (f", ERROR: {r['error']}" if r.get("error") else ""))
            resultados.append(r)
    datos = {"fecha": datetime.datetime.now().isoformat(timespec="seconds"), "aceleracion": nombre_accel,
             "qemu": subprocess.run(["qemu-system-x86_64", "--version"], capture_output=True,
                                    text=True).stdout.splitlines()[0],
             "anfitrion_cpu": next((l.split(":", 1)[1].strip() for l in open("/proc/cpuinfo")
                                    if l.startswith("model name")), ""),
             "px_banco_sha256": sha, "gcc": gcc, "ms": args.ms, "reps": args.reps, "resultados": resultados}
    (args.salida / "resultados.json").write_text(json.dumps(datos, indent=2, ensure_ascii=False) + "\n")
    tabla = tabla_markdown(resultados)
    (args.salida / "tabla.md").write_text(tabla)
    print(tabla, flush=True)
    disco = texto_disco(resultados)
    if disco:
        print(disco, flush=True)
    if args.ci:
        resumen_ci(datos, tabla)
    # [T-220] También con --ci: un sistema con error deja el paso en rojo (y su
    # anotación ::error), en vez del verde silencioso de antes.
    return 1 if any(r.get("error") for r in resultados) else 0


def resumen_ci(datos, tabla):
    """Tabla en el resumen del job y en una anotación (legible sin permisos)."""
    cab = (f"Línea base {datos['aceleracion'].upper()} — {datos['qemu']}; CPU {datos['anfitrion_cpu']}; "
           f"px-banco {datos['px_banco_sha256'][:12]}, {datos['ms']} ms × {datos['reps']}")
    ruta = os.environ.get("GITHUB_STEP_SUMMARY")
    if ruta:
        with open(ruta, "a", encoding="utf-8") as f:
            f.write(f"### {cab}\n\n{tabla}\n")
    for r in datos["resultados"]:
        if r.get("error"):
            # Un salto de línea crudo corta la anotación: se escapa como manda GitHub.
            msj = r["error"][:900].replace("%", "%25").replace("\r", "").replace("\n", "%0A")
            print(f"::error title=linea base {r['sistema']}::{msj}", flush=True)
    filas = [l for l in tabla.splitlines() if l.startswith("| ") and not l.startswith("| Medida")]
    cuerpo = "%0A".join(l.replace("`", "") for l in [cab] + filas)
    print(f"::notice title=linea base {datos['aceleracion']}::{cuerpo[:3900]}", flush=True)
    disco = texto_disco(datos["resultados"])
    if disco:
        print(f"::notice title=linea base disco::{disco.rstrip().replace(chr(10), '%0A')[:3900]}", flush=True)


if __name__ == "__main__":
    sys.exit(main())
