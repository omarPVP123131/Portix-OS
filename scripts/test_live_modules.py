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
import sys
import unittest

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
KERNEL = os.path.join(ROOT, "kernel", "src")
sys.path.insert(0, os.path.join(ROOT, "scripts"))
import posix_suite_sources  # noqa: E402  [T-270] test_posix partido en módulos

# Se usan sin nombrar el módulo desde fuera: por un rasgo o desde su directorio.
WITHOUT_ALLOWED_REFERENCE = {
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


def _sources():
    sources = {}
    for d, _, fs in os.walk(KERNEL):
        for f in fs:
            if f.endswith(".rs"):
                path = os.path.join(d, f)
                with open(path, encoding="utf-8", errors="replace") as h:
                    sources[path] = h.read()
    return sources


class AliveModules(unittest.TestCase):
    def test_each_module_has_who_use(self):
        sources = _sources()
        orphans = []
        for path in sorted(sources):
            rel = os.path.relpath(path, KERNEL).replace(os.sep, "/")
            if rel == "main.rs" or rel in WITHOUT_ALLOWED_REFERENCE:
                continue
            base = os.path.basename(path)[:-3]
            module = os.path.basename(os.path.dirname(path)) if base == "mod" else base
            scope = os.path.dirname(path) + os.sep if base == "mod" else path
            patron = re.compile(r"\b%s::|use [^;]*\b%s\b" % (re.escape(module), re.escape(module)))
            used = any(patron.search(s) for r, s in sources.items()
                        if not (r == scope or r.startswith(scope)))
            if not used:
                orphans.append(rel)
        self.assertEqual(orphans, [], "módulos que se compilan y no usa nadie (T-151): %s" % orphans)

    def test_none_header_promises_stack_gpu_that_no_exists(self):
        with open(os.path.join(KERNEL, "drivers", "gpu", "mod.rs"), encoding="utf-8") as h:
            cab = h.read()
        for promise in ("TTM", "GEM", "Anillos DMA", "Vallas"):
            self.assertNotIn(promise, cab)


class HonestAudio(unittest.TestCase):
    def setUp(self):
        self.tp = posix_suite_sources.text()
        with open(os.path.join(KERNEL, "drivers", "audio", "mod.rs"), encoding="utf-8") as h:
            self.audio = h.read()

    def _block(self, n):
        i = self.tp.index("// %d. " % n)
        end = re.compile(r"\n\s*// \d+\. ").search(self.tp, i + 1)
        return self.tp[i:end.start() if end else len(self.tp)]

    @staticmethod
    def _printed(code):
        """Solo lo que se imprime: los comentarios pueden citar el texto viejo."""
        return "\n".join(re.findall(r'(?:println!|write_str)\(\s*"([^"]*)"', code))

    def test_tests_of_dsp_no_say_dma(self):
        for n in (2692, 2693, 2723):
            b = self._printed(self._block(n)).lower()
            self.assertNotIn("dma", b, "TEST %d" % n)
            self.assertNotIn("44.1khz", b, "TEST %d" % n)

    def test_2723_no_approves_if_dsp_fails(self):
        b = self._block(2723)
        self.assertNotIn("unwrap_or(128)", b)
        self.assertNotRegex(b, r"else\s*\{\s*128\s*\}")

    def test_boot_no_announces_that_no_exists(self):
        printed = self._printed(self.audio)
        self.assertIn("[AUDIO]", printed)
        self.assertNotIn("pcmC0D0p", printed)
        self.assertNotIn("sintetizador", printed.lower())


if __name__ == "__main__":
    unittest.main()
