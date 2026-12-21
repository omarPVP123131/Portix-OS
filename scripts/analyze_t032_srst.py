#!/usr/bin/env python3
"""Compara selección de master y finalización del SRST en una traza QEMU v52.

Los IDEState se comparan sólo dentro de una ejecución. Los eventos de QEMU son
hechos observados: una traza incompleta no identifica causa ni valida arranque.
"""
import argparse
import gzip
import json
import re
from pathlib import Path

if __package__:
    from .analyze_t032_trace import PATTERN_PORT, PATRON_EJEC
else:
    from analyze_t032_trace import PATTERN_PORT, PATRON_EJEC

RESET = re.compile(r"^ide_reset IDEstate (0x[0-9a-fA-F]+)")
STATE = re.compile(r"IDEState (0x[0-9a-fA-F]+)")


def analyze(lines):
    phase = "antes"
    bus = None
    released = False
    first_master = False
    first_identify = False
    second_master = False
    second_slave = False
    data = {
        "bus_primario": None, "primer_master_state": None,
        "srst_primario_linea": None, "reset_master_lineas": [],
        "seleccion_master_linea": None, "state_antes_seleccion_master": None,
        "state_despues_seleccion_master": None, "estado_alternativo_tras_seleccion": None,
        "escritura_identify_master_linea": None, "ejecucion_identify_master_linea": None,
        "state_identify_master": None, "seleccion_slave_linea": None,
        "state_tras_seleccion_slave": None, "lineas_leidas": 0,
    }
    for n, line in enumerate(lines, 1):
        data["lineas_leidas"] = n
        reset = RESET.match(line)
        if reset and phase == "segundo" and data["primer_master_state"] is not None:
            if int(reset[1], 16) == int(data["primer_master_state"], 16):
                data["reset_master_lineas"].append(n)
            continue
        if line.startswith("ide_bus_exec_cmd "):
            m = PATRON_EJEC.match(line)
            if not m or bus is None or int(m[1], 16) != bus or int(m[3], 16) != 0xec:
                continue
            if phase == "primero" and first_identify and data["primer_master_state"] is None:
                data["primer_master_state"] = m[2]
            elif phase == "segundo" and second_master and not second_slave and data["escritura_identify_master_linea"] is not None and data["state_identify_master"] is None:
                data["state_identify_master"] = m[2]
                data["ejecucion_identify_master_linea"] = n
            continue
        if not line.startswith(("ide_ctrl_write ", "ide_ioport_read ", "ide_ioport_write ", "ide_status_read ")):
            continue
        m = PATTERN_PORT.match(line)
        if not m:
            continue
        event, port, value, bus_event = m[1], int(m[2], 16), int(m[3], 16), int(m[4], 16)
        if event == "ide_ctrl_write" and port == 0x3f6:
            if phase == "antes" and value == 0x04:
                phase, bus = "primero", bus_event
                data["bus_primario"] = f"0x{bus:x}"
            elif bus_event == bus and phase == "primero" and value == 0x00:
                released = True
            elif bus_event == bus and phase == "primero" and value == 0x04:
                phase = "entre"
            elif bus_event == bus and phase == "entre" and value == 0x06:
                phase = "segundo"
                data["srst_primario_linea"] = n
            continue
        if bus is None or bus_event != bus:
            continue
        state = STATE.search(line)
        state = state[1] if state else None
        if phase == "primero" and event == "ide_ioport_write":
            if port == 0x1f6 and value == 0xa0 and released:
                first_master = True
            elif port == 0x1f7 and value == 0xec and first_master:
                first_identify = True
        elif phase == "segundo":
            if event == "ide_ioport_write" and port == 0x1f6:
                if value == 0xa0 and not second_master:
                    second_master = True
                    data["seleccion_master_linea"] = n
                    data["state_antes_seleccion_master"] = state
                elif value == 0xb0 and second_master and not second_slave:
                    second_slave = True
                    data["seleccion_slave_linea"] = n
            elif event == "ide_status_read" and port == 0x3f6 and second_master and not second_slave and data["state_despues_seleccion_master"] is None:
                data["state_despues_seleccion_master"] = state
                data["estado_alternativo_tras_seleccion"] = f"0x{value:02x}"
            elif event == "ide_ioport_write" and port == 0x1f7 and value == 0xec and second_master and not second_slave and data["escritura_identify_master_linea"] is None:
                data["escritura_identify_master_linea"] = n
            elif event == "ide_ioport_write" and port == 0x1f1 and second_slave and data["state_tras_seleccion_slave"] is None:
                data["state_tras_seleccion_slave"] = state
    master = data["primer_master_state"]
    after = data["state_despues_seleccion_master"]
    command = data["state_identify_master"]
    reset_first = next(iter(data["reset_master_lineas"]), None)
    sel = data["seleccion_master_linea"]
    ident = data["escritura_identify_master_linea"]
    data["coincide_con_primer_master"] = (int(master, 16) == int(after, 16)) if master and after else None
    data["identify_apunta_al_primer_master"] = (int(master, 16) == int(command, 16)) if master and command else None
    data["reset_master_antes_de_seleccion"] = (reset_first < sel) if reset_first is not None and sel is not None else None
    data["reset_master_antes_de_identify"] = (reset_first < ident) if reset_first is not None and ident is not None else None
    data["cobertura"] = all((master, data["srst_primario_linea"], sel, after, ident,
                              data["ejecucion_identify_master_linea"],
                              data["seleccion_slave_linea"], data["state_tras_seleccion_slave"]))
    return data


def analyze_file(path):
    path = Path(path)
    open_it = gzip.open if path.suffix == ".gz" else open
    # Se consume hasta EOF: gzip valida también el CRC y la longitud.
    with open_it(path, "rt", encoding="ascii", errors="replace") as f:
        result = analyze(f)
    result["traza"] = str(path)
    return result


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("traces", nargs="+", type=Path)
    args = ap.parse_args()
    for path in args.traces:
        print(json.dumps(analyze_file(path), ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
