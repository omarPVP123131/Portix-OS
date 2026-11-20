#!/usr/bin/env python3
"""Pruebas de los criterios del diagnóstico AUTOMOC, sin arrancar la VM."""
import unittest

from diag_cmake_autogen import codigo_proceso, evidencias_miniqt


class EvidenciasAutomoc(unittest.TestCase):
    def test_error_con_palabras_moc_y_link_no_es_exito(self):
        texto = """[1/4] cmake -E cmake_autogen build/miniqt_autogen
FAILED: build/miniqt_autogen/mocs_compilation.cpp
moc error: no se pudo generar el fichero
PROC: exit PID=42 name='/usr/bin/ninja' code=1
"""
        self.assertEqual(evidencias_miniqt(texto), (False, False, False, False))

    def test_moc_enlace_y_salida_real(self):
        texto = """PROC: exit PID=60 name='/usr/lib/qt6/libexec/moc' code=0 marcos=10
[2/4] /usr/bin/c++ -c /root/miniqt/main.cpp -o main.cpp.o
PROC: exit PID=61 name='/usr/bin/c++' code=0 marcos=10
[3/4] /usr/bin/c++ -c /root/miniqt/ventana.cpp -o ventana.cpp.o
PROC: exit PID=62 name='/usr/bin/c++' code=0 marcos=10
[4/4] : && /usr/bin/c++ main.o ventana.o -o miniqt /usr/lib/libQt6Core.so && :
PROC: exit PID=63 name='/usr/bin/c++' code=0 marcos=10
PROC: exit PID=57 name='/usr/bin/ninja' code=0 marcos=10
"""
        self.assertEqual(evidencias_miniqt(texto), (True, True, True, True))

    def test_compilacion_por_salidas_de_cxx_sin_lineas_ninja(self):
        texto = """PROC: exit PID=60 name='/usr/lib/qt6/libexec/moc' code=0
PROC: exit PID=61 name='/usr/bin/c++' code=0
PROC: exit PID=62 name='/usr/bin/c++' code=0
PROC: exit PID=63 name='/usr/bin/c++' code=0
PROC: exit PID=64 name='/usr/bin/c++' code=0
PROC: exit PID=57 name='/usr/bin/ninja' code=0
"""
        self.assertEqual(evidencias_miniqt(texto), (True, True, True, True))

    def test_sin_compilacion_no_hay_enlace_real(self):
        texto = """PROC: exit PID=60 name='/usr/lib/qt6/libexec/moc' code=0
[4/4] : && /usr/bin/c++ main.o -o miniqt /usr/lib/libQt6Core.so && :
PROC: exit PID=57 name='/usr/bin/ninja' code=0
"""
        # Hay línea de enlace y moc, pero ninguna compilación: no basta.
        self.assertEqual(evidencias_miniqt(texto), (True, False, True, True))

    def test_no_inventa_codigo_si_falta(self):
        self.assertIsNone(codigo_proceso("[RUN] de vuelta en la consola", "/usr/bin/ninja"))

    def test_toma_ultimo_codigo_del_proceso(self):
        texto = """PROC: exit PID=1 name='/usr/bin/cmake' code=1
PROC: exit PID=2 name='/usr/bin/cmake' code=0
"""
        self.assertEqual(codigo_proceso(texto, "/usr/bin/cmake"), 0)


if __name__ == "__main__":
    unittest.main()
