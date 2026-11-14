import unittest
from sonda_t006_ppoll_readonly import NAME,OK,OLD,evaluar

def sample(case,control=False):
    m,c=OLD[case] if control else (OK[case],0)
    return f"PROC: create PID=3 name='{NAME}'\n"+(OK['time']+'\n'+OK['eintr']+'\n' if case=='all' else '')+f"{m}\nPROC: exit PID=3 name='{NAME}' code={c} \n"
class TestPpollReadonly(unittest.TestCase):
    def test_perfiles(self):
        for c in OK:self.assertTrue(evaluar(c,sample(c),True,False)[0])
        for c in OLD:
            self.assertTrue(evaluar(c,sample(c,True),True,True)[0]);self.assertFalse(evaluar(c,sample(c,True),True,False)[0]);self.assertFalse(evaluar(c,sample(c),True,True)[0])
        self.assertFalse(evaluar('all',sample('all'),True,True)[0])
    def test_rechaza_fallos_y_faltantes(self):
        s=sample('all')
        self.assertFalse(evaluar('all',s.replace(OK['time'],''),True,False)[0]);self.assertFalse(evaluar('all',s,False,False)[0])
        self.assertFalse(evaluar('time',sample('time',True).replace('code=85','code=0'),True,True)[0])
        self.assertFalse(evaluar('time',sample('time',True)+OK['time'],True,True)[0])
        self.assertFalse(evaluar('eintr',sample('eintr')+'[T006-PPOLL-RO-OTHER-FAIL]',True,False)[0])
        self.assertFalse(evaluar('x','',True,False)[0])
if __name__=='__main__':unittest.main()
