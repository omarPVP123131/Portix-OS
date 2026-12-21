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
    from . import probe_t032_gdb_injection as s
else:
    import probe_t032_gdb_injection as s

GOOD = ("ATA [pri/master] ATA   LBA48  2085 MiB  QEMU HARDDISK\n"
         "[FS] dev0_kind=1\n"
         "[EXT2] montado en / (raiz): lba=75776\n"
         "[R3] init process PID=1 registered\n")
DEGRADED = ("[ INF ] ATA  ningun drive detectado\n"
             "[FS] dev0_kind=0\n"
             "[FS] After mount block, mount_ok=0\n"
             "[MODO DEGRADADO] raiz ext2 no montada o sin /bin/init: sin PID 1; consola del nucleo solamente\n")
HITS_CONTROL = [{"slot": 0, "al_real": 0x58, "al_despues": 0x58},
                {"slot": 1, "al_real": 0, "al_despues": 0}]
HITS_INJECTION = [{"slot": 0, "al_real": 0x58, "al_despues": 0},
                  {"slot": 1, "al_real": 0x58, "al_despues": 0}]


class Rehearsal(unittest.TestCase):
    def test_control_requires_boot_and_no_modifies_rax(self):
        self.assertTrue(s.verify_output("control", GOOD, HITS_CONTROL)[0])
        self.assertFalse(s.verify_output("control", DEGRADED, HITS_CONTROL)[0])
        self.assertFalse(s.verify_output("control", GOOD, HITS_INJECTION)[0])
        self.assertFalse(s.verify_output("control", GOOD.replace("pri/master", "sec/master"), HITS_CONTROL)[0])

    def test_failure_injected_no_is_success_of_boot(self):
        self.assertTrue(s.verify_output("inject", DEGRADED, HITS_INJECTION)[0])
        self.assertFalse(s.classify_boot(DEGRADED)[0])
        self.assertFalse(s.verify_output("inject", GOOD, HITS_INJECTION)[0])
        self.assertFalse(s.verify_output("inject", DEGRADED + GOOD, HITS_INJECTION)[0])
        self.assertFalse(s.verify_output("inject", DEGRADED.replace("dev0_kind=0", "dev0_kind=1"), HITS_INJECTION)[0])
        self.assertFalse(s.verify_output("inject", DEGRADED.replace("mount_ok=0", "mount_ok=1"), HITS_INJECTION)[0])

    def test_requires_two_slots_and_state_real(self):
        self.assertFalse(s.verify_output("inject", DEGRADED, HITS_INJECTION[:1])[0])
        self.assertFalse(s.verify_output("inject", DEGRADED, list(reversed(HITS_INJECTION)))[0])
        copy = [dict(x) for x in HITS_INJECTION]; copy[0]["al_real"] = 0
        self.assertFalse(s.verify_output("inject", DEGRADED, copy)[0])
        copy = [dict(x) for x in HITS_INJECTION]; copy[1]["al_despues"] = 0x58
        self.assertFalse(s.verify_output("inject", DEGRADED, copy)[0])
        self.assertFalse(s.verify_output("otro", DEGRADED, HITS_INJECTION)[0])

    def test_compression_is_without_lost_and_no_overwrites_file(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "traza.log"
            original = b"prueba\n" * 1234
            p.write_bytes(original)
            data = s.compress_y_verify(p)
            z = Path(data["archivo"])
            self.assertFalse(p.exists())
            self.assertEqual(gzip.decompress(z.read_bytes()), original)
            self.assertEqual(data["sha256_contenido"], hashlib.sha256(original).hexdigest())
            self.assertEqual(data["sha256_gzip"], hashlib.sha256(z.read_bytes()).hexdigest())
            p.write_bytes(b"no borrar")
            with self.assertRaises(FileExistsError): s.compress_y_verify(p)
            self.assertEqual(p.read_bytes(), b"no borrar")
            self.assertEqual(gzip.decompress(z.read_bytes()), original)

    def test_identity_kernel_and_sha_are_mandatory(self):
        with tempfile.TemporaryDirectory() as d:
            p = Path(d) / "img"
            p.write_bytes(b"inicio" + b"kernel-esperado" + b"resto")
            img = s.sha256(p); kernel = hashlib.sha256(b"kernel-esperado").hexdigest()
            with patch.object(s, "inside_dist", return_value=True), \
                 patch.object(s, "KERNEL_OFFSET", len(b"inicio")), \
                 patch.object(s, "KERNEL_BYTES", len(b"kernel-esperado")), \
                 patch.object(s, "KERNEL_SHA256", kernel):
                s.check_image(p, img)
                with self.assertRaises(ValueError): s.check_image(p, "0" * 64)
                with patch.object(s, "KERNEL_SHA256", "f" * 64):
                    with self.assertRaises(ValueError): s.check_image(p, img)
            with patch.object(s, "inside_dist", return_value=False):
                with self.assertRaises(ValueError): s.check_image(p, img)

    def _exchange(self, response, correct_checksum=True, ack=b"+"):
        client, server = socket.socketpair()
        client.settimeout(2); server.settimeout(2)
        g = s.RemoteGdb.__new__(s.RemoteGdb); g.sock = client
        observed = []
        def respond():
            try:
                b = bytearray()
                while b"#" not in b: b.extend(server.recv(1))
                b.extend(server.recv(2)); observed.append(bytes(b))
                server.sendall(ack)
                if ack == b"+":
                    c = sum(response) & 255
                    if not correct_checksum: c ^= 1
                    server.sendall(b"$" + response + b"#" + f"{c:02x}".encode())
                    observed.append(server.recv(1))
            finally: server.close()
        t = threading.Thread(target=respond); t.start()
        return g, t, observed

    def test_gdb_accepts_checksum_and_decodes_record(self):
        g, t, observed = self._exchange(b"5800000000000000")
        try: self.assertEqual(g.record(0), 0x58)
        finally: g.close(); t.join(3)
        self.assertEqual(observed, [b"$p0#a0", b"+"])

    def test_gdb_rejects_checksum_and_ack_wrong(self):
        g, t, observed = self._exchange(b"OK", correct_checksum=False)
        try:
            with self.assertRaisesRegex(RuntimeError, "checksum"): g.command("?")
        finally: g.close(); t.join(3)
        self.assertEqual(observed[-1], b"-")
        g, t, observed = self._exchange(b"OK", ack=b"-")
        try:
            with self.assertRaisesRegex(RuntimeError, "confirmó"): g.command("?")
        finally: g.close(); t.join(3)


if __name__ == "__main__":
    unittest.main(verbosity=2)
