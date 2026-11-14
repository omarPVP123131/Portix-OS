#!/usr/bin/env python3
import errno
import hashlib
import struct
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from scripts import crear_t032_imagen_prueba as s


class ImagenT032(unittest.TestCase):
    def test_mbr_conserva_codigo_y_tiene_tres_particiones_no_solapadas(self):
        boot = bytearray((i * 13) & 255 for i in range(512))
        boot[510:] = b"\x55\xaa"
        mbr = s.crear_mbr(boot)
        self.assertEqual(mbr[:446], boot[:446])
        self.assertEqual(mbr[510:], boot[510:])
        partes = []
        for i in range(4):
            p = mbr[446 + 16*i:462 + 16*i]
            partes.append((p[4], *struct.unpack_from("<II", p, 8)))
        self.assertEqual(partes, [(0x83, 1, s.P2_LBA - 1),
                                  (0x0C, s.P2_LBA, s.P2_SECTORES),
                                  (0x83, s.P3_LBA, s.P3_SECTORES), (0, 0, 0)])
        self.assertEqual(partes[0][1] + partes[0][2], partes[1][1])
        self.assertEqual(partes[1][1] + partes[1][2], partes[2][1])
        self.assertGreater(s.P2_LBA, s.KERNEL_LBA + 6636)

    def test_mbr_geometria_grande_no_reproduce_contenido_historico(self):
        boot = bytes(510) + b"\x55\xaa"
        mbr = s.crear_mbr(boot, 2048 * 2048)
        self.assertEqual(struct.unpack_from("<II", mbr, 446 + 2*16 + 8), (s.P3_LBA, 2048 * 2048))
        self.assertEqual((s.P3_LBA + 2048 * 2048) // 2048, 2085)
        with self.assertRaises(ValueError): s.crear_mbr(boot, 1)

    def test_volcar_preserva_huecos_y_valores_en_destino_nuevo(self):
        with tempfile.TemporaryDirectory() as d:
            origen = Path(d) / "origen"; destino = Path(d) / "destino"
            with origen.open("wb") as f:
                f.truncate(256 * 1024)
                f.seek(4097); f.write(b"trozo1")
                f.seek(250_000); f.write(b"trozo2")
            with destino.open("wb") as f: f.truncate(300 * 1024)
            s.volcar(destino, origen, 8)
            self.assertEqual(s.sha256_region(destino, 8*512, origen.stat().st_size), s.sha256(origen))
            self.assertEqual(destino.read_bytes()[:8*512], bytes(8*512))
            with self.assertRaises(ValueError): s.sha256_region(destino, 300*1024-1, 2)

    def test_volcar_funciona_si_seek_hole_no_esta_disponible(self):
        with tempfile.TemporaryDirectory() as d:
            origen = Path(d) / "origen"; destino = Path(d) / "destino"
            origen.write_bytes(b"a" + bytes(4096) + b"z")
            destino.write_bytes(bytes(8192))
            with patch.object(s.os, "lseek", side_effect=OSError(errno.EINVAL, "no soportado")):
                s.volcar(destino, origen, 1)
            self.assertEqual(s.sha256_region(destino, 512, origen.stat().st_size), s.sha256(origen))

    def test_mbr_rechaza_longitud_y_firma(self):
        for b in (b"", bytes(512), bytes(511) + b"\xaa", bytes(510) + b"\x55\xaa\x00"):
            with self.assertRaises(ValueError):
                s.crear_mbr(b)

    def test_integridad_rechaza_sha_y_cambios(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "f"
            p.write_bytes(b"contenido")
            sha = hashlib.sha256(b"contenido").hexdigest()
            self.assertEqual(s.comprobar_archivo(p, sha), sha)
            for incorrecto in ("no-es-sha", "0" * 64):
                with self.assertRaises(ValueError): s.comprobar_archivo(p, incorrecto)
            p.write_bytes(b"alterado")
            with self.assertRaises(ValueError): s.comprobar_archivo(p, sha)

    def test_destino_existente_o_externo_no_se_toca(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "intocable"
            p.write_bytes(b"conservar")
            with patch.object(s, "dentro_de_dist", return_value=True):
                with self.assertRaises(ValueError):
                    s.crear(".", ".", "", ".", "", p)
            self.assertEqual(p.read_bytes(), b"conservar")
            with patch.object(s, "dentro_de_dist", return_value=False):
                with self.assertRaises(ValueError):
                    s.crear(".", ".", "", ".", "", Path(d) / "externo")
            self.assertFalse((Path(d) / "externo").exists())


if __name__ == "__main__":
    unittest.main(verbosity=2)
