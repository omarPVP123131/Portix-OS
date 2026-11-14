import unittest
from sonda_t006_sigsuspend_glibc import NAME,OLD,evaluar

def sample(marker,leader=0,child=None,switched=False):
    trace=("[FORK] parent PID=3 created child PID=4\n"
           "[T006-SIGSUSPEND-GLIBC-WAKE-READY]\nSCHED[0]: PID 3 → 4\n") if switched else ""
    s=f"PROC: create PID=3 name='{NAME}'\n{trace}{marker}\n"
    if child is not None: s+=f"PROC: exit PID=4 name='{NAME}' code={child} \n"
    return s+f"PROC: exit PID=3 name='{NAME}' code={leader} \n"

class TestSondaSigSuspendGlibc(unittest.TestCase):
    def test_control_marcador_y_codigo_exacto(self):
        for case,(marker,code) in OLD.items():
            child=0 if case=='wake' else None
            self.assertTrue(evaluar(case,sample(marker,code,child,True),True,True)[0])
            self.assertFalse(evaluar(case,sample(marker,0,child,True),True,True)[0])
            self.assertFalse(evaluar(case,sample('timeout',code,child,True),True,True)[0])
    def test_sin_consola_o_con_fallo_no_pasa(self):
        p='[T006-SIGSUSPEND-GLIBC-PENDING-PASS]'
        self.assertFalse(evaluar('pending',sample(p),False,False)[0])
        self.assertFalse(evaluar('pending',sample(p+'\n[T006-SIGSUSPEND-GLIBC-WAKE-FAIL]'),True,False)[0])
    def test_hijo_no_sustituye_lider_ni_cesion(self):
        p='[T006-SIGSUSPEND-GLIBC-WAKE-PASS]'
        self.assertFalse(evaluar('wake',sample(p,1,0,True),True,False)[0])
        self.assertFalse(evaluar('wake',sample(p,0,None,True),True,False)[0])
        self.assertFalse(evaluar('wake',sample(p,0,0,False),True,False)[0])
        self.assertTrue(evaluar('wake',sample(p,0,0,True),True,False)[0])
    def test_all_exige_ambas(self):
        a='[T006-SIGSUSPEND-GLIBC-PASS]'
        self.assertFalse(evaluar('all',sample(a,0,0,True),True,False)[0])
        all_markers=a+'\n[T006-SIGSUSPEND-GLIBC-PENDING-PASS]\n[T006-SIGSUSPEND-GLIBC-WAKE-PASS]'
        self.assertTrue(evaluar('all',sample(all_markers,0,0,True),True,False)[0])
        self.assertFalse(evaluar('all',sample(all_markers,0,0,True),True,True)[0])
if __name__=='__main__': unittest.main()
