import unittest
from sonda_t006_ppoll_glibc import NAME,OK,OLD,READY,evaluar

def sample(case,control=False):
    m,c=OLD[case] if control and case in OLD else (OK[case],0)
    s=f"PROC: create PID=3 name='{NAME}'\n"
    if case=='all':s+=OK['time']+'\n'+OK['pending']+'\n'
    if case in ('wake','all'):
        s+=f"[FORK] parent PID=3 created child PID=4\n{READY}\nSCHED[0]: PID 3 → 4\n"
        s+=f"PROC: exit PID=4 name='{NAME}' code=0 \n"
        if case=='all':s+=OK['wake']+'\n'
    return s+f"{m}\nPROC: exit PID=3 name='{NAME}' code={c} \n"

class TestSondaGlibcPpoll(unittest.TestCase):
    def test_candidato(self):
        for case in OK:self.assertTrue(evaluar(case,sample(case),True,False)[0],case)
    def test_control(self):
        for case in OLD:
            self.assertTrue(evaluar(case,sample(case,True),True,True)[0],case)
            self.assertFalse(evaluar(case,sample(case,True),True,False)[0],case)
            self.assertFalse(evaluar(case,sample(case),True,True)[0],case)
            self.assertFalse(evaluar(case,sample(case,True).replace(f'code={OLD[case][1]}','code=0'),True,True)[0],case)
        self.assertFalse(evaluar('all',sample('all'),True,True)[0])
    def test_consola_lider_y_marcas(self):
        self.assertFalse(evaluar('time',sample('time'),False,False)[0])
        self.assertFalse(evaluar('time',sample('time').replace('PID=3 name=', 'PID=8 name=',1),True,False)[0])
        self.assertFalse(evaluar('all',sample('all').replace(OK['pending'],''),True,False)[0])
        self.assertFalse(evaluar('wake',sample('wake')+'[T006-PPOLL-GLIBC-EXTRA-FAIL]',True,False)[0])
    def test_hijo_y_cesion(self):
        s=sample('wake')
        self.assertFalse(evaluar('wake',s.replace('PID 3 → 4','PID 3 → 5'),True,False)[0])
        self.assertFalse(evaluar('wake',s.replace('PID=4 name=', 'PID=6 name='),True,False)[0])
        self.assertFalse(evaluar('wake',s.replace('code=0','code=9',1),True,False)[0])
    def test_marcadores_opuestos_y_caso_invalido(self):
        self.assertFalse(evaluar('pending',sample('pending',True)+OK['pending'],True,True)[0])
        self.assertFalse(evaluar('nope','',True,False)[0])
if __name__=='__main__':unittest.main()
