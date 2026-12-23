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

    python3 scripts/kvm_profile.py                 # todas las cargas
    python3 scripts/kvm_profile.py --load bench   # una sola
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

ROOT = Path(__file__).resolve().parent.parent
IMG = ROOT / "build" / "dist" / "portix.img"
LOGS = ROOT / "build" / "logs"
PROMPT = "root@portix:"
BENCH_GUEST = "/root/px-bench"

# (nombre, orden en la consola, texto que marca el final, plazo en s). Sin texto
# de final se teclea además un Intro vacío: la consola lo atiende (y escribe el
# prompt) sólo cuando la orden ha terminado.
LOADS = [
    ("idle", None, None, 5),
    ("help", "help", None, 60),
    ("ls_bin", "run /usr/bin/ls /usr/bin", None, 120),
    ("elf_echo", "run echo hola-perfil", None, 120),
    ("bench", "bench", None, 300),
    # [2.2.0] 2000 idas y vueltas de 1 byte entre dos procesos: salidas por vuelta.
    ("pipe", f"run portix-bench pipe {2000}", "[PIPE", 300),
    # [2.2.0] La misma con un aviso a virtio-console por línea (como antes de
    # agrupar, /proc/sys/portix/console_batch_us = 0): 2 trazas SCHED por vuelta.
    ("pipe_unbatched",
     "run sh -c 'echo 0 > /proc/sys/portix/console_batch_us && /bin/portix-bench pipe 2000; "
     "echo 1000 > /proc/sys/portix/console_batch_us'", "[PIPE", 300),
    # [2.2.0] La misma, con cada proceso fijado a una CPU: cada espera era un
    # `hlt` despertado por IPI (lo que acababa haciendo px-bench en la línea base).
    # Sin y con el sondeo antes de dormir (/proc/sys/portix/pipe_poll_us), en la
    # misma VM: la CI alterna Intel y AMD y sólo así la comparación es justa.
    ("pipe_cross_no_poll",
     "run sh -c 'echo 0 > /proc/sys/portix/pipe_poll_us && /bin/portix-bench pipe 2000 cross'", "[PIPE", 300),
    ("pipe_cross",
     "run sh -c 'echo 100 > /proc/sys/portix/pipe_poll_us && /bin/portix-bench pipe 2000 cross'", "[PIPE", 300),
    # [2.2.0] fork + execve + waitpid con el reparto de execve por fases
    # (/proc/exec_profile): primero /bin/true (9 KiB) y luego el px-bench de la
    # línea base (estático de glibc, ~900 KiB), que se copia en /root de la
    # copia del disco (T-029: no va en la imagen). Las dos van en un aviso.
    ("forkexec_true", "run portix-bench forkexec 200", "[FORKEXEC-", 300),
    ("forkexec", f"run portix-bench forkexec 200 {BENCH_GUEST} --noop", "[FORKEXEC-", 300),
    # [2.2.0] La misma, larga, con muestras del RIP de las dos CPU por el monitor
    # (`info registers -a` cada ~2 ms): en qué función se va la vida de px-bench
    # (código de usuario sin syscalls ni fallos de página) con KVM.
    ("forkexec_samples", f"run portix-bench forkexec 1500 {BENCH_GUEST} --noop", "[FORKEXEC-", 300),
    # [T-287] Desglose del hilo (pthread_create + pthread_join de px-bench): qué
    # tarda la creación, el primer arranque del hijo (se pone la hora él mismo)
    # y el join; cuántas esperas de cada fase >= 5 ms (= un tick del PIT). Es la
    # sonda de la fila `thread_create_join` de la línea base (que mide el total).
    ("thread", f"run {BENCH_GUEST} /root 300 2 --thread", "[THREAD]", 300),
    # [T-287] Lo mismo con 12 iteraciones y las trazas del ciclo de vida del
    # núcleo encendidas: la secuencia SCHED/[T-005]/[EXIT-TR] entre el exit del
    # hilo y la reanudación del padre. Sólo local (`--load thread_trace`).
    ("thread_trace",
     "run sh -c 'echo 1 > /proc/sys/portix/process_traces && /root/px-bench /root 300 2 --thread 12; echo 0 > /proc/sys/portix/process_traces'",
     "[THREAD]", 300),
    ("test_posix", "run test_posix", "ALL POSIX TESTS COMPLETED", 900),
    # [T-283] `scale`, `syscall` y `meta` miden la ABI de Linux y los hace linux-bench, un
    # proceso de Linux (antes, portix-bench por `syscall` desde un proceso nativo: cruzaba la
    # frontera entre las dos ABI). Las salidas son las mismas.
    # [2.2.0] Escalado con dos CPU (cómputo, getppid, stat y fallos de página):
    # uno solo frente a dos a la vez y esperas del cerrojo grande del núcleo.
    # Va en el aviso de `syscall` (cupo de 10 avisos por paso), justo antes.
    ("scale", "run linux-bench scale 200000", "[SCALE] fin", 300),
    # [2.2.0] munmap y fork+exit del mismo proceso antes y después de 130 000
    # páginas de mmap/munmap de 1 MiB: deben quedarse planos (antes crecían con
    # las tablas vacías que munmap no liberaba). También en el aviso de `syscall`.
    ("munmap", "run linux-bench scale 200000 munmap", "[SCALE] fin", 300),
    # [2.2.0] fork de un proceso con 1, 16 y 64 MiB de memoria anónima tocada:
    # fork + exit, escribir con el hijo vivo y tras salir, y que cada proceso
    # vea sólo lo suyo. También en el aviso de `syscall`.
    ("fork", "run linux-bench scale 200000 fork", "[SCALE] fin", 300),
    # [2.2.0] Desglose de una syscall vacía (hardware, marco, Rust, envoltura,
    # cuerpo): de dónde salen los ~950 ciclos de getppid en Intel. Va la última:
    # en AMD (run 47468269066) no terminó y dejó una CPU con el GS cambiado.
    ("syscall", "run linux-bench syscall 200000", "[SYSCALL] reparto", 120),
    # [2.2.0] stat, open+close y crear+borrar (las filas de metadatos de la
    # línea base, ×2,5–×3,5 en Intel), con muestras del RIP: en qué funciones
    # del núcleo se va el tiempo.
    ("meta_samples", "run linux-bench meta 200000 /root", "[META] ciclos", 300),
    # Lo mismo de una en una (sólo en local: `--load meta_stat_samples` etc.).
    ("meta_stat_samples", "run linux-bench meta 2000000 /root stat", "[META] ciclos", 300),
    ("meta_open_samples", "run linux-bench meta 1000000 /root open", "[META] ciclos", 300),
    ("meta_create_samples", "run linux-bench meta 20000 /root create", "[META] ciclos", 300),
    # [2.2.0] munmap del padre antes y después de unos fork (sólo en local).
    ("munmap_samples", "run linux-bench scale 200000 munmap", "[SCALE] fin", 300),
    # Va en el aviso de `file` (cupo de 10 avisos por paso).
    # [2.2.0] 16 MiB en bloques de 64 KiB + fsync (lo que mide px-bench), con el
    # reparto del tiempo entre el ext2 y el IDE (/proc/disk_profile).
    ("file", "run portix-bench file 16 2", "[FILE] fin", 300),
]
# Cargas cortas que van juntas en un solo aviso de la CI (la última lo emite).
BASIC_LOADS = ("idle", "help", "ls_bin", "elf_echo", "bench")
# Cargas que sólo corren si se piden con --load (la CI no las lanza).
LOCAL_ONLY_LOADS = ("meta_stat_samples", "meta_open_samples", "meta_create_samples", "munmap_samples")
# Cargas cuyo aviso se guarda y sale con el de la carga indicada.
# Cargas adjuntas de las que la anotación sólo lleva las líneas con este prefijo.
COMPACT_LOADS = {"fork": "[SCALE] bifurcar", "scale": "[SCALE]"}
ATTACHED_LOADS = {"forkexec_true": "forkexec", "meta_samples": "file", "scale": "syscall", "munmap": "syscall", "fork": "syscall"}


