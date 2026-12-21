#!/usr/bin/env python3
"""Controles para que la regresión T-034 pueda fallar de verdad."""
import unittest
from pathlib import Path

if __package__:
    from .testing_evidence import with_evidence
    from .checks_t034 import result
else:
    from testing_evidence import with_evidence
    from checks_t034 import result


def serial(mark, code=0, pid=2, pid_output=2):
    return (f"[R3] enter PID={pid} name='/usr/local/t034' entry=0x1\n"
            f"{mark}\nPROC: exit PID={pid_output} name='/usr/local/t034' code={code} marcos=1\n")


class Tests(unittest.TestCase):
    def test_direct_zero(self):
        self.assertEqual(result(serial("[T034-AP] cpu=1 exit_group=0"), "direct", 0)[:2], (True, True))

    def test_direct_42(self):
        self.assertTrue(result(serial("[T034-AP] cpu=1 exit_group=42", 42), "direct", 42)[0])

    def test_zero_no_passes_with_137(self):
        ok, term, _ = result(serial("[T034-AP] cpu=1 exit_group=0", 137), "direct", 0)
        self.assertEqual((ok, term), (False, True))

    def test_other_pid_no_count(self):
        self.assertEqual(result(serial("[T034-AP] cpu=1 exit_group=0", pid_output=3), "direct", 0)[:2], (False, False))

    def test_changes_cpu_no_count(self):
        self.assertFalse(result(serial("[T034-AP] cpu=0 exit_group=0"), "direct", 0)[0])

    def test_only_eco_no_count(self):
        self.assertFalse(result("run /usr/local/t034 direct 0\n", "direct", 0)[0])

    def test_wait_code_exact(self):
        t = "[T034-WAIT] code=42 esperado=10752 observado=10752 pid_correcto=true OK"
        self.assertTrue(result(serial(t), "wait", 42)[0])
        self.assertFalse(result(serial(t.replace("observado=10752", "observado=9")), "wait", 42)[0])

    def test_wait_of_leader_asleep_requires_same_child_and_state(self):
        t = ("[T-005] lider pid=5 salio con hilos vivos: espera al ultimo\n"
             "[T034-AP] cpu=1 exit_group=42\n"
             "[T034-WAIT-DORMIDO] hijo=5 code=42 esperado=10752 observado=10752 pid_correcto=true OK")
        self.assertTrue(result(serial(t), "wait-asleep", 42)[0])
        self.assertFalse(result(serial(t.replace("lider pid=5", "lider pid=6")), "wait-asleep", 42)[0])
        self.assertFalse(result(serial(t.replace("observado=10752", "observado=9")), "wait-asleep", 42)[0])
        self.assertFalse(result(serial(t.replace("cpu=1", "cpu=0")), "wait-asleep", 42)[0])

    def test_sigkill_no_confuses_with_output_normal(self):
        t = "[T034-SIGKILL] esperado=9 observado=9 pid_correcto=true OK"
        self.assertTrue(result(serial(t), "sigkill")[0])
        self.assertFalse(result(serial(t.replace("observado=9", "observado=0")), "sigkill")[0])

    def test_sigkill_external_multithreaded_requires_pid_and_command(self):
        t = ("[T034-VICTIMA] hilo activo en CPU 1\n"
             "[T-005] lider pid=5 salio con hilos vivos: espera al ultimo\n"
             "[T034-PADRE] SIGKILL a hijo=5\n"
             "[T034-SIGKILL-HILOS] hijo=5 listo=true envio=true esperado=9 observado=9 "
             "pid_correcto=true sin_proceso=true OK")
        self.assertTrue(result(serial(t), "sigkill-threads")[0])
        self.assertFalse(result(serial(t.replace("lider pid=5", "lider pid=6")), "sigkill-threads")[0])
        self.assertFalse(result(serial(t.replace("hijo=5 listo", "hijo=6 listo")), "sigkill-threads")[0])
        self.assertFalse(result(serial(t.replace("observado=9", "observado=0")), "sigkill-threads")[0])
        self.assertFalse(result(serial(t.replace("sin_proceso=true", "sin_proceso=false")), "sigkill-threads")[0])
        changed = t.replace("[T-005] lider pid=5 salio con hilos vivos: espera al ultimo\n", "")
        self.assertFalse(result(serial(changed), "sigkill-threads")[0])

    @with_evidence(Path(__file__).resolve().parents[1] / "docs/evidencias/b203/t034-k117g-solo.log")
    def test_sigkill_multithreaded_serial_qemu_real(self):
        path = Path(__file__).resolve().parents[1] / "docs/evidencias/b203/t034-k117g-solo.log"
        self.assertTrue(result(path.read_text(encoding="utf8", errors="replace"), "sigkill-threads")[0])

    def test_error_explicit_no_count(self):
        t = "[T034-AP] cpu=1 exit_group=0\n[T034-ERROR]"
        self.assertFalse(result(serial(t), "direct", 0)[0])

    def test_leader_asleep_requires_branch_of_ap_and_same_pid(self):
        t = ("[T034-LIDER] exit(2) antes del cierre del grupo\n"
             "[T034-AP] cpu=1 exit_group=0\n"
             "[T-005] lider de consola cerrado desde un AP: lo termina el BSP (PID 2)")
        self.assertTrue(result(serial(t), "asleep", 0)[0])
        self.assertFalse(result(serial(t.replace("PID 2)", "PID 3)")), "asleep", 0)[0])
        self.assertFalse(result(serial(t.replace("[T034-LIDER]", "[SIN-LIDER]")), "asleep", 0)[0])


if __name__ == "__main__":
    unittest.main(verbosity=2)
