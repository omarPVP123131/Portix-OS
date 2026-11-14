#!/usr/bin/env python3
"""Controles de seguridad y de clasificación del ensayo GDB de T-032."""
import gzip
import hashlib
import socket
import tempfile
import threading
import unittest
from pathlib import Path
from unittest.mock import patch

if __package__:
    from . import sonda_t032_inyeccion_gdb as s
else:
    import sonda_t032_inyeccion_gdb as s

BUENA = ("ATA [pri/master] ATA   LBA48  2085 MiB  QEMU HARDDISK\n"
         "[FS] dev0_kind=1\n"
         "[EXT2] montado en / (raiz): lba=75776\n"
         "[R3] init process PID=1 registered\n")
DEGRADADA = ("[ INF ] ATA  ningun drive detectado\n"
             "[FS] dev0_kind=0\n"
             "[FS] After mount block, mount_ok=0\n"
             "[MODO DEGRADADO] raiz ext2 no montada o sin /bin/init: sin PID 1; consola del nucleo solamente\n")
HITS_CONTROL = [{"slot": 0, "al_real": 0x58, "al_despues": 0x58},
                {"slot": 1, "al_real": 0, "al_despues": 0}]
HITS_INYECCION = [{"slot": 0, "al_real": 0x58, "al_despues": 0},
                  {"slot": 1, "al_real": 0x58, "al_despues": 0}]


class Ensayo(unittest.TestCase):
    def test_control_exige_arranque_y_no_modifica_rax(self):
        self.assertTrue(s.verificar_salida("control", BUENA, HITS_CONTROL)[0])
        self.assertFalse(s.verificar_salida("control", DEGRADADA, HITS_CONTROL)[0])
        self.assertFalse(s.verificar_salida("control", BUENA, HITS_INYECCION)[0])
        self.assertFalse(s.verificar_salida("control", BUENA.replace("pri/master", "sec/master"), HITS_CONTROL)[0])

    def test_fallo_inyectado_no_es_exito_del_arranque(self):
        self.assertTrue(s.verificar_salida("inyectar", DEGRADADA, HITS_INYECCION)[0])
        self.assertFalse(s.clasificar_arranque(DEGRADADA)[0])
        self.assertFalse(s.verificar_salida("inyectar", BUENA, HITS_INYECCION)[0])
        self.assertFalse(s.verificar_salida("inyectar", DEGRADADA + BUENA, HITS_INYECCION)[0])
        self.assertFalse(s.verificar_salida("inyectar", DEGRADADA.replace("dev0_kind=0", "dev0_kind=1"), HITS_INYECCION)[0])
        self.assertFalse(s.verificar_salida("inyectar", DEGRADADA.replace("mount_ok=0", "mount_ok=1"), HITS_INYECCION)[0])

    def test_exige_los_dos_slots_y_el_estado_real(self):
        self.assertFalse(s.verificar_salida("inyectar", DEGRADADA, HITS_INYECCION[:1])[0])
        self.assertFalse(s.verificar_salida("inyectar", DEGRADADA, list(reversed(HITS_INYECCION)))[0])
        copia = [dict(x) for x in HITS_INYECCION]; copia[0]["al_real"] = 0
        self.assertFalse(s.verificar_salida("inyectar", DEGRADADA, copia)[0])
        copia = [dict(x) for x in HITS_INYECCION]; copia[1]["al_despues"] = 0x58
        self.assertFalse(s.verificar_salida("inyectar", DEGRADADA, copia)[0])
        self.assertFalse(s.verificar_salida("otro", DEGRADADA, HITS_INYECCION)[0])

    def test_compresion_es_sin_perdida_y_no_pisa_archivo(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "traza.log"
            original = b"prueba\n" * 1234
            p.write_bytes(original)
            datos = s.comprimir_y_verificar(p)
            z = Path(datos["archivo"])
            self.assertFalse(p.exists())
            self.assertEqual(gzip.decompress(z.read_bytes()), original)
            self.assertEqual(datos["sha256_contenido"], hashlib.sha256(original).hexdigest())
            self.assertEqual(datos["sha256_gzip"], hashlib.sha256(z.read_bytes()).hexdigest())
            p.write_bytes(b"no borrar")
            with self.assertRaises(FileExistsError): s.comprimir_y_verificar(p)
            self.assertEqual(p.read_bytes(), b"no borrar")
            self.assertEqual(gzip.decompress(z.read_bytes()), original)

    def test_identidad_kernel_y_sha_son_obligatorias(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "img"
            p.write_bytes(b"inicio" + b"kernel-esperado" + b"resto")
            img = s.sha256(p); kernel = hashlib.sha256(b"kernel-esperado").hexdigest()
            with patch.object(s, "dentro_de_dist", return_value=True), \
                 patch.object(s, "KERNEL_OFFSET", len(b"inicio")), \
                 patch.object(s, "KERNEL_BYTES", len(b"kernel-esperado")), \
                 patch.object(s, "KERNEL_SHA256", kernel):
                s.comprobar_imagen(p, img)
                with self.assertRaises(ValueError): s.comprobar_imagen(p, "0" * 64)
                with patch.object(s, "KERNEL_SHA256", "f" * 64):
                    with self.assertRaises(ValueError): s.comprobar_imagen(p, img)
            with patch.object(s, "dentro_de_dist", return_value=False):
                with self.assertRaises(ValueError): s.comprobar_imagen(p, img)

    def _intercambio(self, respuesta, checksum_correcto=True, ack=b"+"):
        cliente, servidor = socket.socketpair()
        cliente.settimeout(2); servidor.settimeout(2)
        g = s.GdbRemoto.__new__(s.GdbRemoto); g.sock = cliente
        observado = []
        def responder():
            try:
                b = bytearray()
                while b"#" not in b: b.extend(servidor.recv(1))
                b.extend(servidor.recv(2)); observado.append(bytes(b))
                servidor.sendall(ack)
                if ack == b"+":
                    c = sum(respuesta) & 255
                    if not checksum_correcto: c ^= 1
                    servidor.sendall(b"$" + respuesta + b"#" + f"{c:02x}".encode())
                    observado.append(servidor.recv(1))
            finally: servidor.close()
        t = threading.Thread(target=responder); t.start()
        return g, t, observado

    def test_gdb_acepta_checksum_y_decodifica_registro(self):
        g, t, observado = self._intercambio(b"5800000000000000")
        try: self.assertEqual(g.registro(0), 0x58)
        finally: g.cerrar(); t.join(3)
        self.assertEqual(observado, [b"$p0#a0", b"+"])

    def test_gdb_rechaza_checksum_y_ack_incorrectos(self):
        g, t, observado = self._intercambio(b"OK", checksum_correcto=False)
        try:
            with self.assertRaisesRegex(RuntimeError, "checksum"): g.comando("?")
        finally: g.cerrar(); t.join(3)
        self.assertEqual(observado[-1], b"-")
        g, t, observado = self._intercambio(b"OK", ack=b"-")
        try:
            with self.assertRaisesRegex(RuntimeError, "confirmó"): g.comando("?")
        finally: g.cerrar(); t.join(3)


if __name__ == "__main__":
    unittest.main(verbosity=2)
