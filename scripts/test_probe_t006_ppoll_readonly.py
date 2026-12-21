import unittest
from probe_t006_ppoll_readonly import NAME,OK,OLD,evaluate

def sample(case,control=False):
    m,c=OLD[case] if control else (OK[case],0)
    return f"PROC: create PID=3 name='{NAME}'\n"+(OK['time']+'\n'+OK['eintr']+'\n' if case=='all' else '')+f"{m}\nPROC: exit PID=3 name='{NAME}' code={c} \n"
class TestPpollReadonly(unittest.TestCase):
    def test_profiles(self):
        for c in OK:self.assertTrue(evaluate(c,sample(c),True,False)[0])
        for c in OLD:
            self.assertTrue(evaluate(c,sample(c,True),True,True)[0]);self.assertFalse(evaluate(c,sample(c,True),True,False)[0]);self.assertFalse(evaluate(c,sample(c),True,True)[0])
        self.assertFalse(evaluate('all',sample('all'),True,True)[0])
    def test_rejects_failures_and_missing(self):
        s=sample('all')
        self.assertFalse(evaluate('all',s.replace(OK['time'],''),True,False)[0]);self.assertFalse(evaluate('all',s,False,False)[0])
        self.assertFalse(evaluate('time',sample('time',True).replace('code=85','code=0'),True,True)[0])
        self.assertFalse(evaluate('time',sample('time',True)+OK['time'],True,True)[0])
        self.assertFalse(evaluate('eintr',sample('eintr')+'[T006-PPOLL-RO-OTHER-FAIL]',True,False)[0])
        self.assertFalse(evaluate('x','',True,False)[0])
if __name__=='__main__':unittest.main()
