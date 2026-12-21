#!/usr/bin/env python3
"""
scripts/headless_runner.py — Automated Headless Test Runner & CI Verification for Portix OS

Interacts directly with Portix OS via serial COM1 (QEMU stdio), executing:
- Hardware and kernel subsystem validation (CPU, Memory, ATA, FAT32)
- Interactive terminal command evaluation (uname, cpu, mem, disks, uptime)
- Ring-3 ELF binary loader & userspace execution (/bin/hello, /bin/uptime)
- Complete POSIX-style syscall conformance test suite (/bin/test_posix):
  * Test 1: getpid()
  * Test 2: time()
  * Test 3: getcwd()
  * Test 4: chdir()
  * Test 5: pipe() reader & writer
  * Test 6: stat() on FAT32 binary
  * Test 7: fstat() on open file descriptor
  * Test 8: lseek()
  * Test 9: fork(), child execution in Ring 3, exit(42), and parent waitpid() reap

El código vive en scripts/headless/, un módulo por parte (T-272). Este fichero es la entrada de la
suite y reexporta lo que importan las sondas y las pruebas.
"""

import subprocess  # noqa: F401  (las sondas parchean hr.subprocess.Popen)

if __package__:
    from .headless.common import (DIST_IMAGENES, ROOT_PROYECTO, RUN_IMAGENES, KernelHalted, copia_privada,
                                  imagen_dentro_de_dist, kernel_halted_from_samples, parse_cpu_states)
    from .headless.runner import PortixHeadlessRunner
    from .headless.cli import ejecutar_con_limpieza, main
else:
    from headless.common import (DIST_IMAGENES, ROOT_PROYECTO, RUN_IMAGENES, KernelHalted, copia_privada,
                                 imagen_dentro_de_dist, kernel_halted_from_samples, parse_cpu_states)
    from headless.runner import PortixHeadlessRunner
    from headless.cli import ejecutar_con_limpieza, main

__all__ = ["DIST_IMAGENES", "ROOT_PROYECTO", "RUN_IMAGENES", "KernelHalted", "PortixHeadlessRunner",
           "copia_privada", "ejecutar_con_limpieza", "imagen_dentro_de_dist", "kernel_halted_from_samples",
           "main", "parse_cpu_states", "subprocess"]

if __name__ == "__main__":
    main()
