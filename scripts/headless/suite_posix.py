"""Secciones de la suite: test_posix (tablas en posix_checks_*.py) y el ensayo de silicio real (T-272).
"""
import os

from .common import GREEN, POSIX_REQUIEREN_TOOLCHAIN, RED, RESET, YELLOW, dns_suite, ntp_suite
from .posix_checks_1 import POSIX_CHECKS_1
from .posix_checks_2 import POSIX_CHECKS_2
from .posix_checks_3 import POSIX_CHECKS_3
from .posix_checks_4 import POSIX_CHECKS_4
from .posix_checks_5 import POSIX_CHECKS_5


class PosixSuiteMixin:
    """Parte de PortixHeadlessRunner (runner.py): run_tests llama a cada sección en orden."""

    def _validate_posix_suite(self):
        """Sección «POSIX Conformance Test Suite (/bin/test_posix)» de la suite."""
        print("\n[*] Validating POSIX Conformance Test Suite (/bin/test_posix):")
        idx_posix = self.get_log_len()
        self.send_command("run test_posix")
        posix_finished, posix_log = self.wait_for_pattern("ALL POSIX TESTS COMPLETED SUCCESSFULLY", start_idx=idx_posix, timeout=float(os.environ.get("PORTIX_POSIX_TIMEOUT", "420")))
        with open("build/posix_log.txt", "w") as f:
            f.write(posix_log)
        print(f"  [NTP] servidor de la suite (10.0.2.2:{ntp_suite.PUERTO}): {ntp_suite.consultas()} consultas atendidas")
        print(f"  [DNS] servidor de la suite (10.0.2.2:{dns_suite.PUERTO}): {dns_suite.consultas()} consultas atendidas")

        # [CICLO 50 / Fase B.4] Tras toda la suite POSIX (miles de fork/exec/mmap) ningun
        # marco de usuario ha tenido que salir del monticulo: el asignador fisico los sirvio todos.
        self.execute_and_verify("mem", "respaldo-monticulo=0", "B.4: 0 marcos de usuario servidos por el monticulo tras la suite POSIX (asignador fisico en uso real)", timeout=5.0)


        posix_checks = (POSIX_CHECKS_1 + POSIX_CHECKS_2 + POSIX_CHECKS_3 + POSIX_CHECKS_4 + [
        # [T-245] En la ISO /boot no es la FAT de arranque: se exige que no lo sea.
        (("TEST 4913] ISO: /boot sin FAT de arranque como dice el contrato" if self.is_iso else "TEST 4913] /boot FAT32 de arranque solo lectura (L3c): kernel.bin regular "),
         "TEST 4913: /boot = FAT32 de arranque de solo lectura bajo el contrato (L3c)"),
        ] + POSIX_CHECKS_5)

        
        # [CICLO 46] Las pruebas de test_posix que eran tautologicas (sin ningun
        # syscall ni comprobacion real) ahora imprimen "[TEST N] NO-VERIFICADO".
        # No cuentan como PASS ni como FAIL: son PENDIENTES y se listan aparte.
        import re as _re
        # [CICLO 47] Tres categorias con etiqueta propia: PENDIENTE (convertible),
        # SIN-SUSTRATO (sin HW/subsistema real) y RESUMEN-DE-EPOCA (sin prueba propia).
        _cats = {}
        # [T-154] Las SIN-SUSTRATO llevan su ticket: "SIN-SUSTRATO (T-NNN):".
        for _n, _c in _re.findall(r'\[TEST (\d+)\] (PENDIENTE|SIN-SUSTRATO|RESUMEN-DE-EPOCA|NO-VERIFICADO)(?: \(T-\d+\))?:', posix_log):
            _cats[_n] = _c
        _no_verificadas = set(_cats)
        self.pendientes = getattr(self, "pendientes", [])
        self.pendientes_cat = getattr(self, "pendientes_cat", {})
        for pattern, label in posix_checks:
            _m = _re.search(r'TEST (\d+)\]', pattern)
            if self.omitir_dependientes and _m and int(_m.group(1)) in POSIX_REQUIEREN_TOOLCHAIN:
                self.omitidas += 1  # necesitan gcc/make/DOOM de las secciones lentas
                continue
            if _m and _m.group(1) in _no_verificadas:
                self.pendientes.append(label)
                _c = _cats[_m.group(1)]
                self.pendientes_cat[_c] = self.pendientes_cat.get(_c, 0) + 1
                continue
            if pattern in posix_log and label.startswith("TEST 5023:"):
                # [T-105, lote 6] portix-wl leyo los pixeles del cliente: su [T006-FRAME]
                # del segundo frame lleva el mismo FNV-1a que calculo el cliente.
                _h = _re.search(r'\[TEST 5023\] portix-wl compone .*hash=(\d+) ', posix_log)
                _fr = f"[T006-FRAME] seq=2 surface=8 buffer=16 64x64 formato=1 hash={_h.group(1)} no_uniforme=true" if _h else None
                if _fr is None or _fr not in posix_log:
                    print(f"    --> falta el [T006-FRAME] del servidor con el hash del cliente: {_fr}")
                    pattern = "\0no-esta"
            if pattern in posix_log and label.startswith("TEST 4939:"):
                # [2.2.0] Ademas del PASS de dentro: entre la marca y el PASS la serie no
                # puede llevar el fork ni el exit del hijo (sólo van a dmesg con 0).
                _h = _re.search(r'\[TEST 4939\] process_traces: .*\(hijo=(\d+)\)', posix_log)
                _i = posix_log.find("[T4939-INICIO]")
                _f = posix_log.find("[TEST 4939] process_traces:")
                _v = posix_log[_i:_f] if (_h and 0 <= _i < _f) else None
                if _v is None or f"created child PID={_h.group(1)}\n" in _v.replace("\r", "") \
                        or f"PROC: exit PID={_h.group(1)} " in _v:
                    print(f"    --> la serie lleva las trazas del hijo con process_traces=0 (o falta la marca)")
                    pattern = "\0no-esta"
            if pattern in posix_log:
                print(f"  {GREEN}✓{RESET} {label:42} [PASS]")
                self.results[label] = True
            else:
                print(f"  {RED}✗{RESET} {label:42} [FAIL]")
                self.results[label] = False
                import re
                test_num_m = re.search(r'\[TEST (\d+)\]', pattern)
                if test_num_m:
                    num = test_num_m.group(1)
                    idx = posix_log.find(f'[TEST {num}]')
                    if idx != -1:
                        # La línea entera (hasta 600): las de fallo llevan todas las
                        # medidas y con 120 caracteres no se veía cuál falló (4932, 4936).
                        _fin = posix_log.find("\n", idx)
                        _fin = len(posix_log) if _fin == -1 else _fin
                        print(f"    --> ACTUAL LOG: {posix_log[idx:min(_fin, idx + 600)].strip()}")
                    else:
                        print(f"    --> PATTERN NOT FOUND AT ALL: {pattern}")

        if self.pendientes:
            _d = ", ".join(f"{k}={v}" for k, v in sorted(self.pendientes_cat.items()))
            print(f"  {YELLOW}○{RESET} test_posix: {len(self.pendientes)} pruebas fuera del computo ({_d})")

    def _validate_real_silicon(self):
        """Sección «Ensayo de silicio real (NVMe, AHCI/SATA, xHCI/USB, HDA)» de la suite."""
        # ── FASE 4.9: SILICIO REAL (ensayo medido, no telemetría simulada) ───
        # Estos chequeos exigen EVIDENCIA MEDIDA en el arranque: identidad leída
        # del controlador, firma escrita por el anfitrión en el bloque 0 y ensayo
        # de ida y vuelta. Si el hardware no está presente, el kernel imprime
        # [SILICIO-AUSENTE] y estos chequeos FALLAN: la suite no puede pasar
        # "porque sí" con telemetría inventada.
        print("\n[*] Ensayo de silicio real (NVMe, AHCI/SATA, xHCI/USB, HDA):")
        sil_log = self.log
        sil_checks = [
            ("[SILICIO-PASS]", "Silicio: veredicto global [SILICIO-PASS]"),
            ("[SILICIO-NVME-LBA0]", "Silicio NVMe: bloque 0 leído por DMA"),
            ("firma del anfitrion=COINCIDE", "Silicio NVMe/SATA/USB: firma del bloque 0 COINCIDE"),
            ("[SILICIO-NVME-ROUNDTRIP]", "Silicio NVMe: escritura y relectura reales"),
            ("[SILICIO-SATA] controlador=SI disco=SI", "Silicio SATA: disco real operado por DMA"),
            ("[SILICIO-USB-DESCRIPTOR]", "Silicio USB: descriptor leído por EP0 (control real)"),
            ("[SILICIO-USB] controlador=SI descriptor=SI almacenamiento=SI", "Silicio USB: almacenamiento masivo verificado"),
            ("[SILICIO-USB-ROUNDTRIP]", "Silicio USB: escritura y relectura por Bulk-Only"),
            ("[SILICIO-HDA] controlador=SI codecs=1 identidad_por_verbos=SI", "Silicio HDA: identidad del códec por verbos"),
            ("identidad_por_verbos=SI vendor=0x000000001AF4", "Silicio HDA: VendorID real del códec"),
        ]
        for patron, etiqueta in sil_checks:
            if patron in sil_log:
                print(f"  {GREEN}✓{RESET} {etiqueta:52} [PASS]")
                self.results[etiqueta] = True
            else:
                print(f"  {RED}✗{RESET} {etiqueta:52} [FAIL]")
                self.results[etiqueta] = False
        # Un veredicto FAIL con hardware presente invalida el arranque entero.
        etiqueta_fail = "Silicio: sin [SILICIO-FAIL] con hardware presente"
        if "[SILICIO-FAIL]" not in sil_log:
            print(f"  {GREEN}✓{RESET} {etiqueta_fail:52} [PASS]")
            self.results[etiqueta_fail] = True
        else:
            print(f"  {RED}✗{RESET} {etiqueta_fail:52} [FAIL]")
            self.results[etiqueta_fail] = False
