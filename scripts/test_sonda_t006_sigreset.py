#!/usr/bin/env python3
"""El control A/B no acepta un PID incorrecto, un fallo ajeno ni un timeout."""
import unittest
from sonda_t006_sigreset import NAME, evaluar


def log(marker, leader_code=0, child_code=None):
    s=f"PROC: create PID=3 name='{NAME}' entry=0x400000\n{marker}\n"
    if child_code is not None:
        s+=f"PROC: exit PID=4 name='{NAME}' code={child_code << 8} marcos_libres=10\n"
    return s+f"PROC: exit PID=3 name='{NAME}' code={leader_code} marcos_libres=10\n"

class TestSondaReset(unittest.TestCase):
    def test_acepta_candidato_estricto(self):
        self.assertTrue(evaluar('inspect',log('[T006-SIGRESET-INSPECT-PASS]'),True,False)[0])
    def test_exige_consola(self):
        self.assertFalse(evaluar('inspect',log('[T006-SIGRESET-INSPECT-PASS]'),False,False)[0])
    def test_exige_lider_cero_no_solo_hijo(self):
        t=log('[T006-SIGRESET-INSPECT-PASS]',51,0)
        self.assertFalse(evaluar('inspect',t,True,False)[0])
    def test_exige_marcador(self):
        self.assertFalse(evaluar('inspect',log('otro'),True,False)[0])
    def test_prohibe_fallo_inesperado(self):
        t=log('[T006-SIGRESET-INSPECT-PASS]\n[T006-SIGRESET-INSPECT-FAIL]')
        self.assertFalse(evaluar('inspect',t,True,False)[0])
    def test_control_requiere_marcador_especifico_y_hijo(self):
        ok=log('[T006-SIGRESET-REPEAT-OLD]',52,91)
        self.assertTrue(evaluar('repeat',ok,True,True)[0])
        for t in (log('fallo ajeno',52,91),log('[T006-SIGRESET-REPEAT-OLD]',52,None),
                  log('[T006-SIGRESET-REPEAT-OLD]',52,90),log('[T006-SIGRESET-REPEAT-OLD]',51,91)):
            self.assertFalse(evaluar('repeat',t,True,True)[0])
    def test_fault_exige_marcador_emitido_en_handler(self):
        self.assertFalse(evaluar('fault',log('[T006-SIGRESET-FAULT-PASS]'),True,False)[0])
        self.assertTrue(evaluar('fault',log('[T006-SIGRESET-FAULT-PASS]\n[T006-SIGRESET-FAULT-HANDLER]'),True,False)[0])
    def test_all_exige_todos_los_casos(self):
        self.assertFalse(evaluar('all',log('[T006-SIGRESET-PASS]'),True,False)[0])
        marks='\n'.join(f'[T006-SIGRESET-{x}-PASS]' for x in ('INSPECT','REPEAT','NODEFER','FAULT'))
        marks+='\n[T006-SIGRESET-FAULT-HANDLER]\n[T006-SIGRESET-PASS]'
        self.assertTrue(evaluar('all',log(marks),True,False)[0])
    def test_control_all_no_inventado(self):
        self.assertFalse(evaluar('all',log('[T006-SIGRESET-PASS]'),True,True)[0])

if __name__=='__main__': unittest.main()
