import unittest
from probe_t006_ppoll_native import NAME,OK,OLD,READY,BLOCKED,evaluate

def sample(case,control=False):
    old=control and case in OLD
    marker,code=OLD[case] if old else (OK[case],0)
    t=f"PROC: create PID=3 name='{NAME}'\n"
    if case in READY:
        t+=f"[FORK] parent PID=3 created child PID=4\n"
        if case=='rt':t+=BLOCKED+'\n'
        t+=f"{READY[case]}\nSCHED[0]: PID 3 → 4\n"
        t+=f"PROC: exit PID=4 name='{NAME}' code={91<<8 if old and case=='rt' else 0} \n"
    elif case=='fatal':
        t+=f"[FORK] parent PID=3 created child PID=4\nPROC: exit PID=4 name='{NAME}' code={91<<8 if old else 10} \n"
    return t+f"{marker}\nPROC: exit PID=3 name='{NAME}' code={code} \n"

def sample_all():
    t=f"PROC: create PID=3 name='{NAME}'\n"
    for c in ('basic','efault','pending','errors','ready'):t+=OK[c]+'\n'
    for child,c in enumerate(('block','wake','null','rt'),4):
        t+=f"[FORK] parent PID=3 created child PID={child}\n"
        if c=='rt':t+=BLOCKED+'\n'
        t+=f"{READY[c]}\nSCHED[0]: PID 3 → {child}\nPROC: exit PID={child} name='{NAME}' code=0 \n{OK[c]}\n"
    t+=f"[FORK] parent PID=3 created child PID=8\nPROC: exit PID=8 name='{NAME}' code=10 \n"
    return t+OK['fatal']+'\n'+OK['all']+f"\nPROC: exit PID=3 name='{NAME}' code=0 \n"

class TestNativePpollRunner(unittest.TestCase):
    def test_candidate_and_control_profiles(self):
        for c in OK:
            if c!='all':self.assertTrue(evaluate(c,sample(c),True,False)[0],c)
        for c in OLD:
            self.assertTrue(evaluate(c,sample(c,True),True,True)[0],c)
            self.assertFalse(evaluate(c,sample(c),True,True)[0],c)
            self.assertFalse(evaluate(c,sample(c,True),True,False)[0],c)
    def test_control_requires_exact_old_and_exit(self):
        for c,(marker,code) in OLD.items():
            s=sample(c,True)
            self.assertFalse(evaluate(c,s.replace(marker,'[T006-NPPOLL-OTHER-OLD]'),True,True)[0],c)
            self.assertFalse(evaluate(c,s.replace(f'code={code} ', 'code=0 '),True,True)[0],c)
            self.assertFalse(evaluate(c,s+OK[c],True,True)[0],c)
    def test_requires_console_leader_and_no_foreign_failure(self):
        s=sample('basic')
        self.assertFalse(evaluate('basic',s,False,False)[0])
        self.assertFalse(evaluate('basic',s.replace('PID=3 name=', 'PID=9 name=',1),True,False)[0])
        self.assertFalse(evaluate('basic',s+'[T006-NPPOLL-OTHER-OLD]',True,False)[0])
        self.assertFalse(evaluate('basic',s+'[T006-NPPOLL-OTHER-FAIL]',True,False)[0])
    def test_async_requires_concrete_fork_switch_and_status(self):
        for c in READY:
            s=sample(c)
            self.assertFalse(evaluate(c,s.replace(f'child PID=4',f'child PID=9'),True,False)[0],c)
            self.assertFalse(evaluate(c,s.replace('PID 3 → 4','PID 3 → 9'),True,False)[0],c)
            self.assertFalse(evaluate(c,s.replace(f"PID=4 name='{NAME}' code=0",f"PID=4 name='{NAME}' code=1"),True,False)[0],c)
        self.assertFalse(evaluate('rt',sample('rt').replace(BLOCKED,''),True,False)[0])
        self.assertFalse(evaluate('rt',sample('rt',True).replace('code=23296','code=0'),True,True)[0])
    def test_fatal_needs_concrete_signal_exit_not_normal_exit(self):
        s=sample('fatal')
        self.assertFalse(evaluate('fatal',s.replace('code=10','code=0'),True,False)[0])
        self.assertFalse(evaluate('fatal',s.replace('child PID=4','child PID=5'),True,False)[0])
        old=sample('fatal',True)
        self.assertFalse(evaluate('fatal',old.replace('code=23296','code=10'),True,True)[0])
    def test_all_requires_all_markers_five_distinct_children_and_switches(self):
        s=sample_all();self.assertTrue(evaluate('all',s,True,False)[0])
        self.assertFalse(evaluate('all',s.replace(OK['pending'],''),True,False)[0])
        self.assertFalse(evaluate('all',s.replace(READY['rt'],''),True,False)[0])
        self.assertFalse(evaluate('all',s.replace('child PID=8','child PID=7'),True,False)[0])
        self.assertFalse(evaluate('all',s.replace('PID 3 → 6','PID 3 → 9'),True,False)[0])
        self.assertFalse(evaluate('all',s,True,True)[0])
    def test_invalid_case(self):self.assertFalse(evaluate('invalido','',True,False)[0])
if __name__=='__main__':unittest.main()
