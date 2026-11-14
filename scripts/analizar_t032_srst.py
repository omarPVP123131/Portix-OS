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
    from .analizar_t032_traza import PATRON_PUERTO, PATRON_EJEC
else:
    from analizar_t032_traza import PATRON_PUERTO, PATRON_EJEC

RESET = re.compile(r"^ide_reset IDEstate (0x[0-9a-fA-F]+)")
STATE = re.compile(r"IDEState (0x[0-9a-fA-F]+)")


def analizar(lineas):
    fase = "antes"
    bus = None
    liberado = False
    primero_master = False
    primero_identify = False
    segundo_master = False
    segundo_slave = False
    datos = {
        "bus_primario": None, "primer_master_state": None,
        "srst_primario_linea": None, "reset_master_lineas": [],
        "seleccion_master_linea": None, "state_antes_seleccion_master": None,
        "state_despues_seleccion_master": None, "estado_alternativo_tras_seleccion": None,
        "escritura_identify_master_linea": None, "ejecucion_identify_master_linea": None,
        "state_identify_master": None, "seleccion_slave_linea": None,
        "state_tras_seleccion_slave": None, "lineas_leidas": 0,
    }
    for n, linea in enumerate(lineas, 1):
        datos["lineas_leidas"] = n
        reset = RESET.match(linea)
        if reset and fase == "segundo" and datos["primer_master_state"] is not None:
            if int(reset[1], 16) == int(datos["primer_master_state"], 16):
                datos["reset_master_lineas"].append(n)
            continue
        if linea.startswith("ide_bus_exec_cmd "):
            m = PATRON_EJEC.match(linea)
            if not m or bus is None or int(m[1], 16) != bus or int(m[3], 16) != 0xec:
                continue
            if fase == "primero" and primero_identify and datos["primer_master_state"] is None:
                datos["primer_master_state"] = m[2]
            elif fase == "segundo" and segundo_master and not segundo_slave and datos["escritura_identify_master_linea"] is not None and datos["state_identify_master"] is None:
                datos["state_identify_master"] = m[2]
                datos["ejecucion_identify_master_linea"] = n
            continue
        if not linea.startswith(("ide_ctrl_write ", "ide_ioport_read ", "ide_ioport_write ", "ide_status_read ")):
            continue
        m = PATRON_PUERTO.match(linea)
        if not m:
            continue
        evento, puerto, valor, bus_evento = m[1], int(m[2], 16), int(m[3], 16), int(m[4], 16)
        if evento == "ide_ctrl_write" and puerto == 0x3f6:
            if fase == "antes" and valor == 0x04:
                fase, bus = "primero", bus_evento
                datos["bus_primario"] = f"0x{bus:x}"
            elif bus_evento == bus and fase == "primero" and valor == 0x00:
                liberado = True
            elif bus_evento == bus and fase == "primero" and valor == 0x04:
                fase = "entre"
            elif bus_evento == bus and fase == "entre" and valor == 0x06:
                fase = "segundo"
                datos["srst_primario_linea"] = n
            continue
        if bus is None or bus_evento != bus:
            continue
        estado = STATE.search(linea)
        estado = estado[1] if estado else None
        if fase == "primero" and evento == "ide_ioport_write":
            if puerto == 0x1f6 and valor == 0xa0 and liberado:
                primero_master = True
            elif puerto == 0x1f7 and valor == 0xec and primero_master:
                primero_identify = True
        elif fase == "segundo":
            if evento == "ide_ioport_write" and puerto == 0x1f6:
                if valor == 0xa0 and not segundo_master:
                    segundo_master = True
                    datos["seleccion_master_linea"] = n
                    datos["state_antes_seleccion_master"] = estado
                elif valor == 0xb0 and segundo_master and not segundo_slave:
                    segundo_slave = True
                    datos["seleccion_slave_linea"] = n
            elif evento == "ide_status_read" and puerto == 0x3f6 and segundo_master and not segundo_slave and datos["state_despues_seleccion_master"] is None:
                datos["state_despues_seleccion_master"] = estado
                datos["estado_alternativo_tras_seleccion"] = f"0x{valor:02x}"
            elif evento == "ide_ioport_write" and puerto == 0x1f7 and valor == 0xec and segundo_master and not segundo_slave and datos["escritura_identify_master_linea"] is None:
                datos["escritura_identify_master_linea"] = n
            elif evento == "ide_ioport_write" and puerto == 0x1f1 and segundo_slave and datos["state_tras_seleccion_slave"] is None:
                datos["state_tras_seleccion_slave"] = estado
    master = datos["primer_master_state"]
    despues = datos["state_despues_seleccion_master"]
    comando = datos["state_identify_master"]
    reset_primero = next(iter(datos["reset_master_lineas"]), None)
    sel = datos["seleccion_master_linea"]
    ident = datos["escritura_identify_master_linea"]
    datos["coincide_con_primer_master"] = (int(master, 16) == int(despues, 16)) if master and despues else None
    datos["identify_apunta_al_primer_master"] = (int(master, 16) == int(comando, 16)) if master and comando else None
    datos["reset_master_antes_de_seleccion"] = (reset_primero < sel) if reset_primero is not None and sel is not None else None
    datos["reset_master_antes_de_identify"] = (reset_primero < ident) if reset_primero is not None and ident is not None else None
    datos["cobertura"] = all((master, datos["srst_primario_linea"], sel, despues, ident,
                              datos["ejecucion_identify_master_linea"],
                              datos["seleccion_slave_linea"], datos["state_tras_seleccion_slave"]))
    return datos


def analizar_archivo(path):
    path = Path(path)
    abrir = gzip.open if path.suffix == ".gz" else open
    # Se consume hasta EOF: gzip valida también el CRC y la longitud.
    with abrir(path, "rt", encoding="ascii", errors="replace") as f:
        resultado = analizar(f)
    resultado["traza"] = str(path)
    return resultado


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("trazas", nargs="+", type=Path)
    args = ap.parse_args()
    for ruta in args.trazas:
        print(json.dumps(analizar_archivo(ruta), ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
