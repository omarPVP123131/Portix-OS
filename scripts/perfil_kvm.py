#!/usr/bin/env python3
"""Perfil de Portix bajo KVM: por qué una carga es lenta.

Arranca ``portix.img`` (KVM si el anfitrión lo ofrece; si no, TCG) y ejecuta
unas cargas cortas por la consola serie. Para cada carga mide:

* el tiempo real;
* los accesos a dispositivos (``memory_region_ops_read/write`` de QEMU),
  agrupados por dispositivo y registro: con KVM cada uno de ellos es una
  salida de la máquina virtual, que es lo que cuesta;
* con KVM, las salidas al espacio de usuario de QEMU por motivo
  (``kvm_run_exit``) y, si se puede leer con sudo, los contadores globales
  de KVM en ``/sys/kernel/debug/kvm`` (exits, io_exits, halt_exits...).

Sólo observa: arranca sobre una copia de la imagen (no la cambia) y no
certifica nada. La copia, y no ``-snapshot``, porque con ``-snapshot`` QEMU
no pasa al anfitrión los FLUSH CACHE del invitado (``cache.no-flush``) y el
``fsync`` sale gratis; la línea base sí los paga. En la CI
publica cada carga como una anotación (los logs no se leen sin token).

    python3 scripts/perfil_kvm.py                 # todas las cargas
    python3 scripts/perfil_kvm.py --carga bench   # una sola
"""
from __future__ import annotations

import argparse
import collections
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import ntp_suite  # noqa: E402  [2.1.1] NTP real para TEST 2754/2755 de test_posix
import dns_suite  # noqa: E402  [2.2.0] DNS real para TEST 2731/2732 de test_posix
import qemu_console  # noqa: E402  [2.2.0] consola por virtio-console, como la suite

RAIZ = Path(__file__).resolve().parent.parent
IMG = RAIZ / "build" / "dist" / "portix.img"
LOGS = RAIZ / "build" / "logs"
PROMPT = "root@portix:"
BANCO_INVITADO = "/root/px-banco"

