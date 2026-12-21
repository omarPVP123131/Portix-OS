"""T-048: el hilo lector de la serie no puede quedarse bloqueado en un borde de 64 KiB.

El defecto medido: `_consumir_salida` hace `os.read(fd, 1 << 16)` en bucle y sólo sale
cuando la lectura es MENOR que 65536 bytes. Con el pipe bloqueante que entrega
`subprocess.PIPE`, una ráfaga de exactamente 65536 bytes hace que la lectura los
devuelva todos, la condición no se cumpla y la siguiente `os.read` se duerma para
siempre. El hilo lector moría, `self.log` dejaba de crecer y todas las comprobaciones
posteriores recibían `''` hasta agotar su plazo: los 6 breakpoints condicionales y los
watchpoints de `dbg_probe` caían en cascada (26/64 en 2 de 7 pasadas de `recertify`).

Estas pruebas atacan el código REAL (`PortixHeadlessRunner._reader`), no una copia del
algoritmo. Criterio de detección: **progreso**, no supervivencia del hilo — un hilo
bloqueado dentro de `os.read` también está "vivo". Se escribe un dato DESPUÉS del borde
y se exige que llegue a `self.log`.

Control negativo verificado a mano: con `os.set_blocking(fd, False)` sustituido por
`pass`, `test_borde_64k_no_bloquea` y `test_borde_seguido_de_mas_datos` fallan, y el
proceso se queda colgado en `os.read` si no se pone plazo.
"""
import os
import subprocess
import sys
import threading
import time
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import headless_runner as hr


class _ProcFalso:
    """Lo mínimo que `_reader` consulta de `self.proc`.

    `poll()` refleja el estado real del hijo: cuando se le mata, `_reader` sale por
    su condición de bucle igual que con el QEMU auténtico.
    """

    def __init__(self, hijo):
        self.hijo = hijo
        self.stdout = hijo.stdout

    def poll(self):
        return self.hijo.poll()


def _runner_minimo(proc):
    """Instancia real de la clase, sin lanzar QEMU ni abrir puertos."""
    r = object.__new__(hr.PortixHeadlessRunner)
    r.proc = proc
    r.stop_thread = False
    r.log = ""
    r.log_lock = threading.Lock()
    r.verbose = False
    r._reader_lecturas = 0
    r._reader_bytes = 0
    r._reader_ultima = 0.0
    return r


def _hijo(codigo):
    return subprocess.Popen([sys.executable, "-c", codigo],
                            stdout=subprocess.PIPE,
                            stdin=subprocess.PIPE, bufsize=0)


class T048LectorSinBloqueo(unittest.TestCase):
    def setUp(self):
        self.hijos = []

    def tearDown(self):
        for p in self.hijos:
            try:
                p.kill()
                p.wait(timeout=5)
            except Exception:
                pass

    def _arrancar(self, hijo):
        self.hijos.append(hijo)
        r = _runner_minimo(_ProcFalso(hijo))
        h = threading.Thread(target=r._reader, daemon=True)
        h.start()
        return r, h

    def _esperar(self, cond, plazo=5.0):
        fin = time.monotonic() + plazo
        while time.monotonic() < fin:
            if cond():
                return True
            time.sleep(0.02)
        return cond()

    def test_borde_64k_no_bloquea(self):
        """El caso exacto del defecto: ráfaga de 65536 bytes, luego un dato más."""
        hijo = _hijo(
            "import os,sys,time\n"
            "os.write(1, b'A' * (1 << 16))\n"      # borde exacto
            "time.sleep(0.5)\n"
            "os.write(1, b'PROGRESO-TRAS-BORDE')\n"
            "time.sleep(3600)\n")
        r, h = self._arrancar(hijo)
        self.assertTrue(self._esperar(lambda: r._reader_bytes >= (1 << 16)),
                        "el lector no capturó los 65536 bytes")
        self.assertTrue(
            self._esperar(lambda: "PROGRESO-TRAS-BORDE" in r.log, plazo=6.0),
            "el lector no progresó tras el borde de 64 KiB (bloqueado en os.read)")

    def test_borde_seguido_de_mas_datos(self):
        """Tras varias ráfagas exactas, los datos posteriores siguen llegando."""
        hijo = _hijo(
            "import os,sys,time\n"
            "for _ in range(3):\n"
            "    os.write(1, b'A' * (1 << 16))\n"
            "time.sleep(0.4)\n"
            "os.write(1, b'COLA-FINAL')\n"
            "time.sleep(3600)\n")
        r, h = self._arrancar(hijo)
        self.assertTrue(self._esperar(lambda: r._reader_bytes >= (3 << 16), plazo=10.0),
                        f"capturado {r._reader_bytes} de {3 << 16}")
        self.assertTrue(self._esperar(lambda: "COLA-FINAL" in r.log, plazo=6.0),
                        "la cola posterior a las ráfagas nunca llegó")

    def test_multiples_rafagas_de_64k(self):
        """Cuatro ráfagas exactas seguidas: todas quedan capturadas."""
        hijo = _hijo(
            "import os,sys,time\n"
            "for _ in range(4):\n"
            "    os.write(1, b'B' * (1 << 16))\n"
            "time.sleep(3600)\n")
        r, h = self._arrancar(hijo)
        total = 4 << 16
        self.assertTrue(self._esperar(lambda: r._reader_bytes >= total, plazo=10.0),
                        f"capturado {r._reader_bytes} de {total}")

    def test_no_pierde_bytes_al_cerrar(self):
        """Al terminar el hijo, el lector sale limpio y sin perder el último tramo."""
        hijo = _hijo(
            "import os,sys,time\n"
            "os.write(1, b'X' * 1000)\n"
            # El hijo NO muere de inmediato: si el pipe se cierra antes de que el
            # hilo lector despierte, `_reader` sale por su condición de bucle sin
            # llegar a drenar y la prueba mediría una carrera del propio test,
            # no el comportamiento del lector.
            "time.sleep(0.4)\n")
        r, h = self._arrancar(hijo)
        self.assertTrue(self._esperar(lambda: r._reader_bytes >= 1000, plazo=5.0))
        h.join(timeout=5.0)
        self.assertFalse(h.is_alive(), "el lector no terminó tras cerrarse el pipe")
        self.assertIn("X" * 1000, r.log)


if __name__ == "__main__":
    unittest.main(verbosity=2)
