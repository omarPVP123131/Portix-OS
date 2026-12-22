#!/usr/bin/env python3
"""Controles de tablas x86-64, estados de PTE y reutilización física observada."""
import copy
import unittest

if __package__:
    from .checks_t033_frames import PHASES, mark_phase, walk_pte, evaluate_captures
else:
    from checks_t033_frames import PHASES, mark_phase, walk_pte, evaluate_captures


def present(p, b): return {"pte": p | 7, "fisica": p, "byte": b}
def reserve(): return {"pte": (3 << 52) | (1 << 10) | 6, "fisica": None, "byte": None}
def absent(): return {"pte": 0, "fisica": None, "byte": None}


def captures():
    return {
        "antes": {"a": present(0x100000, 49), "b": reserve(), "c": reserve()},
        "liberada": {"a": absent(), "b": present(0x100000, 183), "c": reserve()},
        "remapeada": {"a": present(0x101000, 90), "b": present(0x100000, 183), "c": reserve()},
        "segunda-liberada": {"a": absent(), "b": present(0x100000, 183), "c": present(0x101000, 195)},
        "segunda-remapeada": {"a": present(0x102000, 109), "b": present(0x100000, 183), "c": present(0x101000, 195)},
    }


class Frames(unittest.TestCase):
    def test_phases_and_two_reuses(self):
        ok, _, reusos = evaluate_captures(captures())
        self.assertTrue(ok)
        self.assertEqual(reusos, {"primera": True, "segunda": True})

    def test_without_reuse_no_invents(self):
        c = captures()
        for phase in ("liberada", "remapeada", "segunda-liberada", "segunda-remapeada"):
            c[phase]["b"] = present(0x110000, 183)
        ok, detail, reusos = evaluate_captures(c)
        self.assertFalse(ok)
        self.assertIn("no observada", detail)
        self.assertEqual(reusos, {"primera": False, "segunda": True})

    def test_second_reuse_no_invents(self):
        c = captures()
        for phase in ("segunda-liberada", "segunda-remapeada"):
            c[phase]["c"] = present(0x111000, 195)
        ok, _, reusos = evaluate_captures(c)
        self.assertFalse(ok)
        self.assertEqual(reusos, {"primera": True, "segunda": False})

    def test_pte_to_remove_must_be_zero(self):
        c = captures()
        c["liberada"]["a"] = reserve()
        self.assertFalse(evaluate_captures(c)[0])

    def test_page_lazy_no_is_present(self):
        c = captures()
        c["antes"]["b"] = present(0x104000, 0)
        self.assertFalse(evaluate_captures(c)[0])

    def test_bit_lazy_required(self):
        c = captures()
        c["antes"]["c"] = absent()
        self.assertFalse(evaluate_captures(c)[0])

    def test_byte_of_frame_exact(self):
        c = captures()
        c["segunda-remapeada"]["a"]["byte"] = 90
        self.assertFalse(evaluate_captures(c)[0])

    def test_rejects_alias_of_two_frames_present(self):
        c = captures()
        c["remapeada"]["a"] = present(0x100000, 90)
        self.assertFalse(evaluate_captures(c)[0])

    def test_pte_and_frame_must_match(self):
        c = captures()
        c["antes"]["a"]["fisica"] = 0x103000
        self.assertFalse(evaluate_captures(c)[0])

    def test_frame_witness_no_can_change_between_phases(self):
        c = captures()
        c["remapeada"]["b"] = present(0x120000, 183)
        self.assertFalse(evaluate_captures(c)[0])

    def test_no_count_phase_absent(self):
        c = captures()
        del c["antes"]
        self.assertFalse(evaluate_captures(c)[0])

    def test_no_count_phase_additional(self):
        c = captures()
        c["extra"] = copy.deepcopy(c["antes"])
        self.assertFalse(evaluate_captures(c)[0])

    def test_mark_exact_and_addresses(self):
        t = "[T033-FRAMES] fase=antes a=0x1000 b=0x2000 c=0x3000\n"
        self.assertEqual(mark_phase(t, "antes"), {"a": 0x1000, "b": 0x2000, "c": 0x3000})

    def test_mark_duplicated_rejected(self):
        t = "[T033-FRAMES] fase=antes a=0x1000 b=0x2000 c=0x3000\n"
        self.assertIsNone(mark_phase(t + t, "antes"))

    def test_mark_with_virtual_duplicated_rejected(self):
        self.assertIsNone(mark_phase("[T033-FRAMES] fase=antes a=0x1000 b=0x1000 c=0x3000\n", "antes"))

    def test_mark_misaligned_rejected(self):
        self.assertIsNone(mark_phase("[T033-FRAMES] fase=antes a=0x1001 b=0x2000 c=0x3000\n", "antes"))

    def test_mark_in_kernel_rejected(self):
        self.assertIsNone(mark_phase("[T033-FRAMES] fase=antes a=0xffff800000001000 b=0x2000 c=0x3000\n", "antes"))

    def tables(self):
        va = 0x12345000
        indices = [(va >> s) & 511 for s in (39, 30, 21, 12)]
        memory = {0x1000 + indices[0]*8: 0x2000 | 7,
                   0x2000 + indices[1]*8: 0x3000 | 7,
                   0x3000 + indices[2]*8: 0x4000 | 7,
                   0x4000 + indices[3]*8: 0x5000 | 7}
        return va, memory

    def test_walk_four_levels(self):
        va, mem = self.tables()
        self.assertEqual(walk_pte(0x1000, va, mem.__getitem__), {"pte": 0x5007, "fisica": 0x5000})

    def test_pte_absent_keeps_bits(self):
        va, mem = self.tables()
        mem[0x4000 + ((va >> 12) & 511)*8] = (1 << 10) | 6
        self.assertEqual(walk_pte(0x1000, va, mem.__getitem__), {"pte": 1030, "fisica": None})

    def test_intermediate_no_present(self):
        va, mem = self.tables()
        mem[0x1000 + ((va >> 39) & 511)*8] = 0
        with self.assertRaises(ValueError): walk_pte(0x1000, va, mem.__getitem__)

    def test_intermediate_supervisor_rejected(self):
        va, mem = self.tables()
        mem[0x1000 + ((va >> 39) & 511)*8] = 0x2003
        with self.assertRaises(ValueError): walk_pte(0x1000, va, mem.__getitem__)

    def test_page_large_no_is_pte_of_4k(self):
        va, mem = self.tables()
        mem[0x3000 + ((va >> 21) & 511)*8] |= 0x80
        with self.assertRaises(ValueError): walk_pte(0x1000, va, mem.__getitem__)

    def test_cr3_desalineado(self):
        va, mem = self.tables()
        with self.assertRaises(ValueError): walk_pte(0x1001, va, mem.__getitem__)

    def test_page_present_supervisor_rejected(self):
        va, mem = self.tables()
        mem[0x4000 + ((va >> 12) & 511)*8] = 0x5003
        with self.assertRaises(ValueError): walk_pte(0x1000, va, mem.__getitem__)


if __name__ == "__main__":
    unittest.main(verbosity=2)
