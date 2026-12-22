#!/usr/bin/env python3
"""Pruebas del análisis y la tabla de scripts/baseline.py y scripts/baseline_analysis.py (sin QEMU)."""
import os
import sys
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import baseline_analysis as br  # noqa: E402  (T-271: el análisis salió de baseline.py)
import baseline as lb  # noqa: E402

OUTPUT = """\
BENCH-START version=2 ms=300 reps=5
BENCH-INFO clock_res_ns=1 clock_step_ns=10000000 cpus=2
BENCH syscall_getppid median=108.7 min=103.1 max=116.2 unit=ns ops=2750720
PROC: exit PID=7 name='/root/px-bench' code=0
BENCH fork_wait median=85.9 min=84.9 max=86.4 unit=us ops=3502
BENCH write_file_fsync median=88.9 min=84.2 max=94.1 unit=MB/s ops=1280
BENCH-END
"""


class Analysis(unittest.TestCase):
    def test_bench(self):
        r = br.analyze_bench(OUTPUT)
        self.assertEqual(set(r), {"syscall_getppid", "fork_wait", "write_file_fsync"})
        self.assertEqual(r["fork_wait"], {"median": 85.9, "min": 84.9, "max": 86.4, "unit": "us", "ops": 3502})

    def test_bench_line_broken_no_count(self):
        r = br.analyze_bench("BENCH stat median=3[SCHED]51.0 min=1 max=2 unit=ns ops=4\n")
        self.assertEqual(r, {})

    def test_info(self):
        self.assertEqual(br.analyze_info(OUTPUT), {"clock_res_ns": 1, "clock_step_ns": 10000000, "cpus": 2})
        self.assertEqual(br.analyze_info("nada"), {})

    def test_disk_portix(self):
        before = br.analyze_profile_disk("cat /proc/disk_profile\r\ntsc_hz 1000000000\r\nata_flushes_cache 1\r\n"
                                         "ata_cycles_flush_cache 0\r\nata_sectors_written 0\r\n")
        after = br.analyze_profile_disk("tsc_hz 1000000000\nata_flushes_cache 6\nata_cycles_flush_cache 250000000\n"
                                           "ata_sectors_written 163840\nata_commands_write 100\n")
        r = {"bench": br.analyze_bench(OUTPUT), "tsc_hz": 1000000000, "profile_disk": br.difference(before, after)}
        c = br.disk_by_cycle(r)  # 1280 ops = 5 ciclos
        self.assertEqual((c["cycles"], c["flushes"], c["flush_ms"], c["written_mib"]), (5, 1, 50, 16))
        self.assertNotIn("commands", r["profile_disk"])  # sólo lo que está en las dos lecturas
        self.assertIn("1.00 vaciados × 50.0 ms", br.text_disk([{"title": "Portix", **r}]))
        self.assertAlmostEqual(c["cycle_ms"], 16 / 88.9 * 1000)
        self.assertEqual(c["ext2_write_ms"], 0)  # sin el contador en las lecturas
        r["profile_disk"].update({"ext2_cycles_write": 60000000, "ext2_flushes": 5, "ext2_cycles_flush": 300000000})
        c = br.disk_by_cycle(r)
        self.assertEqual((c["ext2_write_ms"], c["ext2_flushes"], c["ext2_flush_ms"]), (12, 1, 60))
        self.assertIn("ext2: write 12.0 ms, truncar 0.0 ms, 1.00 volcados = 60.0 ms",
                      br.text_disk([{"title": "Portix", **r}]))

    def test_pace_fsync(self):
        hz = 1000000  # 1 ciclo = 1 µs
        before = br.analyze_fsyncs("fsync 1000 5 1\r\nfsync 2000 5 1\r\next2_blocks_direct 3\r\n")
        t = "".join(f"fsync {t0} {d} {v}\n" for t0, d, v in
                    [(1000, 5, 1), (2000, 5, 1), (100000, 60000, 50000), (200000, 60000, 50000),
                     (310000, 70000, 60000), (2000000, 60000, 50000)])
        f = br.pace_fsync(before, br.analyze_fsyncs(t), hz)
        self.assertEqual(f["n"], 4)
        self.assertEqual(f["primeros"], [100, 110, 1690])
        self.assertEqual((f["cycle_med"], f["cycle_max"]), (110, 110))  # 1690 > 4 × mediana
        self.assertEqual((f["fsync_med"], f["flush_max"], f["gap_med"]), (60, 60, 50))
        self.assertIsNone(br.pace_fsync(before, before, hz))
        # El reloj frente al TSC (con un núcleo que publica `tsc_now`).
        d = {"bench": {"write_file_fsync": {"ops": 512, "median": 160.0}}, "tsc_hz": 1000,
             "profile_disk": {"clock_ns": 2_100_000_000, "tsc_now": 2000, "irq0_lost": 15,
                              "irq0_reinjected": 15}, "title": "Portix"}
        c = br.disk_by_cycle(d)
        self.assertEqual((c["clock_s"], c["tsc_s"]), (2.1, 2.0))
        self.assertIn("reloj durante px-bench: 2.100 s frente a 2.000 s del TSC (+100 ms); ticks compensados 15, "
                      "reinyectados descontados 15", br.text_disk([d]))
        r = {"title": "Portix", "rate_fsync": f}
        self.assertIn("4 fsync: ciclo 110.0 ms", br.text_disk([r]))

    def test_disk_linux(self):
        t0 = "cat /sys/block/sda/stat; echo @@LB\"\"1@@\r\n  100 0 800 5 10 0 80 2 0 7 7 0 0 0 0 2 4\r\n@@LB1@@\r\n"
        t1 = "     110        0      880        6       60        5    163920      152        0       57       57" \
             "        0        0        0        0        7      204\n"
        r = {"bench": br.analyze_bench(OUTPUT),
             "stat_block": br.difference(br.analyze_stat_block(t0), br.analyze_stat_block(t1))}
        c = br.disk_by_cycle(r)
        self.assertEqual((c["flushes"], c["flush_ms"], c["written_mib"], c["commands"], c["write_ms"]),
                         (1, 40, 16, 10, 30))
        self.assertIsNone(br.disk_by_cycle({"bench": {}}))
        self.assertEqual(br.analyze_stat_block("nada 1 2"), {})
        # bash de Debian: fin del pegado entre corchetes delante de la salida
        t2 = "cat /sys/block/sdb/stat\r\n\x1b[?2004l\r     110 0 880 6 60 5 163920 152 0 57 57 0 0 0 0 7 204\r\n"
        self.assertEqual(br.analyze_stat_block(t2)["flushes_ms"], 204)

    def test_serial_by_op(self):
        # 37 bytes (la línea PROC: y su salto) entre syscall_getppid y fork_wait, en 3502 ops
        r = lb.serial_by_op(OUTPUT)
        self.assertEqual(r["syscall_getppid"], round(len(OUTPUT.split("BENCH syscall")[0].encode()) / 2750720, 1))
        self.assertEqual(r["fork_wait"], round(len("\nPROC: exit PID=7 name='/root/px-bench' code=0\n") / 3502, 1))

    def test_accesses_by_op(self):
        def uart(text):
            return [f"memory_region_ops_write cpu 0 mr 0x1 addr 0x3f8 value {hex(b)} size 1 name 'serial'"
                    for b in text.encode()]
        lines = (["memory_region_ops_write cpu 0 mr 0x2 addr 0x1f7 value 0xca size 1 name 'ide'"] * 6
                  + uart("BENCH create_delete median=1.0 min=1.0 max=1.0 unit=us ops=2\n")
                  + ["memory_region_ops_read cpu 1 mr 0x3 addr 0xfee00300 value 0x0 size 4 name 'apic-msi'"] * 4
                  + ["basura"]
                  + uart("BENCH fork_wait median=1.0 min=1.0 max=1.0 unit=us ops=4\n"))
        r = lb.accesses_by_op(lines)
        n1 = len("BENCH create_delete median=1.0 min=1.0 max=1.0 unit=us ops=2\n")
        n2 = len("BENCH fork_wait median=1.0 min=1.0 max=1.0 unit=us ops=4\n")
        self.assertEqual(r["create_delete"], {"total": round((6 + n1) / 2, 1), "serial": round(n1 / 2, 1), "ide": 3.0})
        self.assertEqual(r["fork_wait"], {"total": round((4 + n2) / 4, 1), "serial": round(n2 / 4, 1), "apic-msi": 1.0})

    def test_accesses_by_hour(self):
        # Consola por virtio: los datos no salen en la traza; las fases se separan
        # por la hora de llegada de cada línea BANCO.
        def access(hour, name):
            return (f"4242@{hour:.6f}:memory_region_ops_write cpu 0 mr 0x1 addr 0x10 value 0x1 "
                    f"size 2 name '{name}'")
        lines = ([access(100.0 + i * 0.01, "ide") for i in range(6)]
                  + [access(100.5, "virtio-pci")]
                  + [access(101.0 + i * 0.01, "apic-msi") for i in range(8)]
                  + ["basura", access(105.0, "ide")])
        marks = [(101.5, "fork_wait", 4), (100.7, "create_delete", 2)]  # desordenadas a propósito
        r = lb.accesses_by_op(lines, marks)
        self.assertEqual(r["create_delete"], {"total": 3.5, "ide": 3.0, "virtio-pci": 0.5})
        self.assertEqual(r["fork_wait"], {"total": 2.0, "apic-msi": 2.0})
        # Sin marcas sigue la reconstrucción por la UART (aquí no hay líneas BANCO).
        self.assertEqual(lb.accesses_by_op(lines), {})

    def test_meminfo(self):
        t = "MemTotal:         439128 kB\r\nMemFree:          400000 kB\r\nMemAvailable:     410000 kB\r\n"
        self.assertEqual(br.analyze_meminfo(t), {"MemTotal": 439128, "MemFree": 400000, "MemAvailable": 410000})

    def test_relation(self):
        self.assertAlmostEqual(br.relation(200.0, [100.0, 50.0], False), 4.0)   # coste: contra el menor
        self.assertAlmostEqual(br.relation(50.0, [100.0, 200.0], True), 4.0)    # MB/s: contra el mayor
        self.assertIsNone(br.relation(None, [1.0], False))
        self.assertIsNone(br.relation(1.0, [None], False))

    def test_format_relation(self):
        self.assertEqual(br._fmt_relation(0.05), "×0.05")
        self.assertEqual(br._fmt_relation(4.84), "×4.8")
        self.assertEqual(br._fmt_relation(149253.7), "×149254")
        self.assertEqual(br._fmt_relation(None), "—")

    def test_format(self):
        self.assertEqual(br._fmt(108.7, "ns"), "108.7 ns")
        self.assertEqual(br._fmt(21197.4, "ns"), "21.2 µs")
        self.assertEqual(br._fmt(85.9, "us"), "85.9 µs")
        self.assertEqual(br._fmt(12500.0, "us"), "12.5 ms")
        self.assertEqual(br._fmt(9390.9, "ns"), "9.4 µs")
        self.assertEqual(br._fmt(1526.9, "us"), "1.5 ms")
        self.assertEqual(br._fmt(None, "ns"), "—")

    def test_table(self):
        res = [
            {"system": "portix", "title": "Portix", "boot_s": 40.0, "meminfo": {"MemAvailable": 409600},
             "bench": br.analyze_bench(OUTPUT)},
            {"system": "alpine", "title": "Alpine 3.25", "boot_s": 16.0, "meminfo": {"MemAvailable": 450560},
             "bench": br.analyze_bench(OUTPUT.replace("85.9", "42.95"))},
        ]
        res[0]["info"] = br.analyze_info(OUTPUT)
        res[1]["info"] = {"clock_res_ns": 1, "clock_step_ns": 40, "cpus": 2}
        t = br.table_markdown(res)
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
            {"system": "portix", "title": "Portix", "bench": br.analyze_bench(OUTPUT)},
            {"system": "portix-no-traces", "title": "Portix sin trazas",
             "bench": br.analyze_bench(OUTPUT.replace("85.9", "8.59"))},
            {"system": "alpine", "title": "Alpine 3.25", "bench": br.analyze_bench(OUTPUT.replace("85.9", "42.95"))},
        ]
        t = br.table_markdown(res)
        self.assertIn("| Medida | Portix | Portix sin trazas | Alpine 3.25 | Portix / mejor Linux"
                      " | Portix sin trazas / mejor Linux |", t)
        self.assertIn("| `fork` + `_exit` + `waitpid` | 85.9 µs | 8.6 µs | 43.0 µs | ×2.0 | ×0.20 |", t)
        self.assertEqual(len({l.count("|") for l in t.strip().splitlines()}), 1)

    def test_table_portix_only(self):
        t = br.table_markdown([{"system": "portix", "title": "Portix", "bench": br.analyze_bench(OUTPUT)},
                               {"system": "portix-no-traces", "title": "Portix sin trazas", "bench": {}}])
        self.assertIn("| Medida | Portix | Portix sin trazas |\n", t)
        self.assertEqual(len({l.count("|") for l in t.strip().splitlines()}), 1)

    def test_measures_match_px_bench(self):
        with open(lb.SOURCE, encoding="utf-8") as f:
            source = f.read()
        for key, _, _ in br.MEASUREMENTS:
            self.assertIn(f'"{key}"', source, key)


