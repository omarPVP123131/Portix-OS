import unittest
from probe_t006_sigsuspend_ignpend import NAME,OLD,OK,evaluar

def sample(marker,code=0):
    return f"PROC: create PID=3 name='{NAME}'\n{marker}\nPROC: exit PID=3 name='{NAME}' code={code} \n"

class TestIgnoradasPendientes(unittest.TestCase):
    def test_v49_dos_fallos_exigidos(self):
        for case,(marker,code) in OLD.items():
            self.assertTrue(evaluar(case,sample(marker,code),True,'v49')[0])
            self.assertFalse(evaluar(case,sample(marker,0),True,'v49')[0])
            self.assertFalse(evaluar(case,sample('timeout',code),True,'v49')[0])
    def test_v50a_mixto(self):
        self.assertTrue(evaluar('multi',sample(OK['multi']),True,'v50a')[0])
        self.assertTrue(evaluar('rtqueue',sample(*OLD['rtqueue']),True,'v50a')[0])
        self.assertFalse(evaluar('multi',sample(*OLD['multi']),True,'v50a')[0])
        self.assertFalse(evaluar('all',sample(OK['all']),True,'v50a')[0])
    def test_actual_no_acepta_old_fail_ni_timeout(self):
        for case,marker in OK.items():
            text=marker+'\n'+OK['multi']+'\n'+OK['rtqueue'] if case=='all' else marker
            self.assertTrue(evaluar(case,sample(text),True,'current')[0])
            self.assertFalse(evaluar(case,sample(text),False,'current')[0])
            self.assertFalse(evaluar(case,sample(text+'\n[T006-SIGSUSPEND-IGM-OLD]'),True,'current')[0])
    def test_lider_y_hijo_distintos(self):
        text=sample(OK['multi'],9)+f"PROC: exit PID=4 name='{NAME}' code=0 \n"
        self.assertFalse(evaluar('multi',text,True,'current')[0])
    def test_perfil_invalido(self):
        self.assertFalse(evaluar('inventado','',True,'current')[0])
        self.assertFalse(evaluar('multi','',True,'otro')[0])
if __name__=='__main__': unittest.main()
