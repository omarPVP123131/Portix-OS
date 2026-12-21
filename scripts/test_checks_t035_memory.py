#!/usr/bin/env python3
"""Rechazo de omisiones, códigos, PID y etapas adulteradas de T-035."""
import unittest
from scripts import checks_t035_memory as v


class Tests(unittest.TestCase):
    def text_vm(self, mode, code=None, body=None, pid=7):
        if code is None:
            code = 1 if mode.startswith("control-") else 0
        if body is None:
            body = "\n".join(v.expected_lines(mode))
        return (f"[R3] enter PID={pid} name='{v.NAME}'\n" + body + "\n"
                + f"PROC: exit PID={pid} name='{v.NAME}' code={code}\nroot@portix:\n")

    def test_all_modes_accept_code_and_stages_exact(self):
        for mode in v.MODES:
            with self.subTest(mode=mode):
                self.assertEqual(v.result_vm(self.text_vm(mode), mode)[:2], (True, True))

    def test_control_that_no_fails_no_passes(self):
        self.assertFalse(v.result_vm(self.text_vm("control-munmap", code=0), "control-munmap")[0])

    def test_error_generic_no_count_as_control(self):
        body = "\n".join(v.expected_lines("control-madvise")).replace("observado=valor:77", "observado=otro-error")
        self.assertFalse(v.result_vm(self.text_vm("control-madvise", body=body), "control-madvise")[0])

    def test_errno_foreign_no_count(self):
        body = "\n".join(v.expected_lines("user")).replace("errno=14", "errno=13")
        self.assertFalse(v.result_vm(self.text_vm("user", body=body), "user")[0])

    def test_child_no_replaces_output_of_leader(self):
        text = self.text_vm("fork").replace("PROC: exit PID=7", "PROC: exit PID=8")
        self.assertEqual(v.result_vm(text, "fork")[:2], (False, False))

    def test_leader_without_entry_no_passes(self):
        text = self.text_vm("fixed").replace("[R3] enter", "[R3] otra-entrada")
        self.assertEqual(v.result_vm(text, "fixed")[:2], (False, False))

    def test_stages_unordered_fail(self):
        lines = v.expected_lines("fork")
        lines[1], lines[2] = lines[2], lines[1]
        self.assertFalse(v.result_vm(self.text_vm("fork", body="\n".join(lines)), "fork")[0])

    def test_stage_duplicated_fails(self):
        lines = v.expected_lines("fixed")
        lines.insert(2, lines[1])
        self.assertFalse(v.result_vm(self.text_vm("fixed", body="\n".join(lines)), "fixed")[0])

    def test_error_additional_fails(self):
        body = "\n".join(v.expected_lines("user")) + "\n[T035-ERROR] otra cosa"
        self.assertFalse(v.result_vm(self.text_vm("user", body=body), "user")[0])

    def test_control_no_accepts_pass(self):
        body = "\n".join(v.expected_lines("control-fixed")) + "\n[T035] PASS modo=control-fixed"
        self.assertFalse(v.result_vm(self.text_vm("control-fixed", body=body), "control-fixed")[0])

    def test_two_outputs_of_same_leader_fail(self):
        t = self.text_vm("munmap").replace("root@portix:", f"PROC: exit PID=7 name='{v.NAME}' code=0\nroot@portix:")
        self.assertEqual(v.result_vm(t, "munmap")[:2], (False, True))

    def test_lazy_no_accepts_maperr_by_accerr(self):
        text = self.text_vm("lazy").replace("senal=11 codigo=2", "senal=11 codigo=1")
        self.assertFalse(v.result_vm(text, "lazy")[0])

    def test_lazy_requires_restore(self):
        text = self.text_vm("lazy").replace("fase=restauracion inicial=0 nueva=77", "fase=restauracion inicial=1 nueva=77")
        self.assertFalse(v.result_vm(text, "lazy")[0])

    def test_control_gap_no_confuses_accerr(self):
        text = self.text_vm("control-lazy-unmapped").replace("codigo:1,faltas:1", "codigo:2,faltas:1")
        self.assertFalse(v.result_vm(text, "control-lazy-unmapped")[0])

    def test_stack_growing_requires_growth(self):
        body = "\n".join(v.expected_lines("growing-stack")[:-1])
        self.assertFalse(v.result_vm(self.text_vm("growing-stack", body=body), "growing-stack")[0])

    def test_stack_protected_no_accepts_maperr(self):
        text = self.text_vm("guarded-stack").replace("senal=11 codigo=2", "senal=11 codigo=1")
        self.assertFalse(v.result_vm(text, "guarded-stack")[0])

    def test_stack_control_no_accepts_read(self):
        text = self.text_vm("control-stack-accessible").replace("observado=valor:0,codigo:0", "observado=valor:77,codigo:0")
        self.assertFalse(v.result_vm(text, "control-stack-accessible")[0])

    def test_protected_materialized_no_accepts_read(self):
        text = self.text_vm("guarded-materialized").replace(
            "fase=lectura-prohibida senal=11 codigo=2 faltas=1 direccion=correcta", "fase=lectura-prohibida valor:77,codigo:0")
        self.assertFalse(v.result_vm(text, "guarded-materialized")[0])

    def test_protected_materialized_requires_content(self):
        text = self.text_vm("guarded-materialized").replace("fase=restauracion inicial=77 nueva=88", "fase=restauracion inicial:0 nueva=88")
        self.assertFalse(v.result_vm(text, "guarded-materialized")[0])

    def test_mode_foreign_launches_error(self):
        with self.assertRaises(ValueError):
            v.expected_lines("inventado")


if __name__ == "__main__":
    unittest.main()
