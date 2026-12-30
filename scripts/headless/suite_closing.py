"""El cierre de la suite: integridad de memoria, silicio ausente y el resumen con el veredicto (T-272).
"""
import os
import time

from .common import BOLD, CYAN, GREEN, RED, RESET, YELLOW


class ClosingSuiteMixin:
    """Parte de PortixHeadlessRunner (runner.py): run_tests llama a cada sección en orden."""

    def _close_and_report(self):
        """Sección «cierre» de la suite."""
        # Phase 5: Kernel Memory Integrity & Silent Fault Scan
        self.current_section = "cierre"  # [--only] el cierre (anomalias, ext2, resumen) siempre se ejecuta
        print("\n[*] Kernel Memory Integrity & Silent Fault Scan:")
        # [T-025 E3a] tras TODA la suite (miles de syscalls, señales, hilos, excepciones, reinicios) el
        # contador de lecturas con GS inválido sigue a cero: ningún camino rompió el invariante swapgs.
        self.execute_and_verify("cat /proc/smp", "gs_invalid: 0 ", "T-025 E3a: invariante swapgs/GS por CPU intacto al final de la suite (gs_invalid: 0)", timeout=5.0)
        self._check_whole_serial_lines()
        # Un #PF no es una anomalía por sí mismo: la suite provoca fallos de
        # página a propósito (copy-on-write, paginación por demanda, swap-in) y
        # también entrega SIGSEGV a manejadores de usuario. Son anomalía sólo
        # los fallos que NADIE atiende.
        _pf_log = self.log
        _pf_handled, _pf_unresolved = [], []
        _pos = _pf_log.find("#PF CR2=")
        while _pos != -1:
            _end = _pf_log.find("#PF CR2=", _pos + 1)
            if _end == -1:
                _end = _pos + 3000
            _window = _pf_log[_pos:min(_end, _pos + 3000)]
            _handled = ("Page Fault resuelto exitosamente" in _window
                         or "[SIG] " in _window
                         or "[R3-EXC]" in _window
                         or "pagina de pila extendida mapeada" in _window  # [b190] crecimiento de pila bajo demanda (CPython con hilos); [b201] la línea lleva el #PF CR2= delante
                         or "#PF recovered" in _window)
            (_pf_handled if _handled else _pf_unresolved).append(_pos)
            _pos = _pf_log.find("#PF CR2=", _pos + 1)
        if _pf_handled:
            print(f"  {GREEN}\u2713{RESET} Fallos de p\u00e1gina de usuario ATENDIDOS por el n\u00facleo (COW/demanda/swap/se\u00f1al): {len(_pf_handled)}")
        anomalies = [
            ("#GP General", "General Protection Fault (#GP)"),
            ("#UD Invalid", "Invalid Opcode (#UD)"),
            ("#DF Double", "Double Fault (#DF)"),
            ("double-free detected", "Allocator Double-Free Corruption"),
            ("assertion failed", "Kernel Panic Assertion"),
            ("Triple Fault", "Fatal Triple Fault"),
        ]
        all_logs = self.log
        has_anomaly = False
        findings = []
        if _pf_unresolved:
            anomalies.insert(0, ("#PF CR2=", f"Page Fault SIN ATENDER ({len(_pf_unresolved)})"))
        for pattern, name in anomalies:
            if pattern in all_logs:
                pos = _pf_unresolved[0] if pattern == "#PF CR2=" else all_logs.find(pattern)
                span = self._span_of(pos)
                frag = self._strip_ansi(all_logs[max(0, pos - 400):pos + 900])
                findings.append((name, pattern, pos, span, frag))
                print(f"  {RED}\u2717 ANOMALY DETECTED:{RESET} {name}  (tramo: {span}, offset: {pos})")
                has_anomaly = True
        if findings:
            os.makedirs("build", exist_ok=True)
            try:
                with open("build/scan_anomaly.log", "w", encoding="utf-8") as fh:
                    fh.write("=== ANOMAL\u00cdAS DETECTADAS POR LA SUPERVISI\u00d3N DE MEMORIA ===\n")
                    fh.write(f"log acumulado: {len(all_logs)} bytes\n\n")
                    for name, pattern, pos, span, frag in findings:
                        fh.write(f"[{name}] patr\u00f3n={pattern!r} offset={pos} tramo={span}\n")
                        fh.write(frag + "\n" + "-" * 72 + "\n")
                print(f"    contexto volcado en build/scan_anomaly.log")
            except Exception as exc:
                print(f"    (no se pudo volcar el contexto: {exc})")

        # ── [CICLO 51 / L2] ext2 verificado por el NUCLEO y por el ANFITRION ──
        # 1) `fsverify`: el verificador interno recorre mapas de bits, contadores,
        #    arbol y enlaces del ext2 montado y debe declararlo LIMPIO.
        # 2) e2fsprogs del anfitrion sobre la particion de la copia privada de
        #    la imagen (QEMU sigue vivo; el nucleo ya vacio la cache del disco):
        #    `e2fsck -fn` debe salir con 0 y `debugfs cat` debe devolver la huella
        #    exacta que escribio la prueba 4912 desde Portix.
        self.execute_and_verify("fsverify", "/ (ext2)", "L3: verificador interno ext2 ejecutado sobre la RAIZ /", timeout=20.0)
        self.check_pattern("/ (ext2) -> LIMPIO", "L3: raiz ext2 LIMPIA segun el verificador interno (mapas, contadores, arbol, enlaces)", start_idx=self._spans[-1][0] if self._spans else 0, timeout=3.0)
        if self.is_iso:
            # [T-245] En la ISO no hay /boot montado y la raíz sale del ramdisk. La ausencia
            # se mira cuando /proc/mounts ya respondió: para entonces fsverify terminó.
            fsverify_start = self._spans[-1][0] if self._spans else 0
            self.execute_and_verify("cat /proc/mounts", "/dev/ram0 / ext2 ", "L3c (ISO): /proc/mounts da la raiz en /dev/ram0 (el ext2 de la ISO)", timeout=8.0)
            self.check_absent(" /boot ", "L3c (ISO): ni fsverify ni /proc/mounts ven /boot (la ISO no trae FAT de arranque)", start_idx=fsverify_start)
            # Las cuatro de `check_ext2_on_host` (e2fsck, huella, T-001 con debugfs y L2b)
            # leen la raíz del disco desde el anfitrión; en la ISO la raíz está en RAM y se pierde
            # al apagar: no hay nada que leer.
            print(f"  {YELLOW}[ISO] omitidas: L2 e2fsck, huella, T-001 debugfs y L2b (la raiz de la ISO vive en RAM; las cubre la suite del disco){RESET}")
            self.omitidas += 4
        else:
            self.check_pattern("/boot (fat32-ro) -> LIMPIO", "L3c: /boot (FAT32 de arranque, solo lectura) montable y con kernel.bin segun el verificador", start_idx=self._spans[-1][0] if self._spans else 0, timeout=3.0)
            self.execute_and_verify("ls /boot", "kernel.bin", "L3c: ls /boot lista el nucleo desde la FAT de arranque por el contrato", timeout=8.0)
            self.check_ext2_on_host()

        label_scan = "Zero Kernel Panics, Faults & Double-Frees"
        if not has_anomaly:
            print(f"  {GREEN}✓{RESET} {label_scan:42} [PASS]")
            self.results[label_scan] = True
        else:
            print(f"  {RED}✗{RESET} {label_scan:42} [FAIL]")
            self.results[label_scan] = False

        self.close()

        # [T-298] PORTIX_SKIP_NESTED_BOOTS=1 (solo desarrollo local): omite los
        # arranques anidados del cierre (negativo de silicio, degradado, guarda
        # de pila y raiz NVMe): no cambian el arranque principal ya validado y
        # cuestan ~30 s por pasada bajo TCG. Apagado por defecto.
        skip_nested = os.environ.get("PORTIX_SKIP_NESTED_BOOTS") == "1"
        if skip_nested:
            print("\n[*] arranques anidados del cierre omitidos (PORTIX_SKIP_NESTED_BOOTS=1)")

        if not skip_nested:
            # ── PRUEBA NEGATIVA DE SILICIO ─────────────────────────────────────
            # Se arranca OTRA vez, ahora SIN los dispositivos: el kernel debe
            # declarar [SILICON-ABSENT] y no puede imprimir ningún [SILICON-PASS].
            # Así un "PASS" sin hardware es imposible.
            negative_label = "Silicio negativo: [SILICON-ABSENT] sin hardware (sin PASS falso)"
            print(f"\n[*] Prueba negativa de silicio (arranque sin NVMe/SATA/USB/HDA):")
            no_hw = None
            try:
                # Se parte de la imagen ORIGINAL: la copia privada de la VM principal ya se borro en close().
                from .runner import PortixHeadlessRunner  # [T-272] runner.py importa esta parte
                no_hw = PortixHeadlessRunner(self._img_original, is_iso=self.is_iso,
                                              timeout=self.timeout, verbose=False, silicon=False, keep=False)
                no_hw.start_qemu()
                # [CICLO 50] se espera al VEREDICTO ([SILICON-ABSENT] o [SILICON-PASS]), no a la cabecera
                # "[SILICON] =====": con la VM principal aun viva, 2 s tras la cabecera no bastaban (carrera).
                t_lim = time.monotonic() + 120.0
                while time.monotonic() < t_lim:
                    with no_hw.log_lock:
                        log_neg = no_hw.log
                    if "[SILICON-ABSENT]" in log_neg or "[SILICON-PASS]" in log_neg:
                        break
                    time.sleep(0.5)
                time.sleep(1.0)
                with no_hw.log_lock:
                    log_neg = no_hw.log
                rc_neg = no_hw.proc.poll() if getattr(no_hw, "proc", None) else "sin-proceso"
                if not (("[SILICON-ABSENT]" in log_neg) and ("[SILICON-PASS]" not in log_neg)):
                    print(f"    [DEBUG FAIL LOG]: qemu rc={rc_neg} bytes={len(log_neg)} cola={log_neg[-1200:]!r}")
                no_hw.close()
                ok_neg = ("[SILICON-ABSENT]" in log_neg) and ("[SILICON-PASS]" not in log_neg)
            except Exception as exc:
                print(f"    --> excepción en la prueba negativa: {exc}")
                ok_neg = False
            finally:
                if no_hw is not None:
                    no_hw.close()
            if no_hw is not None and any(v is False for v in no_hw.results.values()):
                ok_neg = False
            if ok_neg:
                print(f"  {GREEN}✓{RESET} {negative_label} [PASS]")
                self.results[negative_label] = True
            else:
                print(f"  {RED}✗{RESET} {negative_label} [FAIL]")
                self.results[negative_label] = False

        if not skip_nested:
            self.check_degraded_root()  # [T-001]; [T-245] omitida en la ISO

        # ── [T-251] PILA DE NÚCLEO DESBORDADA A PROPÓSITO ─────────────────
        # Arranque aparte (el núcleo queda parado). Con el disco y con la ISO: T-244 fue
        # un desbordamiento en la ISO. Solo en el trozo base (o sin trozos).
        if self.chunk in (None, "base") and not skip_nested:
            self.check_kernel_stack_guard()

        # ── [T-111 L3] INSTALAR EN UN DISCO DESDE EL MENÚ DE portix-wm ─────────
        # Arranque aparte con un disco IDE vacío (instalar lo borra). Con el disco (la ISO la
        # cubre install_check en la CI) y sólo en el trozo base (o sin trozos).
        if not self.is_iso and self.chunk in (None, "base"):
            # Con --chunk base, solo son las secciones del trozo: el filtro es sólo para --only.
            if self.chunk or not self.only or any(p in self.INSTALL_SECTION for p in self.only):
                self.check_install_from_desktop()
            else:
                self.omitidas += len(self.INSTALL_LABELS)

        # ── [T-209] ARRANQUE CON LA RAÍZ EN NVMe ───────────────────────────
        # Copia de portix.img SOLO en un NVMe (sin disco IDE ni el resto del
        # silicio). Antes el NVMe no era un disco: la BIOS arrancaba de él,
        # pero el kernel no encontraba la raíz y caía en [MODO DEGRADADO].
        # Ahora la raíz ext2 se monta desde /dev/nvme0n1p3, PID 1 sale de
        # ella y la consola responde. Sólo en el trozo base (o sin trozos).
        if not self.is_iso and self.chunk in (None, "base") and not skip_nested:
            self._try_nvme_root()

        failed_list = [k for k, v in self.results.items() if not v]
        with open("build/failed_tests.txt", "w") as f:
            for item in failed_list:
                f.write(item + "\n")
        # [2.1.1] Resultado legible por máquina: comprobación -> PASS/FAIL y su
        # sección. Es lo que juntará el job final cuando la completa vaya en trozos.
        try:
            import json as _json, re as _re  # `re` es local más abajo en esta función
            _secc = lambda k: _re.sub(r"\x1b\[[0-9;]*m", "", self.section_of.get(k, "")).strip().removeprefix("[*] Validating ").rstrip(":")
            with open("build/results.json.tmp", "w", encoding="utf-8") as f:
                _json.dump({
                    "mode": "quick" if self.quick else ("chunk" if self.chunk else ("solo" if self.only else "completa")),
                    "chunk": self.chunk,
                    "solo": self.only or [],
                    "total": len(self.results),
                    "passing": sum(1 for v in self.results.values() if v),
                    "skipped": self.omitidas,
                    "pending": len(getattr(self, "pending", [])),
                    "checks": [{"name": k, "ok": bool(v), "section": _secc(k)} for k, v in self.results.items()],
                }, f, ensure_ascii=False, indent=0)
            os.replace("build/results.json.tmp", "build/results.json")  # nunca a medias
        except Exception as exc:
            print(f"[results.json] no se pudo escribir: {exc}")

        # Summary Table
        print(f"\n{BOLD}{CYAN}======================================================================{RESET}")
        print(f"{BOLD}                        TEST EXECUTION SUMMARY                        {RESET}")
        print(f"{BOLD}{CYAN}======================================================================{RESET}")
        total = len(self.results)
        passed = sum(1 for v in self.results.values() if v)
        failed = total - passed

        for test, ok in self.results.items():
            status_str = f"{GREEN}PASS{RESET}" if ok else f"{RED}FAIL{RESET}"
            print(f"  {test:45} [{status_str}]")

        print(f"{BOLD}{CYAN}----------------------------------------------------------------------{RESET}")
        print(f"  TOTAL: {total} | {GREEN}PASSED: {passed}{RESET} | {RED if failed else GREEN}FAILED: {failed}{RESET}")
        if self.chunk:
            print(f"  {YELLOW}TROZO {self.chunk}: {total} comprobaciones ({self.omitidas} omitidas, de otros trozos). Sólo certifica unido a los demás (scripts/merge_chunks.py).{RESET}")
        elif self.quick:
            print(f"  {YELLOW}SUITE RAPIDA: {total} comprobaciones de las secciones rapidas ({self.omitidas} omitidas). Sirve para cada push; NO certifica: la release exige la suite completa.{RESET}")
        elif self.only:
            print(f"  {YELLOW}--only {','.join(self.only)}: {self.omitidas} comprobaciones OMITIDAS. Resultado parcial, NO certificable: la suite completa es obligatoria antes de cerrar.{RESET}")
        _pend = len(getattr(self, "pending", []))
        if _pend:
            print(f"  {YELLOW}PENDIENTES (no verificadas, fuera del computo): {_pend}{RESET}  -> ver [TEST n] PENDIENTE/NO-SUBSTRATE/EPOCH-SUMMARY en build/posix_log.txt")
            _d = ", ".join(f"{k}: {v}" for k, v in sorted(getattr(self, "pending_by_category", {}).items()))
            if _d: print(f"  {YELLOW}  desglose -> {_d}{RESET}")
        print(f"{BOLD}{CYAN}======================================================================{RESET}\n")

        return failed == 0
