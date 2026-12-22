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

PATTERN_PORT = re.compile(
    r"^(ide_ctrl_write|ide_ioport_read|ide_ioport_write|ide_status_read) "
    r".* @ (0x[0-9a-fA-F]+) .*; val (0x[0-9a-fA-F]+); bus (0x[0-9a-fA-F]+)"
)
PATRON_EJEC = re.compile(
    r"^ide_bus_exec_cmd IDE exec cmd: bus (0x[0-9a-fA-F]+); "
    r"state (0x[0-9a-fA-F]+); cmd (0x[0-9a-fA-F]+)"
)


class Reads:
    """Histograma y transiciones acotadas; no materializa el bucle completo."""
    def __init__(self):
        self.frequencies = Counter()
        self.first = None
        self.last = None
        self.transitions = []
        self.skipped_transitions = 0

    def aggregate(self, value):
        value = f"0x{value:02x}"
        self.frequencies[value] += 1
        if self.first is None:
            self.first = value
        if value != self.last:
            if len(self.transitions) < 32:
                self.transitions.append(value)
            else:
                self.skipped_transitions += 1
        self.last = value

    def result(self):
        return {
            "cantidad": sum(self.frequencies.values()),
            "by_value": dict(sorted(self.frequencies.items())),
            "primera": self.first,
            "ultima": self.last,
            "transiciones": self.transitions,
            "transitions_omitidas": self.skipped_transitions,
        }


