#!/usr/bin/env python3
"""El control A/B no acepta un PID incorrecto, un fallo ajeno ni un timeout."""
import unittest
from probe_t006_sigreset import NAME, evaluate


def log(marker, leader_code=0, child_code=None):
    s=f"PROC: create PID=3 name='{NAME}' entry=0x400000\n{marker}\n"
    if child_code is not None:
        s+=f"PROC: exit PID=4 name='{NAME}' code={child_code << 8} marcos_libres=10\n"
    return s+f"PROC: exit PID=3 name='{NAME}' code={leader_code} marcos_libres=10\n"

class TestProbeReset(unittest.TestCase):
    def test_accepts_candidate_strict(self):
        self.assertTrue(evaluate('inspect',log('[T006-SIGRESET-INSPECT-PASS]'),True,False)[0])
    def test_requires_console(self):
        self.assertFalse(evaluate('inspect',log('[T006-SIGRESET-INSPECT-PASS]'),False,False)[0])
    def test_requires_leader_zero_no_only_child(self):
        t=log('[T006-SIGRESET-INSPECT-PASS]',51,0)
        self.assertFalse(evaluate('inspect',t,True,False)[0])
    def test_requires_marker(self):
        self.assertFalse(evaluate('inspect',log('otro'),True,False)[0])
    def test_forbids_failure_unexpected(self):
        t=log('[T006-SIGRESET-INSPECT-PASS]\n[T006-SIGRESET-INSPECT-FAIL]')
        self.assertFalse(evaluate('inspect',t,True,False)[0])
    def test_control_requires_marker_specific_and_child(self):
        ok=log('[T006-SIGRESET-REPEAT-OLD]',52,91)
        self.assertTrue(evaluate('repeat',ok,True,True)[0])
        for t in (log('fallo ajeno',52,91),log('[T006-SIGRESET-REPEAT-OLD]',52,None),
                  log('[T006-SIGRESET-REPEAT-OLD]',52,90),log('[T006-SIGRESET-REPEAT-OLD]',51,91)):
            self.assertFalse(evaluate('repeat',t,True,True)[0])
    def test_fault_requires_marker_emitted_in_handler(self):
        self.assertFalse(evaluate('fault',log('[T006-SIGRESET-FAULT-PASS]'),True,False)[0])
        self.assertTrue(evaluate('fault',log('[T006-SIGRESET-FAULT-PASS]\n[T006-SIGRESET-FAULT-HANDLER]'),True,False)[0])
    def test_all_requires_all_cases(self):
        self.assertFalse(evaluate('all',log('[T006-SIGRESET-PASS]'),True,False)[0])
        marks='\n'.join(f'[T006-SIGRESET-{x}-PASS]' for x in ('INSPECT','REPEAT','NODEFER','FAULT'))
        marks+='\n[T006-SIGRESET-FAULT-HANDLER]\n[T006-SIGRESET-PASS]'
        self.assertTrue(evaluate('all',log(marks),True,False)[0])
    def test_control_all_no_invented(self):
        self.assertFalse(evaluate('all',log('[T006-SIGRESET-PASS]'),True,True)[0])

if __name__=='__main__': unittest.main()
