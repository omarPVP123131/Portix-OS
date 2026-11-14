#!/usr/bin/env python3
"""A/B: marcadores, PID líder/hijos, retorno a consola y cesión observable."""
import unittest
from sonda_t006_sigsuspend import NAME, CONTROL, cambio_a_hijo, evaluar

def trace(which,child=4):
    return (f"[FORK] parent PID=3 created child PID={child}\n"
            f"[T006-SIGSUSPEND-{which}-READY]\nSCHED[0]: PID 3 → {child}\n")

def sample(marker, code=0, child=None, switched=""):
    s=f"PROC: create PID=3 name='{NAME}' entry=0x400000\n{switched}{marker}\n"
    if child is not None: s+=f"PROC: exit PID=4 name='{NAME}' code={child}\n"
    return s+f"PROC: exit PID=3 name='{NAME}' code={code}\n"

class TestSondaSigSuspend(unittest.TestCase):
    def test_candidato_valido(self):
        self.assertTrue(evaluar('size',sample('[T006-SIGSUSPEND-SIZE-PASS]'),True,False)[0])
    def test_control_especifico(self):
        self.assertTrue(evaluar('pending',sample(CONTROL,42),True,True)[0])
        for log in (sample(CONTROL,0),sample('fallo ajeno',42),sample(CONTROL+'\n[T006-SIGSUSPEND-PENDING-FAIL]',42)):
            self.assertFalse(evaluar('pending',log,True,True)[0])
    def test_no_basta_hijo_cero(self):
        self.assertFalse(evaluar('size',sample('[T006-SIGSUSPEND-SIZE-PASS]',2,0),True,False)[0])
    def test_exige_consola(self):
        self.assertFalse(evaluar('size',sample('[T006-SIGSUSPEND-SIZE-PASS]'),False,False)[0])
    def test_fallo_inesperado_rechazado(self):
        t=sample('[T006-SIGSUSPEND-SIZE-PASS]\n[T006-SIGSUSPEND-WAKE-OLD]')
        self.assertFalse(evaluar('size',t,True,False)[0])
    def test_all_exige_marcadores_y_dos_cesiones(self):
        self.assertFalse(evaluar('all',sample('[T006-SIGSUSPEND-PASS]'),True,False)[0])
        markers='\n'.join(f'[T006-SIGSUSPEND-{x}-PASS]' for x in ('SIZE','PENDING','WAKE','IGN','DEFAULT'))
        exits=f"PROC: exit PID=5 name='{NAME}' code=0 \nPROC: exit PID=6 name='{NAME}' code=10 \n"
        text=sample(markers+'\n[T006-SIGSUSPEND-PASS]\n'+exits,0,0,trace('WAKE',4)+trace('IGN',5))
        self.assertTrue(evaluar('all',text,True,False)[0])
        self.assertFalse(evaluar('all',text.replace('SCHED[0]: PID 3 → 5','SCHED[0]: PID 3 → 9'),True,False)[0])
    def test_control_despertar_exige_alarma_codigo_cesion(self):
        for caso, which, marker, code in (('wake','WAKE','[T006-SIGSUSPEND-WAKE-OLD] despertador de seguridad',43),
                                          ('ignored','IGN','[T006-SIGSUSPEND-IGN-OLD] despertador de seguridad',44)):
            self.assertTrue(evaluar(caso,sample(marker,code,0,trace(which)),True,True)[0])
            self.assertFalse(evaluar(caso,sample(marker,0,0,trace(which)),True,True)[0])
            self.assertFalse(evaluar(caso,sample('timeout',code,0,trace(which)),True,True)[0])
            self.assertFalse(evaluar(caso,sample(marker,code,0),True,True)[0])
        self.assertFalse(evaluar('all',sample('[T006-SIGSUSPEND-PASS]'),True,True)[0])
    def test_cesion_antes_de_salida_y_al_hijo_correcto(self):
        t=trace('WAKE')
        self.assertTrue(cambio_a_hijo(t,'3','[T006-SIGSUSPEND-WAKE-READY]'))
        self.assertFalse(cambio_a_hijo(t.replace('→ 4','→ 9'),'3','[T006-SIGSUSPEND-WAKE-READY]'))
        self.assertFalse(cambio_a_hijo(t.replace('SCHED','PROC: exit PID=4\nSCHED'),'3','[T006-SIGSUSPEND-WAKE-READY]'))
        self.assertFalse(cambio_a_hijo(t,'8','[T006-SIGSUSPEND-WAKE-READY]'))
    def test_default_exige_estado_de_hijo(self):
        old='[T006-SIGSUSPEND-DEFAULT-OLD] accion mortal quedo bloqueada'
        self.assertTrue(evaluar('default',sample(old,45,97<<8),True,True)[0])
        self.assertFalse(evaluar('default',sample(old,45,0),True,True)[0])
        marker='[T006-SIGSUSPEND-DEFAULT-PASS]'
        self.assertTrue(evaluar('default',sample(marker,0,10),True,False)[0])
        self.assertFalse(evaluar('default',sample(marker,0,0),True,False)[0])
    def test_caso_desconocido(self):
        self.assertFalse(evaluar('inexistente','',True,False)[0])

if __name__=='__main__': unittest.main()
