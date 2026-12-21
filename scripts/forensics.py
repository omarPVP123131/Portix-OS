#!/usr/bin/env python3
"""Forensia estandar de Portix: volcado de estado del invitado en un comando.

Un solo comando para el diagnostico que antes se repartia en cuadernillos
ad-hoc: estado de QEMU, estado de cada CPU, tabla de procesos, nucleos,
ticks y contadores de shootdown de TLB. Todo sale en un informe con marca de
tiempo que se guarda como artefacto.

Uso tipico:
    python3 scripts/forensics.py                     # auto-detecta el QMP
    python3 scripts/forensics.py --kernel build/hello.elf
    python3 scripts/forensics.py --qmp /tmp/portix-qmp-1234.sock

Los offsets de la tabla de procesos y los simbolos corresponden al layout del
nucleo (nm de build/hello.elf). Si el nucleo cambia de layout, actualiza
LAYOUT_PROC.
"""
import argparse
import datetime
import glob
import json
import os
import re
import socket
import struct
import subprocess
import sys
import tempfile

BASE_VIRT = 0xFFFFFFFF80000000          # virt = phys + BASE_VIRT (identidad del kernel)
LAYOUT_PROC = {                          # por slot (stride en nm: PROCESS_TABLE*)
    "stride": 0x3CB0,
    "max": 64,
    "pid": (0, "<Q"),
    "ppid": (8, "<Q"),
    "estado": (16, "<B"),
    "nombre": (17, "32s"),
    "cr3": (64, "<Q"),
    "kernel_rsp": (72, "<Q"),
    "kbase": (96, "<Q"),
}
SYMBOLS_U64 = [
    "CORES", "TICKS",
    "TLB_AP_KICKS", "TLB_ACKS", "TLB_WORST_US", "TLB_LATE",
    "TLB_SENT", "TLB_NO_ACK",
]
STATES_PROC = {0: "LIBRE", 1: "LISTO", 2: "EXEC", 3: "BLOQ", 4: "ZOMBIE",
                5: "DETENIDO", 6: "INIT"}


class QMP:
    def __init__(self, path):
        self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.s.settimeout(5)
        self.s.connect(path)
        self._recv()                          # banner
        self.run("qmp_capabilities")

    def _recv(self):
        data = b""
        while not data.endswith(b"\n"):
            chunk = self.s.recv(65536)
            if not chunk:
                break
            data += chunk
        return data.decode("utf-8", "replace")

    def run(self, cmd, args=None):
        msg = {"execute": cmd}
        if args:
            msg["arguments"] = args
        self.s.sendall((json.dumps(msg) + "\n").encode())
        while True:
            r = json.loads(self._recv())
            if "return" in r or "error" in r:
                return r

    def hmp(self, line):
        r = self.run("human-monitor-command",
                          {"command-line": line})
        return r.get("return", "") if "return" in r else str(r.get("error"))

    def pmemsave(self, phys, tam):
        fd, path = tempfile.mkstemp(prefix="forensia-")
        os.close(fd)
        self.hmp(f'pmemsave 0x{phys:x} {tam} "{path}"')
        try:
            with open(path, "rb") as f:
                return f.read()
        finally:
            os.unlink(path)


def symbols(path_elf):
    output = subprocess.run(["nm", path_elf], capture_output=True, text=True).stdout
    table = {}
    for line in output.splitlines():
        parts = line.split()
        if len(parts) == 3:
            table[parts[2]] = int(parts[0], 16)
    return table


