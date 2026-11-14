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
`test_medicion_serie_real`, que se omite si no hay captura disponible (las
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
CONTROL_LEGITIMO = {0x09, 0x0A, 0x0D, 0x1B}


class SalvaguardasDelTransporte(unittest.TestCase):
    """La consola no debe tener una puerta abierta a memoria cruda."""

    @classmethod
    def setUpClass(cls):
        cls.serial = SERIAL.read_text(encoding="utf-8", errors="replace")
        cls.debug = DEBUG_CMD.read_text(encoding="utf-8", errors="replace")

    def test_write_bytes_raw_avisa_de_los_volcados_grandes(self):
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

    def test_hexdump_codifica_y_acota_la_lectura(self):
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

    def test_no_hay_bucle_que_escriba_memoria_cruda_a_la_serie(self):
        """[T-045] Ningun modulo vuelca memoria cruda byte a byte a la serie.

        El patron del defecto era `for … { serial::write_byte(buf[i]) }` sobre
        un buffer del llamador: asi `sendfile` a stdout inundaba la consola con
        ceros y punteros. La forma correcta es `serial::write_bytes_texto(..)`,
        que sanea lo no imprimible; esta prueba acepta esa y ninguna otra.
        """
        sospechosos = []
        for ruta in (ROOT / "kernel/src").rglob("*.rs"):
            if ruta.name == "serial.rs":
                continue
            texto = ruta.read_text(encoding="utf-8", errors="replace")
            for m in re.finditer(
                r"for\s+[^\n{]*\bin\b[^\n{]*\{\s*\n\s*[^\n]*serial::write_byte\(",
                texto,
            ):
                linea = texto[: m.start()].count("\n") + 1
                # La unica forma admitida es delegar en el saneador de texto.
                fragmento = texto[m.start(): m.start() + 400]
                if "write_bytes_texto" in fragmento:
                    continue
                sospechosos.append(f"{ruta.relative_to(ROOT)}:{linea}")
        self.assertEqual(
            sospechosos, [],
            "escritura byte a byte sobre algo iterable en la consola: "
            + ", ".join(sospechosos[:6]),
        )


class SondasDeUsuarioNoVuelcanCeros(unittest.TestCase):
    """[T-045] Las sondas de usuario tampoco deben escribir binario a stdout."""

    def test_portix_fuzz_no_escribe_un_buffer_a_cero(self):
        """`portix-fuzz` hacia `sys_write(fd, scratch)` con `fd` pseudoaleatorio.

        Con `scratch` a cero, cuando el LFSR elegia stdout (fd 1) volcaba 32
        ceros: los 40 NUL medidos en la captura de la suite completa. El
        buffer debe ser texto inocuo.
        """
        fuente = (ROOT / "userland/bin/portix-fuzz/src/main.rs").read_text(
            encoding="utf-8", errors="replace"
        )
        self.assertNotIn(
            "let mut scratch = [0u8; 32];", fuente,
            "portix-fuzz volvio a preparar un buffer a cero para escribir a "
            "un fd pseudoaleatorio: inundara la consola de NUL",
        )
        self.assertRegex(
            fuente, r"let mut scratch = \[b'\w'; 32\];",
            "el buffer de escritura de portix-fuzz ya no es texto inocuo",
        )


class MedicionSerieReal(unittest.TestCase):
    """Mide una captura real de la serie, si hay alguna disponible."""

    CANDIDATAS = (
        ROOT / "build/headless_serial.log",
        Path("/home/user/serial_integro.log"),
    )

    def _captura(self):
        for c in self.CANDIDATAS:
            if c.exists() and c.stat().st_size > 100_000:
                return c
        return None

    def test_medicion_serie_real(self):
        ruta = self._captura()
        if ruta is None:
            self.skipTest("no hay captura de serie disponible en esta maquina")
        datos = ruta.read_bytes()
        total = len(datos)
        # Un mensaje puede CITAR el byte NUL como texto: la secuencia
        # `\\x00` (cuatro caracteres legibles) es correcta y no es ruido.
        # Se descarta antes de contar para no confundirla con memoria cruda.
        limpio = datos.replace(b"\\x00", b"    ")
        ruido = sum(
            1 for b in limpio if b < 0x20 and b not in CONTROL_LEGITIMO
        )
        ceros = limpio.count(b"\x00")
        proporcion = 100.0 * ruido / total if total else 0.0
        # El ticket midio 1,486 % y 1,740 % en las suites con ruido y 88,7 %
        # en dbg_probe. Una pasada sana debe estar muy por debajo del 0,5 %.
        self.assertEqual(
            ceros, 0,
            f"{ceros} bytes NUL en {ruta.name}: la consola volvio a "
            "transportar memoria cruda",
        )
        self.assertLess(
            proporcion, 0.5,
            f"{ruido} bytes de control no legitimos ({proporcion:.3f} %) "
            f"sobre {total} en {ruta.name}; "
            "T-045 medía 1,486-1,740 % cuando estaba abierto",
        )
        print(
            f"\n    [T-045] {ruta.name}: {total/1048576:.2f} MB, "
            f"ruido real {ruido} ({proporcion:.4f} %), NUL {ceros}"
        )


if __name__ == "__main__":
    unittest.main(verbosity=2)
