"""Estado que la construcción cambia sobre la marcha y leen varios módulos.

Antes eran globales de build.py que se reasignaban con `global`
(T-271): ahora los módulos los leen y escriben como `state.NOMBRE`.
"""
import time

OBJCOPY    = "objcopy"
ISO_MODE   = "disk"
ISO_METHOD = None
T0 = time.monotonic()