def partition_root(img: Path) -> int | None:
    """Desplazamiento en bytes de la partición ext2 raíz (la 0x83 mayor del MBR)."""
    with open(img, "rb") as f:
        mbr = f.read(512)
    best = None
    for i in range(4):
        e = mbr[446 + 16 * i: 446 + 16 * (i + 1)]
        lba, n = int.from_bytes(e[8:12], "little"), int.from_bytes(e[12:16], "little")
        if e[4] == 0x83 and n and (best is None or n > best[1]):
            best = (lba, n)
    return best[0] * 512 if best else None


def inject_bench(disk: Path, tmp: Path) -> str:
    """Compila px-bench como la línea base y lo deja en BENCH_GUEST del disco."""
    import baseline
    binary = tmp / "px-bench"
    try:
        baseline.compile_bench(binary)
    except (SystemExit, subprocess.CalledProcessError, OSError) as e:
        return f"no se pudo compilar px-bench: {e}"
    debugfs = shutil.which("debugfs") or next((x for x in ("/sbin/debugfs", "/usr/sbin/debugfs") if os.path.exists(x)), None)
    off = partition_root(disk)
    if not debugfs or off is None:
        return "sin debugfs o sin partición ext2"
    folder, name = BENCH_GUEST.rsplit("/", 1)
    script = tmp / "banco.debugfs"
    script.write_text(f"cd {folder}\nwrite {binary} {name}\nsif {BENCH_GUEST} mode 0100755\n")
    r = subprocess.run([debugfs, "-w", "-f", str(script), f"{disk}?offset={off}"], capture_output=True, text=True)
    errors = [x for x in r.stderr.splitlines() if x.strip() and not x.startswith("debugfs ")]
    if r.returncode or errors:
        return f"debugfs: {errors[:2]}"
    return f"px-bench ({binary.stat().st_size} bytes) en {BENCH_GUEST}"
