#!/usr/bin/env python3
"""[T-151] Ningún módulo del núcleo se compila sin que nadie lo llame, y las
pruebas de /dev/dsp no prometen más de lo que comprueban.

Antes de T-151 había 12 módulos (3235 líneas) que se compilaban y no llamaba
nadie: Wi-Fi 7, ext4, tmpfs con cuotas, ISO 9660, TLS 1.3 del núcleo,
cortafuegos… La ficha de cada uno prometía soporte. Inventario en
docs/evidencias/t151/inventario.md.
"""
import os
import re
import unittest

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
NUCLEO = os.path.join(RAIZ, "kernel", "src")
TEST_POSIX = os.path.join(RAIZ, "userland", "bin", "test_posix", "src", "main.rs")

# Se usan sin nombrar el módulo desde fuera: por un rasgo o desde su directorio.
SIN_REFERENCIA_PERMITIDOS = {
    "fs/ramfs_adapter.rs",            # impl FileSystem (vfs lo usa por el rasgo)
    "graphics/driver/mod.rs",         # vacío; el módulo vive en sus hijos
    "graphics/render/mod.rs",
    "arch/isr_handlers/faults.rs",    # T-262: manejadores #[no_mangle] que llama arch/isr.asm
    "arch/isr_handlers/page_fault.rs",
    "drivers/bus/xhci/bulk.rs",       # T-263: métodos de `XhciController`; se usan por el tipo
    "drivers/bus/xhci/control.rs",
    "drivers/bus/xhci/init.rs",
    "drivers/storage/ahci/controller.rs", # T-263: métodos de `AhciController`; se usan por el tipo
    "drivers/storage/fat32/volume.rs", # T-263: métodos de `Fat32Volume`; se usan por el tipo
    "drivers/storage/nvme/init.rs",   # T-263: métodos de `NvmeControllerState`; se usan por el tipo
    "fs/ext2/block_io.rs",            # T-264: métodos de `Ext2`; se usan por el tipo
    "fs/ext2/dirs.rs",
    "fs/ext2/inodes.rs",
    "fs/ext2/vfs_impl.rs",            # T-264: impl FileSystem (vfs lo usa por el rasgo)
    "net/tcp/connection.rs",          # T-265: métodos de `TcpConnection`; se usan por el tipo
    "graphics/driver/framebuffer/draw.rs", # T-266: métodos de `Framebuffer`; se usan por el tipo
}


def _fuentes():
    fuentes = {}
    for d, _, fs in os.walk(NUCLEO):
        for f in fs:
            if f.endswith(".rs"):
                ruta = os.path.join(d, f)
                with open(ruta, encoding="utf-8", errors="replace") as h:
                    fuentes[ruta] = h.read()
    return fuentes


class ModulosVivos(unittest.TestCase):
    def test_cada_modulo_tiene_quien_lo_use(self):
        fuentes = _fuentes()
        huerfanos = []
        for ruta in sorted(fuentes):
            rel = os.path.relpath(ruta, NUCLEO).replace(os.sep, "/")
            if rel == "main.rs" or rel in SIN_REFERENCIA_PERMITIDOS:
                continue
            base = os.path.basename(ruta)[:-3]
            modulo = os.path.basename(os.path.dirname(ruta)) if base == "mod" else base
            alcance = os.path.dirname(ruta) + os.sep if base == "mod" else ruta
            patron = re.compile(r"\b%s::|use [^;]*\b%s\b" % (re.escape(modulo), re.escape(modulo)))
            usado = any(patron.search(s) for r, s in fuentes.items()
                        if not (r == alcance or r.startswith(alcance)))
            if not usado:
                huerfanos.append(rel)
        self.assertEqual(huerfanos, [], "módulos que se compilan y no usa nadie (T-151): %s" % huerfanos)

    def test_ninguna_cabecera_promete_la_pila_gpu_que_no_existe(self):
        with open(os.path.join(NUCLEO, "drivers", "gpu", "mod.rs"), encoding="utf-8") as h:
            cab = h.read()
        for promesa in ("TTM", "GEM", "Anillos DMA", "Vallas"):
            self.assertNotIn(promesa, cab)


class AudioHonesto(unittest.TestCase):
    def setUp(self):
        with open(TEST_POSIX, encoding="utf-8", errors="replace") as h:
            self.tp = h.read()
        with open(os.path.join(NUCLEO, "drivers", "audio", "mod.rs"), encoding="utf-8") as h:
            self.audio = h.read()

    def _bloque(self, n):
        i = self.tp.index("// %d. " % n)
        fin = re.compile(r"\n\s*// \d+\. ").search(self.tp, i + 1)
        return self.tp[i:fin.start() if fin else len(self.tp)]

    @staticmethod
    def _impreso(codigo):
        """Solo lo que se imprime: los comentarios pueden citar el texto viejo."""
        return "\n".join(re.findall(r'(?:println!|write_str)\(\s*"([^"]*)"', codigo))

    def test_las_pruebas_de_dsp_no_dicen_dma(self):
        for n in (2692, 2693, 2723):
            b = self._impreso(self._bloque(n)).lower()
            self.assertNotIn("dma", b, "TEST %d" % n)
            self.assertNotIn("44.1khz", b, "TEST %d" % n)

    def test_2723_no_aprueba_si_dsp_falla(self):
        b = self._bloque(2723)
        self.assertNotIn("unwrap_or(128)", b)
        self.assertNotRegex(b, r"else\s*\{\s*128\s*\}")

    def test_el_arranque_no_anuncia_lo_que_no_existe(self):
        impreso = self._impreso(self.audio)
        self.assertIn("[AUDIO]", impreso)
        self.assertNotIn("pcmC0D0p", impreso)
        self.assertNotIn("sintetizador", impreso.lower())


if __name__ == "__main__":
    unittest.main()