def analyze(lines):
    """Devuelve hechos observados, incluso si falta cobertura o IDENTIFY falla."""
    first = {
        "reset_04": False, "release_00": False, "select_master": False,
        "identify_written": False, "identify_executed_qemu": 0,
        "next_reset_04": False,
    }
    second = {
        "reset_06": False, "release_02": False, "select_master": False,
        "identify_written": False, "identify_executed_qemu": 0,
        "select_slave": False,
        # Son punteros de QEMU, comparables sólo dentro de una misma VM.
        "qemu_state_master": None, "qemu_state_after_select_slave": None,
        "qemu_same_state_after_select_slave": None,
    }
    reads = {key: Reads() for key in (
        "first_status_before_identify", "first_status_after_identify",
        "second_alt_during_reset", "second_alt_after_release",
        "second_alt_after_select", "second_alt_after_identify",
        "second_status_after_identify",
    )}
    phase = "antes"
    bus = None
    lines_read = 0
    for line in lines:
        lines_read += 1
        if line.startswith("ide_bus_exec_cmd "):
            m = PATRON_EJEC.match(line)
            if m and bus is not None and int(m[1], 16) == bus and int(m[3], 16) == 0xec:
                if phase == "primero" and first["identify_written"]:
                    first["identify_executed_qemu"] += 1
                elif phase == "segundo" and second["identify_written"]:
                    second["identify_executed_qemu"] += 1
            continue
        if not line.startswith(("ide_ctrl_write ", "ide_ioport_read ",
                                 "ide_ioport_write ", "ide_status_read ")):
            continue
        m = PATTERN_PORT.match(line)
        if not m:
            continue
        event, port, value, bus_event = m[1], int(m[2], 16), int(m[3], 16), int(m[4], 16)
        if event == "ide_ctrl_write" and port == 0x3f6:
            if phase == "antes" and value == 0x04:
                phase, bus = "primero", bus_event
                first["reset_04"] = True
                continue
            if bus != bus_event:
                continue
            if phase == "primero" and value == 0x00:
                first["release_00"] = True
            elif phase == "primero" and value == 0x04:
                first["next_reset_04"] = True
                phase = "between_polls"
            elif phase == "between_polls" and value == 0x06:
                second["reset_06"] = True
                phase = "segundo"
            elif phase == "segundo" and value == 0x02:
                second["release_02"] = True
            continue
        if bus is None or bus_event != bus:
            continue
        if phase == "segundo" and second["select_slave"]:
            # El evento de selección muestra el IDEState anterior; la primera
            # escritura de Features posterior permite observar el seleccionado.
            if event == "ide_ioport_write" and port == 0x1f1:
                state = re.search(r"IDEState (0x[0-9a-fA-F]+)", line)
                if state:
                    second["qemu_state_after_select_slave"] = state[1]
                if second["qemu_state_master"] is not None and state:
                    second["qemu_same_state_after_select_slave"] = (
                        int(second["qemu_state_master"], 16) == int(state[1], 16))
                break
            # No incorporar lecturas del slave a los histogramas del master.
            if event == "ide_ioport_write" and port == 0x1f6:
                break
            continue
        if event == "ide_ioport_write" and port == 0x1f1 and phase == "segundo" and second["select_master"]:
            state = re.search(r"IDEState (0x[0-9a-fA-F]+)", line)
            if state:
                second["qemu_state_master"] = state[1]
        elif event == "ide_ioport_write" and port == 0x1f6:
            if phase == "primero" and first["release_00"] and value == 0xa0:
                first["select_master"] = True
            elif phase == "segundo" and second["release_02"]:
                if value == 0xa0:
                    second["select_master"] = True
                elif value == 0xb0 and second["select_master"]:
                    second["select_slave"] = True
        elif event == "ide_ioport_write" and port == 0x1f7 and value == 0xec:
            if phase == "primero" and first["select_master"]:
                first["identify_written"] = True
            elif phase == "segundo" and second["select_master"]:
                second["identify_written"] = True
        elif event == "ide_ioport_read" and port == 0x1f7:
            if phase == "primero" and first["select_master"]:
                name = "first_status_after_identify" if first["identify_written"] else "first_status_before_identify"
                reads[name].aggregate(value)
            elif phase == "segundo" and second["identify_written"]:
                reads["second_status_after_identify"].aggregate(value)
        elif event == "ide_status_read" and port == 0x3f6 and phase == "segundo":
            if not second["release_02"]:
                name = "second_alt_during_reset"
            elif not second["select_master"]:
                name = "second_alt_after_release"
            elif not second["identify_written"]:
                name = "second_alt_after_select"
            else:
                name = "second_alt_after_identify"
            reads[name].aggregate(value)
    # No se exige IDENTIFY: una ausencia o un timeout legítimos son datos. La
    # cobertura sólo afirma que se observaron los límites y la lectura de reset.
    coverage = all((first["reset_04"], first["release_00"],
                     first["select_master"], first["next_reset_04"],
                     bool(reads["first_status_before_identify"].frequencies),
                     not first["identify_written"] or (
                         first["identify_executed_qemu"] == 1 and
                         bool(reads["first_status_after_identify"].frequencies)),
                     second["reset_06"], second["release_02"],
                     second["select_master"], second["select_slave"],
                     bool(reads["second_alt_during_reset"].frequencies),
                     bool(reads["second_alt_after_select"].frequencies),
                     not second["identify_written"] or (
                         second["identify_executed_qemu"] == 1 and
                         bool(reads["second_alt_after_identify"].frequencies))))
    return {
        "alcance": "patrón de sondeos v52; no clasifica el arranque ni demuestra causalidad",
        "pattern_coverage": coverage,
        "lines_read_until_window_end": lines_read,
        "first_poll": first,
        "second_poll": second,
        "lecturas": {k: v.result() for k, v in reads.items()},
    }


def open_it(path):
    if path.suffix == ".gz":
        return gzip.open(path, "rt", encoding="ascii", errors="replace")
    return path.open("r", encoding="ascii", errors="replace")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("traces", nargs="+", type=Path)
    args = parser.parse_args()
    full = True
    for path in args.traces:
        try:
            with open_it(path) as f:
                result = analyze(f)
                # Leer hasta EOF valida también el CRC/tamaño de gzip; la
                # ventana de análisis puede acabar mucho antes del archivo.
                while f.read(1024 * 1024):
                    pass
            result = {"traza": str(path), "read_full": True, **result}
            full &= result["pattern_coverage"]
        except (OSError, EOFError) as e:
            result = {"traza": str(path), "error": str(e), "pattern_coverage": False}
            full = False
        print(json.dumps(result, ensure_ascii=False, sort_keys=True))
    return 0 if full else 1


if __name__ == "__main__":
    raise SystemExit(main())
