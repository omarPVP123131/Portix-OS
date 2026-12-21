#!/usr/bin/env python3
"""Línea base de rendimiento: Portix frente a Alpine y Debian en la misma VM.

Los tres sistemas arrancan en la MISMA máquina virtual (QEMU `pc`, 512 MiB,
2 vCPU, disco IDE, e1000 con red de usuario, consola serie; KVM si el anfitrión
lo ofrece y, si no, TCG) y ejecutan el MISMO binario estático, `px-bench`
(userland/c_linux/px-bench.c, ABI de Linux), compilado aquí con el gcc del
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
  python3 scripts/baseline.py [--systems portix,portix-no-traces,alpine,debian] [--ms 300]
          [--reps 5] [--accel auto|kvm|tcg] [--img build/dist/portix.img]
Deja build/baseline/resultados.json y la tabla en Markdown (también en
build/baseline/tabla.md).

`portix-no-traces` es la misma imagen con `/proc/sys/portix/process_traces` a 0
antes de px-bench: las trazas de procesos ([FORK], PROC: exit, SCHED…) siguen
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
from repo_c import WARNINGS as WARNINGS_C  # [T-216] -Wall -Wextra -Werror
from baseline_analysis import (analyze_bench, analyze_info, analyze_profile_disk, analyze_fsyncs,
                               pace_fsync, analyze_stat_block, difference, text_disk, analyze_meminfo,
                               table_markdown)

ROOT = Path(__file__).resolve().parent.parent
SOURCE = ROOT / "userland" / "c_linux" / "px-bench.c"
OUTPUT = ROOT / "build" / "baseline"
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


def log(msg):
    print(f"[linea-base] {msg}", flush=True)


# ── preparación en el anfitrión ───────────────────────────────────────────────

def total(path, algo="sha256"):
    """Suma de un fichero leído a trozos (la imagen de Portix ocupa más que la RAM)."""
    h = hashlib.new(algo)
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def compile_bench(destination):
    gcc = shutil.which("gcc")
    if not gcc:
        raise SystemExit("[linea-base] hace falta gcc con libc estática (libc6-dev)")
    subprocess.run([gcc, "-static", "-O2", *WARNINGS_C, "-o", str(destination), str(SOURCE), "-lpthread"],
                   check=True)
    version = subprocess.run([gcc, "--version"], capture_output=True, text=True).stdout.splitlines()[0]
    return total(destination), version


def download(info, key):
    CACHE.mkdir(parents=True, exist_ok=True)
    f = CACHE / info["fichero"]
    algo = "sha512" if key == "sha512" else "sha256"
    if f.exists() and total(f, algo) == info[key]:
        return f
    log(f"descargando {info['url']}")
    tmp = f.with_suffix(".part")
    with urllib.request.urlopen(info["url"], timeout=60) as r, open(tmp, "wb") as o:
        shutil.copyfileobj(r, o, 1 << 20)
    h = total(tmp, algo)
    if h != info[key]:
        tmp.unlink()
        raise SystemExit(f"[linea-base] {info['fichero']}: {algo} {h} no coincide con el fijado")
    tmp.rename(f)
    return f


def _partition_root(raw):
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


def prepare_debian(qcow2):
    """Copia de Debian sin asistente de primer arranque y con root en la serie."""
    prep = CACHE / (qcow2.stem + "-preparada.qcow2")
    if prep.exists():
        return prep
    debugfs = shutil.which("debugfs") or "/sbin/debugfs"
    with tempfile.TemporaryDirectory(dir=CACHE) as d:
        d = Path(d)
        raw, root = d / "d.raw", d / "raiz.img"
        subprocess.run(["qemu-img", "convert", "-O", "raw", str(qcow2), str(raw)], check=True)
        ini, n = _partition_root(raw)
        subprocess.run(["dd", f"if={raw}", f"of={root}", "bs=512", f"skip={ini}", f"count={n}",
                        "conv=sparse", "status=none"], check=True)
        conf = d / "autologin.conf"
        conf.write_text("[Service]\nExecStart=\nExecStart=-/sbin/agetty --autologin root "
                        "--keep-baud 115200,57600,38400,9600 - $TERM\n")
        commands = ("symlink /etc/systemd/system/systemd-firstboot.service /dev/null\n"
                   "mkdir /etc/systemd/system/serial-getty@ttyS0.service.d\n"
                   f"write {conf} /etc/systemd/system/serial-getty@ttyS0.service.d/autologin.conf\n")
        subprocess.run([debugfs, "-w", "-f", "-", str(root)], input=commands, text=True, check=True,
                       capture_output=True)
        subprocess.run(["e2fsck", "-fn", str(root)], check=True, capture_output=True)
        subprocess.run(["dd", f"if={root}", f"of={raw}", "bs=512", f"seek={ini}", "conv=notrunc,sparse",
                        "status=none"], check=True)
        tmp = prep.with_suffix(".part")
        subprocess.run(["qemu-img", "convert", "-O", "qcow2", str(raw), str(tmp)], check=True)
        tmp.rename(prep)
    return prep


def disk_bench(binary, destination):
    """Disco ext2 de 64 MiB con px-bench en la raíz (para Alpine y Debian)."""
    with tempfile.TemporaryDirectory() as d:
        shutil.copy2(binary, Path(d) / "px-bench")
        os.chmod(Path(d) / "px-bench", 0o755)
        subprocess.run(["mke2fs", "-q", "-F", "-t", "ext2", "-L", "BANCO", "-d", d, str(destination), "64M"],
                       check=True)


# ── máquina virtual ───────────────────────────────────────────────────────────

def acceleration(mode):
    if mode == "kvm" or (mode == "auto" and os.access("/dev/kvm", os.R_OK | os.W_OK)):
        return ["-accel", "kvm", "-cpu", "host"], "kvm"
    return ["-accel", "tcg"], "tcg"


class VM:
    """QEMU con la consola serie por stdio y un registro con marca de tiempo."""

    def __init__(self, disks, accel, extra=(), console=("-serial", "stdio"), record=None):
        self.buf = bytearray()
        self.lock = threading.Lock()
        # [T-220] La consola se escribe según llega: si algo se cuelga, el registro dice dónde
        # (antes solo se guardaba al terminar, y un cuelgue no dejaba nada).
        self.record = open(record, "wb") if record else None
        cmd = ["qemu-system-x86_64", "-m", "512M", "-smp", "2", *disks,
               "-netdev", "user,id=u1", "-device", "e1000,netdev=u1",
               "-display", "none", *console, "-monitor", "none", *accel, *extra]
        self.t0 = time.monotonic()
        # [2.2.0] (fin del trozo en `buf`, hora de reloj de pared al llegar): con la
        # consola por virtio, `--accesses` separa las fases por la hora de llegada
        # de cada línea BANCO (ver `hours_bench`).
        self.arrivals = []
        self.p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT, bufsize=0)
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        while True:
            b = self.p.stdout.read(4096)
            if not b:
                break
            with self.lock:
                self.buf.extend(b)
                self.arrivals.append((len(self.buf), time.time()))
            if self.record:
                self.record.write(b)
                self.record.flush()

    def hours_bench(self, since=0):
        """[(hora de llegada, medida, ops)] de cada línea BANCO desde `desde`."""
        with self.lock:
            buf, arrivals = bytes(self.buf), list(self.arrivals)
        marks = []
        for m in re.finditer(rb"BANCO (\S+) mediana=\S+ min=\S+ max=\S+ unidad=\S+ ops=(\d+)", buf[since:]):
            end = since + m.end()
            hour = next((h for f, h in arrivals if f >= end), None)
            if hour is not None and int(m.group(2)) > 0:
                marks.append((hour, m.group(1).decode(), int(m.group(2))))
        return marks

    def long(self):
        with self.lock:
            return len(self.buf)

    def text(self, since=0):
        with self.lock:
            return self.buf[since:].decode(errors="replace")

    def wait(self, patron, since=0, timeout=60.0):
        """Espera `patron` (o cualquiera de una tupla de patrones) desde `desde`."""
        end = time.monotonic() + timeout
        if LIMIT_END is not None:
            end = min(end, LIMIT_END)
        ps = [x.encode() for x in ((patron,) if isinstance(patron, str) else patron)]
        while time.monotonic() < end:
            with self.lock:
                if any(p in self.buf[since:] for p in ps):
                    return True
            if self.p.poll() is not None:
                return False
            time.sleep(0.05)
        return False

    def send(self, s, pause=0.0):
        for c in s:
            self.p.stdin.write(c.encode())
            self.p.stdin.flush()
            if pause:
                time.sleep(pause)

    def command(self, line, timeout=120.0, end=None):
        """Ejecuta `linea` en una consola Linux y espera su marca de fin."""
        mark = f"@@LB{int(time.monotonic() * 1000) % 10**8}@@"
        split = mark[:4] + '""' + mark[4:]  # el eco escribe @@LB""…, la salida @@LB…
        since = self.long()
        self.send(f"{line}; echo {split}\r", pause=0.002)
        ok = self.wait(end or mark, since, timeout)
        return ok, self.text(since)

    def close(self):
        try:
            self.p.kill()
            self.p.wait(timeout=10)
        except Exception:
            pass
        if self.record:
            self.record.close()


def alive_record(system):
    """[T-220] build/baseline/<sistema>_consola.log, escrito según llega."""
    return (OUTPUT_SERIAL.parent / f"{system}_consola.log") if OUTPUT_SERIAL else None


def _linux_common(vm, res, disk_dev, ms, reps, wait):
    time.sleep(wait)
    _, t = vm.command("cat /proc/meminfo | head -3; uname -r", timeout=60)
    res["meminfo"] = analyze_meminfo(t)
    m = re.search(r"\n(\d+\.\d+\S*)\r?\n", t)
    res["nucleo"] = m.group(1) if m else ""
    # El controlador ext4 monta el ext2 del disco; en Alpine hay que cargarlo.
    # [T-220] El disco se busca por su etiqueta (BANCO, de disco_banco): Linux
    # sondea los discos en paralelo y sda/sdb pueden salir cambiados (Debian montó
    # su raíz como sdb1, y el mount de /dev/sdb falló). `disk_dev` queda de reserva.
    ok, t = vm.command(f"modprobe ext4 2>/dev/null; d=$(findfs LABEL=BANCO 2>/dev/null || echo {disk_dev}); "
                     "echo DISCO=$d; mkdir -p /mnt/b && mount -t ext4 $d /mnt/b && sha256sum /mnt/b/px-bench",
                     timeout=60)
    m = re.search(r"DISCO=(/dev/\w+)", t)
    disk_dev = m.group(1) if m else disk_dev
    res["disco_banco"] = disk_dev
    res["sha256_invitado"] = (re.search(r"\b([0-9a-f]{64})\b", t) or [None, None])[1]
    if not res["sha256_invitado"]:
        res["error"] = f"no se montó el disco de px-bench ({disk_dev}): " + t[-300:]
        return
    dev = disk_dev.rsplit("/", 1)[-1]
    _, t0 = vm.command(f"cat /sys/block/{dev}/stat", timeout=30)
    ok, t = vm.command(f"/mnt/b/px-bench /mnt/b {ms} {reps}", timeout=1800)
    _, t1 = vm.command(f"cat /sys/block/{dev}/stat", timeout=30)
    res["stat_bloque"] = difference(analyze_stat_block(t0), analyze_stat_block(t1))
    res["banco"] = analyze_bench(t)
    res["info"] = analyze_info(t)
    if "BANCO-FIN" not in t:
        res["error"] = "px-bench no terminó: " + (re.search(r"BANCO-ERROR.*", t) or [t[-300:]])[0]


def measure_alpine(iso, disk, accel, ms, reps, wait):
    res = {"sistema": "alpine", "titulo": "Alpine 3.25", "version": ALPINE["nombre"]}
    vm = VM(["-drive", f"file={disk},format=raw,if=ide,index=0,media=disk",
             "-drive", f"file={iso},format=raw,if=ide,index=2,media=cdrom,readonly=on", "-boot", "d"], accel,
            record=alive_record("alpine"))
    try:
        if not vm.wait("boot:", timeout=120):
            return {**res, "error": "sin prompt de syslinux"}
        vm.send("virt console=ttyS0,115200\r")
        if not vm.wait("login:", timeout=600):
            return {**res, "error": "sin login:"}
        res["arranque_s"] = time.monotonic() - vm.t0
        since = vm.long()
        vm.send("root\r")
        if not vm.wait(":~# ", since, timeout=60):
            return {**res, "error": "sin shell tras login"}
        time.sleep(1)
        _linux_common(vm, res, "/dev/sda", ms, reps, wait)
    finally:
        vm.close()
    return res


def measure_debian(base, disk, accel, ms, reps, wait, tmp):
    res = {"sistema": "debian", "titulo": "Debian 13", "version": DEBIAN["nombre"]}
    layer = Path(tmp) / "debian-capa.qcow2"
    subprocess.run(["qemu-img", "create", "-q", "-f", "qcow2", "-b", str(base), "-F", "qcow2", str(layer)],
                   check=True)
    vm = VM(["-drive", f"file={layer},format=qcow2,if=ide,index=0,media=disk",
             "-drive", f"file={disk},format=raw,if=ide,index=1,media=disk"], accel,
            record=alive_record("debian"))
    try:
        if not vm.wait("login:", timeout=900):
            return {**res, "error": "sin login:"}
        res["arranque_s"] = time.monotonic() - vm.t0
        if not vm.wait(":~# ", timeout=120):
            return {**res, "error": "sin shell tras el login automático"}
        time.sleep(1)
        _linux_common(vm, res, "/dev/sdb", ms, reps, wait)
    finally:
        vm.close()
    return res


# Registro serie de Portix durante px-bench (lo fija main con --output).
OUTPUT_SERIAL = None
# --accesses: traza de QEMU con los accesos a dispositivos (sólo Portix; frena la VM).
ACCESSES = False
# [T-220] Límite global (time.monotonic() en que se acaba; None = sin límite). Toda
# espera de la consola se recorta a él: al agotarse, el sistema en curso sale con
# error, los que faltan se dan por no medidos y la tabla se publica igual.
LIMIT_END = None


def exhausted_time():
    return LIMIT_END is not None and time.monotonic() >= LIMIT_END


def serial_by_op(t):
    """Bytes de la consola serie que emite el núcleo por operación de cada
    medida: los que hay entre la línea BANCO anterior y la suya, entre `ops`.
    Con KVM cada byte es al menos una salida de la VM (`outb` al UART)."""
    out = {}
    previous = 0
    for m in re.finditer(r"BANCO (\S+) mediana=\S+ min=\S+ max=\S+ unidad=\S+ ops=(\d+)", t):
        ops = int(m.group(2))
        span = t[previous:m.start()].encode(errors="replace")
        if ops > 0:
            out[m.group(1)] = round(len(span) / ops, 1)
        previous = m.end()
    return out


_TRACE_ACCESS = re.compile(r"(?:\d+@(\d+\.\d+):)?memory_region_ops_(read|write) cpu -?\d+ mr \S+ "
                           r"addr (0x[0-9a-f]+) value (0x[0-9a-f]+) size \d name '([^']*)'")


def accesses_by_op(lines, marks=None):
    """Accesos a dispositivos por operación de cada medida, a partir de la traza
    `memory_region_ops_read/write` de QEMU (``--accesses``). Con KVM cada acceso a
    un dispositivo emulado en QEMU es una salida de la VM, que es lo que cuesta.

    Las fases se separan por las líneas BANCO. Con `marcas` ([(hora, medida,
    ops)], de `VM.hours_bench`), por la hora: la traza lleva la de cada acceso
    (`-msg timestamp=on`) y una fase son los accesos hasta que llega su línea
    BANCO. Es lo necesario con la consola por virtio-console, cuyos datos no
    salen en la traza. Sin marcas, reconstruyendo las líneas de lo que el
    invitado escribe en el registro de datos de la UART (0x3f8)."""
    if marks:
        return _accesses_by_hour(lines, sorted(marks))
    out = {}
    count = collections.Counter()
    line = bytearray()
    for l in lines:
        m = _TRACE_ACCESS.match(l)
        if not m:
            continue
        _hour, rw, addr, val, name = m.groups()
        count[name] += 1
        if name == "serial" and rw == "write" and addr in ("0x0", "0x3f8"):
            b = int(val, 16) & 0xFF
            if b != 10:
                line.append(b)
                continue
            mm = re.search(r"BANCO (\S+) mediana=\S+ min=\S+ max=\S+ unidad=\S+ ops=(\d+)",
                           line.decode(errors="replace"))
            line = bytearray()
            if mm and int(mm.group(2)) > 0:
                ops = int(mm.group(2))
                out[mm.group(1)] = {"total": round(sum(count.values()) / ops, 1),
                                    **{k: round(v / ops, 1) for k, v in count.most_common(4)}}
                count = collections.Counter()
    return out


def _accesses_by_hour(lines, marks):
    """`accesses_by_op` con las fases separadas por hora (ver allí)."""
    out = {}
    count = collections.Counter()
    phase = 0
    for l in lines:
        m = _TRACE_ACCESS.match(l)
        if not m or m.group(1) is None:
            continue
        hour = float(m.group(1))
        while phase < len(marks) and hour > marks[phase][0]:
            _, measured, ops = marks[phase]
            out[measured] = {"total": round(sum(count.values()) / ops, 1),
                           **{k: round(v / ops, 1) for k, v in count.most_common(4)}}
            count = collections.Counter()
            phase += 1
        if phase >= len(marks):
            break
        count[m.group(5)] += 1
    while phase < len(marks):  # fases sin accesos después del último
        _, measured, ops = marks[phase]
        out[measured] = {"total": round(sum(count.values()) / ops, 1),
                       **{k: round(v / ops, 1) for k, v in count.most_common(4)}}
        count = collections.Counter()
        phase += 1
    return out


def measure_portix(img, binary, accel, ms, reps, wait, tmp, traces=True):
    res = ({"sistema": "portix", "titulo": "Portix"} if traces
           else {"sistema": "portix-no-traces", "titulo": "Portix sin trazas"})
    copy = Path(tmp) / "portix.img"
    subprocess.run(["cp", "--sparse=always", str(img), str(copy)], check=True)
    res["imagen_sha256"] = total(img)
    try:
        res["version"] = "Portix " + subprocess.run(["git", "describe", "--always", "--dirty"], cwd=ROOT,
                                                    capture_output=True, text=True).stdout.strip()
    except Exception:
        res["version"] = "Portix"
    # Servidor HTTP del anfitrión con sólo px-bench (10.0.2.2:<puerto> desde el invitado).
    serve = Path(tmp) / ("http" if traces else "http-no-traces")
    serve.mkdir()
    shutil.copy2(binary, serve / "px-bench")

    class Silent(http.server.SimpleHTTPRequestHandler):
        def log_message(self, *a):
            pass
    srv = http.server.ThreadingHTTPServer(("127.0.0.1", 0), functools.partial(Silent, directory=str(serve)))
    port = srv.server_address[1]
    threading.Thread(target=srv.serve_forever, daemon=True).start()
    trace = Path(tmp) / ("accesos.log" if traces else "accesos_no_traces.log")
    if ACCESSES:
        accel = [*accel, "-trace", "memory_region_ops_read", "-trace", "memory_region_ops_write", "-D", str(trace),
                 "-msg", "timestamp=on"]  # hora en cada acceso: fases por hora (accesses_by_op)
    # [2.2.0] Portix con su consola por virtio-console, como en la suite (los
    # Linux, por ttyS0: su getty está ahí y no escriben trazas).
    res["consola"] = qemu_console.console_mode()
    marks = None
    vm = VM(["-drive", f"file={copy},format=raw,if=ide,index=0,media=disk"], accel,
            console=qemu_console.console_args(), record=alive_record(res["sistema"]))
    prompt = "root@portix:"
    try:
        # La consola serie de Portix dibuja el prompt al recibir entrada: tras
        # registrarse init, un retorno de carro cada 0,5 s hasta que aparece.
        log(f"{res['sistema']}: arrancando")
        if not vm.wait("init process PID=1 registered", timeout=900):
            return {**res, "error": "init no arrancó; últimos bytes de la serie: " + vm.text(max(0, vm.long() - 400))}
        ready = False
        for _ in range(240):
            vm.send("\r")
            if vm.wait(prompt, max(0, vm.long() - 64), 0.5):
                ready = True
                break
        if not ready:
            return {**res, "error": "sin prompt"}
        res["arranque_s"] = time.monotonic() - vm.t0
        log(f"{res['sistema']}: prompt a los {res['arranque_s']:.0f} s")
        time.sleep(wait)

        def console(line, patron, timeout):
            since = vm.long()
            vm.send(line + "\r", pause=0.01)
            ok = vm.wait(patron, since + len(line), timeout)
            if ok and patron != prompt:
                vm.wait(prompt, since + len(line), 60)
            return ok, vm.text(since)
        _, t = console("cat /proc/meminfo", "MemAvailable", 60)
        res["meminfo"] = analyze_meminfo(t)
        vm.wait(prompt, vm.long() - 200, 10)
        ok, t = console(f"run curl -o /root/px-bench http://10.0.2.2:{port}/px-bench",
                        "guardado exitosamente", 600)
        if not ok:
            return {**res, "error": "no se pudo descargar px-bench: " + t[-300:]}
        # [T-220] curl lo guarda 0644 y, desde T-189, execve exige el permiso de
        # ejecución: sin esto, la medida fork+execve fallaba (EACCES en el hijo).
        console("run chmod 755 /root/px-bench", prompt, 60)
        log(f"{res['sistema']}: px-bench descargado")
        if not traces:
            # Sólo dmesg para las trazas de procesos; se comprueba leyendo el nodo.
            # Se sincroniza con la línea de salida "\nTRAZAS", no con el eco de la orden
            # (como _marked_command del runner), y después con el prompt.
            since = vm.long()
            vm.send("run sh -c 'echo 0 > /proc/sys/portix/process_traces; echo TRAZAS; "
                      "cat /proc/sys/portix/process_traces'\r", pause=0.01)
            if vm.wait("\nTRAZAS", since, 60):
                vm.wait(prompt, since + vm.text(since).find("\nTRAZAS") + 7, 30)
            t = vm.text(since)
            i = t.find("\nTRAZAS")
            # Entre la marca y el valor pueden ir trazas del núcleo ([PROCFS] OPEN …).
            if i < 0 or not re.search(r"^0\r*$", t[i + 7:], re.M) or re.search(r"^1\r*$", t[i + 7:], re.M):
                return {**res, "error": "no se pudo poner process_traces a 0: " + t[-300:]}
        _, t0 = console("cat /proc/disk_profile", "ext2_bloques_directos", 60)
        start_bench = vm.long()
        log(f"{res['sistema']}: px-bench en marcha")
        # [T-220] También BANCO-ERROR: px-bench sale al primer fallo, y esperar sólo
        # BANCO-FIN colgaba la línea base una hora (el paso de CI se cortaba sin resultado).
        ok, t = console(f"run /root/px-bench /root {ms} {reps}", ("BANCO-FIN", "BANCO-ERROR"), 3600)
        log(f"{res['sistema']}: px-bench " + ("terminó" if "BANCO-FIN" in t else "falló o no terminó"))
        if ok and "BANCO-FIN" in t:
            _, t1 = console("cat /proc/disk_profile", "ext2_bloques_directos", 60)
            before, after = analyze_profile_disk(t0), analyze_profile_disk(t1)
            res["tsc_hz"] = after.get("tsc_hz", 0)
            res["perfil_disco"] = difference(before, after)
            res["ritmo_fsync"] = pace_fsync(analyze_fsyncs(t0), analyze_fsyncs(t1), res["tsc_hz"])
        marks = vm.hours_bench(start_bench) if qemu_console.console_mode() == "virtio" else None
        res["banco"] = analyze_bench(t)
        res["info"] = analyze_info(t)
        res["trazas_serie_bytes"] = len(t.encode())
        res["serie_por_op"] = serial_by_op(t)
        if OUTPUT_SERIAL:
            serial_log = Path(OUTPUT_SERIAL)
            if not traces:
                serial_log = serial_log.with_name(serial_log.stem + "_no_traces" + serial_log.suffix)
            serial_log.write_text(t, errors="replace")
        if not ok:
            res["error"] = "px-bench no terminó: " + (re.search(r"BANCO-ERROR.*", t) or [t[-300:]])[0]
    finally:
        vm.close()
        srv.shutdown()
    if ACCESSES and trace.exists():
        with open(trace, errors="replace") as f:
            res["accesos_por_op"] = accesses_by_op(f, marks)
    return res


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--systems", default="portix,portix-no-traces,alpine,debian")
    ap.add_argument("--img", type=Path, default=ROOT / "build" / "dist" / "portix.img")
    ap.add_argument("--ms", type=int, default=300, help="milisegundos por repetición de cada medida")
    ap.add_argument("--reps", type=int, default=5, help="repeticiones de cada medida (se da la mediana)")
    ap.add_argument("--accel", choices=["auto", "kvm", "tcg"], default="auto")
    ap.add_argument("--wait", type=float, default=15.0, help="segundos en reposo tras arrancar")
    ap.add_argument("--output", type=Path, default=OUTPUT)
    ap.add_argument("--ci", action="store_true",
                    help="GitHub Actions: tabla en el resumen del job y en una anotación; cada error, "
                         "una anotación ::error (sale 1 si alguno falla)")
    ap.add_argument("--accesses", action="store_true",
                    help="cuenta los accesos a dispositivos por operación (traza de QEMU; las medidas salen más lentas)")
    ap.add_argument("--table", type=Path, help="sólo redibuja la tabla de un resultados.json ya medido")
    ap.add_argument("--limit", type=float, default=0,
                    help="segundos para todo (0 = sin límite): al agotarse se corta lo que esté en "
                         "marcha, se publica lo medido y cada sistema sin terminar sale como error")
    args = ap.parse_args()
    if args.table:
        print(table_markdown(json.loads(args.table.read_text())["resultados"]), end="")
        return 0
    systems = [s.strip() for s in args.systems.split(",") if s.strip()]
    accel, name_accel = acceleration(args.accel)
    args.output.mkdir(parents=True, exist_ok=True)
    global OUTPUT_SERIAL, ACCESSES, LIMIT_END
    if args.limit > 0:
        LIMIT_END = time.monotonic() + args.limit
    OUTPUT_SERIAL = args.output / "portix_serial.log"
    ACCESSES = args.accesses
    binary = args.output / "px-bench"
    sha, gcc = compile_bench(binary)
    log(f"px-bench {binary.stat().st_size} B sha256={sha[:16]}… ({gcc}); aceleración {name_accel}")
    results = []
    with tempfile.TemporaryDirectory(prefix="linea-base-") as tmp:
        disk = Path(tmp) / "banco.img"
        for s in systems:
            log(f"=== {s} ===")
            t0 = time.monotonic()
            if exhausted_time():
                r = {"sistema": s, "error": f"sin medir: límite global de {args.limit:.0f} s agotado"}
                log(f"{s}: {r['error']}")
                results.append(r)
                continue
            if s in ("portix", "portix-no-traces"):
                r = measure_portix(args.img, binary, accel, args.ms, args.reps, args.wait, tmp,
                                 traces=(s == "portix"))
            elif s == "alpine":
                disk_bench(binary, disk)
                r = measure_alpine(download(ALPINE, "sha256"), disk, accel, args.ms, args.reps, args.wait)
            elif s == "debian":
                disk_bench(binary, disk)
                base = prepare_debian(download(DEBIAN, "sha512"))
                r = measure_debian(base, disk, accel, args.ms, args.reps, args.wait, tmp)
            else:
                raise SystemExit(f"[linea-base] sistema desconocido: {s}")
            if r.get("sha256_invitado") and r["sha256_invitado"] != sha:
                r["error"] = f"el binario del invitado no es el compilado ({r['sha256_invitado'][:16]}…)"
            if exhausted_time():
                r["error"] = (f"límite global de {args.limit:.0f} s agotado durante la medida"
                              + (f" ({r['error']})" if r.get("error") else ""))
            r["duracion_s"] = round(time.monotonic() - t0, 1)
            log(f"{s}: arranque {r.get('arranque_s', 0):.1f} s, {len(r.get('banco', {}))} medidas"
                + (f", ERROR: {r['error']}" if r.get("error") else ""))
            results.append(r)
    data = {"fecha": datetime.datetime.now().isoformat(timespec="seconds"), "aceleracion": name_accel,
             "qemu": subprocess.run(["qemu-system-x86_64", "--version"], capture_output=True,
                                    text=True).stdout.splitlines()[0],
             "anfitrion_cpu": next((l.split(":", 1)[1].strip() for l in open("/proc/cpuinfo")
                                    if l.startswith("model name")), ""),
             "px_bench_sha256": sha, "gcc": gcc, "ms": args.ms, "reps": args.reps, "resultados": results}
    (args.output / "resultados.json").write_text(json.dumps(data, indent=2, ensure_ascii=False) + "\n")
    table = table_markdown(results)
    (args.output / "tabla.md").write_text(table)
    print(table, flush=True)
    disk = text_disk(results)
    if disk:
        print(disk, flush=True)
    if args.ci:
        summary_ci(data, table)
    # [T-220] También con --ci: un sistema con error deja el paso en rojo (y su
    # anotación ::error), en vez del verde silencioso de antes.
    return 1 if any(r.get("error") for r in results) else 0


def summary_ci(data, table):
    """Tabla en el resumen del job y en una anotación (legible sin permisos)."""
    cab = (f"Línea base {data['aceleracion'].upper()} — {data['qemu']}; CPU {data['anfitrion_cpu']}; "
           f"px-bench {data['px_bench_sha256'][:12]}, {data['ms']} ms × {data['reps']}")
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a", encoding="utf-8") as f:
            f.write(f"### {cab}\n\n{table}\n")
    for r in data["resultados"]:
        if r.get("error"):
            # Un salto de línea crudo corta la anotación: se escapa como manda GitHub.
            msg = r["error"][:900].replace("%", "%25").replace("\r", "").replace("\n", "%0A")
            print(f"::error title=linea base {r['sistema']}::{msg}", flush=True)
    rows = [l for l in table.splitlines() if l.startswith("| ") and not l.startswith("| Medida")]
    body = "%0A".join(l.replace("`", "") for l in [cab] + rows)
    print(f"::notice title=linea base {data['aceleracion']}::{body[:3900]}", flush=True)
    disk = text_disk(data["resultados"])
    if disk:
        print(f"::notice title=linea base disco::{disk.rstrip().replace(chr(10), '%0A')[:3900]}", flush=True)


if __name__ == "__main__":
    sys.exit(main())
