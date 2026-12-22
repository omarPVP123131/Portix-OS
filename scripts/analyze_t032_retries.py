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
    from .analyze_t032_trace import PATTERN_PORT, PATRON_EJEC
else:
    from analyze_t032_trace import PATTERN_PORT, PATRON_EJEC

RESET = re.compile(r"^ide_reset IDEstate (0x[0-9a-fA-F]+)")
STATE = re.compile(r"IDEState (0x[0-9a-fA-F]+)")


def analyze(lines):
    phase = "antes"
    bus = None
    released = False
    initial_selection = False
    initial_identify = False
    sample_pending = None
    r = {
        "bus_primary": None, "state_master_initial": None,
        "srst_line": None, "reset_master_lines": [],
        "attempts_before_identify": 0, "attempts_a0": 0, "attempts_b0": 0,
        "attempts_before_reset_master": 0, "sample_attempts": [],
        "identify_write_line": None, "identify_event_line": None,
        "identify_state": None, "lines_read": 0,
    }
    for n, line in enumerate(lines, 1):
        r["lines_read"] = n
        reset = RESET.match(line)
        if reset and phase == "segundo" and r["state_master_initial"]:
            if int(reset[1], 16) == int(r["state_master_initial"], 16):
                r["reset_master_lines"].append(n)
            continue
        if line.startswith("ide_bus_exec_cmd "):
            m = PATRON_EJEC.match(line)
            if not m or bus is None or int(m[1], 16) != bus or int(m[3], 16) != 0xEC:
                continue
            if phase == "primero" and initial_identify and r["state_master_initial"] is None:
                r["state_master_initial"] = m[2]
            elif phase == "segundo" and r["identify_write_line"] is not None and r["identify_event_line"] is None:
                r["identify_event_line"] = n
                r["identify_state"] = m[2]
            continue
        if not line.startswith(("ide_ctrl_write ", "ide_ioport_read ", "ide_ioport_write ", "ide_status_read ")):
            continue
        m = PATTERN_PORT.match(line)
        if not m:
            continue
        event, port, value, bus_event = m[1], int(m[2], 16), int(m[3], 16), int(m[4], 16)
        if event == "ide_ctrl_write" and port == 0x3F6:
            if phase == "antes" and value == 0x04:
                phase, bus = "primero", bus_event
                r["bus_primary"] = f"0x{bus:x}"
            elif phase == "primero" and bus_event == bus and value == 0x00:
                released = True
            elif phase == "primero" and bus_event == bus and value == 0x06:
                phase = "segundo"
                r["srst_line"] = n
            continue
        if bus is None or bus_event != bus:
            continue
        mstate = STATE.search(line)
        state = mstate[1] if mstate else None
        if phase == "primero" and event == "ide_ioport_write":
            if port == 0x1F6 and value == 0xA0 and released:
                initial_selection = True
            elif port == 0x1F7 and value == 0xEC and initial_selection:
                initial_identify = True
        elif phase == "segundo":
            if event == "ide_ioport_write" and port == 0x1F6 and value in (0xA0, 0xB0) and r["identify_write_line"] is None:
                r["attempts_before_identify"] += 1
                r["attempts_a0" if value == 0xA0 else "attempts_b0"] += 1
                if not r["reset_master_lines"]:
                    r["attempts_before_reset_master"] += 1
                sample_pending = None
                if len(r["sample_attempts"]) < 16:
                    sample_pending = {"linea": n, "head": f"0x{value:02x}", "state_before": state,
                                         "state_alt_after": None, "state_after": None}
                    r["sample_attempts"].append(sample_pending)
            elif event == "ide_status_read" and port == 0x3F6 and sample_pending is not None:
                sample_pending["state_alt_after"] = f"0x{value:02x}"
                sample_pending["state_after"] = state
                sample_pending = None
            elif event == "ide_ioport_write" and port == 0x1F7 and value == 0xEC and r["identify_write_line"] is None:
                r["identify_write_line"] = n
    master = r["state_master_initial"]
    destination = r["identify_state"]
    reset = next(iter(r["reset_master_lines"]), None)
    command = r["identify_write_line"]
    r["reset_before_identify"] = reset < command if reset is not None and command is not None else None
    r["identify_points_to_initial_master"] = int(master,16) == int(destination,16) if master and destination else None
    r["cobertura"] = all((r["bus_primary"], master, r["srst_line"], reset, command,
                          r["identify_event_line"], destination))
    return r


def analyze_file(path):
    path = Path(path)
    open_it = gzip.open if path.suffix == ".gz" else open
    with open_it(path, "rt", encoding="ascii", errors="replace") as f:
        r = analyze(f)
    r["traza"] = str(path)
    return r


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("traces", nargs="+", type=Path)
    args = ap.parse_args()
    for path in args.traces:
        print(json.dumps(analyze_file(path), ensure_ascii=False, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
