#!/usr/bin/env python3
# scripts/build.py — PORTIX Build System v5.3
#
# Imágenes que produce (2.1.0, en build/dist/):
#
#   portix.img         Disco único BIOS+UEFI. MBR con stage1/stage2 y kernel en
#                      LBA 68; P2 = FAT32 tipo 0xEF (ESP con BOOTX64.EFI y
#                      /PORTIX/KERNEL.BIN); P3 = raíz ext2.
#   portix.iso         Híbrida BIOS+UEFI (El Torito no-emul + entrada EFI) con
#                      la raíz en RAM (PXRDISK1). xorriso se invoca SIN
#                      -boot-info-table: la BIT (bytes 8-23 del boot image,
#                      que stage2 lee en 0x7C08-0x7C17) la escribe
#                      _parchear_bit(). Si xorriso falla, el build aborta; no
#                      hay respaldo raw.
#   portix.vdi/.vmdk   Conversión de portix.img para VirtualBox/VMware.
#   kernel.elf         Kernel con tablas de líneas (addr2line).
#
#   --persistence crea aparte build/dist/portix-persistent.img (PXPERS01) para
#   probar la persistencia de la ISO en QEMU; no forma parte de la release.
#
#   Eliminadas en 2.1.0: portix-uefi.{img,iso,vdi,vmdk}, portix-dual.img,
#   portix-ventoy-sim.img (y antes portix-vbox.iso).
#
#   Validación: QEMU (BIOS y UEFI, disco e ISO) en local y en la CI
#   (scripts/ci_arranque.py). VirtualBox y hardware físico no certificados.
#
# Heredado de v5.2:
#   [FIX-ALL-IMAGES]   main() siempre genera las cuatro imágenes.
#   [FIX-GP-DF]        ISRs con guardia valid==0 → VGA 0xB8000 fallback.
#
# El código está en scripts/builder/, un módulo por responsabilidad (T-271).
# Este fichero es el punto de entrada documentado y expone los nombres de
# todos ellos como `build.NOMBRE`, que es como lo usan las pruebas.
"""Punto de entrada de la construcción (`python3 scripts/build.py --help`)."""
import sys
import types

if __package__:
    from .builder import (config, state, common, reproducible, fat, pki, preflight, kernel, userland,
                          partitions, ext2, raw_image, iso, qemu, cli)
else:
    from builder import (config, state, common, reproducible, fat, pki, preflight, kernel, userland,
                         partitions, ext2, raw_image, iso, qemu, cli)

MODULES = (config, state, common, reproducible, fat, pki, preflight, kernel, userland,
           partitions, ext2, raw_image, iso, qemu, cli)

for _module in MODULES:
    for _name, _value in vars(_module).items():
        if not _name.startswith("__"):
            globals().setdefault(_name, _value)


class _Facade(types.ModuleType):
    """Asignar `build.NOMBRE` cambia también ese nombre en cada módulo de builder que lo comparte.

    Así `mock.patch.object(build, "log", …)` sigue alcanzando a todas las funciones que llaman a
    `log`, aunque cada módulo lo haya importado por su cuenta, y al salir lo restaura en todos.
    """

    def __setattr__(self, name, value):
        missing = object()
        current = self.__dict__.get(name, missing)
        if current is not missing:
            for module in MODULES:
                if module.__dict__.get(name, missing) is current:
                    setattr(module, name, value)
        super().__setattr__(name, value)


sys.modules[__name__].__class__ = _Facade

if __name__ == "__main__":
    main()  # noqa: F821  (viene de builder/cli.py)
