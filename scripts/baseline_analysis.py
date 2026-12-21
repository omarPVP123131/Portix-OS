"""Análisis de la salida de px-bench y tabla de la línea base (sin QEMU).

Parte de scripts/baseline.py (T-271): lee los resultados de cada sistema y escribe la
tabla Markdown. El código es el de antes.
"""
import re


# Medidas de px-bench: (nombre, descripción, ¿más es mejor?)
MEASUREMENTS = [
    ("syscall_getppid", "syscall vacía (`getppid`)", False),
    ("cpuid", "instrucción `cpuid` desde Ring 3 (salida a la VM con KVM)", False),
    ("abrir_cerrar", "`open` + `close` de un fichero", False),
    ("stat", "`stat` de un fichero", False),
    ("leer_dev_zero_4k", "`read` de 4 KiB de /dev/zero", False),
    ("crear_borrar", "crear y borrar un fichero vacío", False),
    ("tuberia_ida_vuelta", "tubería: 1 byte de ida y vuelta entre dos procesos", False),
    ("fork_wait", "`fork` + `_exit` + `waitpid`", False),
    ("fork_exec_wait", "`fork` + `execve` (estático) + `waitpid`", False),
    ("hilo_crear_unir", "`pthread_create` + `pthread_join`", False),
    ("fallo_de_pagina", "fallo de página anónima (16 MiB, por página)", False),
    ("escribir_fichero_fsync", "escribir 16 MiB en bloques de 64 KiB + `fsync`", True),
    ("releer_fichero", "releer esos 16 MiB (en caché)", True),
]
_RE_BENCH = re.compile(r"BANCO (\w+) mediana=([\d.]+) min=([\d.]+) max=([\d.]+) unidad=(\S+) ops=(\d+)")
_RE_INFO = re.compile(r"BANCO-INFO reloj_res_ns=(\d+) reloj_paso_ns=(-?\d+) cpus=(-?\d+)")
_RE_MEMINFO = re.compile(r"^(MemTotal|MemFree|MemAvailable):\s+(\d+) kB", re.M)


# ── análisis (probado en scripts/test_baseline.py) ──────────────────────────

def analyze_bench(text):
    """Medidas `BANCO …` de una salida de px-bench (la última de cada nombre)."""
    res = {}
    for m in _RE_BENCH.finditer(text):
        res[m.group(1)] = {"mediana": float(m.group(2)), "min": float(m.group(3)),
                           "max": float(m.group(4)), "unidad": m.group(5), "ops": int(m.group(6))}
    return res


def analyze_info(text):
    """Resolución declarada y paso real de CLOCK_MONOTONIC (ns), y CPUs en línea."""
    m = _RE_INFO.search(text)
    if not m:
        return {}
    return {"reloj_res_ns": int(m.group(1)), "reloj_paso_ns": int(m.group(2)), "cpus": int(m.group(3))}


_RE_KEY_VALUE = re.compile(r"^([a-z][a-z0-9_]*) (\d+)\r*$", re.M)
# Campos de /sys/block/<dev>/stat (Documentation/block/stat.rst; 17 desde Linux 5.5).
FIELDS_STAT_BLOCK = ("lect_ios", "lect_fusiones", "lect_sectores", "lect_ms", "escr_ios", "escr_fusiones",
                      "escr_sectores", "escr_ms", "en_vuelo", "io_ms", "cola_ms", "desc_ios", "desc_fusiones",
                      "desc_sectores", "desc_ms", "vaciados", "vaciados_ms")


def analyze_profile_disk(text):
    """Contadores `clave valor` de /proc/disk_profile de Portix."""
    return {k: int(v) for k, v in _RE_KEY_VALUE.findall(text)}


_RE_FSYNC = re.compile(r"^fsync (\d+) (\d+) (\d+)\r*$", re.M)


def analyze_fsyncs(text):
    """Líneas `fsync <tsc al entrar> <ciclos> <ciclos del vaciado>` de /proc/disk_profile."""
    return [tuple(int(x) for x in m) for m in _RE_FSYNC.findall(text)]


