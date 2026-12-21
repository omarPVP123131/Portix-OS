#!/usr/bin/env python3
"""Controles de selección y aislamiento del ejecutor T-035."""
import unittest
from types import SimpleNamespace
from unittest.mock import patch
from scripts import probe_t035_b203 as s


class Tests(unittest.TestCase):
    def test_default_runs_all(self):
        self.assertEqual(s.select_modes(""), s.MODES)

    def test_selection_sorts_as_asks(self):
        self.assertEqual(s.select_modes("fork,madvise"), ("fork", "madvise"))

    def test_mode_invented_rejects(self):
        with self.assertRaises(ValueError):
            s.select_modes("fork,inventado")

    def test_duplicate_rejects(self):
        with self.assertRaises(ValueError):
            s.select_modes("fork,fork")

    def test_list_with_element_empty_rejects(self):
        with self.assertRaises(ValueError):
            s.select_modes("fork,")

    def test_forbids_inspect_vm_active(self):
        r = SimpleNamespace(proc=SimpleNamespace(poll=lambda: None), _img_copy="no-abrir.img")
        with patch("builtins.open", side_effect=AssertionError("no se debe abrir")):
            self.assertFalse(s.verify_elf_stopped_disk(r, "0" * 64))

    def test_vm_without_copy_no_passes(self):
        r = SimpleNamespace(proc=SimpleNamespace(poll=lambda: 0), _img_copy=None)
        self.assertFalse(s.verify_elf_stopped_disk(r, "0" * 64))


if __name__ == "__main__":
    unittest.main()
