import unittest
from probe_t006_ppoll_ignarrival import NAME,CASES,READY,OK,BLOCKED,PASS,OLD,evaluate

def sample(case,control=False):
    chosen=CASES if case=='all' else (case,)
    s=f"PROC: create PID=3 name='{NAME}'\n"
    for i,c in enumerate(chosen,4):
        s+=f"{BLOCKED}\n[FORK] parent PID=3 created child PID={i}\n{READY[c]}\nSCHED[0]: PID 3 → {i}\n"
        s+=f"PROC: exit PID={i} name='{NAME}' code={91<<8 if control else 0} \n"
        s+=((OLD if control else OK[c])+'\n')
    return s+(PASS+'\n' if case=='all' else '')+f"PROC: exit PID=3 name='{NAME}' code={63 if control else 0} \n"

class TestPollIgnArrival(unittest.TestCase):
    def test_both_profiles(self):
        for c in CASES:
            self.assertTrue(evaluate(c,sample(c),True,False)[0]);self.assertTrue(evaluate(c,sample(c,True),True,True)[0])
            self.assertFalse(evaluate(c,sample(c,True),True,False)[0]);self.assertFalse(evaluate(c,sample(c),True,True)[0])
        self.assertTrue(evaluate('all',sample('all'),True,False)[0]);self.assertFalse(evaluate('all',sample('all'),True,True)[0])
    def test_rejects_missing(self):
        s=sample('all')
        self.assertFalse(evaluate('all',s.replace(BLOCKED,'',1),True,False)[0])
        self.assertFalse(evaluate('all',s.replace(OK['poll'],''),True,False)[0])
        self.assertFalse(evaluate('all',s.replace('PID 3 → 5','PID 3 → 6'),True,False)[0])
        self.assertFalse(evaluate('all',s.replace('PID=6 name=', 'PID=4 name='),True,False)[0])
        self.assertFalse(evaluate('all',s,False,False)[0])
    def test_rejects_failures(self):
        s=sample('mask',True)
        self.assertFalse(evaluate('mask',s.replace('code=23296','code=0'),True,True)[0])
        self.assertFalse(evaluate('mask',s+OK['mask'],True,True)[0])
        self.assertFalse(evaluate('mask',sample('mask')+'[T006-PPOLL-IGA-FAIL]',True,False)[0])
        self.assertFalse(evaluate('x','',True,False)[0])
if __name__=='__main__':unittest.main()
