"""Análisis de la salida de px-bench y tabla de la línea base (sin QEMU).

Parte de scripts/linea_base.py (T-271): lee los resultados de cada sistema y escribe la
tabla Markdown. El código es el de antes.
"""
import re


# Medidas de px-bench: (nombre, descripción, ¿más es mejor?)
MEDIDAS = [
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
_RE_BANCO = re.compile(r"BANCO (\w+) mediana=([\d.]+) min=([\d.]+) max=([\d.]+) unidad=(\S+) ops=(\d+)")
_RE_INFO = re.compile(r"BANCO-INFO reloj_res_ns=(\d+) reloj_paso_ns=(-?\d+) cpus=(-?\d+)")
_RE_MEMINFO = re.compile(r"^(MemTotal|MemFree|MemAvailable):\s+(\d+) kB", re.M)


# ── análisis (probado en scripts/test_linea_base.py) ──────────────────────────

def analizar_banco(texto):
    """Medidas `BANCO …` de una salida de px-bench (la última de cada nombre)."""
    res = {}
    for m in _RE_BANCO.finditer(texto):
        res[m.group(1)] = {"mediana": float(m.group(2)), "min": float(m.group(3)),
                           "max": float(m.group(4)), "unidad": m.group(5), "ops": int(m.group(6))}
    return res


def analizar_info(texto):
    """Resolución declarada y paso real de CLOCK_MONOTONIC (ns), y CPUs en línea."""
    m = _RE_INFO.search(texto)
    if not m:
        return {}
    return {"reloj_res_ns": int(m.group(1)), "reloj_paso_ns": int(m.group(2)), "cpus": int(m.group(3))}


_RE_CLAVE_VALOR = re.compile(r"^([a-z][a-z0-9_]*) (\d+)\r*$", re.M)
# Campos de /sys/block/<dev>/stat (Documentation/block/stat.rst; 17 desde Linux 5.5).
CAMPOS_STAT_BLOQUE = ("lect_ios", "lect_fusiones", "lect_sectores", "lect_ms", "escr_ios", "escr_fusiones",
                      "escr_sectores", "escr_ms", "en_vuelo", "io_ms", "cola_ms", "desc_ios", "desc_fusiones",
                      "desc_sectores", "desc_ms", "vaciados", "vaciados_ms")


def analizar_perfil_disco(texto):
    """Contadores `clave valor` de /proc/perfil_disco de Portix."""
    return {k: int(v) for k, v in _RE_CLAVE_VALOR.findall(texto)}


_RE_FSYNC = re.compile(r"^fsync (\d+) (\d+) (\d+)\r*$", re.M)


def analizar_fsyncs(texto):
    """Líneas `fsync <tsc al entrar> <ciclos> <ciclos del vaciado>` de /proc/perfil_disco."""
    return [tuple(int(x) for x in m) for m in _RE_FSYNC.findall(texto)]


def ritmo_fsync(antes, despues, hz):
    """Ritmo del bucle de escribir + `fsync` con los `fsync` que hizo px-bench
    (los de `despues` que no estaban en `antes`): mediana y máximo, en ms, de
    lo que va de un `fsync` al siguiente (un ciclo), de lo que dura el `fsync`,
    de su vaciado y del hueco entre ellos (escribir, abrir, cerrar y usuario).
    Los intervalos de más de 4 veces la mediana (cambio de repetición o de
    fase) no cuentan. `None` sin datos."""
    if not hz:
        return None
    visto = max((t for t, _, _ in antes), default=0)
    f = [x for x in despues if x[0] > visto]
    if len(f) < 3:
        return None
    ms = lambda c: c / hz * 1000  # noqa: E731
    med = lambda v: sorted(v)[len(v) // 2]  # noqa: E731
    inter = [ms(b[0] - a[0]) for a, b in zip(f, f[1:])]
    m = med(inter)
    pares = [(i, ms(a[1])) for i, a in zip(inter, f) if i <= 4 * m]
    huecos = [i - d for i, d in pares]
    dur = [ms(x[1]) for x in f]
    vac = [ms(x[2]) for x in f]
    return {"n": len(f), "ciclo_med": med([i for i, _ in pares]), "ciclo_max": max(i for i, _ in pares),
            "fsync_med": med(dur), "fsync_max": max(dur), "vaciado_med": med(vac), "vaciado_max": max(vac),
            "hueco_med": med(huecos), "hueco_max": max(huecos),
            "primeros": [round(i) for i in inter[:12]]}


def analizar_stat_bloque(texto):
    """/sys/block/<dev>/stat de Linux: la última línea sólo de números (11 a 17).
    Sin secuencias de escape ni retornos de carro: el bash de Debian escribe
    `ESC[?2004l` y un `\r` (fin del pegado entre corchetes) delante de la salida."""
    texto = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", texto).replace("\r", "\n")
    lineas = re.findall(r"^[ \t]*((?:\d+[ \t]+){10,16}\d+)[ \t]*$", texto, re.M)
    if not lineas:
        return {}
    return dict(zip(CAMPOS_STAT_BLOQUE, (int(x) for x in lineas[-1].split())))


def diferencia(antes, despues):
    """Lo que subió cada contador entre dos lecturas (sólo los que están en ambas)."""
    return {k: despues[k] - antes[k] for k in despues if k in antes}


def disco_por_ciclo(r):
    """Lo que hizo el disco durante px-bench, por cada ciclo de «escribir 16 MiB
    + fsync» (casi toda la E/S de px-bench es ésa): vaciados de la caché del
    disco y lo que tardaron, y lo escrito y lo que tardó. Portix lo cuenta en
    /proc/perfil_disco; Linux, en /sys/block/<dev>/stat. `None` si no hay datos."""
    medida = r.get("banco", {}).get("escribir_fichero_fsync", {})
    ops = medida.get("ops", 0)
    ciclos = ops / 256 if ops else 0
    if not ciclos:
        return None
    # Lo que dura un ciclo según la mediana de px-bench (16 MiB a tantos MB/s).
    ciclo_ms = 16 / medida["mediana"] * 1000 if medida.get("mediana") else 0
    if r.get("perfil_disco"):
        d = r["perfil_disco"]
        hz = r.get("tsc_hz") or 0
        if not hz:
            return None
        ms = lambda c: c / hz * 1000 / ciclos  # noqa: E731
        return {"ciclos": ciclos, "ciclo_ms": ciclo_ms, "vaciados": d.get("ata_vaciados_cache", 0) / ciclos,
                "vaciado_ms": ms(d.get("ata_ciclos_vaciado_cache", 0)),
                "escrito_mib": d.get("ata_sectores_escritos", 0) * 512 / 2**20 / ciclos,
                "ordenes": d.get("ata_ordenes_escritura", 0) / ciclos,
                "escritura_ms": ms(d.get("ata_ciclos_orden", 0)),
                # Lado del ext2: `write`, truncados y volcados (fsync, sync, plazo).
                "ext2_escribir_ms": ms(d.get("ext2_ciclos_escritura", 0)),
                "ext2_truncar_ms": ms(d.get("ext2_ciclos_truncar", 0)),
                "ext2_volcados": d.get("ext2_volcados", 0) / ciclos,
                "ext2_volcado_ms": ms(d.get("ext2_ciclos_volcado", 0)),
                # El reloj frente al TSC durante px-bench (sin `tsc_ahora`, núcleo antiguo).
                "reloj_s": d.get("reloj_ns", 0) / 1e9, "tsc_s": d.get("tsc_ahora", 0) / hz,
                "ticks_perdidos": d.get("irq0_perdidos", 0), "ticks_reinyectados": d.get("irq0_reinyectados", 0)}
    if r.get("stat_bloque"):
        d = r["stat_bloque"]
        if "vaciados" not in d:
            return None
        return {"ciclos": ciclos, "ciclo_ms": ciclo_ms, "vaciados": d["vaciados"] / ciclos,
                "vaciado_ms": d["vaciados_ms"] / ciclos,
                "escrito_mib": d["escr_sectores"] * 512 / 2**20 / ciclos, "ordenes": d["escr_ios"] / ciclos,
                "escritura_ms": d["escr_ms"] / ciclos}
    return None


def texto_disco(resultados):
    """Una línea por sistema con `disco_por_ciclo`, o "" si ninguno tiene datos."""
    partes = []
    for r in resultados:
        c = disco_por_ciclo(r)
        if c:
            partes.append(f"{r.get('titulo', r.get('sistema'))}: {c['vaciados']:.2f} vaciados × "
                          f"{c['vaciado_ms'] / max(c['vaciados'], 1e-9):.1f} ms = {c['vaciado_ms']:.1f} ms; "
                          f"escrito {c['escrito_mib']:.1f} MiB en {c['ordenes']:.0f} órdenes, "
                          f"{c['escritura_ms']:.1f} ms; ciclo {c['ciclo_ms']:.1f} ms ({c['ciclos']:.0f} ciclos)"
                          + (f"; ext2: write {c['ext2_escribir_ms']:.1f} ms, truncar {c['ext2_truncar_ms']:.1f} ms, "
                             f"{c['ext2_volcados']:.2f} volcados = {c['ext2_volcado_ms']:.1f} ms"
                             if "ext2_escribir_ms" in c else ""))
        f = r.get("ritmo_fsync")
        if f:
            partes.append(f"  {r.get('titulo', r.get('sistema'))}, {f['n']} fsync: ciclo {f['ciclo_med']:.1f} ms "
                          f"(máx {f['ciclo_max']:.1f}), fsync {f['fsync_med']:.1f} (máx {f['fsync_max']:.1f}), "
                          f"vaciado {f['vaciado_med']:.1f} (máx {f['vaciado_max']:.1f}), entre fsync "
                          f"{f['hueco_med']:.1f} (máx {f['hueco_max']:.1f}); primeros ciclos {f['primeros']}")
        if c and c.get("tsc_s"):
            partes.append(f"  {r.get('titulo', r.get('sistema'))}, reloj durante px-bench: {c['reloj_s']:.3f} s "
                          f"frente a {c['tsc_s']:.3f} s del TSC ({(c['reloj_s'] - c['tsc_s']) * 1000:+.0f} ms); "
                          f"ticks compensados {c['ticks_perdidos']}, reinyectados descontados {c['ticks_reinyectados']}")
    if not partes:
        return ""
    return "Disco durante px-bench, por ciclo de escribir 16 MiB + fsync:\n" + "\n".join(partes) + "\n"


def analizar_meminfo(texto):
    """kB de MemTotal, MemFree y MemAvailable (la última aparición de cada uno)."""
    return {k: int(v) for k, v in _RE_MEMINFO.findall(texto)}


def _fmt(v, unidad):
    if v is None:
        return "—"
    if unidad == "s":
        return f"{v:.1f} s"
    if unidad == "MiB":
        return f"{v:.0f} MiB"
    if unidad in ("ns", "us"):
        ns = v * (1000 if unidad == "us" else 1)
        for div, nombre in ((1e9, "s"), (1e6, "ms"), (1e3, "µs")):
            if ns >= div:
                return f"{ns / div:.1f} {nombre}"
        return f"{ns:.1f} ns"
    return f"{v:.1f} {unidad}"


def relacion(portix, linux, mas_es_mejor):
    """Veces que Portix es más lento que el mejor Linux (>1 = más lento)."""
    vals = [v for v in linux if v]
    if not portix or not vals:
        return None
    mejor = max(vals) if mas_es_mejor else min(vals)
    return mejor / portix if mas_es_mejor else portix / mejor


def _fmt_relacion(q):
    if q is None:
        return "—"
    if q < 1:
        return f"×{q:.2f}"
    return f"×{q:.0f}" if q >= 100 else f"×{q:.1f}"


def tabla_markdown(resultados):
    """Tabla con una columna por sistema y la relación Portix / mejor Linux."""
    sistemas = [r for r in resultados if r.get("sistema")]
    nombres = [r["sistema"] for r in sistemas]
    por = {r["sistema"]: r for r in sistemas}
    linux = [n for n in nombres if not n.startswith("portix")]
    # Una columna de relación por cada variante de Portix medida (con y sin trazas).
    portix_variants = [n for n in nombres if n.startswith("portix")] if linux else []
    cab = "| Medida | " + " | ".join(por[n].get("titulo", n) for n in nombres)
    cab += "".join(f" | {por[n].get('titulo', n)} / mejor Linux" for n in portix_variants) + " |"
    lineas = [cab, "|" + "---|" * (len(nombres) + 1 + len(portix_variants))]

    def fila(desc, valores, unidad, mas_es_mejor):
        celdas = [_fmt(valores.get(n), unidad) for n in nombres]
        s = f"| {desc} | " + " | ".join(celdas)
        for variant in portix_variants:
            q = relacion(valores.get(variant), [valores.get(n) for n in linux], mas_es_mejor)
            s += " | " + _fmt_relacion(q)
        lineas.append(s + " |")

    fila("Resolución declarada de `CLOCK_MONOTONIC` (`clock_getres`)",
         {n: por[n].get("info", {}).get("reloj_res_ns") for n in nombres}, "ns", False)
    fila("Paso real de `CLOCK_MONOTONIC` (menor salto observado)",
         {n: por[n].get("info", {}).get("reloj_paso_ns") for n in nombres}, "ns", False)
    fila("Arranque hasta la consola", {n: por[n].get("arranque_s") for n in nombres}, "s", False)
    disp = {}
    for n in nombres:
        kb = por[n].get("meminfo", {}).get("MemAvailable")
        disp[n] = kb / 1024 if kb else None
    fila("Memoria disponible en reposo (MemAvailable)", disp, "MiB", True)
    for clave, desc, mas in MEDIDAS:
        vals, unidad = {}, None
        for n in nombres:
            b = por[n].get("banco", {}).get(clave)
            if b:
                vals[n], unidad = b["mediana"], b["unidad"]
        fila(desc, vals, unidad or "", mas)
    return "\n".join(lineas) + "\n"
