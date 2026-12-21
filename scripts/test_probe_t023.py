#!/usr/bin/env python3
"""Controles estáticos y de parsing para T-023 (sin sustituir QEMU)."""
import unittest
from pathlib import Path

if __package__:
    from . import rust_source
    from .headless.source import suite_source
    from .probe_t023_traces import conteos, valor_nodo
else:
    import rust_source
    from headless.source import suite_source
    from probe_t023_traces import conteos, valor_nodo

ROOT = Path(__file__).resolve().parents[1]


class SondaT023(unittest.TestCase):
    def test_conteos_distingue_las_tres_familias(self):
        texto = "[SYS] A\n[RAMFS] B\nSCHED: C\n[SYS] D\n[PROCFS] no\n"
        self.assertEqual(conteos(texto), {"[SYS]": 2, "[RAMFS]": 1, "SCHED:": 1})

    def test_valor_nodo_exige_linea_independiente(self):
        self.assertEqual(valor_nodo("cat /proc/sys/portix/serial_trace\r\n0\r\nT023\r\n"), "0")
        self.assertEqual(valor_nodo("cat nodo\r\r\n0\r\r\n"), "0")
        self.assertEqual(valor_nodo("prompt$ echo 1\r\n1\r\n"), "1")
        self.assertIsNone(valor_nodo("echo 1\r\nno existe\r\n"))
        self.assertIsNone(valor_nodo("10\r\n"))

    def test_todos_los_emisores_tienen_guarda(self):
        archivos = (
            "kernel/src/syscall/mod.rs",
            "kernel/src/drivers/storage/ramfs.rs",
            "kernel/src/process/scheduler.rs",
        )
        hallados = 0
        # T-261 y T-076: el planificador y `syscall/` están partidos; se recorren también sus submódulos.
        rutas = [f for rel in archivos for f in rust_source.module_files(ROOT / rel)]
        for ruta in rutas:
            rel = ruta.relative_to(ROOT).as_posix()
            lineas = ruta.read_text(encoding="utf-8").splitlines()
            for i, linea in enumerate(lineas):
                # serial::line: trazas de una sola escritura (2.2.0-alpha.19).
                if "serial::write_str" not in linea and "serial::line(" not in linea:
                    continue
                if not any(p in linea for p in ("[SYS]", "[RAMFS]", "SCHED:")):
                    continue
                hallados += 1
                contexto = "\n".join(lineas[max(0, i - 7):i + 1])
                self.assertIn("trace_enabled", contexto, f"emisor sin guarda: {rel}:{i + 1}")
        self.assertGreaterEqual(hallados, 39)

    def test_nodo_runtime_es_legible_y_escribible(self):
        procfs = (ROOT / "kernel/src/drivers/storage/procfs.rs").read_text(encoding="utf-8")
        syscall = rust_source.read_module(ROOT / "kernel/src/syscall/mod.rs")  # T-076: partido en submódulos
        devsuite = rust_source.read_module(ROOT / "kernel/src/system/devsuite.rs")  # T-266: partido en submódulos
        serial = (ROOT / "kernel/src/drivers/serial.rs").read_text(encoding="utf-8")
        self.assertIn('rel == "sys/portix/serial_trace"', procfs)
        self.assertIn("ProcFileType::SerialTrace => \"serial_trace\"", procfs)
        self.assertIn("process::ProcFileType::SerialTrace", syscall)
        self.assertIn('("serial_trace", "on")', devsuite)
        self.assertIn('("serial_trace", "off")', devsuite)
        self.assertIn("TRACE_ENABLED: AtomicBool = AtomicBool::new(false)", serial)

    def test_runner_acota_todos_los_consumidores_de_mmap(self):
        fuente = suite_source()
        regiones = (
            ("idx_t1b = self.get_log_len()", 'print("\\n[*] Validating T1c'),
            ("idx_tcc = self.get_log_len()", 'self.execute_and_verify("run /usr/bin/tcc -run'),
            ("idx_t010v = self.get_log_len()", "idx_t026j = self.get_log_len()"),
        )
        for inicio, fin in regiones:
            with self.subTest(region=inicio):
                i = fuente.index(inicio)
                j = fuente.index(fin, i)
                antes = fuente[:i]
                self.assertGreater(
                    antes.rfind("self.serial_trace(True)"),
                    antes.rfind("self.serial_trace(False)"),
                    f"la traza no esta activa al entrar en {inicio}",
                )
                self.assertIn(
                    "self.serial_trace(False)", fuente[i:j],
                    f"la traza no se apaga al salir de {inicio}",
                )


if __name__ == "__main__":
    unittest.main(verbosity=2)