# (nombre, orden en la consola, texto que marca el final, plazo en s). Sin texto
# de final se teclea además un Intro vacío: la consola lo atiende (y escribe el
# prompt) sólo cuando la orden ha terminado.
CARGAS = [
    ("reposo", None, None, 5),
    ("help", "help", None, 60),
    ("ls_bin", "run /usr/bin/ls /usr/bin", None, 120),
    ("elf_echo", "run echo hola-perfil", None, 120),
    ("bench", "bench", None, 300),
    # [2.2.0] 2000 idas y vueltas de 1 byte entre dos procesos: salidas por vuelta.
    ("tuberia", f"run portix-bench tuberia {2000}", "[TUBERIA", 300),
    # [2.2.0] La misma con un aviso a virtio-console por línea (como antes de
    # agrupar, /proc/sys/portix/console_batch_us = 0): 2 trazas SCHED por vuelta.
    ("tuberia_sin_agrupar",
     "run sh -c 'echo 0 > /proc/sys/portix/console_batch_us && /bin/portix-bench tuberia 2000; "
     "echo 1000 > /proc/sys/portix/console_batch_us'", "[TUBERIA", 300),
    # [2.2.0] La misma, con cada proceso fijado a una CPU: cada espera era un
    # `hlt` despertado por IPI (lo que acababa haciendo px-banco en la línea base).
    # Sin y con el sondeo antes de dormir (/proc/sys/portix/pipe_poll_us), en la
    # misma VM: la CI alterna Intel y AMD y sólo así la comparación es justa.
    ("tuberia_cruzada_sin_sondeo",
     "run sh -c 'echo 0 > /proc/sys/portix/pipe_poll_us && /bin/portix-bench tuberia 2000 cruzada'", "[TUBERIA", 300),
    ("tuberia_cruzada",
     "run sh -c 'echo 100 > /proc/sys/portix/pipe_poll_us && /bin/portix-bench tuberia 2000 cruzada'", "[TUBERIA", 300),
    # [2.2.0] fork + execve + waitpid con el reparto de execve por fases
    # (/proc/perfil_exec): primero /bin/true (9 KiB) y luego el px-banco de la
    # línea base (estático de glibc, ~900 KiB), que se copia en /root de la
    # copia del disco (T-029: no va en la imagen). Las dos van en un aviso.
    ("forkexec_true", "run portix-bench forkexec 200", "[FORKEXEC-", 300),
    ("forkexec", f"run portix-bench forkexec 200 {BANCO_INVITADO} --nada", "[FORKEXEC-", 300),
    # [2.2.0] La misma, larga, con muestras del RIP de las dos CPU por el monitor
    # (`info registers -a` cada ~2 ms): en qué función se va la vida de px-banco
    # (código de usuario sin syscalls ni fallos de página) con KVM.
    ("forkexec_muestras", f"run portix-bench forkexec 1500 {BANCO_INVITADO} --nada", "[FORKEXEC-", 300),
    ("test_posix", "run test_posix", "ALL POSIX TESTS COMPLETED", 900),
    # [2.2.0] Escalado con dos CPU (cómputo, getppid, stat y fallos de página):
    # uno solo frente a dos a la vez y esperas del cerrojo grande del núcleo.
    # Va en el aviso de `syscall` (cupo de 10 avisos por paso), justo antes.
    ("escala", "run portix-bench escala 200000", "[ESCALA] fin", 300),
    # [2.2.0] munmap y fork+exit del mismo proceso antes y después de 130 000
    # páginas de mmap/munmap de 1 MiB: deben quedarse planos (antes crecían con
    # las tablas vacías que munmap no liberaba). También en el aviso de `syscall`.
    ("munmap", "run portix-bench escala 200000 munmap", "[ESCALA] fin", 300),
    # [2.2.0] fork de un proceso con 1, 16 y 64 MiB de memoria anónima tocada:
    # fork + exit, escribir con el hijo vivo y tras salir, y que cada proceso
    # vea sólo lo suyo. También en el aviso de `syscall`.
    ("bifurcar", "run portix-bench escala 200000 bifurcar", "[ESCALA] fin", 300),
    # [2.2.0] Desglose de una syscall vacía (hardware, marco, Rust, envoltura,
    # cuerpo): de dónde salen los ~950 ciclos de getppid en Intel. Va la última:
    # en AMD (run 47468269066) no terminó y dejó una CPU con el GS cambiado.
    ("syscall", "run portix-bench syscall 200000", "[SYSCALL] reparto", 120),
    # [2.2.0] stat, open+close y crear+borrar (las filas de metadatos de la
    # línea base, ×2,5–×3,5 en Intel), con muestras del RIP: en qué funciones
    # del núcleo se va el tiempo.
    ("meta_muestras", "run portix-bench meta 200000 /root", "[META] ciclos", 300),
    # Lo mismo de una en una (sólo en local: `--carga meta_stat` etc.).
    ("meta_stat_muestras", "run portix-bench meta 2000000 /root stat", "[META] ciclos", 300),
    ("meta_abrir_muestras", "run portix-bench meta 1000000 /root abrir", "[META] ciclos", 300),
    ("meta_crear_muestras", "run portix-bench meta 20000 /root crear", "[META] ciclos", 300),
    # [2.2.0] munmap del padre antes y después de unos fork (sólo en local).
    ("munmap_muestras", "run portix-bench escala 200000 munmap", "[ESCALA] fin", 300),
    # Va en el aviso de `fichero` (cupo de 10 avisos por paso).
    # [2.2.0] 16 MiB en bloques de 64 KiB + fsync (lo que mide px-banco), con el
    # reparto del tiempo entre el ext2 y el IDE (/proc/perfil_disco).
    ("fichero", "run portix-bench fichero 16 2", "[FICHERO] fin", 300),
]
# Cargas cortas que van juntas en un solo aviso de la CI (la última lo emite).
CARGAS_BASICAS = ("reposo", "help", "ls_bin", "elf_echo", "bench")
# Cargas que sólo corren si se piden con --carga (la CI no las lanza).
LOCAL_ONLY_LOADS = ("meta_stat_muestras", "meta_abrir_muestras", "meta_crear_muestras", "munmap_muestras")
# Cargas cuyo aviso se guarda y sale con el de la carga indicada.
# Cargas adjuntas de las que la anotación sólo lleva las líneas con este prefijo.
CARGAS_COMPACTAS = {"bifurcar": "[ESCALA] bifurcar", "escala": "[ESCALA]"}
CARGAS_ADJUNTAS = {"forkexec_true": "forkexec", "meta_muestras": "fichero", "escala": "syscall", "munmap": "syscall", "bifurcar": "syscall"}