KVM_STATS = ["exits", "io_exits", "mmio_exits", "halt_exits", "halt_wakeup",
             "irq_exits", "irq_window_exits", "insn_emulation", "signal_exits",
             "request_irq_exits", "hypercalls", "pf_taken", "tlb_flush"]
REASONS_KVM = {2: "IO", 6: "MMIO", 7: "IRQ_WINDOW", 8: "SHUTDOWN", 9: "FAIL_ENTRY",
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


def kvm_histograms(start: bool) -> dict[str, collections.Counter] | None:
    """Disparadores `hist` de tracefs sobre kvm_exit (por motivo) y kvm_msr
    (por MSR y sentido). `iniciar=True` los pone a cero; `False` los lee y
    los quita. Requieren root; None si no se puede."""
    commands = []
    for ev, keys in HISTOGRAMS.items():
        trig = f"$T/events/kvm/{ev}/trigger"
        commands.append(f"echo '!hist:keys={keys}' > {trig} 2>/dev/null; ")
        if start:
            commands.append(f"echo 'hist:keys={keys}:size=4096' > {trig}; ")
        else:
            commands.insert(len(commands) - 1, f"echo '=== {ev}'; cat $T/events/kvm/{ev}/hist; ")
    try:
        r = subprocess.run(["sudo", "-n", "sh", "-c", _TRACEFS + "".join(commands)],
                           capture_output=True, text=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired):
        return None
    if start:
        return {} if r.returncode == 0 else None
    return parse_histograms(r.stdout) or None


def parse_histograms(text: str, amd: bool | None = None) -> dict[str, collections.Counter]:
    """`{ exit_reason: 30 } hitcount: 12` → {"kvm_exit": Counter({"IO": 12})};
    `{ ecx: 1760, write: 1 } hitcount: 3` → {"kvm_msr": Counter({"TSC_DEADLINE w": 3})}."""
    if amd is None:
        amd = host_is_amd()
    exit_names = SVM_EXIT_REASONS if amd else VMX_EXIT_REASONS
    res: dict[str, collections.Counter] = {}
    actual = None
    for l in text.splitlines():
        if l.startswith("=== "):
            actual = res.setdefault(l[4:].strip(), collections.Counter())
            continue
        m = re.match(r"\{\s*(.*?)\s*\}\s*hitcount:\s*(\d+)", l.strip())
        if actual is None or not m:
            continue
        fields = dict(re.findall(r"(\w+):\s*(\S+?),?(?=\s|$)", m.group(1)))
        n = int(m.group(2))
        try:
            if "exit_reason" in fields:
                v = int(fields["exit_reason"], 0)
                actual[exit_names.get(v if amd else v & 0xFFFF, f"reason_{v}")] += n
            elif "port" in fields:
                port = int(fields["port"], 0)
                meaning = "w" if int(fields.get("rw", "0"), 0) else "r"
                actual[f"{PIO_NAMES.get(port, hex(port))} {meaning}"] += n
            elif "ecx" in fields:
                ecx = int(fields["ecx"], 0)
                meaning = "w" if int(fields.get("write", "0"), 0) else "r"
                actual[f"{MSR_NAMES.get(ecx, hex(ecx))} {meaning}"] += n
        except ValueError:
            continue
    return res


def with_kvm() -> bool:
    return os.environ.get("PORTIX_ACCEL", "auto") != "tcg" and os.access("/dev/kvm", os.R_OK | os.W_OK)


def read_kvm_stats() -> dict[str, int] | None:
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
    def __init__(self, trace: Path, hmp: Path, disk: Path):
        ntp_suite.start()
        dns_suite.start()
        acel = ["-accel", "kvm", "-cpu", "host"] if with_kvm() else ["-accel", "tcg", "-cpu", "max"]
        self.cmd = ["qemu-system-x86_64", *acel, "-m", "512M", "-smp", "2",
                    "-drive", f"format=raw,file={disk},if=ide,index=0,media=disk",
                    "-netdev", "user,id=u1", "-device", "e1000,netdev=u1",
                    # [2.2.0] La misma consola que la suite (virtio-console; PORTIX_CONSOLE=uart, la de antes).
                    "-display", "none", "-vga", "std", *qemu_console.console_args(),
                    "-monitor", f"unix:{hmp},server,nowait", "-D", str(trace)]
        self.log = bytearray()
        self.lock = threading.Lock()
        self.hmp_path = hmp
        self.proc = subprocess.Popen(self.cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                     stderr=subprocess.STDOUT, bufsize=0)
        threading.Thread(target=self._read, daemon=True).start()

    def _read(self):
        while True:
            b = self.proc.stdout.read(4096)
            if not b:
                return
            with self.lock:
                self.log += b

    def text(self, since=0) -> str:
        with self.lock:
            return self.log[since:].decode(errors="replace")

    def long(self) -> int:
        with self.lock:
            return len(self.log)

    def wait(self, patron: str, since: int, deadline: float) -> bool:
        t0 = time.monotonic()
        while time.monotonic() - t0 < deadline:
            if patron in self.text(since):
                return True
            if self.proc.poll() is not None:
                return False
            time.sleep(0.05)
        return False

    def wait_n(self, patron: str, n: int, since: int, deadline: float) -> bool:
        t0 = time.monotonic()
        while time.monotonic() - t0 < deadline:
            if self.text(since).count(patron) >= n:
                return True
            if self.proc.poll() is not None:
                return False
            time.sleep(0.02)
        return False

    def type_keys(self, command: str):
        for c in command + "\r":
            self.proc.stdin.write(c.encode())
            self.proc.stdin.flush()
            time.sleep(0.003)

    def hmp(self, command: str):
        s = socket.socket(socket.AF_UNIX)
        s.settimeout(5)
        s.connect(str(self.hmp_path))
        time.sleep(0.1)
        s.sendall(command.encode() + b"\n")
        time.sleep(0.2)
        s.close()

    def trace(self, active: bool):
        state = "on" if active else "off"
        events = ["memory_region_ops_read", "memory_region_ops_write"]
        if with_kvm():
            events.append("kvm_run_exit")
        for ev in events:
            self.hmp(f"trace-event {ev} {state}")

    def close(self):
        if self.proc.poll() is None:
            self.proc.terminate()
            try:
                self.proc.wait(10)
            except subprocess.TimeoutExpired:
                self.proc.kill()


RE_MR = re.compile(r"memory_region_ops_(read|write) .*?addr (0x[0-9a-f]+) .*?size (\d+) name '([^']*)'")
RE_EXIT = re.compile(r"kvm_run_exit cpu_index (\d+), reason (\d+)")


RE_RIP = re.compile(r"RIP=([0-9a-f]{16}) .*?\nCS =([0-9a-f]{4})", re.S)


class Sampling:
    """[2.2.0] RIP y anillo de cada CPU, pedidos por el monitor mientras corre una carga."""

    def __init__(self, hmp: Path):
        self.hmp, self.samples, self.end = hmp, [], threading.Event()
        self.thread = threading.Thread(target=self._loop, daemon=True)

    def _loop(self):
        try:
            s = socket.socket(socket.AF_UNIX)
            s.settimeout(5)
            s.connect(str(self.hmp))
            buf = b""
            while self.end.is_set() is False:
                s.sendall(b"info registers -a\n")
                buf = b""
                while b"(qemu) " not in buf[-200:] or b"RIP=" not in buf:
                    chunk = s.recv(65536)
                    if not chunk:
                        return
                    buf += chunk
                for rip, cs in RE_RIP.findall(buf.decode(errors="replace")):
                    self.samples.append((int(rip, 16), int(cs, 16) & 3))
                time.sleep(0.002)
            s.close()
        except OSError:
            return

    def start(self):
        self.thread.start()

    def stop(self):
        self.end.set()
        self.thread.join(10)


def symbols(elf: Path) -> tuple[list[int], list[str]]:
    """Funciones de `elf` ordenadas por dirección (vacío si no hay nm o el fichero)."""
    try:
        sal = subprocess.run(["nm", "-n", "-C", str(elf)], capture_output=True, text=True, timeout=60).stdout
    except (OSError, subprocess.SubprocessError):
        return [], []
    dirs, names = [], []
    for l in sal.splitlines():
        p = l.split(None, 2)
        if len(p) == 3 and p[1] in "tTwW":
            dirs.append(int(p[0], 16))
            names.append(p[2][:60])
    return dirs, names


def group(rips, table) -> collections.Counter:
    import bisect
    dirs, names = table
    c = collections.Counter()
    for r in rips:
        i = bisect.bisect_right(dirs, r) - 1
        c[names[i] if i >= 0 else f"{r:#x}"] += 1
    return c


def report_samples(samples, bench: Path, kernel: Path) -> list[str]:
    user = [r for r, cpl in samples if cpl == 3]
    kernel_r = [r for r, cpl in samples if cpl == 0]
    lines = [f"muestras de RIP: {len(samples)} (usuario {len(user)}, núcleo {len(kernel_r)})"]
    for title, rips, elf in (("usuario", user, bench), ("núcleo", kernel_r, kernel)):
        c = group(rips, symbols(elf))
        n = max(1, len(rips))  # porcentajes dentro de cada anillo
        lines.append(f"{title} ({len(c)} funciones): " + ", ".join(f"{k} {100 * v / n:.1f}%" for k, v in c.most_common(14)))
    return lines


def analyze(trace: Path, since: int) -> tuple[collections.Counter, collections.Counter, collections.Counter, int]:
    by_disp = collections.Counter()
    by_reg = collections.Counter()
    outputs = collections.Counter()
    n = 0
    with open(trace, "rb") as f:
        f.seek(since)
        for line in f:
            l = line.decode(errors="replace")
            m = RE_MR.search(l)
            if m:
                n += 1
                op, addr, _size, name = m.groups()
                by_disp[name] += 1
                by_reg[f"{name}+{addr} {op[0]}"] += 1
                continue
            m = RE_EXIT.search(l)
            if m:
                outputs[REASONS_KVM.get(int(m.group(2)), m.group(2))] += 1
    return by_disp, by_reg, outputs, n


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--load", action="append", choices=[c[0] for c in LOADS])
    a = ap.parse_args()
    if not IMG.exists() or not shutil.which("qemu-system-x86_64"):
        print(f"[PROFILE] falta {IMG} o qemu-system-x86_64", file=sys.stderr)
        return 2
    LOGS.mkdir(parents=True, exist_ok=True)
    tmp = Path(tempfile.mkdtemp(prefix="perfil-"))
    trace, hmp = tmp / "traza.log", tmp / "hmp.sock"
    acel = "kvm" if with_kvm() else "tcg"
    print(f"[PROFILE] acelerador {acel}", flush=True)
    # [2.2.0] Como baseline.py: copia dispersa, caché writeback, flush real.
    disk = tmp / "portix.img"
    subprocess.run(["cp", "--sparse=always", str(IMG), str(disk)], check=True)
    if not a.load or any(c.startswith("forkexec") or c.startswith("thread") for c in a.load):
        print(f"[PROFILE] {inject_bench(disk, tmp)}", flush=True)
    vm = Vm(trace, hmp, disk)
    report = []
    ci = bool(os.environ.get("GITHUB_ACTIONS"))
    # [2.2.0] GitHub guarda como mucho 10 avisos (`notice`) por paso: con once
    # cargas se perdía la última (test_posix, luego syscall). Las básicas van
    # juntas en uno; una carga sin terminar va como `warning` (cupo propio).
    basic = []
    attached: dict[str, list[str]] = {}

    def record(title, lines_, level="notice"):
        msg = "%0A".join(x.replace("%", "%25") for x in lines_)
        print(f"::{level} title=perfil {acel} {title}::{msg[:3500]}", flush=True)
    try:
        t0 = time.monotonic()
        if not vm.wait("init process PID=1 registered", 0, 120 if acel == "kvm" else 400):
            print("[PROFILE] no llegó a PID 1", flush=True)
            print(vm.text()[-2000:])
            return 1
        time.sleep(2)
        for _ in range(5):  # el prompt sólo sale por el serie tras una orden
            ini = vm.long()
            vm.type_keys("")
            if vm.wait(PROMPT, ini, 10):
                break
        else:
            print("[PROFILE] la consola no contesta", flush=True)
            print(vm.text()[-2000:])
            return 1
        print(f"[PROFILE] prompt en {time.monotonic() - t0:.1f} s", flush=True)
        time.sleep(3)
        for name, command, end, deadline in LOADS:
            if a.load and name not in a.load:
                continue
            if not a.load and name in LOCAL_ONLY_LOADS:
                continue
            tam = trace.stat().st_size if trace.exists() else 0
            k0 = read_kvm_stats() if acel == "kvm" else None
            hist_ok = acel == "kvm" and kvm_histograms(True) is not None
            vm.trace(not name.endswith("_samples"))
            sampling = Sampling(hmp) if name.endswith("_samples") else None
            if sampling:
                sampling.start()
            ini = vm.long()
            t = time.monotonic()
            if command is None:
                time.sleep(deadline)
                ok = True
            else:
                vm.type_keys(command)
                if end is None:
                    vm.type_keys("")
                    ok = vm.wait_n(PROMPT, 2, ini, deadline)
                else:
                    ok = vm.wait(command, ini, 10) and vm.wait(end, ini + len(command) + 2, deadline)
            dur = time.monotonic() - t
            if sampling:
                sampling.stop()
            vm.trace(False)
            k1 = read_kvm_stats() if acel == "kvm" else None
            hist = kvm_histograms(False) if hist_ok else None
            time.sleep(0.5)
            by_disp, by_reg, outputs, n = analyze(trace, tam)
            lines = [f"{name}: {dur:.1f} s ({'ok' if ok else 'SIN TERMINAR'}), {n} accesos a dispositivos "
                      f"({n / dur if dur else 0:.0f}/s), acelerador {acel}"]
            if outputs:
                lines.append("salidas a QEMU: " + ", ".join(f"{k}={v}" for k, v in outputs.most_common()))
            if k0 and k1:
                dif = {s: k1.get(s, 0) - k0.get(s, 0) for s in KVM_STATS if s in k1}
                lines.append("KVM: " + ", ".join(f"{s}={v}" for s, v in dif.items() if v))
            # [2.2.0] Por motivo y por MSR; en la tubería, también por ida y vuelta.
            laps = 2000 if name.startswith("pipe") else 0
            for ev, title in (("kvm_exit", "motivos"), ("kvm_msr", "MSR"), ("kvm_pio", "puertos (KVM)")):
                c = (hist or {}).get(ev)
                if c:
                    lines.append(f"{title}: " + ", ".join(
                        f"{k}={v}" + (f" ({v / laps:.2f}/vuelta)" if laps else "") for k, v in c.most_common(10)))
            if sampling:
                user_elf = tmp / "px-bench" if name.startswith("forkexec") else ROOT / "build" / "rootfs-ext2" / "bin" / "portix-bench"
                lines += report_samples(sampling.samples, user_elf, ROOT / "build" / "dist" / "kernel.elf")
            if name.startswith(("pipe", "forkexec", "meta", "thread")) or name in ("syscall", "file", "scale", "munmap", "munmap_samples", "fork"):
                for m in re.finditer(r"\[(?:TUBERIA|SYSCALL|FICHERO|FORKEXEC|META|ESCALA|THREAD)[^\n]*", vm.text(ini)):
                    lines.append(m.group(0).strip()[:500 if name in ("file", "forkexec", "forkexec_true", "thread") else 300])
            if name == "thread_trace":
                # [T-287] La secuencia del planificador entre el exit del hilo y
                # la reanudación del padre: qué línea falta bajo KVM.
                pat = (r"SCHED\[[^\n]*|exit switch to PID[^\n]*|ocioso -> PID[^\n]*"
                       r"|\[T-005\][^\n]*|\[EXIT-TR\][^\n]*|sin procesos listos[^\n]*")
                for m in list(re.finditer(pat, vm.text(ini)))[:80]:
                    lines.append(m.group(0).strip()[:220])
            # [2.2.0] Lo que diga el núcleo de un GS cambiado, y el final de la
            # consola si la carga no terminó: sin eso no se sabe dónde se quedó.
            lines += ["gs: " + m.group(0).strip()[:300]
                       for m in list(re.finditer(r"\[GS![^\n]*", vm.text(ini)))[:4]]
            if not ok:
                queue = [x.strip() for x in vm.text(ini).splitlines() if x.strip()][-12:]
                lines += ["consola: " + x[:200] for x in queue]
            lines.append("dispositivos: " + ", ".join(f"{k}={v}" for k, v in by_disp.most_common(8)))
            lines.append("registros: " + ", ".join(f"{k}={v}" for k, v in by_reg.most_common(10)))
            if name == "bench":
                m = re.findall(r"[^\n]*(?:KiB/s|MiB/s)[^\n]*", vm.text(ini))
                if m:
                    lines += ["bench: " + x.strip()[max(0, x.strip().find("[BENCH-REAL]")):][:400] for x in m[:4]]
            report.append(lines)
            print("\n  ".join(lines), flush=True)
            if ci:
                if not ok:
                    record(name, lines, "warning")
                elif name in ATTACHED_LOADS and name in COMPACT_LOADS:
                    # Sólo sus líneas de resultado y al principio de la anotación
                    # (que se corta a 3500 caracteres): detrás de `scale` y
                    # `munmap` no llegaba a verse.
                    # (`scale` sin las líneas de diagnóstico de tablas ni las de
                    # «uno tras los fork»: no caben).
                    compact = lines[:1] + [x for x in lines if x.lstrip().startswith(COMPACT_LOADS[name])
                                              and " tables: " not in x and " uno tras los fork: " not in x]
                    attached.setdefault(ATTACHED_LOADS[name], [])[:0] = compact + [""]
                elif name in ATTACHED_LOADS:
                    attached.setdefault(ATTACHED_LOADS[name], []).extend(lines + [""])
                elif name in BASIC_LOADS:
                    basic += lines[:4] + [""]
                    if name == BASIC_LOADS[-1]:
                        record("básicas", basic)
                        basic = []
                else:
                    record(name, attached.pop(name, []) + lines)
        for destination, previous in attached.items() if ci else ():
            record(destination, previous)
        if ci and basic:
            record("básicas", basic)
    finally:
        vm.close()
        (LOGS / "profile_serial.log").write_text(vm.text(), errors="replace")
        shutil.rmtree(tmp, ignore_errors=True)
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write(f"\n## Perfil ({acel})\n\n```\n" + "\n\n".join("\n".join(l) for l in report) + "\n```\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
