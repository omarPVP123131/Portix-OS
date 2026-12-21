#!/usr/bin/env python3
"""A/B: marcadores, PID líder/hijos, retorno a consola y cesión observable."""
import unittest
from probe_t006_sigsuspend import NAME, CONTROL, change_a_child, evaluate

def trace(which,child=4):
    return (f"[FORK] parent PID=3 created child PID={child}\n"
            f"[T006-SIGSUSPEND-{which}-READY]\nSCHED[0]: PID 3 → {child}\n")

def sample(marker, code=0, child=None, switched=""):
    s=f"PROC: create PID=3 name='{NAME}' entry=0x400000\n{switched}{marker}\n"
    if child is not None: s+=f"PROC: exit PID=4 name='{NAME}' code={child}\n"
    return s+f"PROC: exit PID=3 name='{NAME}' code={code}\n"

class TestProbeSigSuspend(unittest.TestCase):
    def test_candidate_valid(self):
        self.assertTrue(evaluate('size',sample('[T006-SIGSUSPEND-SIZE-PASS]'),True,False)[0])
    def test_control_specific(self):
        self.assertTrue(evaluate('pending',sample(CONTROL,42),True,True)[0])
        for log in (sample(CONTROL,0),sample('fallo ajeno',42),sample(CONTROL+'\n[T006-SIGSUSPEND-PENDING-FAIL]',42)):
            self.assertFalse(evaluate('pending',log,True,True)[0])
    def test_no_suffices_child_zero(self):
        self.assertFalse(evaluate('size',sample('[T006-SIGSUSPEND-SIZE-PASS]',2,0),True,False)[0])
    def test_requires_console(self):
        self.assertFalse(evaluate('size',sample('[T006-SIGSUSPEND-SIZE-PASS]'),False,False)[0])
    def test_failure_unexpected_rejected(self):
        t=sample('[T006-SIGSUSPEND-SIZE-PASS]\n[T006-SIGSUSPEND-WAKE-OLD]')
        self.assertFalse(evaluate('size',t,True,False)[0])
    def test_all_requires_markers_and_two_handovers(self):
        self.assertFalse(evaluate('all',sample('[T006-SIGSUSPEND-PASS]'),True,False)[0])
        markers='\n'.join(f'[T006-SIGSUSPEND-{x}-PASS]' for x in ('SIZE','PENDING','WAKE','IGN','DEFAULT'))
        exits=f"PROC: exit PID=5 name='{NAME}' code=0 \nPROC: exit PID=6 name='{NAME}' code=10 \n"
        text=sample(markers+'\n[T006-SIGSUSPEND-PASS]\n'+exits,0,0,trace('WAKE',4)+trace('IGN',5))
        self.assertTrue(evaluate('all',text,True,False)[0])
        self.assertFalse(evaluate('all',text.replace('SCHED[0]: PID 3 → 5','SCHED[0]: PID 3 → 9'),True,False)[0])
    def test_control_wake_requires_alarm_code_handover(self):
        for case, which, marker, code in (('wake','WAKE','[T006-SIGSUSPEND-WAKE-OLD] despertador de seguridad',43),
                                          ('ignored','IGN','[T006-SIGSUSPEND-IGN-OLD] despertador de seguridad',44)):
            self.assertTrue(evaluate(case,sample(marker,code,0,trace(which)),True,True)[0])
            self.assertFalse(evaluate(case,sample(marker,0,0,trace(which)),True,True)[0])
            self.assertFalse(evaluate(case,sample('timeout',code,0,trace(which)),True,True)[0])
            self.assertFalse(evaluate(case,sample(marker,code,0),True,True)[0])
        self.assertFalse(evaluate('all',sample('[T006-SIGSUSPEND-PASS]'),True,True)[0])
    def test_handover_before_of_output_and_to_child_correct(self):
        t=trace('WAKE')
        self.assertTrue(change_a_child(t,'3','[T006-SIGSUSPEND-WAKE-READY]'))
        self.assertFalse(change_a_child(t.replace('→ 4','→ 9'),'3','[T006-SIGSUSPEND-WAKE-READY]'))
        self.assertFalse(change_a_child(t.replace('SCHED','PROC: exit PID=4\nSCHED'),'3','[T006-SIGSUSPEND-WAKE-READY]'))
        self.assertFalse(change_a_child(t,'8','[T006-SIGSUSPEND-WAKE-READY]'))
    def test_default_requires_state_of_child(self):
        old='[T006-SIGSUSPEND-DEFAULT-OLD] accion mortal quedo bloqueada'
        self.assertTrue(evaluate('default',sample(old,45,97<<8),True,True)[0])
        self.assertFalse(evaluate('default',sample(old,45,0),True,True)[0])
        marker='[T006-SIGSUSPEND-DEFAULT-PASS]'
        self.assertTrue(evaluate('default',sample(marker,0,10),True,False)[0])
        self.assertFalse(evaluate('default',sample(marker,0,0),True,False)[0])
    def test_case_unknown(self):
        self.assertFalse(evaluate('inexistente','',True,False)[0])

if __name__=='__main__': unittest.main()
