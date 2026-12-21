import unittest
from probe_t006_sigsuspend_ignpend import NAME,OLD,OK,evaluate

def sample(marker,code=0):
    return f"PROC: create PID=3 name='{NAME}'\n{marker}\nPROC: exit PID=3 name='{NAME}' code={code} \n"

class TestIgnoredPending(unittest.TestCase):
    def test_v49_two_failures_required(self):
        for case,(marker,code) in OLD.items():
            self.assertTrue(evaluate(case,sample(marker,code),True,'v49')[0])
            self.assertFalse(evaluate(case,sample(marker,0),True,'v49')[0])
            self.assertFalse(evaluate(case,sample('timeout',code),True,'v49')[0])
    def test_v50a_mixed(self):
        self.assertTrue(evaluate('multi',sample(OK['multi']),True,'v50a')[0])
        self.assertTrue(evaluate('rtqueue',sample(*OLD['rtqueue']),True,'v50a')[0])
        self.assertFalse(evaluate('multi',sample(*OLD['multi']),True,'v50a')[0])
        self.assertFalse(evaluate('all',sample(OK['all']),True,'v50a')[0])
    def test_current_no_accepts_old_fail_nor_timeout(self):
        for case,marker in OK.items():
            text=marker+'\n'+OK['multi']+'\n'+OK['rtqueue'] if case=='all' else marker
            self.assertTrue(evaluate(case,sample(text),True,'current')[0])
            self.assertFalse(evaluate(case,sample(text),False,'current')[0])
            self.assertFalse(evaluate(case,sample(text+'\n[T006-SIGSUSPEND-IGM-OLD]'),True,'current')[0])
    def test_leader_and_child_different(self):
        text=sample(OK['multi'],9)+f"PROC: exit PID=4 name='{NAME}' code=0 \n"
        self.assertFalse(evaluate('multi',text,True,'current')[0])
    def test_profile_invalid(self):
        self.assertFalse(evaluate('inventado','',True,'current')[0])
        self.assertFalse(evaluate('multi','',True,'otro')[0])
if __name__=='__main__': unittest.main()
