#!/usr/bin/env python3
"""Resume los dos sondeos IDE de T-032 a partir de la traza de QEMU.

Reconoce el patrón de los núcleos v52: reset primario 04/00 por dispositivo
seguido del reset 06/02 de AtaBus::scan. No es una prueba de arranque ni
reemplaza el registro serie. Un patrón distinto o una traza incompleta se
reportan como cobertura insuficiente, no como un disco ausente ni como PASS.
"""
import argparse
from collections import Counter
import gzip
import json
import re
from pathlib import Path

PATRON_PUERTO = re.compile(
    r"^(ide_ctrl_write|ide_ioport_read|ide_ioport_write|ide_status_read) "
    r".* @ (0x[0-9a-fA-F]+) .*; val (0x[0-9a-fA-F]+); bus (0x[0-9a-fA-F]+)"
)
PATRON_EJEC = re.compile(
    r"^ide_bus_exec_cmd IDE exec cmd: bus (0x[0-9a-fA-F]+); "
    r"state (0x[0-9a-fA-F]+); cmd (0x[0-9a-fA-F]+)"
)


class Lecturas:
    """Histograma y transiciones acotadas; no materializa el bucle completo."""
    def __init__(self):
        self.frecuencias = Counter()
        self.primera = None
        self.ultima = None
        self.transiciones = []
        self.transiciones_omitidas = 0

    def agregar(self, valor):
        valor = f"0x{valor:02x}"
        self.frecuencias[valor] += 1
        if self.primera is None:
            self.primera = valor
        if valor != self.ultima:
            if len(self.transiciones) < 32:
                self.transiciones.append(valor)
            else:
                self.transiciones_omitidas += 1
        self.ultima = valor

    def resultado(self):
        return {
            "cantidad": sum(self.frecuencias.values()),
            "por_valor": dict(sorted(self.frecuencias.items())),
            "primera": self.primera,
            "ultima": self.ultima,
            "transiciones": self.transiciones,
            "transiciones_omitidas": self.transiciones_omitidas,
        }