def particion_raiz(img: Path) -> int | None:
    """Desplazamiento en bytes de la partición ext2 raíz (la 0x83 mayor del MBR)."""
    with open(img, "rb") as f:
        mbr = f.read(512)
    mejor = None
    for i in range(4):
        e = mbr[446 + 16 * i: 446 + 16 * (i + 1)]
        lba, n = int.from_bytes(e[8:12], "little"), int.from_bytes(e[12:16], "little")
        if e[4] == 0x83 and n and (mejor is None or n > mejor[1]):
            mejor = (lba, n)
    return mejor[0] * 512 if mejor else None


def inyectar_banco(disco: Path, tmp: Path) -> str:
    """Compila px-banco como la línea base y lo deja en BANCO_INVITADO del disco."""
    import linea_base
    binario = tmp / "px-banco"
    try:
        linea_base.compilar_banco(binario)
    except (SystemExit, subprocess.CalledProcessError, OSError) as e:
        return f"no se pudo compilar px-banco: {e}"
    debugfs = shutil.which("debugfs") or next((x for x in ("/sbin/debugfs", "/usr/sbin/debugfs") if os.path.exists(x)), None)
    off = particion_raiz(disco)
    if not debugfs or off is None:
        return "sin debugfs o sin partición ext2"
    carpeta, nombre = BANCO_INVITADO.rsplit("/", 1)
    guion = tmp / "banco.debugfs"
    guion.write_text(f"cd {carpeta}\nwrite {binario} {nombre}\nsif {BANCO_INVITADO} mode 0100755\n")
    r = subprocess.run([debugfs, "-w", "-f", str(guion), f"{disco}?offset={off}"], capture_output=True, text=True)
    errores = [x for x in r.stderr.splitlines() if x.strip() and not x.startswith("debugfs ")]
    if r.returncode or errores:
        return f"debugfs: {errores[:2]}"
    return f"px-banco ({binario.stat().st_size} bytes) en {BANCO_INVITADO}"
KVM_STATS = ["exits", "io_exits", "mmio_exits", "halt_exits", "halt_wakeup",
             "irq_exits", "irq_window_exits", "insn_emulation", "signal_exits",
             "request_irq_exits", "hypercalls", "pf_taken", "tlb_flush"]
MOTIVOS_KVM = {2: "IO", 6: "MMIO", 7: "IRQ_WINDOW", 8: "SHUTDOWN", 9: "FAIL_ENTRY",
               10: "INTR", 17: "INTERNAL_ERROR", 24: "SYSTEM_EVENT"}


# [2.2.0] Motivos de salida de VMX (Intel SDM, apéndice C) para el histograma
# del punto de traza kvm:kvm_exit. Las salidas que KVM atiende en el núcleo
# (MSR, registros de depuración, LAPIC…) no se ven en kvm_run_exit ni tienen
# contador propio en debugfs: eran ~270 000 de las 306 000 de test_posix.
VMX_EXIT_REASONS = {0: "EXCEPCION_NMI", 1: "INTERRUPCION_EXTERNA", 7: "VENTANA_IRQ", 8: "VENTANA_NMI",
               10: "CPUID", 12: "HLT", 14: "INVLPG", 16: "RDTSC", 18: "VMCALL", 28: "CR",
               29: "DR", 30: "IO", 31: "RDMSR", 32: "WRMSR", 36: "MWAIT", 40: "PAUSE",
               43: "TPR_BAJO", 44: "ACCESO_APIC", 45: "EOI", 46: "GDTR_IDTR", 47: "LDTR_TR",
               48: "EPT_VIOLACION", 49: "EPT_MMIO", 51: "RDTSCP", 52: "TEMPORIZADOR_PREEMPCION",
               54: "WBINVD", 55: "XSETBV", 56: "ESCRITURA_APIC", 57: "RDRAND", 58: "INVPCID"}
# MSR conocidos (los demás se muestran en hexadecimal).
MSR_NAMES = {0x6E0: "TSC_DEADLINE", 0x80B: "x2APIC_EOI", 0x830: "x2APIC_ICR", 0x838: "x2APIC_TMICT",
               0x808: "x2APIC_TPR", 0x1B: "APIC_BASE", 0xC0000100: "FS_BASE", 0xC0000101: "GS_BASE",
               0xC0000102: "KERNEL_GS_BASE", 0x10: "TSC", 0x48: "SPEC_CTRL", 0x49: "PRED_CMD",
               0xC0000080: "EFER", 0x277: "PAT", 0xC0000103: "TSC_AUX", 0x3A: "FEATURE_CONTROL"}
