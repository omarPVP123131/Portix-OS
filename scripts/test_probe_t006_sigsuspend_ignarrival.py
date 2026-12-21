import unittest
from probe_t006_sigsuspend_ignarrival import NAME,READY,BLOCKED,PASS,OLD,evaluate

def sample(control=False):
    parent,child=3,4
    marker,leader,sub=(OLD,63,91<<8) if control else (PASS,0,0)
    return (f"PROC: create PID={parent} name='{NAME}'\n"
            f"[FORK] parent PID={parent} created child PID={child}\n{BLOCKED}\n{READY}\n"
            f"SCHED[0]: PID {parent} → {child}\n"
            f"PROC: exit PID={child} name='{NAME}' code={sub} \n{marker}\n"
            f"PROC: exit PID={parent} name='{NAME}' code={leader} \n")

class TestIgnoredToArrive(unittest.TestCase):
    def test_candidate_and_control_require_results_opposite(self):
        self.assertTrue(evaluate(sample(),True,False)[0])
        self.assertTrue(evaluate(sample(True),True,True)[0])
        self.assertFalse(evaluate(sample(True),True,False)[0])
        self.assertFalse(evaluate(sample(),True,True)[0])
    def test_requires_signals_blocked(self):
        self.assertFalse(evaluate(sample().replace(BLOCKED,''),True,False)[0])
    def test_requires_handover_and_no_only_child(self):
        self.assertFalse(evaluate(sample().replace('PID 3 → 4','PID 3 → 9'),True,False)[0])
        self.assertFalse(evaluate(sample().replace('PID=4 name=', 'PID=8 name='),True,False)[0])
    def test_requires_leader_and_console(self):
        self.assertFalse(evaluate(sample().replace('PID=3 name=', 'PID=8 name=',1),True,False)[0])
        self.assertFalse(evaluate(sample(),False,False)[0])
    def test_rejects_failures_interleaved(self):
        self.assertFalse(evaluate(sample()+'[T006-SIGSUSPEND-IGA-FAIL]',True,False)[0])
        self.assertFalse(evaluate(sample(True)+'[T006-SIGSUSPEND-IGA-FAIL]',True,True)[0])
if __name__=='__main__': unittest.main()