class _AliveProcess:
    def poll(self):
        return None


def _fake_vm(text=b""):
    """Una VM sin QEMU: sólo lo que usa VM.esperar."""
    import threading
    vm = object.__new__(lb.VM)
    vm.buf, vm.lock, vm.p = bytearray(text), threading.Lock(), _AliveProcess()
    return vm


class T220(unittest.TestCase):
    """[T-220] La línea base no puede colgarse esperando una marca que nunca llega."""

    def tearDown(self):
        lb.LIMIT_END = None

    def test_wait_any_of_several_marks(self):
        # px-bench sale al primer fallo con BENCH-ERROR: esperar sólo BENCH-END
        # colgaba la medida de Portix una hora (3600 s) en la CI.
        vm = _fake_vm(b"BENCH fork_wait ...\nBENCH-ERROR execve errno=127\n")
        t0 = lb.time.monotonic()
        self.assertTrue(vm.wait(("BENCH-END", "BENCH-ERROR"), 0, 30))
        self.assertLess(lb.time.monotonic() - t0, 1)
        self.assertFalse(vm.wait("BENCH-END", 0, 0.1))

    def test_wait_respects_limit_global(self):
        vm = _fake_vm()
        lb.LIMIT_END = lb.time.monotonic() + 0.3
        t0 = lb.time.monotonic()
        self.assertFalse(vm.wait("BENCH-END", 0, 3600))
        self.assertLess(lb.time.monotonic() - t0, 2)
        self.assertTrue(lb.exhausted_time())

    def test_without_limit_no_exhausts(self):
        self.assertFalse(lb.exhausted_time())

    def test_table_with_system_without_measure(self):
        t = br.table_markdown([
            {"system": "portix", "title": "Portix", "bench": br.analyze_bench(OUTPUT)},
            {"system": "alpine", "error": "sin medir: límite global de 1800 s agotado"}])
        self.assertIn("| `fork` + `_exit` + `waitpid` | 85.9 µs |", t)
        self.assertEqual(len({l.count("|") for l in t.strip().splitlines()}), 1)

    def test_summary_ci_gives_error_visible(self):
        import contextlib
        import io
        data = {"acceleration": "kvm", "qemu": "QEMU", "host_cpu": "x", "px_bench_sha256": "0" * 64,
                 "ms": 300, "reps": 5,
                 "results": [{"system": "alpine", "error": "sin medir: límite global de 1800 s agotado"}]}
        output = io.StringIO()
        old = os.environ.pop("GITHUB_STEP_SUMMARY", None)
        try:
            with contextlib.redirect_stdout(output):
                lb.summary_ci(data, "| Medida | Alpine |\n|---|---|\n")
        finally:
            if old is not None:
                os.environ["GITHUB_STEP_SUMMARY"] = old
        self.assertIn("::error title=baseline alpine::sin medir: límite global", output.getvalue())
        self.assertNotIn("::warning", output.getvalue())

    def test_error_of_several_lines_is_single_annotation(self):
        import contextlib
        import io
        data = {"acceleration": "kvm", "qemu": "QEMU", "host_cpu": "x", "px_bench_sha256": "0" * 64,
                 "ms": 300, "reps": 5,
                 "results": [{"system": "portix", "error": "px-bench no terminó: a\r\nBENCH-ERROR x 100%\n"}]}
        output = io.StringIO()
        old = os.environ.pop("GITHUB_STEP_SUMMARY", None)
        try:
            with contextlib.redirect_stdout(output):
                lb.summary_ci(data, "")
        finally:
            if old is not None:
                os.environ["GITHUB_STEP_SUMMARY"] = old
        line = [l for l in output.getvalue().splitlines() if l.startswith("::error")]
        self.assertEqual(line, ["::error title=baseline portix::px-bench no terminó: a%0ABENCH-ERROR x 100%25%0A"])

    def test_portix_grants_exec_permission_to_px_bench(self):
        # curl guarda 0644 y execve exige +x desde T-189: sin el chmod, fork+execve falla.
        with open(lb.__file__, encoding="utf-8") as f:
            source = f.read()
        self.assertIn('console("run chmod 755 /root/px-bench"', source)
        self.assertLess(source.index("run chmod 755 /root/px-bench"),
                        source.index('f"run /root/px-bench /root {ms} {reps}"'))

    def test_linux_searches_disk_by_its_label(self):
        # sda/sdb no son estables (sondeo en paralelo): Debian montó su raíz como sdb1.
        with open(lb.__file__, encoding="utf-8") as f:
            source = f.read()
        self.assertIn("findfs LABEL=BENCH", source)
        self.assertIn('"-L", "BENCH"', source)


if __name__ == "__main__":
    unittest.main()
