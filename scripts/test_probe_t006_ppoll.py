import unittest
from probe_t006_ppoll import NAME,OK,OLD,READY,evaluate

def sample(case,control=False):
    marker,code=OLD[case] if control and case in OLD else (OK[case],0)
    text=f"PROC: create PID=3 name='{NAME}'\n"
    if case in READY:
        text+=f"[FORK] parent PID=3 created child PID=4\n{READY[case]}\nSCHED[0]: PID 3 → 4\n"
        text+=f"PROC: exit PID=4 name='{NAME}' code=0 \n"
    return text+f"{marker}\nPROC: exit PID=3 name='{NAME}' code={code} \n"

def sample_all():
    t=f"PROC: create PID=3 name='{NAME}'\n"
    for c in ('basic','time','pending'): t+=OK[c]+'\n'
    for n,c in enumerate(('nomask','ignored','infinite','pollzero','pollfd'),4):
        t+=f"[FORK] parent PID=3 created child PID={n}\n{READY[c]}\nSCHED[0]: PID 3 → {n}\n"
        t+=f"PROC: exit PID={n} name='{NAME}' code=0 \n{OK[c]}\n"
    return t+f"{OK['all']}\nPROC: exit PID=3 name='{NAME}' code=0 \n"

class TestProbePpoll(unittest.TestCase):
    def test_controls_require_failure_specific_and_code(self):
        for case in OLD:
            self.assertTrue(evaluate(case,sample(case,True),True,True)[0],case)
            self.assertFalse(evaluate(case,sample(case,True).replace('code='+str(OLD[case][1]),'code=0'),True,True)[0],case)
            self.assertFalse(evaluate(case,sample(case,True),True,False)[0],case)
            self.assertFalse(evaluate(case,sample(case),True,True)[0],case)
    def test_candidates(self):
        for case in OK:
            if case!='all': self.assertTrue(evaluate(case,sample(case),True,False)[0],case)
        self.assertTrue(evaluate('all',sample_all(),True,False)[0])
        self.assertFalse(evaluate('all',sample_all(),True,True)[0])
    def test_requires_console_and_leader(self):
        self.assertFalse(evaluate('basic',sample('basic'),False,False)[0])
        self.assertFalse(evaluate('basic',sample('basic').replace('PID=3 name=', 'PID=9 name=',1),True,False)[0])
    def test_child_correct_and_handover(self):
        s=sample('nomask')
        self.assertFalse(evaluate('nomask',s.replace('PID 3 → 4','PID 3 → 8'),True,False)[0])
        self.assertFalse(evaluate('nomask',s.replace('PID=4 name=', 'PID=9 name='),True,False)[0])
        self.assertFalse(evaluate('nomask',s.replace('code=0','code=1',1),True,False)[0])
    def test_all_requires_each_marker_and_five_children(self):
        s=sample_all()
        self.assertFalse(evaluate('all',s.replace(OK['pollzero'],''),True,False)[0])
        self.assertFalse(evaluate('all',s.replace('PID=8 name=', 'PID=4 name='),True,False)[0])
        self.assertFalse(evaluate('all',s.replace(READY['ignored'],''),True,False)[0])
    def test_rejects_failure_grafted_or_markers_opposite(self):
        self.assertFalse(evaluate('basic',sample('basic')+'[T006-POLL-FD-OLD]',True,False)[0])
        self.assertFalse(evaluate('time',sample('time',True)+OK['time'],True,True)[0])
        self.assertFalse(evaluate('time',sample('time',True)+'[T006-PPOLL-OTHER-FAIL]',True,True)[0])
    def test_case_invalid(self):
        self.assertFalse(evaluate('invalido','',True,False)[0])
if __name__=='__main__': unittest.main()