def analizar(lineas):
    """Devuelve hechos observados, incluso si falta cobertura o IDENTIFY falla."""
    primero = {
        "reset_04": False, "liberacion_00": False, "seleccion_master": False,
        "identify_escrito": False, "identify_ejecutado_qemu": 0,
        "siguiente_reset_04": False,
    }
    segundo = {
        "reset_06": False, "liberacion_02": False, "seleccion_master": False,
        "identify_escrito": False, "identify_ejecutado_qemu": 0,
        "seleccion_slave": False,
        # Son punteros de QEMU, comparables sólo dentro de una misma VM.
        "qemu_state_master": None, "qemu_state_tras_seleccionar_slave": None,
        "qemu_mismo_state_tras_seleccionar_slave": None,
    }
    lecturas = {clave: Lecturas() for clave in (
        "primero_status_antes_identify", "primero_status_despues_identify",
        "segundo_alt_durante_reset", "segundo_alt_tras_liberacion",
        "segundo_alt_tras_seleccion", "segundo_alt_tras_identify",
        "segundo_status_tras_identify",
    )}
    fase = "antes"
    bus = None
    lineas_leidas = 0
    for linea in lineas:
        lineas_leidas += 1
        if linea.startswith("ide_bus_exec_cmd "):
            m = PATRON_EJEC.match(linea)
            if m and bus is not None and int(m[1], 16) == bus and int(m[3], 16) == 0xec:
                if fase == "primero" and primero["identify_escrito"]:
                    primero["identify_ejecutado_qemu"] += 1
                elif fase == "segundo" and segundo["identify_escrito"]:
                    segundo["identify_ejecutado_qemu"] += 1
            continue
        if not linea.startswith(("ide_ctrl_write ", "ide_ioport_read ",
                                 "ide_ioport_write ", "ide_status_read ")):
            continue
        m = PATRON_PUERTO.match(linea)
        if not m:
            continue
        evento, puerto, valor, bus_evento = m[1], int(m[2], 16), int(m[3], 16), int(m[4], 16)
        if evento == "ide_ctrl_write" and puerto == 0x3f6:
            if fase == "antes" and valor == 0x04:
                fase, bus = "primero", bus_evento
                primero["reset_04"] = True
                continue
            if bus != bus_evento:
                continue
            if fase == "primero" and valor == 0x00:
                primero["liberacion_00"] = True
            elif fase == "primero" and valor == 0x04:
                primero["siguiente_reset_04"] = True
                fase = "entre_sondeos"
            elif fase == "entre_sondeos" and valor == 0x06:
                segundo["reset_06"] = True
                fase = "segundo"
            elif fase == "segundo" and valor == 0x02:
                segundo["liberacion_02"] = True
            continue
        if bus is None or bus_evento != bus:
            continue
        if fase == "segundo" and segundo["seleccion_slave"]:
            # El evento de selección muestra el IDEState anterior; la primera
            # escritura de Features posterior permite observar el seleccionado.
            if evento == "ide_ioport_write" and puerto == 0x1f1:
                estado = re.search(r"IDEState (0x[0-9a-fA-F]+)", linea)
                if estado:
                    segundo["qemu_state_tras_seleccionar_slave"] = estado[1]
                if segundo["qemu_state_master"] is not None and estado:
                    segundo["qemu_mismo_state_tras_seleccionar_slave"] = (
                        int(segundo["qemu_state_master"], 16) == int(estado[1], 16))
                break
            # No incorporar lecturas del slave a los histogramas del master.
            if evento == "ide_ioport_write" and puerto == 0x1f6:
                break
            continue
        if evento == "ide_ioport_write" and puerto == 0x1f1 and fase == "segundo" and segundo["seleccion_master"]:
            estado = re.search(r"IDEState (0x[0-9a-fA-F]+)", linea)
            if estado:
                segundo["qemu_state_master"] = estado[1]
        elif evento == "ide_ioport_write" and puerto == 0x1f6:
            if fase == "primero" and primero["liberacion_00"] and valor == 0xa0:
                primero["seleccion_master"] = True
            elif fase == "segundo" and segundo["liberacion_02"]:
                if valor == 0xa0:
                    segundo["seleccion_master"] = True
                elif valor == 0xb0 and segundo["seleccion_master"]:
                    segundo["seleccion_slave"] = True
        elif evento == "ide_ioport_write" and puerto == 0x1f7 and valor == 0xec:
            if fase == "primero" and primero["seleccion_master"]:
                primero["identify_escrito"] = True
            elif fase == "segundo" and segundo["seleccion_master"]:
                segundo["identify_escrito"] = True
        elif evento == "ide_ioport_read" and puerto == 0x1f7:
            if fase == "primero" and primero["seleccion_master"]:
                nombre = "primero_status_despues_identify" if primero["identify_escrito"] else "primero_status_antes_identify"
                lecturas[nombre].agregar(valor)
            elif fase == "segundo" and segundo["identify_escrito"]:
                lecturas["segundo_status_tras_identify"].agregar(valor)
        elif evento == "ide_status_read" and puerto == 0x3f6 and fase == "segundo":
            if not segundo["liberacion_02"]:
                nombre = "segundo_alt_durante_reset"
            elif not segundo["seleccion_master"]:
                nombre = "segundo_alt_tras_liberacion"
            elif not segundo["identify_escrito"]:
                nombre = "segundo_alt_tras_seleccion"
            else:
                nombre = "segundo_alt_tras_identify"
            lecturas[nombre].agregar(valor)
    # No se exige IDENTIFY: una ausencia o un timeout legítimos son datos. La
    # cobertura sólo afirma que se observaron los límites y la lectura de reset.
    cobertura = all((primero["reset_04"], primero["liberacion_00"],
                     primero["seleccion_master"], primero["siguiente_reset_04"],
                     bool(lecturas["primero_status_antes_identify"].frecuencias),
                     not primero["identify_escrito"] or (
                         primero["identify_ejecutado_qemu"] == 1 and
                         bool(lecturas["primero_status_despues_identify"].frecuencias)),
                     segundo["reset_06"], segundo["liberacion_02"],
                     segundo["seleccion_master"], segundo["seleccion_slave"],
                     bool(lecturas["segundo_alt_durante_reset"].frecuencias),
                     bool(lecturas["segundo_alt_tras_seleccion"].frecuencias),
                     not segundo["identify_escrito"] or (
                         segundo["identify_ejecutado_qemu"] == 1 and
                         bool(lecturas["segundo_alt_tras_identify"].frecuencias))))
    return {
        "alcance": "patrón de sondeos v52; no clasifica el arranque ni demuestra causalidad",
        "cobertura_del_patron": cobertura,
        "lineas_leidas_hasta_fin_de_ventana": lineas_leidas,
        "primer_sondeo": primero,
        "segundo_sondeo": segundo,
        "lecturas": {k: v.resultado() for k, v in lecturas.items()},
    }


def abrir(ruta):
    if ruta.suffix == ".gz":
        return gzip.open(ruta, "rt", encoding="ascii", errors="replace")
    return ruta.open("r", encoding="ascii", errors="replace")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("trazas", nargs="+", type=Path)
    args = parser.parse_args()
    completo = True
    for ruta in args.trazas:
        try:
            with abrir(ruta) as f:
                resultado = analizar(f)
                # Leer hasta EOF valida también el CRC/tamaño de gzip; la
                # ventana de análisis puede acabar mucho antes del archivo.
                while f.read(1024 * 1024):
                    pass
            resultado = {"traza": str(ruta), "lectura_completa": True, **resultado}
            completo &= resultado["cobertura_del_patron"]
        except (OSError, EOFError) as e:
            resultado = {"traza": str(ruta), "error": str(e), "cobertura_del_patron": False}
            completo = False
        print(json.dumps(resultado, ensure_ascii=False, sort_keys=True))
    return 0 if completo else 1


if __name__ == "__main__":
    raise SystemExit(main())
