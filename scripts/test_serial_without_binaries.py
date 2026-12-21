#!/usr/bin/env python3
"""Guardian de T-045: la consola serie solo debe transportar texto.

Contexto del ticket
-------------------
T-045 midio que el 88,7 % de los bytes de una corrida de `dbg_probe` eran
`0x00`, con bloques de una pagina entera de ceros y punteros de pila
`0x7effffff...`. En las suites completas el ruido era menor pero constante
(1,486 % y 1,740 % de bytes no imprimibles sobre 7,2-7,5 MB de serie).

Consecuencia: cualquier comprobacion que busque una cadena con digitos puede
fallar aunque el sistema haya hecho lo correcto, porque los bytes crudos se
mezclan con el texto. La observabilidad es la base de todas las demas pruebas.

Que vigila este fichero
-----------------------
Estas pruebas son *estaticas* (no arrancan QEMU) y cubren las dos formas en
que el defecto puede volver:

1. Un punto de escritura nuevo que mande memoria cruda al puerto serie sin
   codificar (el `write_bytes_raw` de `serial.rs` y sus llamadores).
2. Que se pierda alguna de las salvaguardas que hoy lo impiden: el aviso
   `[SERIE-BULTO]` para escrituras >= 256 B, el limite de tamano del hexdump,
   o la sustitucion por `.` de los bytes no imprimibles.

La medicion real sobre la serie capturada de una pasada completa vive en
`test_measurement_serial_real`, que se omite si no hay captura disponible (las
capturas no se versionan: pesan megabytes).
"""

from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parents[1]
SERIAL = ROOT / "kernel/src/drivers/serial.rs"
DEBUG_CMD = ROOT / "kernel/src/console/terminal/commands/debug.rs"

# Bytes de control que SI son legitimas en la consola: tab, LF, CR (y ESC de
# las secuencias de color que el runner interpreta). Todo lo demas es ruido.
LEGITIMATE_CONTROL = {0x09, 0x0A, 0x0D, 0x1B}


class TransportSafeguards(unittest.TestCase):
    """La consola no debe tener una puerta abierta a memoria cruda."""

    @classmethod
    def setUpClass(cls):
        cls.serial = SERIAL.read_text(encoding="utf-8", errors="replace")
        cls.debug = DEBUG_CMD.read_text(encoding="utf-8", errors="replace")

    def test_write_bytes_raw_warns_of_dumps_large(self):
        """[T-045] Una escritura >= 256 B deja rastro con tamano, pid y linea.

        Sin este aviso, localizar quien inunda la consola vuelve a ser una
        caceria como la que costo este ticket.
        """
        self.assertIn(
            "SERIE-BULTO", self.serial,
            "desaparecio el aviso [SERIE-BULTO] que identifica los volcados",
        )
        self.assertIn(
            "s.len() >= 256", self.serial,
            "el umbral de aviso de write_bytes_raw ya no es 256 B",
        )

    def test_hexdump_encodes_and_bounds_read(self):
        """[T-045] El hexdump del depurador sale codificado y con tope.

        Debe imprimir nibbles hexadecimales y sustituir lo no imprimible por
        '.', nunca volcar bytes crudos. `count` esta acotado a 256.
        """
        self.assertIn("as_bytes", self.debug)  # hay una ruta de codificacion
        # cada byte se imprime como dos nibbles desde la tabla hexadecimal
        self.assertRegex(
            self.debug, r"b\"0123456789ABCDEF\"",
            "el hexdump ya no usa la tabla hexadecimal (¿volcado crudo?)",
        )
        # tope explicito del numero de bytes por volcado
        self.assertRegex(
            self.debug, r"\.min\(256\)",
            "el hexdump perdio el tope de 256 bytes por volcado",
        )
        # los no imprimibles se sustituyen, no se escriben tal cual
        self.assertRegex(
            self.debug, r"\[b'\.'; 16\]",
            "ya no se prepara el relleno '.' para bytes no imprimibles",
        )

    def test_no_there_is_loop_that_writes_memory_raw_to_serial(self):
        """[T-045] Ningun modulo vuelca memoria cruda byte a byte a la serie.

        El patron del defecto era `for … { serial::write_byte(buf[i]) }` sobre
        un buffer del llamador: asi `sendfile` a stdout inundaba la consola con
        ceros y punteros. La forma correcta es `serial::write_bytes_text(..)`,
        que sanea lo no imprimible; esta prueba acepta esa y ninguna otra.
        """
        suspicious = []
        for path in (ROOT / "kernel/src").rglob("*.rs"):
            if path.name == "serial.rs":
                continue
            text = path.read_text(encoding="utf-8", errors="replace")
            for m in re.finditer(
                r"for\s+[^\n{]*\bin\b[^\n{]*\{\s*\n\s*[^\n]*serial::write_byte\(",
                text,
            ):
                line = text[: m.start()].count("\n") + 1
                # La unica forma admitida es delegar en el saneador de texto.
                fragment = text[m.start(): m.start() + 400]
                if "write_bytes_text" in fragment:
                    continue
                suspicious.append(f"{path.relative_to(ROOT)}:{line}")
        self.assertEqual(
            suspicious, [],
            "escritura byte a byte sobre algo iterable en la consola: "
            + ", ".join(suspicious[:6]),
        )


