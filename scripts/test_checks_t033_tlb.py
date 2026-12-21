#!/usr/bin/env python3
"""Controles negativos del clasificador de reservas y contadores T-033."""
import unittest

if __package__:
    from .checks_t033_tlb import NAME, result_tlb
else:
    from checks_t033_tlb import NAME, result_tlb


def serial(mode="hilos", pid=7):
    ap = "1" if mode == "hilos" else "sin-hilo"
    return (f"[R3] enter PID={pid} name='{NAME}' entry=0x1\n"
            f"[T033-TLB] listo modo={mode} cpu_lider=0 cpu_ap={ap} paginas=4096\n"
            f"[T033-TLB] modo={mode} comienza=mmap paginas=4096\n"
            f"[T033-TLB] modo={mode} fase=mmap paginas=4096 inicio=100 fin=200 delta=100\n"
            f"[T033-TLB] modo={mode} comienza=munmap paginas=4096\n"
            f"[T033-TLB] modo={mode} fase=munmap paginas=4096 inicio=200 fin=350 delta=150\n"
            f"[T033-TLB] modo={mode} proteccion=3-antes-3-despues errno=12 reutilizacion=OK\n"
            f"[T033-TLB] PASS modo={mode}\n"
            f"PROC: exit PID={pid} name='{NAME}' code=0 marcos_libres=100\n")


class T033TLB(unittest.TestCase):
    def test_serial_full_with_both_modes(self):
        for mode in ("solo", "hilos"):
            ok, term, _, figures = result_tlb(serial(mode), mode)
            self.assertTrue(ok and term)
            self.assertEqual(figures, {"mmap": 100, "munmap": 150})

    def test_no_count_without_entry(self):
        self.assertFalse(result_tlb(serial().replace("[R3] enter", "ECO [R3] enter"), "hilos")[0])

    def test_no_count_output_of_other_pid(self):
        self.assertEqual(result_tlb(serial().replace("exit PID=7", "exit PID=8"), "hilos")[:2], (False, False))

    def test_code_wrong_fails(self):
        self.assertEqual(result_tlb(serial().replace("code=0", "code=137"), "hilos")[:2], (False, True))

    def test_requires_cpu_one(self):
        self.assertFalse(result_tlb(serial().replace("cpu_ap=1", "cpu_ap=0"), "hilos")[0])

    def test_missing_count_fails(self):
        self.assertFalse(result_tlb(serial().replace("fase=mmap", "fase=desconocida"), "hilos")[0])

    def test_count_inconsistent_fails(self):
        self.assertFalse(result_tlb(serial().replace("fin=200 delta=100", "fin=200 delta=99"), "hilos")[0])

    def test_start_no_connects_with_end_previous(self):
        self.assertFalse(result_tlb(serial().replace("inicio=200 fin=350 delta=150", "inicio=201 fin=351 delta=150"), "hilos")[0])

    def test_stage_outside_of_command_fails(self):
        text = serial().replace("comienza=mmap", "comienza=OTRA", 1).replace("comienza=munmap", "comienza=mmap", 1).replace("comienza=OTRA", "comienza=munmap", 1)
        self.assertFalse(result_tlb(text, "hilos")[0])

    def test_error_explicit_fails(self):
        self.assertFalse(result_tlb(serial().replace("[T033-TLB] PASS", "[T033-ERROR] 1\n[T033-TLB] PASS"), "hilos")[0])

    def test_semantics_incomplete_fails(self):
        self.assertFalse(result_tlb(serial().replace("errno=12", "errno=22"), "hilos")[0])

    def test_record_duplicate_fails(self):
        line = "[T033-TLB] modo=hilos fase=mmap paginas=4096 inicio=100 fin=200 delta=100\n"
        self.assertFalse(result_tlb(serial().replace(line, line * 2), "hilos")[0])

    def test_mode_invalid(self):
        with self.assertRaises(ValueError):
            result_tlb(serial(), "otro")


if __name__ == "__main__":
    unittest.main(verbosity=2)