def search_sim(syms, name):
    """Los simbolos del nucleo vienen enmanglados (Rust v0): busca el segmento
    con longitud de nombre exacta («8TLB_ACKS») y sufijo .llvm opcional."""
    if name in syms:
        return name
    patron = re.compile(r"\d{1,2}" + re.escape(name) + r"(\.llvm\.\d+)?$")
    for k in syms:
        if patron.search(k):
            return k
    return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--qmp", help="socket QMP (por defecto, el mas reciente)")
    ap.add_argument("--kernel", default="kernel/target/x86_64-portix/release/kernel",
                    help="ELF del nucleo para nm (por defecto el del target cargo)")
    ap.add_argument("--out", help="fichero del informe (por defecto /home/user/forensia-HHMMSS.txt)")
    args = ap.parse_args()

    path_qmp = args.qmp
    if not path_qmp:
        candidates = sorted(glob.glob("/tmp/portix-qmp-*.sock"),
                            key=os.path.getmtime)
        if not candidates:
            print("sin sockets QMP en /tmp (¿esta QEMU arrancado?)")
            return 1
        path_qmp = candidates[-1]
    q = QMP(path_qmp)

    lines = []
    def log(t=""):
        print(t)
        lines.append(t)

    log(f"=== FORENSIA Portix {datetime.datetime.now():%Y-%m-%d %H:%M:%S} ===")
    log(f"qmp: {path_qmp}")
    log(f"estado: {json.loads(json.dumps(q.run('query-status'))).get('return')}")
    log()
    log("--- CPUs ---")
    for l in q.hmp("info cpus").splitlines():
        log(l)
    regs = q.hmp("info registers")
    for line in regs.splitlines():
        if any(k in line for k in ("RIP=", "RSP=", "RFLAGS=", "CR2=", "CR3=", "CR0=")):
            log(line.strip())

    syms = {}
    if os.path.isfile(args.kernel):
        syms = symbols(args.kernel)
        log()
        log(f"--- simbolos ({args.kernel}) ---")
    else:
        log(f"[AVISO] no existe {args.kernel}: solo estado de CPUs")

    def read_u64(name):
        for cand in (name, name.removeprefix("TLB_")):
            k = search_sim(syms, cand)
            if k is not None:
                data = q.pmemsave(syms[k] - BASE_VIRT, 8)
                return struct.unpack("<Q", data)[0] if len(data) == 8 else None
        return None

    if syms:
        log()
        log("--- nucleo ---")
        for n in ("CORES", "TICKS"):
            v = read_u64(n)
            log(f"{n} = {v}")
        log()
        log("--- shootdown TLB ---")
        for n in SYMBOLS_U64[2:]:
            v = read_u64(n)
            log(f"{n} = {v}")
        key_cpu = search_sim(syms, "TLB_ACKS_CPU") or search_sim(syms, "ACKS_CPU")
        if key_cpu:
            data = q.pmemsave(syms[key_cpu] - BASE_VIRT, 8 * 16)
            acks = struct.unpack("<16Q", data[:8 * 16])
            log("TLB_ACKS_CPU = " +
                " ".join(f"[{i}]{v}" for i, v in enumerate(acks) if v))

        base = search_sim(syms, "PROCESS_TABLE")
        base = syms.get(base) if base else None
        if base:
            log()
            log("--- tabla de procesos ---")
            blob = q.pmemsave(base - BASE_VIRT,
                              LAYOUT_PROC["stride"] * LAYOUT_PROC["max"])
            for i in range(LAYOUT_PROC["max"]):
                off = i * LAYOUT_PROC["stride"]
                slot = blob[off:off + LAYOUT_PROC["stride"]]
                if len(slot) < LAYOUT_PROC["stride"]:
                    break
                pid = struct.unpack("<Q", slot[0:8])[0]
                if pid == 0:
                    continue
                ppid = struct.unpack("<Q", slot[8:16])[0]
                state = slot[16]
                name = slot[17:49].split(b"\0")[0].decode("utf-8", "replace")
                cr3 = struct.unpack("<Q", slot[64:72])[0]
                krsp = struct.unpack("<Q", slot[72:80])[0]
                log(f"pid={pid:<3} ppid={ppid:<3} "
                    f"estado={STATES_PROC.get(state, state)!s:<7} "
                    f"cr3=0x{cr3:016x} kstack=0x{krsp:016x} '{name}'")

    path_out = args.out or f"/home/user/forensia-{datetime.datetime.now():%H%M%S}.txt"
    with open(path_out, "w", encoding="utf-8") as f:
        f.write("\n".join(lines) + "\n")
    print(f"\ninforme: {path_out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