# [2.2.0] Códigos de salida de SVM (AMD APM vol. 2, apéndice C): los runners
# de CI son unas veces Intel y otras AMD EPYC.
SVM_EXIT_REASONS = {**{c: f"CR{c}_LECTURA" for c in range(16)}, **{0x10 + c: f"CR{c}_ESCRITURA" for c in range(16)},
                    **{0x20 + c: f"DR{c}_LECTURA" for c in range(16)}, **{0x30 + c: f"DR{c}_ESCRITURA" for c in range(16)},
                    **{0x40 + c: f"EXCEPCION_{c}" for c in range(32)},
                    0x60: "INTERRUPCION_EXTERNA", 0x61: "NMI", 0x63: "INIT", 0x64: "VENTANA_IRQ",
                    0x65: "CR0_SEL", 0x6E: "RDTSC", 0x6F: "RDPMC", 0x72: "CPUID", 0x74: "IRET", 0x76: "INVD",
                    0x77: "PAUSE", 0x78: "HLT", 0x79: "INVLPG", 0x7B: "IO", 0x7C: "MSR", 0x7D: "TASK_SWITCH",
                    0x7F: "SHUTDOWN", 0x81: "VMMCALL", 0x87: "RDTSCP", 0x8B: "MWAIT", 0x8D: "XSETBV",
                    0x400: "NPF_MMIO", 0x401: "AVIC_IPI_INCOMPLETA", 0x402: "AVIC_ACCESO_NO_ACELERADO"}
# Puertos de E/S que KVM emula en el núcleo (PIC, PIT, …) y por eso no salen en
# la traza de QEMU; el histograma kvm_pio los cuenta por puerto.
PIO_NAMES = {0x20: "PIC1_CMD", 0x21: "PIC1_DATOS", 0xA0: "PIC2_CMD", 0xA1: "PIC2_DATOS", 0x40: "PIT0",
             0x41: "PIT1", 0x42: "PIT2", 0x43: "PIT_CMD", 0x61: "PUERTO_B", 0x70: "RTC_INDICE", 0x71: "RTC_DATOS",
             0x80: "RETARDO_0x80", 0x64: "i8042_ESTADO", 0x60: "i8042_DATOS", 0x3F8: "SERIE", 0x3FD: "SERIE_LSR",
             0x1F7: "IDE_ESTADO", 0x3F6: "IDE_ALT", 0x4D0: "ELCR1", 0x4D1: "ELCR2", 0xCF8: "PCI_DIR", 0xCFC: "PCI_DATOS"}
HISTOGRAMS = {"kvm_exit": "exit_reason", "kvm_msr": "ecx,write", "kvm_pio": "port,rw"}


def host_is_amd() -> bool:
    try:
        return "AuthenticAMD" in Path("/proc/cpuinfo").read_text(errors="replace")
    except OSError:
        return False
_TRACEFS = "for T in /sys/kernel/tracing /sys/kernel/debug/tracing; do [ -d $T/events/kvm ] && break; done; "


def kvm_histograms(iniciar: bool) -> dict[str, collections.Counter] | None:
    """Disparadores `hist` de tracefs sobre kvm_exit (por motivo) y kvm_msr
    (por MSR y sentido). `iniciar=True` los pone a cero; `False` los lee y
    los quita. Requieren root; None si no se puede."""
    ordenes = []
    for ev, claves in HISTOGRAMS.items():
        trig = f"$T/events/kvm/{ev}/trigger"
        ordenes.append(f"echo '!hist:keys={claves}' > {trig} 2>/dev/null; ")
        if iniciar:
            ordenes.append(f"echo 'hist:keys={claves}:size=4096' > {trig}; ")
        else:
            ordenes.insert(len(ordenes) - 1, f"echo '=== {ev}'; cat $T/events/kvm/{ev}/hist; ")
    try:
        r = subprocess.run(["sudo", "-n", "sh", "-c", _TRACEFS + "".join(ordenes)],
                           capture_output=True, text=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired):
        return None
    if iniciar:
        return {} if r.returncode == 0 else None
    return parse_histograms(r.stdout) or None


