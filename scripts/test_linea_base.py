#!/usr/bin/env python3
"""Pruebas del análisis y la tabla de scripts/linea_base.py y scripts/baseline_analysis.py (sin QEMU)."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import baseline_analysis as br  # noqa: E402  (T-271: el análisis salió de linea_base.py)
import linea_base as lb  # noqa: E402

SALIDA = """\
BANCO-INICIO version=2 ms=300 reps=5
BANCO-INFO reloj_res_ns=1 reloj_paso_ns=10000000 cpus=2
BANCO syscall_getppid mediana=108.7 min=103.1 max=116.2 unidad=ns ops=2750720
PROC: exit PID=7 name='/root/px-bench' code=0
BANCO fork_wait mediana=85.9 min=84.9 max=86.4 unidad=us ops=3502
BANCO escribir_fichero_fsync mediana=88.9 min=84.2 max=94.1 unidad=MB/s ops=1280
BANCO-FIN
"""


class Analisis(unittest.TestCase):
    def test_banco(self):
        r = br.analizar_banco(SALIDA)
        self.assertEqual(set(r), {"syscall_getppid", "fork_wait", "escribir_fichero_fsync"})
        self.assertEqual(r["fork_wait"], {"mediana": 85.9, "min": 84.9, "max": 86.4, "unidad": "us", "ops": 3502})

    def test_banco_linea_rota_no_cuenta(self):
        r = br.analizar_banco("BANCO stat mediana=3[SCHED]51.0 min=1 max=2 unidad=ns ops=4\n")
        self.assertEqual(r, {})

    def test_info(self):
        self.assertEqual(br.analizar_info(SALIDA), {"reloj_res_ns": 1, "reloj_paso_ns": 10000000, "cpus": 2})
        self.assertEqual(br.analizar_info("nada"), {})

    def test_disco_portix(self):
        antes = br.analizar_perfil_disco("cat /proc/perfil_disco\r\ntsc_hz 1000000000\r\nata_vaciados_cache 1\r\n"
                                         "ata_ciclos_vaciado_cache 0\r\nata_sectores_escritos 0\r\n")
        despues = br.analizar_perfil_disco("tsc_hz 1000000000\nata_vaciados_cache 6\nata_ciclos_vaciado_cache 250000000\n"
                                           "ata_sectores_escritos 163840\nata_ordenes_escritura 100\n")
        r = {"banco": br.analizar_banco(SALIDA), "tsc_hz": 1000000000, "perfil_disco": br.diferencia(antes, despues)}
        c = br.disco_por_ciclo(r)  # 1280 ops = 5 ciclos
        self.assertEqual((c["ciclos"], c["vaciados"], c["vaciado_ms"], c["escrito_mib"]), (5, 1, 50, 16))
        self.assertNotIn("ordenes", r["perfil_disco"])  # sólo lo que está en las dos lecturas
        self.assertIn("1.00 vaciados × 50.0 ms", br.texto_disco([{"titulo": "Portix", **r}]))
        self.assertAlmostEqual(c["ciclo_ms"], 16 / 88.9 * 1000)
        self.assertEqual(c["ext2_escribir_ms"], 0)  # sin el contador en las lecturas
        r["perfil_disco"].update(ext2_ciclos_escritura=60000000, ext2_volcados=5, ext2_ciclos_volcado=300000000)
        c = br.disco_por_ciclo(r)
        self.assertEqual((c["ext2_escribir_ms"], c["ext2_volcados"], c["ext2_volcado_ms"]), (12, 1, 60))
        self.assertIn("ext2: write 12.0 ms, truncar 0.0 ms, 1.00 volcados = 60.0 ms",
                      br.texto_disco([{"titulo": "Portix", **r}]))

    def test_ritmo_fsync(self):
        hz = 1000000  # 1 ciclo = 1 µs
        antes = br.analizar_fsyncs("fsync 1000 5 1\r\nfsync 2000 5 1\r\next2_bloques_directos 3\r\n")
        t = "".join(f"fsync {t0} {d} {v}\n" for t0, d, v in
                    [(1000, 5, 1), (2000, 5, 1), (100000, 60000, 50000), (200000, 60000, 50000),
                     (310000, 70000, 60000), (2000000, 60000, 50000)])
        f = br.ritmo_fsync(antes, br.analizar_fsyncs(t), hz)
        self.assertEqual(f["n"], 4)
        self.assertEqual(f["primeros"], [100, 110, 1690])
        self.assertEqual((f["ciclo_med"], f["ciclo_max"]), (110, 110))  # 1690 > 4 × mediana
        self.assertEqual((f["fsync_med"], f["vaciado_max"], f["hueco_med"]), (60, 60, 50))
        self.assertIsNone(br.ritmo_fsync(antes, antes, hz))
        # El reloj frente al TSC (con un núcleo que publica `tsc_ahora`).
        d = {"banco": {"escribir_fichero_fsync": {"ops": 512, "mediana": 160.0}}, "tsc_hz": 1000,
             "perfil_disco": {"reloj_ns": 2_100_000_000, "tsc_ahora": 2000, "irq0_perdidos": 15,
                              "irq0_reinyectados": 15}, "titulo": "Portix"}
        c = br.disco_por_ciclo(d)
        self.assertEqual((c["reloj_s"], c["tsc_s"]), (2.1, 2.0))
        self.assertIn("reloj durante px-bench: 2.100 s frente a 2.000 s del TSC (+100 ms); ticks compensados 15, "
                      "reinyectados descontados 15", br.texto_disco([d]))
        r = {"titulo": "Portix", "ritmo_fsync": f}
        self.assertIn("4 fsync: ciclo 110.0 ms", br.texto_disco([r]))

    def test_disco_linux(self):
        t0 = "cat /sys/block/sda/stat; echo @@LB\"\"1@@\r\n  100 0 800 5 10 0 80 2 0 7 7 0 0 0 0 2 4\r\n@@LB1@@\r\n"
        t1 = "     110        0      880        6       60        5    163920      152        0       57       57" \
             "        0        0        0        0        7      204\n"
        r = {"banco": br.analizar_banco(SALIDA),
             "stat_bloque": br.diferencia(br.analizar_stat_bloque(t0), br.analizar_stat_bloque(t1))}
        c = br.disco_por_ciclo(r)
        self.assertEqual((c["vaciados"], c["vaciado_ms"], c["escrito_mib"], c["ordenes"], c["escritura_ms"]),
                         (1, 40, 16, 10, 30))
        self.assertIsNone(br.disco_por_ciclo({"banco": {}}))
        self.assertEqual(br.analizar_stat_bloque("nada 1 2"), {})
        # bash de Debian: fin del pegado entre corchetes delante de la salida
        t2 = "cat /sys/block/sdb/stat\r\n\x1b[?2004l\r     110 0 880 6 60 5 163920 152 0 57 57 0 0 0 0 7 204\r\n"
        self.assertEqual(br.analizar_stat_bloque(t2)["vaciados_ms"], 204)

    def test_serie_por_op(self):
        # 37 bytes (la línea PROC: y su salto) entre syscall_getppid y fork_wait, en 3502 ops
        r = lb.serie_por_op(SALIDA)
        self.assertEqual(r["syscall_getppid"], round(len(SALIDA.split("BANCO syscall")[0].encode()) / 2750720, 1))
        self.assertEqual(r["fork_wait"], round(len("\nPROC: exit PID=7 name='/root/px-bench' code=0\n") / 3502, 1))

    def test_accesos_por_op(self):
        def uart(texto):
            return [f"memory_region_ops_write cpu 0 mr 0x1 addr 0x3f8 value {hex(b)} size 1 name 'serial'"
                    for b in texto.encode()]
        lineas = (["memory_region_ops_write cpu 0 mr 0x2 addr 0x1f7 value 0xca size 1 name 'ide'"] * 6
                  + uart("BANCO crear_borrar mediana=1.0 min=1.0 max=1.0 unidad=us ops=2\n")
                  + ["memory_region_ops_read cpu 1 mr 0x3 addr 0xfee00300 value 0x0 size 4 name 'apic-msi'"] * 4
                  + ["basura"]
                  + uart("BANCO fork_wait mediana=1.0 min=1.0 max=1.0 unidad=us ops=4\n"))
        r = lb.accesos_por_op(lineas)
        n1 = len("BANCO crear_borrar mediana=1.0 min=1.0 max=1.0 unidad=us ops=2\n")
        n2 = len("BANCO fork_wait mediana=1.0 min=1.0 max=1.0 unidad=us ops=4\n")
        self.assertEqual(r["crear_borrar"], {"total": round((6 + n1) / 2, 1), "serial": round(n1 / 2, 1), "ide": 3.0})
        self.assertEqual(r["fork_wait"], {"total": round((4 + n2) / 4, 1), "serial": round(n2 / 4, 1), "apic-msi": 1.0})

    def test_accesos_por_hora(self):
        # Consola por virtio: los datos no salen en la traza; las fases se separan
        # por la hora de llegada de cada línea BANCO.
        def acceso(hora, nombre):
            return (f"4242@{hora:.6f}:memory_region_ops_write cpu 0 mr 0x1 addr 0x10 value 0x1 "
                    f"size 2 name '{nombre}'")
        lineas = ([acceso(100.0 + i * 0.01, "ide") for i in range(6)]
                  + [acceso(100.5, "virtio-pci")]
                  + [acceso(101.0 + i * 0.01, "apic-msi") for i in range(8)]
                  + ["basura", acceso(105.0, "ide")])
        marcas = [(101.5, "fork_wait", 4), (100.7, "crear_borrar", 2)]  # desordenadas a propósito
        r = lb.accesos_por_op(lineas, marcas)
        self.assertEqual(r["crear_borrar"], {"total": 3.5, "ide": 3.0, "virtio-pci": 0.5})
        self.assertEqual(r["fork_wait"], {"total": 2.0, "apic-msi": 2.0})
        # Sin marcas sigue la reconstrucción por la UART (aquí no hay líneas BANCO).
        self.assertEqual(lb.accesos_por_op(lineas), {})

    def test_meminfo(self):
        t = "MemTotal:         439128 kB\r\nMemFree:          400000 kB\r\nMemAvailable:     410000 kB\r\n"
        self.assertEqual(br.analizar_meminfo(t), {"MemTotal": 439128, "MemFree": 400000, "MemAvailable": 410000})

    def test_relacion(self):
        self.assertAlmostEqual(br.relacion(200.0, [100.0, 50.0], False), 4.0)   # coste: contra el menor
        self.assertAlmostEqual(br.relacion(50.0, [100.0, 200.0], True), 4.0)    # MB/s: contra el mayor
        self.assertIsNone(br.relacion(None, [1.0], False))
        self.assertIsNone(br.relacion(1.0, [None], False))

    def test_formato_relacion(self):
        self.assertEqual(br._fmt_relacion(0.05), "×0.05")
        self.assertEqual(br._fmt_relacion(4.84), "×4.8")
        self.assertEqual(br._fmt_relacion(149253.7), "×149254")
        self.assertEqual(br._fmt_relacion(None), "—")

    def test_formato(self):
        self.assertEqual(br._fmt(108.7, "ns"), "108.7 ns")
        self.assertEqual(br._fmt(21197.4, "ns"), "21.2 µs")
        self.assertEqual(br._fmt(85.9, "us"), "85.9 µs")
        self.assertEqual(br._fmt(12500.0, "us"), "12.5 ms")
        self.assertEqual(br._fmt(9390.9, "ns"), "9.4 µs")
        self.assertEqual(br._fmt(1526.9, "us"), "1.5 ms")
        self.assertEqual(br._fmt(None, "ns"), "—")

    def test_tabla(self):
        res = [
            {"sistema": "portix", "titulo": "Portix", "arranque_s": 40.0, "meminfo": {"MemAvailable": 409600},
             "banco": br.analizar_banco(SALIDA)},
            {"sistema": "alpine", "titulo": "Alpine 3.25", "arranque_s": 16.0, "meminfo": {"MemAvailable": 450560},
             "banco": br.analizar_banco(SALIDA.replace("85.9", "42.95"))},
        ]
        res[0]["info"] = br.analizar_info(SALIDA)
        res[1]["info"] = {"reloj_res_ns": 1, "reloj_paso_ns": 40, "cpus": 2}
        t = br.tabla_markdown(res)
        self.assertIn("| Resolución declarada de `CLOCK_MONOTONIC` (`clock_getres`) | 1.0 ns | 1.0 ns | ×1.0 |", t)
        self.assertIn("| Paso real de `CLOCK_MONOTONIC` (menor salto observado) | 10.0 ms | 40.0 ns | ×250000 |", t)
        self.assertIn("| Medida | Portix | Alpine 3.25 | Portix / mejor Linux |", t)
        self.assertIn("| Arranque hasta la consola | 40.0 s | 16.0 s | ×2.5 |", t)
        self.assertIn("| `fork` + `_exit` + `waitpid` | 85.9 µs | 43.0 µs | ×2.0 |", t)
        self.assertIn("| Memoria disponible en reposo (MemAvailable) | 400 MiB | 440 MiB | ×1.1 |", t)
        # Una medida que falta en todos sale con guiones, sin romper la tabla.
        self.assertIn("| `stat` de un fichero | — | — | — |", t)
        self.assertEqual(len({l.count("|") for l in t.strip().splitlines()}), 1)

    def test_table_with_and_without_traces(self):
        # Una columna de relación por cada variante de Portix, contra el mejor Linux.
        res = [
            {"sistema": "portix", "titulo": "Portix", "banco": br.analizar_banco(SALIDA)},
            {"sistema": "portix-no-traces", "titulo": "Portix sin trazas",
             "banco": br.analizar_banco(SALIDA.replace("85.9", "8.59"))},
            {"sistema": "alpine", "titulo": "Alpine 3.25", "banco": br.analizar_banco(SALIDA.replace("85.9", "42.95"))},
        ]
        t = br.tabla_markdown(res)
        self.assertIn("| Medida | Portix | Portix sin trazas | Alpine 3.25 | Portix / mejor Linux"
                      " | Portix sin trazas / mejor Linux |", t)
        self.assertIn("| `fork` + `_exit` + `waitpid` | 85.9 µs | 8.6 µs | 43.0 µs | ×2.0 | ×0.20 |", t)
        self.assertEqual(len({l.count("|") for l in t.strip().splitlines()}), 1)

    def test_table_portix_only(self):
        t = br.tabla_markdown([{"sistema": "portix", "titulo": "Portix", "banco": br.analizar_banco(SALIDA)},
                               {"sistema": "portix-no-traces", "titulo": "Portix sin trazas", "banco": {}}])
        self.assertIn("| Medida | Portix | Portix sin trazas |\n", t)
        self.assertEqual(len({l.count("|") for l in t.strip().splitlines()}), 1)

    def test_measures_match_px_bench(self):
        with open(lb.FUENTE, encoding="utf-8") as f:
            fuente = f.read()
        for clave, _, _ in br.MEDIDAS:
            self.assertIn(f'"{clave}"', fuente, clave)


class _ProcesoVivo:
    def poll(self):
        return None


def _vm_falsa(texto=b""):
    """Una VM sin QEMU: sólo lo que usa VM.esperar."""
    import threading
    vm = object.__new__(lb.VM)
    vm.buf, vm.lock, vm.p = bytearray(texto), threading.Lock(), _ProcesoVivo()
    return vm


class T220(unittest.TestCase):
    """[T-220] La línea base no puede colgarse esperando una marca que nunca llega."""

    def tearDown(self):
        lb.LIMITE_FIN = None

    def test_esperar_cualquiera_de_varias_marcas(self):
        # px-bench sale al primer fallo con BANCO-ERROR: esperar sólo BANCO-FIN
        # colgaba la medida de Portix una hora (3600 s) en la CI.
        vm = _vm_falsa(b"BANCO fork_wait ...\nBANCO-ERROR execve errno=127\n")
        t0 = lb.time.monotonic()
        self.assertTrue(vm.esperar(("BANCO-FIN", "BANCO-ERROR"), 0, 30))
        self.assertLess(lb.time.monotonic() - t0, 1)
        self.assertFalse(vm.esperar("BANCO-FIN", 0, 0.1))

    def test_esperar_respeta_el_limite_global(self):
        vm = _vm_falsa()
        lb.LIMITE_FIN = lb.time.monotonic() + 0.3
        t0 = lb.time.monotonic()
        self.assertFalse(vm.esperar("BANCO-FIN", 0, 3600))
        self.assertLess(lb.time.monotonic() - t0, 2)
        self.assertTrue(lb.tiempo_agotado())

    def test_sin_limite_no_se_agota(self):
        self.assertFalse(lb.tiempo_agotado())

    def test_tabla_con_un_sistema_sin_medir(self):
        t = br.tabla_markdown([
            {"sistema": "portix", "titulo": "Portix", "banco": br.analizar_banco(SALIDA)},
            {"sistema": "alpine", "error": "sin medir: límite global de 1800 s agotado"}])
        self.assertIn("| `fork` + `_exit` + `waitpid` | 85.9 µs |", t)
        self.assertEqual(len({l.count("|") for l in t.strip().splitlines()}), 1)

    def test_resumen_ci_da_error_visible(self):
        import contextlib
        import io
        datos = {"aceleracion": "kvm", "qemu": "QEMU", "anfitrion_cpu": "x", "px_bench_sha256": "0" * 64,
                 "ms": 300, "reps": 5,
                 "resultados": [{"sistema": "alpine", "error": "sin medir: límite global de 1800 s agotado"}]}
        salida = io.StringIO()
        viejo = os.environ.pop("GITHUB_STEP_SUMMARY", None)
        try:
            with contextlib.redirect_stdout(salida):
                lb.resumen_ci(datos, "| Medida | Alpine |\n|---|---|\n")
        finally:
            if viejo is not None:
                os.environ["GITHUB_STEP_SUMMARY"] = viejo
        self.assertIn("::error title=linea base alpine::sin medir: límite global", salida.getvalue())
        self.assertNotIn("::warning", salida.getvalue())

    def test_error_de_varias_lineas_es_una_sola_anotacion(self):
        import contextlib
        import io
        datos = {"aceleracion": "kvm", "qemu": "QEMU", "anfitrion_cpu": "x", "px_bench_sha256": "0" * 64,
                 "ms": 300, "reps": 5,
                 "resultados": [{"sistema": "portix", "error": "px-bench no terminó: a\r\nBANCO-ERROR x 100%\n"}]}
        salida = io.StringIO()
        viejo = os.environ.pop("GITHUB_STEP_SUMMARY", None)
        try:
            with contextlib.redirect_stdout(salida):
                lb.resumen_ci(datos, "")
        finally:
            if viejo is not None:
                os.environ["GITHUB_STEP_SUMMARY"] = viejo
        linea = [l for l in salida.getvalue().splitlines() if l.startswith("::error")]
        self.assertEqual(linea, ["::error title=linea base portix::px-bench no terminó: a%0ABANCO-ERROR x 100%25%0A"])

    def test_portix_grants_exec_permission_to_px_bench(self):
        # curl guarda 0644 y execve exige +x desde T-189: sin el chmod, fork+execve falla.
        with open(lb.__file__, encoding="utf-8") as f:
            fuente = f.read()
        self.assertIn('consola("run chmod 755 /root/px-bench"', fuente)
        self.assertLess(fuente.index("run chmod 755 /root/px-bench"),
                        fuente.index('f"run /root/px-bench /root {ms} {reps}"'))

    def test_linux_busca_el_disco_por_su_etiqueta(self):
        # sda/sdb no son estables (sondeo en paralelo): Debian montó su raíz como sdb1.
        with open(lb.__file__, encoding="utf-8") as f:
            fuente = f.read()
        self.assertIn("findfs LABEL=BANCO", fuente)
        self.assertIn('"-L", "BANCO"', fuente)


if __name__ == "__main__":
    unittest.main()
