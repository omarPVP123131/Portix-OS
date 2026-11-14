import unittest
from sonda_t006_sigsuspend_ignarrival import NAME,READY,BLOCKED,PASS,OLD,evaluar

def sample(control=False):
    parent,child=3,4
    marker,leader,sub=(OLD,63,91<<8) if control else (PASS,0,0)
    return (f"PROC: create PID={parent} name='{NAME}'\n"
            f"[FORK] parent PID={parent} created child PID={child}\n{BLOCKED}\n{READY}\n"
            f"SCHED[0]: PID {parent} → {child}\n"
            f"PROC: exit PID={child} name='{NAME}' code={sub} \n{marker}\n"
            f"PROC: exit PID={parent} name='{NAME}' code={leader} \n")

class TestIgnoradaAlLlegar(unittest.TestCase):
    def test_candidato_y_control_exigen_resultados_opuestos(self):
        self.assertTrue(evaluar(sample(),True,False)[0])
        self.assertTrue(evaluar(sample(True),True,True)[0])
        self.assertFalse(evaluar(sample(True),True,False)[0])
        self.assertFalse(evaluar(sample(),True,True)[0])
    def test_exige_senales_bloqueadas(self):
        self.assertFalse(evaluar(sample().replace(BLOCKED,''),True,False)[0])
    def test_exige_cesion_y_no_solo_child(self):
        self.assertFalse(evaluar(sample().replace('PID 3 → 4','PID 3 → 9'),True,False)[0])
        self.assertFalse(evaluar(sample().replace('PID=4 name=', 'PID=8 name='),True,False)[0])
    def test_exige_lider_y_consola(self):
        self.assertFalse(evaluar(sample().replace('PID=3 name=', 'PID=8 name=',1),True,False)[0])
        self.assertFalse(evaluar(sample(),False,False)[0])
    def test_rechaza_fallos_intercalados(self):
        self.assertFalse(evaluar(sample()+'[T006-SIGSUSPEND-IGA-FAIL]',True,False)[0])
        self.assertFalse(evaluar(sample(True)+'[T006-SIGSUSPEND-IGA-FAIL]',True,True)[0])
if __name__=='__main__': unittest.main()