def parse_histograms(texto: str, amd: bool | None = None) -> dict[str, collections.Counter]:
    """`{ exit_reason: 30 } hitcount: 12` → {"kvm_exit": Counter({"IO": 12})};
    `{ ecx: 1760, write: 1 } hitcount: 3` → {"kvm_msr": Counter({"TSC_DEADLINE w": 3})}."""
    if amd is None:
        amd = host_is_amd()
    exit_names = SVM_EXIT_REASONS if amd else VMX_EXIT_REASONS
    res: dict[str, collections.Counter] = {}
    actual = None
    for l in texto.splitlines():
        if l.startswith("=== "):
            actual = res.setdefault(l[4:].strip(), collections.Counter())
            continue
        m = re.match(r"\{\s*(.*?)\s*\}\s*hitcount:\s*(\d+)", l.strip())
        if actual is None or not m:
            continue
        campos = dict(re.findall(r"(\w+):\s*(\S+?),?(?=\s|$)", m.group(1)))
        n = int(m.group(2))
        try:
            if "exit_reason" in campos:
                v = int(campos["exit_reason"], 0)
                actual[exit_names.get(v if amd else v & 0xFFFF, f"motivo_{v}")] += n
            elif "port" in campos:
                port = int(campos["port"], 0)
                sentido = "w" if int(campos.get("rw", "0"), 0) else "r"
                actual[f"{PIO_NAMES.get(port, hex(port))} {sentido}"] += n
            elif "ecx" in campos:
                ecx = int(campos["ecx"], 0)
                sentido = "w" if int(campos.get("write", "0"), 0) else "r"
                actual[f"{MSR_NAMES.get(ecx, hex(ecx))} {sentido}"] += n
        except ValueError:
            continue
    return res


def con_kvm() -> bool:
    return os.environ.get("PORTIX_ACCEL", "auto") != "tcg" and os.access("/dev/kvm", os.R_OK | os.W_OK)


def leer_kvm_stats() -> dict[str, int] | None:
    """Contadores globales de KVM (suma de todas las VM). Requieren root."""
    base = "/sys/kernel/debug/kvm"
    try:
        r = subprocess.run(["sudo", "-n", "sh", "-c",
                            f"cd {base} && for f in {' '.join(KVM_STATS)}; do [ -f $f ] && echo $f $(cat $f); done"],
                           capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.TimeoutExpired):
        return None
    d = {}
    for l in r.stdout.splitlines():
        p = l.split()
        if len(p) == 2 and p[1].isdigit():
            d[p[0]] = int(p[1])
    return d or None


