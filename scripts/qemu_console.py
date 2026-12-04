#!/usr/bin/env python3
"""Argumentos de QEMU para la consola de Portix (runner y línea base).

Dos modos, elegidos con PORTIX_CONSOLE (por defecto `virtio`):

- `virtio`: el UART (COM1) y el puerto 1 de un virtio-serial comparten el
  mismo chardev `stdio` con `mux=on`, así que el anfitrión lee UNA sola
  corriente: el arranque temprano por el UART y, desde que el núcleo encuentra
  el dispositivo, todo por virtio (una notificación por línea en vez de una
  salida de la VM por byte). Con varios frontends en el mux, QEMU da la
  entrada al último (el virtserialport); el núcleo lee de las dos fuentes.
  Un `virtserialport` y no una `virtconsole`: si el anfitrión no lee a tiempo
  (stdout lleno, EAGAIN), QEMU descarta lo que envía una virtconsole y, en
  cambio, frena al invitado con un virtserialport (sin perder nada).
  `max_ports=2` activa MULTIPORT; `nr=1` porque el puerto 0 queda reservado
  a la virtconsole. `-echr 255`: el escape del mux es Ctrl-A por defecto y
  «Ctrl-A x» cerraría QEMU si una prueba lo tecleara; 0xFF nunca aparece en
  texto UTF-8.
- `uart`: sólo `-serial stdio`, como hasta la 2.2.0. Sirve para comparar y
  para probar el respaldo del núcleo cuando no hay virtio-console.

El hierro, VirtualBox y las sondas de arranque (ci_arranque.py,
perfil_kvm.py) siguen sólo con el UART: así también se ejerce el respaldo.
"""
import os

CONSOLE_MODES = ("virtio", "uart")
CONSOLE_ENV = "PORTIX_CONSOLE"


def console_mode(mode=None):
    """Modo pedido (argumento, PORTIX_CONSOLE o `virtio`), validado."""
    mode = (mode or os.environ.get(CONSOLE_ENV) or "virtio").strip().lower()
    if mode not in CONSOLE_MODES:
        raise ValueError(f"{CONSOLE_ENV}={mode!r}: se admite {', '.join(CONSOLE_MODES)}")
    return mode


def console_args(mode=None):
    """Argumentos de QEMU para la consola por stdio en el modo pedido."""
    if console_mode(mode) == "uart":
        return ["-serial", "stdio"]
    return [
        "-chardev", "stdio,id=console0,mux=on",
        "-serial", "chardev:console0",
        "-device", "virtio-serial-pci,max_ports=2",
        "-device", "virtserialport,chardev=console0,nr=1,name=org.portix.console",
        "-echr", "255",
    ]
