#!/usr/bin/env python3
"""Verificaciones puras para la inspección QMP de tablas y marcos de T-033."""
import re

PHASES = ("antes", "liberada", "remapeada", "segunda-liberada", "segunda-remapeada")
ADDRESSES = ("a", "b", "c")
PHYSICAL_MASK = 0x000F_FFFF_FFFF_F000
PRESENT = 1
USER = 4
LARGE = 0x80
LAZY = 1 << 10


def mark_phase(text, phase):
    """Extrae una marca única y tres direcciones virtuales distintas y alineadas."""
    if phase not in PHASES:
        raise ValueError("fase inválida")
    patron = (rf"(?m)^\[T033-MARCOS\] fase={re.escape(phase)} "
              r"a=0x([0-9a-f]+) b=0x([0-9a-f]+) c=0x([0-9a-f]+)$")
    found = list(re.finditer(patron, text.replace("\r", "")))
    if len(found) != 1:
        return None
    addresses = tuple(int(x, 16) for x in found[0].groups())
    if len(set(addresses)) != 3 or any(x < 0x1000 or x >= 0x0000800000000000 or x & 0xfff for x in addresses):
        return None
    return dict(zip(ADDRESSES, addresses))


def walk_pte(cr3, virtual, read64):
    """Recorre tablas x86-64 reales mediante lector físico; rechaza páginas grandes."""
    if cr3 <= 0 or cr3 & 0xfff or cr3 & ~PHYSICAL_MASK:
        raise ValueError("CR3 inválido")
    if virtual < 0x1000 or virtual >= 0x0000800000000000 or virtual & 0xfff:
        raise ValueError("virtual inválida")
    table = cr3
    for offset in (39, 30, 21):
        entry = read64(table + ((virtual >> offset) & 511) * 8)
        if not isinstance(entry, int) or entry < 0 or entry >= (1 << 64):
            raise ValueError("lectura de entrada inválida")
        if entry & (PRESENT | USER) != (PRESENT | USER):
            raise ValueError("tabla intermedia ausente o no accesible a usuario")
        if offset in (30, 21) and entry & LARGE:
            raise ValueError("tabla intermedia es página grande")
        table = entry & PHYSICAL_MASK
        if not table:
            raise ValueError("tabla intermedia sin dirección física")
    pte = read64(table + ((virtual >> 12) & 511) * 8)
    if not isinstance(pte, int) or pte < 0 or pte >= (1 << 64):
        raise ValueError("PTE inválida")
    if pte & PRESENT:
        if not pte & USER:
            raise ValueError("página presente no accesible a usuario")
        physical = pte & PHYSICAL_MASK
        if not physical:
            raise ValueError("página presente en marco físico cero")
    else:
        physical = None
    return {"pte": pte, "fisica": physical}


def evaluate_captures(captures):
    """Valida estados y bytes; devuelve sólo reutilizaciones físicas observadas.

    Sin igualdad de marco no hay evidencia de reutilización; no se declara que
    el asignador sea incorrecto por elegir otro marco.
    """
    if set(captures) != set(PHASES):
        return False, "faltan o sobran fases", None
    states = {
        "antes": (("P", 49), ("D", None), ("D", None)),
        "liberada": (("Z", None), ("P", 183), ("D", None)),
        "remapeada": (("P", 90), ("P", 183), ("D", None)),
        "segunda-liberada": (("Z", None), ("P", 183), ("P", 195)),
        "segunda-remapeada": (("P", 109), ("P", 183), ("P", 195)),
    }
    for phase in PHASES:
        cap = captures[phase]
        if set(cap) != set(ADDRESSES):
            return False, f"{phase}: faltan direcciones", None
        for name, (klass, byte) in zip(ADDRESSES, states[phase]):
            datum = cap[name]
            if not isinstance(datum, dict) or set(datum) != {"pte", "fisica", "byte"}:
                return False, f"{phase}/{name}: registro inválido", None
            pte, physical, observed = datum["pte"], datum["fisica"], datum["byte"]
            if not isinstance(pte, int) or pte < 0 or pte >= 1 << 64:
                return False, f"{phase}/{name}: PTE inválida", None
            if klass == "P":
                if (pte & 7) != 7 or not isinstance(physical, int) or physical <= 0 or physical & 0xfff or physical != (pte & PHYSICAL_MASK) or observed != byte:
                    return False, f"{phase}/{name}: página presente o byte inesperados", None
            elif klass == "D":
                if pte & PRESENT or not pte & LAZY or physical is not None or observed is not None:
                    return False, f"{phase}/{name}: reserva perezosa inesperada", None
            elif pte != 0 or physical is not None or observed is not None:
                return False, f"{phase}/{name}: PTE no retirada", None
        present_frames = [cap[n]["fisica"] for n in ADDRESSES if cap[n]["fisica"] is not None]
        if len(present_frames) != len(set(present_frames)):
            return False, f"{phase}: alias físico entre páginas presentes", None
    b_frames = {captures[phase]["b"]["fisica"] for phase in PHASES[1:]}
    c_frames = {captures[phase]["c"]["fisica"] for phase in PHASES[3:]}
    if len(b_frames) != 1 or len(c_frames) != 1:
        return False, "cambió inesperadamente un marco testigo vivo", None
    reutilizaciones = {
        "primera": captures["antes"]["a"]["fisica"] == captures["liberada"]["b"]["fisica"],
        "segunda": captures["remapeada"]["a"]["fisica"] == captures["segunda-liberada"]["c"]["fisica"],
    }
    if not all(reutilizaciones.values()):
        return False, "reutilización física no observada en todas las parejas; no es fallo del asignador", reutilizaciones
    return True, "dos reutilizaciones físicas observadas; páginas presentes distintas", reutilizaciones