class Vm:
    def __init__(self, traza: Path, hmp: Path, disco: Path):
        ntp_suite.iniciar()
        dns_suite.iniciar()
        acel = ["-accel", "kvm", "-cpu", "host"] if con_kvm() else ["-accel", "tcg", "-cpu", "max"]
        self.cmd = ["qemu-system-x86_64", *acel, "-m", "512M", "-smp", "2",
                    "-drive", f"format=raw,file={disco},if=ide,index=0,media=disk",
                    "-netdev", "user,id=u1", "-device", "e1000,netdev=u1",
                    # [2.2.0] La misma consola que la suite (virtio-console; PORTIX_CONSOLE=uart, la de antes).
                    "-display", "none", "-vga", "std", *qemu_console.console_args(),
                    "-monitor", f"unix:{hmp},server,nowait", "-D", str(traza)]
        self.log = bytearray()
        self.lock = threading.Lock()
        self.hmp_path = hmp
        self.proc = subprocess.Popen(self.cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=subprocess.STDOUT, bufsize=0)
        threading.Thread(target=self._leer, daemon=True).start()

    def _leer(self):
        while True:
            b = self.proc.stdout.read(4096)
            if not b:
                return
            with self.lock:
                self.log += b

    def texto(self, desde=0) -> str:
        with self.lock:
            return self.log[desde:].decode(errors="replace")

    def largo(self) -> int:
        with self.lock:
            return len(self.log)

    def esperar(self, patron: str, desde: int, plazo: float) -> bool:
        t0 = time.monotonic()
        while time.monotonic() - t0 < plazo:
            if patron in self.texto(desde):
                return True
            if self.proc.poll() is not None:
                return False
            time.sleep(0.05)
        return False

    def esperar_n(self, patron: str, n: int, desde: int, plazo: float) -> bool:
        t0 = time.monotonic()
        while time.monotonic() - t0 < plazo:
            if self.texto(desde).count(patron) >= n:
                return True
            if self.proc.poll() is not None:
                return False
            time.sleep(0.02)
        return False

    def teclear(self, orden: str):
        for c in orden + "\r":
            self.proc.stdin.write(c.encode())
            self.proc.stdin.flush()
            time.sleep(0.003)

    def hmp(self, orden: str):
        s = socket.socket(socket.AF_UNIX)
        s.settimeout(5)
        s.connect(str(self.hmp_path))
        time.sleep(0.1)
        s.sendall(orden.encode() + b"\n")
        time.sleep(0.2)
        s.close()

    def trazar(self, activa: bool):
        estado = "on" if activa else "off"
        eventos = ["memory_region_ops_read", "memory_region_ops_write"]
        if con_kvm():
            eventos.append("kvm_run_exit")
        for ev in eventos:
            self.hmp(f"trace-event {ev} {estado}")

    def cerrar(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()


RE_MR = re.compile(r"memory_region_ops_(read|write) .*?addr (0x[0-9a-f]+) .*?size (\d+) name '([^']*)'")
RE_EXIT = re.compile(r"kvm_run_exit cpu_index (\d+), reason (\d+)")


RE_RIP = re.compile(r"RIP=([0-9a-f]{16}) .*?\nCS =([0-9a-f]{4})", re.S)


class Muestreo:
    """[2.2.0] RIP y anillo de cada CPU, pedidos por el monitor mientras corre una carga."""

    def __init__(self, hmp: Path):
        self.hmp, self.muestras, self.fin = hmp, [], threading.Event()
        self.hilo = threading.Thread(target=self._bucle, daemon=True)

    def _bucle(self):
        try:
            s = socket.socket(socket.AF_UNIX)
            s.settimeout(5)
            s.connect(str(self.hmp))
            buf = b""
            while self.fin.is_set() is False:
                s.sendall(b"info registers -a\n")
                buf = b""
                while b"(qemu) " not in buf[-200:] or b"RIP=" not in buf:
                    trozo = s.recv(65536)
                    if not trozo:
                        return
                    buf += trozo
                for rip, cs in RE_RIP.findall(buf.decode(errors="replace")):
                    self.muestras.append((int(rip, 16), int(cs, 16) & 3))
                time.sleep(0.002)
            s.close()
        except OSError:
            return

    def empezar(self):
        self.hilo.start()

    def parar(self):
        self.fin.set()
        self.hilo.join(10)


def simbolos(elf: Path) -> tuple[list[int], list[str]]:
    """Funciones de `elf` ordenadas por dirección (vacío si no hay nm o el fichero)."""
    try:
        sal = subprocess.run(["nm", "-n", "-C", str(elf)], capture_output=True, text=True, timeout=60).stdout
    except (OSError, subprocess.SubprocessError):
        return [], []
    dirs, nombres = [], []
    for l in sal.splitlines():
        p = l.split(None, 2)
        if len(p) == 3 and p[1] in "tTwW":
            dirs.append(int(p[0], 16))
            nombres.append(p[2][:60])
    return dirs, nombres


def agrupar(rips, tabla) -> collections.Counter:
    import bisect
    dirs, nombres = tabla
    c = collections.Counter()
    for r in rips:
        i = bisect.bisect_right(dirs, r) - 1
        c[nombres[i] if i >= 0 else f"{r:#x}"] += 1
    return c


def informe_muestras(muestras, banco: Path, nucleo: Path) -> list[str]:
    usuario = [r for r, cpl in muestras if cpl == 3]
    nucleo_r = [r for r, cpl in muestras if cpl == 0]
    lineas = [f"muestras de RIP: {len(muestras)} (usuario {len(usuario)}, núcleo {len(nucleo_r)})"]
    for titulo, rips, elf in (("usuario", usuario, banco), ("núcleo", nucleo_r, nucleo)):
        c = agrupar(rips, simbolos(elf))
        n = max(1, len(rips))  # porcentajes dentro de cada anillo
        lineas.append(f"{titulo} ({len(c)} funciones): " + ", ".join(f"{k} {100 * v / n:.1f}%" for k, v in c.most_common(14)))
    return lineas


def analizar(traza: Path, desde: int) -> tuple[collections.Counter, collections.Counter, collections.Counter, int]:
    por_disp = collections.Counter()
    por_reg = collections.Counter()
    salidas = collections.Counter()
    n = 0
    with open(traza, "rb") as f:
        f.seek(desde)
        for linea in f:
            l = linea.decode(errors="replace")
            m = RE_MR.search(l)
            if m:
                n += 1
                op, addr, _size, nombre = m.groups()
                por_disp[nombre] += 1
                por_reg[f"{nombre}+{addr} {op[0]}"] += 1
                continue
            m = RE_EXIT.search(l)
            if m:
                salidas[MOTIVOS_KVM.get(int(m.group(2)), m.group(2))] += 1
    return por_disp, por_reg, salidas, n


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--carga", action="append", choices=[c[0] for c in CARGAS])
    a = ap.parse_args()
    if not IMG.exists() or not shutil.which("qemu-system-x86_64"):
        print(f"[PERFIL] falta {IMG} o qemu-system-x86_64", file=sys.stderr)
        return 2
    LOGS.mkdir(parents=True, exist_ok=True)
    tmp = Path(tempfile.mkdtemp(prefix="perfil-"))
    traza, hmp = tmp / "traza.log", tmp / "hmp.sock"
    acel = "kvm" if con_kvm() else "tcg"
    print(f"[PERFIL] acelerador {acel}", flush=True)
    # [2.2.0] Como linea_base.py: copia dispersa, caché writeback, flush real.
    disco = tmp / "portix.img"
    subprocess.run(["cp", "--sparse=always", str(IMG), str(disco)], check=True)
    if not a.carga or any(c.startswith("forkexec") for c in a.carga):
        print(f"[PERFIL] {inyectar_banco(disco, tmp)}", flush=True)
    vm = Vm(traza, hmp, disco)
    informe = []
    ci = bool(os.environ.get("GITHUB_ACTIONS"))
    # [2.2.0] GitHub guarda como mucho 10 avisos (`notice`) por paso: con once
    # cargas se perdía la última (test_posix, luego syscall). Las básicas van
    # juntas en uno; una carga sin terminar va como `warning` (cupo propio).
    basicas = []
    adjuntas: dict[str, list[str]] = {}

    def anotar(titulo, lineas_, nivel="notice"):
        msg = "%0A".join(x.replace("%", "%25") for x in lineas_)
        print(f"::{nivel} title=perfil {acel} {titulo}::{msg[:3500]}", flush=True)
    try:
        t0 = time.monotonic()
        if not vm.esperar("init process PID=1 registered", 0, 120 if acel == "kvm" else 400):
            print("[PERFIL] no llegó a PID 1", flush=True)
            print(vm.texto()[-2000:])
            return 1
        time.sleep(2)
        for _ in range(5):  # el prompt sólo sale por el serie tras una orden
            ini = vm.largo()
            vm.teclear("")
            if vm.esperar(PROMPT, ini, 10):
                break
        else:
            print("[PERFIL] la consola no contesta", flush=True)
            print(vm.texto()[-2000:])
            return 1
        print(f"[PERFIL] prompt en {time.monotonic() - t0:.1f} s", flush=True)
        time.sleep(3)
        for nombre, orden, fin, plazo in CARGAS:
            if a.carga and nombre not in a.carga:
                continue
            if not a.carga and nombre in LOCAL_ONLY_LOADS:
                continue
            tam = traza.stat().st_size if traza.exists() else 0
            k0 = leer_kvm_stats() if acel == "kvm" else None
            hist_ok = acel == "kvm" and kvm_histograms(True) is not None
            vm.trazar(not nombre.endswith("_muestras"))
            muestreo = Muestreo(hmp) if nombre.endswith("_muestras") else None
            if muestreo:
                muestreo.empezar()
            ini = vm.largo()
            t = time.monotonic()
            if orden is None:
                time.sleep(plazo)
                ok = True
            else:
                vm.teclear(orden)
                if fin is None:
                    vm.teclear("")
                    ok = vm.esperar_n(PROMPT, 2, ini, plazo)
                else:
                    ok = vm.esperar(orden, ini, 10) and vm.esperar(fin, ini + len(orden) + 2, plazo)
            dur = time.monotonic() - t
            if muestreo:
                muestreo.parar()
            vm.trazar(False)
            k1 = leer_kvm_stats() if acel == "kvm" else None
            hist = kvm_histograms(False) if hist_ok else None
            time.sleep(0.5)
            por_disp, por_reg, salidas, n = analizar(traza, tam)
            lineas = [f"{nombre}: {dur:.1f} s ({'ok' if ok else 'SIN TERMINAR'}), {n} accesos a dispositivos "
                      f"({n / dur if dur else 0:.0f}/s), acelerador {acel}"]
            if salidas:
                lineas.append("salidas a QEMU: " + ", ".join(f"{k}={v}" for k, v in salidas.most_common()))
            if k0 and k1:
                dif = {s: k1.get(s, 0) - k0.get(s, 0) for s in KVM_STATS if s in k1}
                lineas.append("KVM: " + ", ".join(f"{s}={v}" for s, v in dif.items() if v))
            # [2.2.0] Por motivo y por MSR; en la tubería, también por ida y vuelta.
            vueltas = 2000 if nombre.startswith("tuberia") else 0
            for ev, titulo in (("kvm_exit", "motivos"), ("kvm_msr", "MSR"), ("kvm_pio", "puertos (KVM)")):
                c = (hist or {}).get(ev)
                if c:
                    lineas.append(f"{titulo}: " + ", ".join(
                        f"{k}={v}" + (f" ({v / vueltas:.2f}/vuelta)" if vueltas else "") for k, v in c.most_common(10)))
            if muestreo:
                usuario_elf = tmp / "px-banco" if nombre.startswith("forkexec") else RAIZ / "build" / "rootfs-ext2" / "bin" / "portix-bench"
                lineas += informe_muestras(muestreo.muestras, usuario_elf, RAIZ / "build" / "dist" / "kernel.elf")
            if nombre.startswith(("tuberia", "forkexec", "meta")) or nombre in ("syscall", "fichero", "escala", "munmap", "munmap_muestras", "bifurcar"):
                for m in re.finditer(r"\[(?:TUBERIA|SYSCALL|FICHERO|FORKEXEC|META|ESCALA)[^\n]*", vm.texto(ini)):
                    lineas.append(m.group(0).strip()[:420 if nombre in ("fichero", "forkexec", "forkexec_true") else 300])
            # [2.2.0] Lo que diga el núcleo de un GS cambiado, y el final de la
            # consola si la carga no terminó: sin eso no se sabe dónde se quedó.
            lineas += ["gs: " + m.group(0).strip()[:300]
                       for m in list(re.finditer(r"\[GS![^\n]*", vm.texto(ini)))[:4]]
            if not ok:
                cola = [x.strip() for x in vm.texto(ini).splitlines() if x.strip()][-12:]
                lineas += ["consola: " + x[:200] for x in cola]
            lineas.append("dispositivos: " + ", ".join(f"{k}={v}" for k, v in por_disp.most_common(8)))
            lineas.append("registros: " + ", ".join(f"{k}={v}" for k, v in por_reg.most_common(10)))
            if nombre == "bench":
                m = re.findall(r"[^\n]*(?:KiB/s|MiB/s)[^\n]*", vm.texto(ini))
                if m:
                    lineas += ["bench: " + x.strip()[max(0, x.strip().find("[BENCH-REAL]")):][:400] for x in m[:4]]
            informe.append(lineas)
            print("\n  ".join(lineas), flush=True)
            if ci:
                if not ok:
                    anotar(nombre, lineas, "warning")
                elif nombre in CARGAS_ADJUNTAS and nombre in CARGAS_COMPACTAS:
                    # Sólo sus líneas de resultado y al principio de la anotación
                    # (que se corta a 3500 caracteres): detrás de `escala` y
                    # `munmap` no llegaba a verse.
                    # (`escala` sin las líneas de diagnóstico de tablas ni las de
                    # «uno tras los fork»: no caben).
                    compactas = lineas[:1] + [x for x in lineas if x.lstrip().startswith(CARGAS_COMPACTAS[nombre])
                                              and " tablas: " not in x and " uno tras los fork: " not in x]
                    adjuntas.setdefault(CARGAS_ADJUNTAS[nombre], [])[:0] = compactas + [""]
                elif nombre in CARGAS_ADJUNTAS:
                    adjuntas.setdefault(CARGAS_ADJUNTAS[nombre], []).extend(lineas + [""])
                elif nombre in CARGAS_BASICAS:
                    basicas += lineas[:4] + [""]
                    if nombre == CARGAS_BASICAS[-1]:
                        anotar("básicas", basicas)
                        basicas = []
                else:
                    anotar(nombre, adjuntas.pop(nombre, []) + lineas)
        for destino, previas in adjuntas.items() if ci else ():
            anotar(destino, previas)
        if ci and basicas:
            anotar("básicas", basicas)
    finally:
        vm.cerrar()
        (LOGS / "perfil_serie.log").write_text(vm.texto(), errors="replace")
        shutil.rmtree(tmp, ignore_errors=True)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write(f"\n## Perfil ({acel})\n\n```\n" + "\n\n".join("\n".join(l) for l in informe) + "\n```\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