def pace_fsync(before, after, hz):
    """Ritmo del bucle de escribir + `fsync` con los `fsync` que hizo px-bench
    (los de `despues` que no estaban en `antes`): mediana y máximo, en ms, de
    lo que va de un `fsync` al siguiente (un ciclo), de lo que dura el `fsync`,
    de su vaciado y del hueco entre ellos (escribir, abrir, cerrar y usuario).
    Los intervalos de más de 4 veces la mediana (cambio de repetición o de
    fase) no cuentan. `None` sin datos."""
    if not hz:
        return None
    seen = max((t for t, _, _ in before), default=0)
    f = [x for x in after if x[0] > seen]
    if len(f) < 3:
        return None
    ms = lambda c: c / hz * 1000  # noqa: E731
    med = lambda v: sorted(v)[len(v) // 2]  # noqa: E731
    inter = [ms(b[0] - a[0]) for a, b in zip(f, f[1:])]
    m = med(inter)
    pairs = [(i, ms(a[1])) for i, a in zip(inter, f) if i <= 4 * m]
    gaps = [i - d for i, d in pairs]
    dur = [ms(x[1]) for x in f]
    vac = [ms(x[2]) for x in f]
    return {"n": len(f), "ciclo_med": med([i for i, _ in pairs]), "ciclo_max": max(i for i, _ in pairs),
            "fsync_med": med(dur), "fsync_max": max(dur), "vaciado_med": med(vac), "vaciado_max": max(vac),
            "hueco_med": med(gaps), "hueco_max": max(gaps),
            "primeros": [round(i) for i in inter[:12]]}


def analyze_stat_block(text):
    """/sys/block/<dev>/stat de Linux: la última línea sólo de números (11 a 17).
    Sin secuencias de escape ni retornos de carro: el bash de Debian escribe
    `ESC[?2004l` y un `\r` (fin del pegado entre corchetes) delante de la salida."""
    text = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", text).replace("\r", "\n")
    lines = re.findall(r"^[ \t]*((?:\d+[ \t]+){10,16}\d+)[ \t]*$", text, re.M)
    if not lines:
        return {}
    return dict(zip(FIELDS_STAT_BLOCK, (int(x) for x in lines[-1].split())))


def difference(before, after):
    """Lo que subió cada contador entre dos lecturas (sólo los que están en ambas)."""
    return {k: after[k] - before[k] for k in after if k in before}


def disk_by_cycle(r):
    """Lo que hizo el disco durante px-bench, por cada ciclo de «escribir 16 MiB
    + fsync» (casi toda la E/S de px-bench es ésa): vaciados de la caché del
    disco y lo que tardaron, y lo escrito y lo que tardó. Portix lo cuenta en
    /proc/disk_profile; Linux, en /sys/block/<dev>/stat. `None` si no hay datos."""
    measured = r.get("banco", {}).get("escribir_fichero_fsync", {})
    ops = measured.get("ops", 0)
    cycles = ops / 256 if ops else 0
    if not cycles:
        return None
    # Lo que dura un ciclo según la mediana de px-bench (16 MiB a tantos MB/s).
    cycle_ms = 16 / measured["mediana"] * 1000 if measured.get("mediana") else 0
    if r.get("perfil_disco"):
        d = r["perfil_disco"]
        hz = r.get("tsc_hz") or 0
        if not hz:
            return None
        ms = lambda c: c / hz * 1000 / cycles  # noqa: E731
        return {"ciclos": cycles, "ciclo_ms": cycle_ms, "vaciados": d.get("ata_vaciados_cache", 0) / cycles,
                "vaciado_ms": ms(d.get("ata_ciclos_vaciado_cache", 0)),
                "escrito_mib": d.get("ata_sectores_escritos", 0) * 512 / 2**20 / cycles,
                "ordenes": d.get("ata_ordenes_escritura", 0) / cycles,
                "escritura_ms": ms(d.get("ata_ciclos_orden", 0)),
                # Lado del ext2: `write`, truncados y volcados (fsync, sync, plazo).
                "ext2_escribir_ms": ms(d.get("ext2_ciclos_escritura", 0)),
                "ext2_truncar_ms": ms(d.get("ext2_ciclos_truncar", 0)),
                "ext2_volcados": d.get("ext2_volcados", 0) / cycles,
                "ext2_volcado_ms": ms(d.get("ext2_ciclos_volcado", 0)),
                # El reloj frente al TSC durante px-bench (sin `tsc_ahora`, núcleo antiguo).
                "reloj_s": d.get("reloj_ns", 0) / 1e9, "tsc_s": d.get("tsc_ahora", 0) / hz,
                "ticks_perdidos": d.get("irq0_perdidos", 0), "ticks_reinyectados": d.get("irq0_reinyectados", 0)}
    if r.get("stat_bloque"):
        d = r["stat_bloque"]
        if "vaciados" not in d:
            return None
        return {"ciclos": cycles, "ciclo_ms": cycle_ms, "vaciados": d["vaciados"] / cycles,
                "vaciado_ms": d["vaciados_ms"] / cycles,
                "escrito_mib": d["escr_sectores"] * 512 / 2**20 / cycles, "ordenes": d["escr_ios"] / cycles,
                "escritura_ms": d["escr_ms"] / cycles}
    return None


def text_disk(results):
    """Una línea por sistema con `disk_by_cycle`, o "" si ninguno tiene datos."""
    parts = []
    for r in results:
        c = disk_by_cycle(r)
        if c:
            parts.append(f"{r.get('titulo', r.get('sistema'))}: {c['vaciados']:.2f} vaciados × "
                          f"{c['vaciado_ms'] / max(c['vaciados'], 1e-9):.1f} ms = {c['vaciado_ms']:.1f} ms; "
                          f"escrito {c['escrito_mib']:.1f} MiB en {c['ordenes']:.0f} órdenes, "
                          f"{c['escritura_ms']:.1f} ms; ciclo {c['ciclo_ms']:.1f} ms ({c['ciclos']:.0f} ciclos)"
                          + (f"; ext2: write {c['ext2_escribir_ms']:.1f} ms, truncar {c['ext2_truncar_ms']:.1f} ms, "
                             f"{c['ext2_volcados']:.2f} volcados = {c['ext2_volcado_ms']:.1f} ms"
                             if "ext2_escribir_ms" in c else ""))
        f = r.get("ritmo_fsync")
        if f:
            parts.append(f"  {r.get('titulo', r.get('sistema'))}, {f['n']} fsync: ciclo {f['ciclo_med']:.1f} ms "
                          f"(máx {f['ciclo_max']:.1f}), fsync {f['fsync_med']:.1f} (máx {f['fsync_max']:.1f}), "
                          f"vaciado {f['vaciado_med']:.1f} (máx {f['vaciado_max']:.1f}), entre fsync "
                          f"{f['hueco_med']:.1f} (máx {f['hueco_max']:.1f}); primeros ciclos {f['primeros']}")
        if c and c.get("tsc_s"):
            parts.append(f"  {r.get('titulo', r.get('sistema'))}, reloj durante px-bench: {c['reloj_s']:.3f} s "
                          f"frente a {c['tsc_s']:.3f} s del TSC ({(c['reloj_s'] - c['tsc_s']) * 1000:+.0f} ms); "
                          f"ticks compensados {c['ticks_perdidos']}, reinyectados descontados {c['ticks_reinyectados']}")
    if not parts:
        return ""
    return "Disco durante px-bench, por ciclo de escribir 16 MiB + fsync:\n" + "\n".join(parts) + "\n"


def analyze_meminfo(text):
    """kB de MemTotal, MemFree y MemAvailable (la última aparición de cada uno)."""
    return {k: int(v) for k, v in _RE_MEMINFO.findall(text)}


def _fmt(v, unit):
    if v is None:
        return "—"
    if unit == "s":
        return f"{v:.1f} s"
    if unit == "MiB":
        return f"{v:.0f} MiB"
    if unit in ("ns", "us"):
        ns = v * (1000 if unit == "us" else 1)
        for div, name in ((1e9, "s"), (1e6, "ms"), (1e3, "µs")):
            if ns >= div:
                return f"{ns / div:.1f} {name}"
        return f"{ns:.1f} ns"
    return f"{v:.1f} {unit}"


def relation(portix, linux, more_is_best):
    """Veces que Portix es más lento que el mejor Linux (>1 = más lento)."""
    vals = [v for v in linux if v]
    if not portix or not vals:
        return None
    best = max(vals) if more_is_best else min(vals)
    return best / portix if more_is_best else portix / best


def _fmt_relation(q):
    if q is None:
        return "—"
    if q < 1:
        return f"×{q:.2f}"
    return f"×{q:.0f}" if q >= 100 else f"×{q:.1f}"


def table_markdown(results):
    """Tabla con una columna por sistema y la relación Portix / mejor Linux."""
    systems = [r for r in results if r.get("sistema")]
    names = [r["sistema"] for r in systems]
    by = {r["sistema"]: r for r in systems}
    linux = [n for n in names if not n.startswith("portix")]
    # Una columna de relación por cada variante de Portix medida (con y sin trazas).
    portix_variants = [n for n in names if n.startswith("portix")] if linux else []
    cab = "| Medida | " + " | ".join(by[n].get("titulo", n) for n in names)
    cab += "".join(f" | {by[n].get('titulo', n)} / mejor Linux" for n in portix_variants) + " |"
    lines = [cab, "|" + "---|" * (len(names) + 1 + len(portix_variants))]

    def row(desc, values, unit, more_is_best):
        cells = [_fmt(values.get(n), unit) for n in names]
        s = f"| {desc} | " + " | ".join(cells)
        for variant in portix_variants:
            q = relation(values.get(variant), [values.get(n) for n in linux], more_is_best)
            s += " | " + _fmt_relation(q)
        lines.append(s + " |")

    row("Resolución declarada de `CLOCK_MONOTONIC` (`clock_getres`)",
         {n: by[n].get("info", {}).get("reloj_res_ns") for n in names}, "ns", False)
    row("Paso real de `CLOCK_MONOTONIC` (menor salto observado)",
         {n: by[n].get("info", {}).get("reloj_paso_ns") for n in names}, "ns", False)
    row("Arranque hasta la consola", {n: by[n].get("arranque_s") for n in names}, "s", False)
    disp = {}
    for n in names:
        kb = by[n].get("meminfo", {}).get("MemAvailable")
        disp[n] = kb / 1024 if kb else None
    row("Memoria disponible en reposo (MemAvailable)", disp, "MiB", True)
    for key, desc, more in MEASUREMENTS:
        vals, unit = {}, None
        for n in names:
            b = by[n].get("banco", {}).get(key)
            if b:
                vals[n], unit = b["mediana"], b["unidad"]
        row(desc, vals, unit or "", more)
    return "\n".join(lines) + "\n"
