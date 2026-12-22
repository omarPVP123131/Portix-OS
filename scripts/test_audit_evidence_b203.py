#!/usr/bin/env python3
"""Controles del analizador de texto; no simulan ni certifican Portix/QEMU."""

import unittest

from audit_evidence_b203 import audit


RECORD = """[DEB] libstdc++6_14.2.0-19_amd64.deb: Size OK, SHA256 ab1fa05837aa7a92 OK, control: libstdc++6 14.2.0-19
[DEB-OK] instalados: other_1 libstdc++6_14.2.0-19 rustc_1
root@portix:/home/user$ cat /proc/smp
mmap_lazy_file: spans_alive 0 registrados 971 pages_from_file 47268 bytes 193413058
root@portix:/home/user$ run pkg deb-add openjdk-21-jre-headless
root@portix:/home/user$ run /usr/lib/jvm/java-21-openjdk-amd64/bin/java -cp /usr/local T010Java
[T010-PASS] terminada
root@portix:/home/user$ cat /proc/smp
mmap_lazy_file: spans_alive 0 registrados 1067 pages_from_file 60464 bytes 247452498
root@portix:/home/user$ run test_posix
"""


class TestAudit(unittest.TestCase):
    def assert_fails(self, text):
        with self.assertRaises(ValueError):
            audit(text)

    def test_evidence_full(self):
        e = audit(RECORD)
        self.assertEqual((e.pages_before, e.pages_after, e.delta), (47268, 60464, 13196))
        self.assertEqual(e.prefix_sha256, "ab1fa05837aa7a92")

    def test_missing_read_previous(self):
        self.assert_fails(RECORD.replace("pages_from_file 47268", "data_absent 47268"))

    def test_missing_read_later(self):
        self.assert_fails(RECORD.replace("pages_from_file 60464", "data_absent 60464"))

    def test_read_old_no_serves(self):
        self.assert_fails(RECORD.replace("root@portix:/home/user$ run pkg deb-add", "root@portix:/home/user$ run other_command\nroot@portix:/home/user$ run pkg deb-add"))

    def test_delta_zero_or_negative(self):
        self.assert_fails(RECORD.replace("pages_from_file 60464", "pages_from_file 47268"))
        self.assert_fails(RECORD.replace("pages_from_file 60464", "pages_from_file 1"))

    def test_limits(self):
        self.assert_fails(RECORD.replace("pages_from_file 60464", "pages_from_file 48267"))
        self.assert_fails(RECORD.replace("pages_from_file 60464", "pages_from_file 81657"))
        self.assertEqual(audit(RECORD.replace("pages_from_file 60464", "pages_from_file 48268")).delta, 1000)
        self.assertEqual(audit(RECORD.replace("pages_from_file 60464", "pages_from_file 81656")).delta, 34388)

    def test_name_in_url_no_shows_verification(self):
        text = RECORD.replace("[DEB] libstdc++6_14.2.0-19_amd64.deb: Size OK, SHA256 ab1fa05837aa7a92 OK, control: libstdc++6 14.2.0-19", "[CURL] https://repo/libstdc++6_14.2.0-19_amd64.deb")
        self.assert_fails(text)

    def test_verify_no_is_install(self):
        self.assert_fails(RECORD.replace("[DEB-OK] instalados: other_1 libstdc++6_14.2.0-19 rustc_1", "[DEB-OK] instalados: other_1 rustc_1"))

    def test_missing_probe_java(self):
        self.assert_fails(RECORD.replace("[T010-PASS]", "[T010-FAIL]"))

    def test_mark_late_no_shows_success_of_java(self):
        self.assert_fails(RECORD.replace("[T010-PASS] terminada", "[T010-FAIL] falló") + "[T010-PASS] tardío\n")

    def test_counters_with_padding_of_t179(self):
        # Desde f6dfa29 (T-179) la línea de /proc/smp sigue con dos contadores.
        text = RECORD.replace("bytes 193413058", "bytes 193413058 fills_failed 0 fills_deferred 2")
        text = text.replace("bytes 247452498", "bytes 247452498 fills_failed 0 fills_deferred 5")
        self.assertEqual(audit(text).delta, 13196)

    def test_counters_ambiguous(self):
        line = "mmap_lazy_file: spans_alive 0 registrados 971 pages_from_file 47268 bytes 193413058"
        self.assert_fails(RECORD.replace(line, line + "\n" + line))


if __name__ == "__main__":
    unittest.main(verbosity=2)
