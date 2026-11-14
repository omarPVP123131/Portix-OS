#!/usr/bin/env python3
"""Ordena SRST, múltiples selecciones e IDENTIFY en trazas T-032.

Los IDEState sólo se comparan dentro de cada proceso QEMU. El evento
ide_bus_exec_cmd ocurre antes de sus guardias y NO prueba que el manejador del
comando haya sido ejecutado. Consume gzip hasta EOF para validar CRC.
"""
import argparse
import gzip
import json
import re
from pathlib import Path

if __package__:
    from .analizar_t032_traza import PATRON_PUERTO, PATRON_EJEC
else:
    from analizar_t032_traza import PATRON_PUERTO, PATRON_EJEC

RESET = re.compile(r"^ide_reset IDEstate (0x[0-9a-fA-F]+)")
STATE = re.compile(r"IDEState (0x[0-9a-fA-F]+)")


def analizar(lineas):
    fase = "antes"
    bus = None
    liberado = False
    seleccion_inicial = False
    identify_inicial = False
    muestra_pendiente = None
    r = {
        "bus_primario": None, "state_master_inicial": None,
        "srst_linea": None, "reset_master_lineas": [],
        "intentos_antes_identify": 0, "intentos_a0": 0, "intentos_b0": 0,
        "intentos_antes_reset_master": 0, "muestra_intentos": [],
        "identify_escritura_linea": None, "identify_evento_linea": None,
        "identify_state": None, "lineas_leidas": 0,
    }
    for n, linea in enumerate(lineas, 1):
        r["lineas_leidas"] = n
        reset = RESET.match(linea)
        if reset and fase == "segundo" and r["state_master_inicial"]:
            if int(reset[1], 16) == int(r["state_master_inicial"], 16):
                r["reset_master_lineas"].append(n)
            continue
        if linea.startswith("ide_bus_exec_cmd "):
            m = PATRON_EJEC.match(linea)
            if not m or bus is None or int(m[1], 16) != bus or int(m[3], 16) != 0xEC:
                continue
            if fase == "primero" and identify_inicial and r["state_master_inicial"] is None:
                r["state_master_inicial"] = m[2]
            elif fase == "segundo" and r["identify_escritura_linea"] is not None and r["identify_evento_linea"] is None:
                r["identify_evento_linea"] = n
                r["identify_state"] = m[2]
            continue
        if not linea.startswith(("ide_ctrl_write ", "ide_ioport_read ", "ide_ioport_write ", "ide_status_read ")):
            continue
        m = PATRON_PUERTO.match(linea)
        if not m:
            continue
        evento, puerto, valor, bus_evento = m[1], int(m[2], 16), int(m[3], 16), int(m[4], 16)
        if evento == "ide_ctrl_write" and puerto == 0x3F6:
            if fase == "antes" and valor == 0x04:
                fase, bus = "primero", bus_evento
                r["bus_primario"] = f"0x{bus:x}"
            elif fase == "primero" and bus_evento == bus and valor == 0x00:
                liberado = True
            elif fase == "primero" and bus_evento == bus and valor == 0x06:
                fase = "segundo"
                r["srst_linea"] = n
            continue
        if bus is None or bus_evento != bus:
            continue
        mstate = STATE.search(linea)
        state = mstate[1] if mstate else None
        if fase == "primero" and evento == "ide_ioport_write":
            if puerto == 0x1F6 and valor == 0xA0 and liberado:
                seleccion_inicial = True
            elif puerto == 0x1F7 and valor == 0xEC and seleccion_inicial:
                identify_inicial = True
        elif fase == "segundo":
            if evento == "ide_ioport_write" and puerto == 0x1F6 and valor in (0xA0, 0xB0) and r["identify_escritura_linea"] is None:
                r["intentos_antes_identify"] += 1
                r["intentos_a0" if valor == 0xA0 else "intentos_b0"] += 1
                if not r["reset_master_lineas"]:
                    r["intentos_antes_reset_master"] += 1
                muestra_pendiente = None
                if len(r["muestra_intentos"]) < 16:
                    muestra_pendiente = {"linea": n, "head": f"0x{valor:02x}", "state_antes": state,
                                         "estado_alt_despues": None, "state_despues": None}
                    r["muestra_intentos"].append(muestra_pendiente)
            elif evento == "ide_status_read" and puerto == 0x3F6 and muestra_pendiente is not None:
                muestra_pendiente["estado_alt_despues"] = f"0x{valor:02x}"
                muestra_pendiente["state_despues"] = state
                muestra_pendiente = None
            elif evento == "ide_ioport_write" and puerto == 0x1F7 and valor == 0xEC and r["identify_escritura_linea"] is None:
                r["identify_escritura_linea"] = n
    master = r["state_master_inicial"]
    destino = r["identify_state"]
    reset = next(iter(r["reset_master_lineas"]), None)
    comando = r["identify_escritura_linea"]
    r["reset_antes_identify"] = reset < comando if reset is not None and comando is not None else None
    r["identify_apunta_a_master_inicial"] = int(master,16) == int(destino,16) if master and destino else None
    r["cobertura"] = all((r["bus_primario"], master, r["srst_linea"], reset, comando,
                          r["identify_evento_linea"], destino))
    return r


def analizar_archivo(path):
    path = Path(path)
    abrir = gzip.open if path.suffix == ".gz" else open
    with abrir(path, "rt", encoding="ascii", errors="replace") as f:
        r = analizar(f)
    r["traza"] = str(path)
    return r


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("trazas", nargs="+", type=Path)
    args = ap.parse_args()
    for path in args.trazas:
        print(json.dumps(analizar_archivo(path), ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
