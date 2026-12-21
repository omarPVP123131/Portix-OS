import unittest
from probe_t006_ppoll_glibc import NAME,OK,OLD,READY,evaluate

def sample(case,control=False):
    m,c=OLD[case] if control and case in OLD else (OK[case],0)
    s=f"PROC: create PID=3 name='{NAME}'\n"
    if case=='all':s+=OK['time']+'\n'+OK['pending']+'\n'
    if case in ('wake','all'):
        s+=f"[FORK] parent PID=3 created child PID=4\n{READY}\nSCHED[0]: PID 3 → 4\n"
        s+=f"PROC: exit PID=4 name='{NAME}' code=0 \n"
        if case=='all':s+=OK['wake']+'\n'
    return s+f"{m}\nPROC: exit PID=3 name='{NAME}' code={c} \n"

class TestProbeGlibcPpoll(unittest.TestCase):
    def test_candidate(self):
        for case in OK:self.assertTrue(evaluate(case,sample(case),True,False)[0],case)
    def test_control(self):
        for case in OLD:
            self.assertTrue(evaluate(case,sample(case,True),True,True)[0],case)
            self.assertFalse(evaluate(case,sample(case,True),True,False)[0],case)
            self.assertFalse(evaluate(case,sample(case),True,True)[0],case)
            self.assertFalse(evaluate(case,sample(case,True).replace(f'code={OLD[case][1]}','code=0'),True,True)[0],case)
        self.assertFalse(evaluate('all',sample('all'),True,True)[0])
    def test_console_leader_and_marks(self):
        self.assertFalse(evaluate('time',sample('time'),False,False)[0])
        self.assertFalse(evaluate('time',sample('time').replace('PID=3 name=', 'PID=8 name=',1),True,False)[0])
        self.assertFalse(evaluate('all',sample('all').replace(OK['pending'],''),True,False)[0])
        self.assertFalse(evaluate('wake',sample('wake')+'[T006-PPOLL-GLIBC-EXTRA-FAIL]',True,False)[0])
    def test_child_and_handover(self):
        s=sample('wake')
        self.assertFalse(evaluate('wake',s.replace('PID 3 → 4','PID 3 → 5'),True,False)[0])
        self.assertFalse(evaluate('wake',s.replace('PID=4 name=', 'PID=6 name='),True,False)[0])
        self.assertFalse(evaluate('wake',s.replace('code=0','code=9',1),True,False)[0])
    def test_markers_opposite_and_case_invalid(self):
        self.assertFalse(evaluate('pending',sample('pending',True)+OK['pending'],True,True)[0])
        self.assertFalse(evaluate('nope','',True,False)[0])
if __name__=='__main__':unittest.main()
