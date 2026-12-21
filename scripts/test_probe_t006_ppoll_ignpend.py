import unittest
from probe_t006_ppoll_ignpend import NAME,OK,OLD,evaluar

def sample(case,profile):
    old=profile=='v51a' and case=='rtqueue';m,c=OLD[case] if old else (OK[case],0)
    return f"PROC: create PID=3 name='{NAME}'\n"+(OK['multi']+'\n'+OK['rtqueue']+'\n' if case=='all' else '')+f"{m}\nPROC: exit PID=3 name='{NAME}' code={c} \n"
class TestPollIgnPend(unittest.TestCase):
    def test_perfiles(self):
        for c in ('multi','rtqueue','all'):self.assertTrue(evaluar(c,sample(c,'current'),True,'current')[0])
        for c in ('multi','rtqueue'):self.assertTrue(evaluar(c,sample(c,'v51a'),True,'v51a')[0])
        self.assertFalse(evaluar('rtqueue',sample('rtqueue','v51a'),True,'current')[0])
        self.assertFalse(evaluar('rtqueue',sample('rtqueue','current'),True,'v51a')[0])
        self.assertFalse(evaluar('all',sample('all','current'),True,'v51a')[0])
    def test_rechaza_faltantes_y_contradiccion(self):
        s=sample('all','current')
        self.assertFalse(evaluar('all',s.replace(OK['multi'],''),True,'current')[0])
        self.assertFalse(evaluar('all',s,False,'current')[0])
        self.assertFalse(evaluar('rtqueue',sample('rtqueue','v51a')+OK['rtqueue'],True,'v51a')[0])
        self.assertFalse(evaluar('multi',sample('multi','current')+'[T006-PPOLL-IGRT-FAIL]',True,'current')[0])
        self.assertFalse(evaluar('multi',sample('multi','current').replace('code=0','code=1'),True,'current')[0])
if __name__=='__main__':unittest.main()
