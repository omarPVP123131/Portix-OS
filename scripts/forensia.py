#!/usr/bin/env python3
"""Forensia estandar de Portix: volcado de estado del invitado en un comando.

Un solo comando para el diagnostico que antes se repartia en cuadernillos
ad-hoc: estado de QEMU, estado de cada CPU, tabla de procesos, nucleos,
ticks y contadores de shootdown de TLB. Todo sale en un informe con marca de
tiempo que se guarda como artefacto.

Uso tipico:
    python3 scripts/forensia.py                     # auto-detecta el QMP
    python3 scripts/forensia.py --kernel build/hello.elf
    python3 scripts/forensia.py --qmp /tmp/portix-qmp-1234.sock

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
SIMBOLOS_U64 = [
    "NUCLEOS", "TICKS",
    "TLB_AP_PATADAS", "TLB_ACUSES", "TLB_PEOR_US", "TLB_TARDIOS",
    "TLB_ENVIADOS", "TLB_SIN_ACUSE",
]
ESTADOS_PROC = {0: "LIBRE", 1: "LISTO", 2: "EXEC", 3: "BLOQ", 4: "ZOMBIE",
                5: "DETENIDO", 6: "INIT"}


class QMP:
    def __init__(self, ruta):
        self.s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.s.settimeout(5)
        self.s.connect(ruta)
        self._recv()                          # banner
        self.ejecutar("qmp_capabilities")

    def _recv(self):
        datos = b""
        while not datos.endswith(b"\n"):
            trozo = self.s.recv(65536)
            if not trozo:
                break
            datos += trozo
        return datos.decode("utf-8", "replace")

    def ejecutar(self, cmd, args=None):
        msg = {"execute": cmd}
        if args:
            msg["arguments"] = args
        self.s.sendall((json.dumps(msg) + "\n").encode())
        while True:
            r = json.loads(self._recv())
            if "return" in r or "error" in r:
                return r

    def hmp(self, linea):
        r = self.ejecutar("human-monitor-command",
                          {"command-line": linea})
        return r.get("return", "") if "return" in r else str(r.get("error"))

    def pmemsave(self, phys, tam):
        fd, ruta = tempfile.mkstemp(prefix="forensia-")
        os.close(fd)
        self.hmp(f'pmemsave 0x{phys:x} {tam} "{ruta}"')
        try:
            with open(ruta, "rb") as f:
                return f.read()
        finally:
            os.unlink(ruta)


def simbolos(ruta_elf):
    salida = subprocess.run(["nm", ruta_elf], capture_output=True, text=True).stdout
    tabla = {}
    for linea in salida.splitlines():
        partes = linea.split()
        if len(partes) == 3:
            tabla[partes[2]] = int(partes[0], 16)
    return tabla


def buscar_sim(syms, nombre):
    """Los simbolos del nucleo vienen enmanglados (Rust v0): busca el segmento
    con longitud de nombre exacta («10TLB_ACUSES») y sufijo .llvm opcional."""
    if nombre in syms:
        return nombre
    patron = re.compile(r"\d{1,2}" + re.escape(nombre) + r"(\.llvm\.\d+)?$")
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

    ruta_qmp = args.qmp
    if not ruta_qmp:
        candidatos = sorted(glob.glob("/tmp/portix-qmp-*.sock"),
                            key=os.path.getmtime)
        if not candidatos:
            print("sin sockets QMP en /tmp (¿esta QEMU arrancado?)")
            return 1
        ruta_qmp = candidatos[-1]
    q = QMP(ruta_qmp)

    lineas = []
    def log(t=""):
        print(t)
        lineas.append(t)

    log(f"=== FORENSIA Portix {datetime.datetime.now():%Y-%m-%d %H:%M:%S} ===")
    log(f"qmp: {ruta_qmp}")
    log(f"estado: {json.loads(json.dumps(q.ejecutar('query-status'))).get('return')}")
    log()
    log("--- CPUs ---")
    for l in q.hmp("info cpus").splitlines():
        log(l)
    regs = q.hmp("info registers")
    for linea in regs.splitlines():
        if any(k in linea for k in ("RIP=", "RSP=", "RFLAGS=", "CR2=", "CR3=", "CR0=")):
            log(linea.strip())

    syms = {}
    if os.path.isfile(args.kernel):
        syms = simbolos(args.kernel)
        log()
        log(f"--- simbolos ({args.kernel}) ---")
    else:
        log(f"[AVISO] no existe {args.kernel}: solo estado de CPUs")

    def leer_u64(nombre):
        for cand in (nombre, nombre.removeprefix("TLB_")):
            k = buscar_sim(syms, cand)
            if k is not None:
                datos = q.pmemsave(syms[k] - BASE_VIRT, 8)
                return struct.unpack("<Q", datos)[0] if len(datos) == 8 else None
        return None

    if syms:
        log()
        log("--- nucleo ---")
        for n in ("NUCLEOS", "TICKS"):
            v = leer_u64(n)
            log(f"{n} = {v}")
        log()
        log("--- shootdown TLB ---")
        for n in SIMBOLOS_U64[2:]:
            v = leer_u64(n)
            log(f"{n} = {v}")
        clave_cpu = buscar_sim(syms, "TLB_ACUSES_CPU") or buscar_sim(syms, "ACUSES_CPU")
        if clave_cpu:
            datos = q.pmemsave(syms[clave_cpu] - BASE_VIRT, 8 * 16)
            acuses = struct.unpack("<16Q", datos[:8 * 16])
            log("TLB_ACUSES_CPU = " +
                " ".join(f"[{i}]{v}" for i, v in enumerate(acuses) if v))

        base = buscar_sim(syms, "PROCESS_TABLE")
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
                estado = slot[16]
                nombre = slot[17:49].split(b"\0")[0].decode("utf-8", "replace")
                cr3 = struct.unpack("<Q", slot[64:72])[0]
                krsp = struct.unpack("<Q", slot[72:80])[0]
                log(f"pid={pid:<3} ppid={ppid:<3} "
                    f"estado={ESTADOS_PROC.get(estado, estado)!s:<7} "
                    f"cr3=0x{cr3:016x} kstack=0x{krsp:016x} '{nombre}'")

    ruta_out = args.out or f"/home/user/forensia-{datetime.datetime.now():%H%M%S}.txt"
    with open(ruta_out, "w", encoding="utf-8") as f:
        f.write("\n".join(lineas) + "\n")
    print(f"\ninforme: {ruta_out}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
