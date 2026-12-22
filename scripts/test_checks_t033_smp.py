#!/usr/bin/env python3
"""Controles positivos, negativos y de falsificación del predicado T-033 SMP."""
import unittest

if __package__:
    from .checks_t033_smp import MODES, ADDITIONAL_MODES, NAME, expected_lines, result_smp
else:
    from checks_t033_smp import MODES, ADDITIONAL_MODES, NAME, expected_lines, result_smp


def serial(mode="munmap", pid=7):
    code = 1 if mode.startswith("control-") else 0
    lines = [f"[R3] enter PID={pid} name='{NAME}' entry=0x1", *expected_lines(mode),
              f"PROC: exit PID={pid} name='{NAME}' code={code} frames_free=100"]
    return "\n".join(lines) + "\n"


class VerificationSMP(unittest.TestCase):
    def test_seven_series_exact(self):
        for mode in MODES + ADDITIONAL_MODES:
            with self.subTest(mode=mode):
                self.assertEqual(result_smp(serial(mode), mode)[:2], (True, True))

    def test_protection_local_no_accepts_value_in_time_of_missing(self):
        t = serial("protection-local").replace("senal=11 codigo=2", "valor=77")
        self.assertFalse(result_smp(t, "protection-local")[0])

    def test_control_local_must_fail_by_reason_exact(self):
        t = serial("control-protection-local").replace("observado=valor:77", "observado=valor:0")
        self.assertFalse(result_smp(t, "control-protection-local")[0])

    def test_missing_entry(self):
        t = serial().replace("[R3] enter", "ECO [R3] enter")
        self.assertEqual(result_smp(t, "munmap")[:2], (False, False))

    def test_entry_duplicated(self):
        t = serial().replace("[R3] enter PID=7", "[R3] enter PID=7", 1)
        line = t.splitlines()[0]
        self.assertEqual(result_smp(t.replace(line, line + "\n" + line), "munmap")[:2], (False, False))

    def test_name_different(self):
        self.assertFalse(result_smp(serial().replace(NAME, "/otro"), "munmap")[0])

    def test_thread_no_replaces_leader(self):
        t = serial().replace("exit PID=7", "exit PID=8")
        self.assertEqual(result_smp(t, "munmap")[:2], (False, False))

    def test_output_duplicated(self):
        t = serial()
        line = t.splitlines()[-1]
        self.assertEqual(result_smp(t + line + "\n", "munmap")[:2], (False, True))

    def test_code_real_must_be_zero(self):
        self.assertEqual(result_smp(serial().replace("code=0", "code=1"), "munmap")[:2], (False, True))

    def test_code_control_must_be_one(self):
        t = serial("control-munmap").replace("code=1", "code=137")
        self.assertEqual(result_smp(t, "control-munmap")[:2], (False, True))

    def test_control_no_accepts_error_generic(self):
        t = serial("control-munmap").replace("observado=valor:49,codigo:0,faltas:0", "señal inesperada")
        self.assertFalse(result_smp(t, "control-munmap")[0])

    def test_control_no_accepts_value_different(self):
        t = serial("control-protection").replace("observado=valor:77", "observado=valor:0")
        self.assertFalse(result_smp(t, "control-protection")[0])

    def test_control_no_accepts_pass_false(self):
        t = serial("control-munmap").replace(
            "[T033-SMP] modo=control-munmap fin",
            "[T033-SMP] PASS modo=control-munmap\n[T033-SMP] modo=control-munmap fin")
        self.assertFalse(result_smp(t, "control-munmap")[0])

    def test_control_no_accepts_two_errors(self):
        t = serial("control-munmap").replace("fin cpu_leader", "fin cpu_leader", 1)
        pos = t.index("[T033-SMP] modo=control-munmap fin")
        t = t[:pos] + "[T033-SMP-ERROR] otro\n" + t[pos:]
        self.assertFalse(result_smp(t, "control-munmap")[0])

    def test_cpu_0_and_1_required(self):
        self.assertFalse(result_smp(serial().replace("cpu_ap=1", "cpu_ap=0"), "munmap")[0])

    def test_maperr_exact(self):
        t = serial().replace("senal=11 codigo=1", "senal=11 codigo=2")
        self.assertFalse(result_smp(t, "munmap")[0])

    def test_accerr_exact(self):
        t = serial("protection").replace("senal=11 codigo=2", "senal=11 codigo=1")
        self.assertFalse(result_smp(t, "protection")[0])

    def test_single_missing(self):
        self.assertFalse(result_smp(serial().replace("faltas=1", "faltas=2"), "munmap")[0])

    def test_address_correct(self):
        self.assertFalse(result_smp(serial().replace("direccion=correcta", "direccion=otra"), "munmap")[0])

    def test_zero_new_exact(self):
        self.assertFalse(result_smp(serial().replace("directo inicial=0", "directo inicial=90"), "munmap")[0])

    def test_isolation_required(self):
        self.assertFalse(result_smp(serial().replace("aisladas=si", "aisladas=no"), "munmap")[0])

    def test_missing_stage(self):
        self.assertFalse(result_smp(serial().replace("fase=remapeada", "fase=otra"), "munmap")[0])

    def test_stage_duplicated(self):
        t = serial()
        line = expected_lines("munmap")[1]
        self.assertFalse(result_smp(t.replace(line, line + "\n" + line), "munmap")[0])

    def test_command_required(self):
        t = serial()
        a, b = expected_lines("munmap")[2:4]
        self.assertFalse(result_smp(t.replace(a, "TEMP").replace(b, a).replace("TEMP", b), "munmap")[0])

    def test_error_additional_in_positive(self):
        t = serial().replace("[T033-SMP] PASS", "[T033-SMP-ERROR] ejemplo\n[T033-SMP] PASS")
        self.assertFalse(result_smp(t, "munmap")[0])

    def test_mark_after_of_output_no_count(self):
        t = serial()
        line = expected_lines("munmap")[-1]
        self.assertFalse(result_smp(t.replace(line + "\n", "") + line + "\n", "munmap")[0])

    def test_mode_unknown(self):
        with self.assertRaises(ValueError):
            result_smp(serial(), "otro")


if __name__ == "__main__":
    unittest.main(verbosity=2)
