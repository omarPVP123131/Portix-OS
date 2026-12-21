import unittest
from probe_t006_sigsuspend_glibc import NAME,OLD,evaluate

def sample(marker,leader=0,child=None,switched=False):
    trace=("[FORK] parent PID=3 created child PID=4\n"
           "[T006-SIGSUSPEND-GLIBC-WAKE-READY]\nSCHED[0]: PID 3 → 4\n") if switched else ""
    s=f"PROC: create PID=3 name='{NAME}'\n{trace}{marker}\n"
    if child is not None: s+=f"PROC: exit PID=4 name='{NAME}' code={child} \n"
    return s+f"PROC: exit PID=3 name='{NAME}' code={leader} \n"

class TestProbeSigSuspendGlibc(unittest.TestCase):
    def test_control_marker_and_code_exact(self):
        for case,(marker,code) in OLD.items():
            child=0 if case=='wake' else None
            self.assertTrue(evaluate(case,sample(marker,code,child,True),True,True)[0])
            self.assertFalse(evaluate(case,sample(marker,0,child,True),True,True)[0])
            self.assertFalse(evaluate(case,sample('timeout',code,child,True),True,True)[0])
    def test_without_console_or_with_failure_no_passes(self):
        p='[T006-SIGSUSPEND-GLIBC-PENDING-PASS]'
        self.assertFalse(evaluate('pending',sample(p),False,False)[0])
        self.assertFalse(evaluate('pending',sample(p+'\n[T006-SIGSUSPEND-GLIBC-WAKE-FAIL]'),True,False)[0])
    def test_child_no_replaces_leader_nor_handover(self):
        p='[T006-SIGSUSPEND-GLIBC-WAKE-PASS]'
        self.assertFalse(evaluate('wake',sample(p,1,0,True),True,False)[0])
        self.assertFalse(evaluate('wake',sample(p,0,None,True),True,False)[0])
        self.assertFalse(evaluate('wake',sample(p,0,0,False),True,False)[0])
        self.assertTrue(evaluate('wake',sample(p,0,0,True),True,False)[0])
    def test_all_requires_both(self):
        a='[T006-SIGSUSPEND-GLIBC-PASS]'
        self.assertFalse(evaluate('all',sample(a,0,0,True),True,False)[0])
        all_markers=a+'\n[T006-SIGSUSPEND-GLIBC-PENDING-PASS]\n[T006-SIGSUSPEND-GLIBC-WAKE-PASS]'
        self.assertTrue(evaluate('all',sample(all_markers,0,0,True),True,False)[0])
        self.assertFalse(evaluate('all',sample(all_markers,0,0,True),True,True)[0])
if __name__=='__main__': unittest.main()