class ProbesOfUserNoDumpZeros(unittest.TestCase):
    """[T-045] Las sondas de usuario tampoco deben escribir binario a stdout."""

    def test_portix_fuzz_no_writes_buffer_to_zero(self):
        """`portix-fuzz` hacia `sys_write(fd, scratch)` con `fd` pseudoaleatorio.

        Con `scratch` a cero, cuando el LFSR elegia stdout (fd 1) volcaba 32
        ceros: los 40 NUL medidos en la captura de la suite completa. El
        buffer debe ser texto inocuo.
        """
        source = (ROOT / "userland/bin/portix-fuzz/src/main.rs").read_text(
            encoding="utf-8", errors="replace"
        )
        self.assertNotIn(
            "let mut scratch = [0u8; 32];", source,
            "portix-fuzz volvio a preparar un buffer a cero para escribir a "
            "un fd pseudoaleatorio: inundara la consola de NUL",
        )
        self.assertRegex(
            source, r"let mut scratch = \[b'\w'; 32\];",
            "el buffer de escritura de portix-fuzz ya no es texto inocuo",
        )


class MeasurementRealSerial(unittest.TestCase):
    """Mide una captura real de la serie, si hay alguna disponible."""

    CANDIDATES = (
        ROOT / "build/headless_serial.log",
        Path("/home/user/serial_integro.log"),
    )

    def _capture(self):
        for c in self.CANDIDATES:
            if c.exists() and c.stat().st_size > 100_000:
                return c
        return None

    def test_measurement_serial_real(self):
        path = self._capture()
        if path is None:
            self.skipTest("no hay captura de serie disponible en esta maquina")
        data = path.read_bytes()
        total = len(data)
        # Un mensaje puede CITAR el byte NUL como texto: la secuencia
        # `\\x00` (cuatro caracteres legibles) es correcta y no es ruido.
        # Se descarta antes de contar para no confundirla con memoria cruda.
        clean = data.replace(b"\\x00", b"    ")
        noise = sum(
            1 for b in clean if b < 0x20 and b not in LEGITIMATE_CONTROL
        )
        zeros = clean.count(b"\x00")
        ratio = 100.0 * noise / total if total else 0.0
        # El ticket midio 1,486 % y 1,740 % en las suites con ruido y 88,7 %
        # en dbg_probe. Una pasada sana debe estar muy por debajo del 0,5 %.
        self.assertEqual(
            zeros, 0,
            f"{zeros} bytes NUL en {path.name}: la consola volvio a "
            "transportar memoria cruda",
        )
        self.assertLess(
            ratio, 0.5,
            f"{noise} bytes de control no legitimos ({ratio:.3f} %) "
            f"sobre {total} en {path.name}; "
            "T-045 medía 1,486-1,740 % cuando estaba abierto",
        )
        print(
            f"\n    [T-045] {path.name}: {total/1048576:.2f} MB, "
            f"ruido real {noise} ({ratio:.4f} %), NUL {zeros}"
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)
