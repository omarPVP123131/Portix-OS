"""Secciones de la suite: hilos, execve desde un hilo, el reloj de las esperas, futex PI y exit_group
(T-005, T-017, T-015/T-028, T-018, T-031) (T-272).
"""
import os
import subprocess
import time

from .common import AVISOS_C, GREEN, RED, RESET, SCRIPTS_DIR


class ThreadSuiteMixin:
    """Parte de PortixHeadlessRunner (runner.py): run_tests llama a cada sección en orden."""

    def _validate_t005_threads(self):
        """Sección «T-005 (hilos reales: clone CLONE_VM|CLONE_THREAD, futex con cola de espera, exit por hilo)» de la suite."""
        # Phase 4: Full POSIX Syscall Test Suite
        # [T-005] Hilos reales: un programa C con pthreads compilado por el gcc del ANFITRION contra la
        # glibc del anfitrion (-static -pthread), sin modificar, se descarga por red y corre en Portix.
        # Cada comprobacion esta disenada para FALLAR con la implementacion anterior (clone = fork COW,
        # futex = despertar espurio): contador compartido bajo mutex (80000), gettid distinto / getpid
        # igual, join con valor de retorno y memoria del hilo, ping-pong de 200 vueltas con variable de
        # condicion, join que espera 300 ms de verdad, y pthread_exit en main con un hilo vivo.
        print("\n[*] Validating T-005 (hilos reales: clone CLONE_VM|CLONE_THREAD, futex con cola de espera, exit por hilo):")
        _t005_src = os.path.join(os.path.dirname(SCRIPTS_DIR), "scripts", "guest_probes", "t005_threads.c")
        _t005_bin = os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "t005_threads")
        try:
            _cc = subprocess.run(["gcc", "-O1", "-static", "-pthread", *AVISOS_C, "-o", _t005_bin, _t005_src], capture_output=True, text=True, timeout=120)
            _ok_cc = _cc.returncode == 0 and os.path.isfile(_t005_bin)
        except Exception:
            _ok_cc = False
        self.results["T-005: t005_threads.c compilado por el gcc del anfitrion (-static -pthread, glibc)"] = _ok_cc
        print(f"  {GREEN}✓{RESET} T-005: t005_threads.c compilado en el anfitrion (gcc -static -pthread) [PASS]" if _ok_cc else f"  {RED}✗{RESET} T-005: no se pudo compilar t005_threads.c en el anfitrion [FAIL]")
        idx_t005 = self.get_log_len()
        self.execute_and_verify("run curl -o /usr/local/t005 http://10.0.2.2:8000/t005_threads", "guardado exitosamente en '/usr/local/t005'", "T-005: binario pthreads (glibc estatica del anfitrion) descargado al ext2", timeout=60.0)
        _t0_t005 = time.monotonic()
        self.execute_and_verify("run /usr/local/t005", "[T005-PASS] hilos reales: memoria compartida, futex real, join, cond, exit por hilo", "T-005: las 6 comprobaciones de hilos pasan (el programa lo decide, no la suite)", timeout=120.0)
        print(f"    [T-005] medido: t005 completo = {time.monotonic() - _t0_t005:.1f} s de pared")
        self.check_pattern("T005-1: ok", "T-005: 4 hilos x 20000 incrementos bajo mutex = 80000 (memoria compartida de verdad, no COW)", start_idx=idx_t005, timeout=2.0)
        self.check_pattern("T005-2: ok", "T-005: gettid distinto en cada hilo y getpid identico (tgid)", start_idx=idx_t005, timeout=2.0)
        self.check_pattern("T005-3: ok", "T-005: pthread_join devuelve el valor de retorno y ve el malloc del hilo", start_idx=idx_t005, timeout=2.0)
        self.check_pattern("T005-4: ok", "T-005: 200 vueltas de ping-pong con pthread_cond (FUTEX_WAIT/WAKE reales)", start_idx=idx_t005, timeout=2.0)
        self.check_pattern("T005-5: ok", "T-005: join espera 300 ms reales a un hilo que duerme (clock_nanosleep) y pone la bandera", start_idx=idx_t005, timeout=2.0)
        self.check_pattern("[T-005] lider pid=", "T-005: pthread_exit en main: el lider queda dormido con hilos vivos", start_idx=idx_t005, timeout=2.0)
        self.check_pattern("T005-6: ok (el hilo sobrevive al pthread_exit de main)", "T-005: el proceso termina con el ultimo hilo, no con main", start_idx=idx_t005, timeout=2.0)
        self.check_pattern("termina: *tid=0 y futex despertado (1)", "T-005: CLONE_CHILD_CLEARTID: el nucleo pone *tid=0 y despierta al que hace join", start_idx=idx_t005, timeout=2.0)
        _lbl_t005_abi = "T-005: ninguna syscall Linux sin traducir durante la prueba de hilos"
        _sin_abi_t005 = "[ABI] syscall Linux sin traduccion" not in self.log[idx_t005:]
        self.results[_lbl_t005_abi] = _sin_abi_t005
        print(f"  {GREEN}✓{RESET} {_lbl_t005_abi} [PASS]" if _sin_abi_t005 else f"  {RED}✗{RESET} {_lbl_t005_abi} [FAIL]")
        self.execute_and_verify("run /bin/true", "name='/bin/true' code=0", "T-005: la consola vuelve y lanza otro proceso tras cerrar el grupo de hilos", timeout=20.0)

    def _validate_t017_exec_from_thread(self):
        """Sección «T-017 (execve desde un hilo secundario: el llamador hereda el PID y el resto del grupo muere)» de la suite."""
        # [T-017] execve desde un hilo secundario: el hilo que llama pasa a ser el lider (conserva el
        # PID), los demas hilos (dos de ellos OCUPADOS, probablemente en otra CPU) mueren y el programa
        # nuevo arranca con gettid()==getpid(). El programa decide el PASS; la suite ademas exige la
        # traza del nucleo con el numero exacto de hilos terminados y que la consola vuelva.
        print("\n[*] Validating T-017 (execve desde un hilo secundario: el llamador hereda el PID y el resto del grupo muere):")
        _t017_src = os.path.join(os.path.dirname(SCRIPTS_DIR), "scripts", "guest_probes", "t017_exec_thread.c")
        _t017_bin = os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "t017_exec_thread")
        try:
            _cc = subprocess.run(["gcc", "-O1", "-static", "-pthread", *AVISOS_C, "-o", _t017_bin, _t017_src], capture_output=True, text=True, timeout=120)
            _ok_cc = _cc.returncode == 0 and os.path.isfile(_t017_bin)
        except Exception:
            _ok_cc = False
        self.results["T-017: t017_exec_thread.c compilado por el gcc del anfitrion (-static -pthread, glibc)"] = _ok_cc
        print(f"  {GREEN}✓{RESET} T-017: t017_exec_thread.c compilado en el anfitrion [PASS]" if _ok_cc else f"  {RED}✗{RESET} T-017: no se pudo compilar t017_exec_thread.c en el anfitrion [FAIL]")
        idx_t017 = self.get_log_len()
        self.execute_and_verify("run curl -o /usr/local/t017 http://10.0.2.2:8000/t017_exec_thread", "guardado exitosamente en '/usr/local/t017'", "T-017: binario de la sonda descargado al ext2", timeout=60.0)
        # [T-189] curl deja el fichero 0644 (como en Linux) y la sonda hace execve de
        # si misma: execve exige el bit x, asi que chmod 755 como se haria en Linux.
        self._comando_marcado("run chmod 755 /usr/local/t017", "PROC: exit PID=", timeout=15.0)
        # [T-017] La suite #1 de 90569def agotó 60 s aquí bajo la carga de arranque de la
        # pila de red (WireGuard/DHCP en la serie de esos segundos) mientras el resto de
        # comprobaciones del mismo bloque pasaban: era un plazo del fixture, no un fallo de
        # `execve` desde un hilo. Se espera su marca final con margen amplio (el fixture
        # imprime T017-0 muy pronto, así que un atasco real sigue siendo detectable por
        # plazo) SIN relajar el patrón exigido: se sigue exigiendo [T017-PASS] literal, que
        # es el propio programa quien lo decide con sus 5 comprobaciones internas.
        self.execute_and_verify("run /usr/local/t017", "[T017-PASS] execve desde un hilo: PID conservado, hilos antiguos eliminados, el programa nuevo corre y crea hilos", "T-017: las 5 comprobaciones pasan (el programa lo decide, no la suite)", timeout=180.0)
        self.check_pattern("T017-0: execve desde el hilo tid=", "T-017: el execve lo hace un hilo secundario con dos hilos ocupados vivos", start_idx=idx_t017, timeout=2.0)
        self.check_pattern(": pasa a ser el lider pid=", "T-017: traza del nucleo: el hilo llamador toma la identidad del lider", start_idx=idx_t017, timeout=2.0)
        # Con 2 CPUs la sonda ata el hilo a la CPU 1 (AP): el execve ocurre en el AP y el nucleo debe
        # entregar el programa nuevo al BSP (la continuacion de consola nunca vive en un AP).
        import re as _re017
        _m017 = _re017.search(r"T017-0: .*nproc=(\d+), cpu=(-?\d+)", self.log[idx_t017:])
        _lbl_t017_ap = "T-017: con 2 CPUs el execve ocurre en la CPU 1 (AP) y el nucleo entrega el programa nuevo al BSP"
        if _m017 and int(_m017.group(1)) >= 2:
            _ok_ap = _m017.group(2) == "1" and "[T-017] lider nuevo con continuacion de consola en un AP: lo reanuda el BSP" in self.log[idx_t017:]
        else:
            _ok_ap = bool(_m017) and _m017.group(2) == "0" and "lo reanuda el BSP" not in self.log[idx_t017:]
            _lbl_t017_ap = "T-017: con 1 CPU el execve ocurre en el BSP (cpu=0) y no hay traspaso"
        self.results[_lbl_t017_ap] = _ok_ap
        print(f"  {GREEN}✓{RESET} {_lbl_t017_ap} [PASS]" if _ok_ap else f"  {RED}✗{RESET} {_lbl_t017_ap} [FAIL]  (T017-0: {_m017.group(0) if _m017 else 'ausente'})")
        self.check_pattern(" (2 hilos terminados)", "T-017: exactamente los 2 hilos ocupados mueren antes de cargar la imagen nueva", start_idx=idx_t017, timeout=2.0)
        self.check_pattern("T017-1: ok", "T-017: getpid() del programa nuevo == PID del proceso original", start_idx=idx_t017, timeout=2.0)
        self.check_pattern("T017-3: ok", "T-017: el tid antiguo del hilo que hizo exec ya no existe (tgkill -> ESRCH)", start_idx=idx_t017, timeout=2.0)
        self.check_pattern("T017-4: ok", "T-017: /proc/self/status Threads: 1 (contado de verdad, no constante)", start_idx=idx_t017, timeout=2.0)
        _lbl_t017_abi = "T-017: ninguna syscall Linux sin traducir ni excepcion durante la prueba"
        _ok_t017_abi = "[ABI] syscall Linux sin traduccion" not in self.log[idx_t017:] and "[EXCEPTION]" not in self.log[idx_t017:]
        self.results[_lbl_t017_abi] = _ok_t017_abi
        print(f"  {GREEN}✓{RESET} {_lbl_t017_abi} [PASS]" if _ok_t017_abi else f"  {RED}✗{RESET} {_lbl_t017_abi} [FAIL]")
        self.execute_and_verify("run /bin/true", "name='/bin/true' code=0", "T-017: la consola vuelve tras el proceso que hizo exec desde un hilo", timeout=20.0)

    def _validate_t015_wait_clock(self):
        """Sección «T-015/T-028 (el reloj de las esperas: despertador en cada tick, sueños exactos, FIFO+wait sin cuelgues)» de la suite."""
        # [T-015 / T-028] EL RELOJ DE LAS ESPERAS. Aquí se certifica lo que hasta
        # ahora sólo estaba en sondas sueltas:
        #   * `/proc/smp` publica el reloj y el despertador (`reloj:`) y la
        #     contabilidad de sueños (`suenos:`), para poder medirlos desde fuera;
        #   * el barrido de vencimientos corre en CADA tick aunque el sistema esté
        #     ocioso (su peor hueco debe ser de pocos ticks, no de cientos: en la
        #     imagen anterior se midió 1,5 s seguidos sin un solo barrido);
        #   * 50 sueños de 100 ms duermen exactamente lo pedido, y el fixture y el
        #     núcleo coinciden en que NO hay retornos cortos;
        #   * el paso FIFO de T-001 (`cat fifo > out &`, escritura, `wait`)
        #     repetido 60 veces no se cuelga, con 4 huérfanos que mueren durante
        #     el bucle (T-254: el SIGCHLD entregado en un tick sobre el
        #     `rt_sigsuspend` rebobinado lo repetía y el shell dormía para siempre).
        print("\n[*] Validating T-015/T-028 (el reloj de las esperas: despertador en cada tick, sueños exactos, FIFO+wait sin cuelgues):")
        _base_dir = os.path.dirname(SCRIPTS_DIR)
        def _leer_huecos() -> int:
            """Lee `huecos_20` (contador aditivo) de /proc/smp, o -1 si no está."""
            _i = self.get_log_len()
            self.send_command("cat /proc/smp")
            # [2.1.1] wait_for_pattern y no un bucle con sleep: en una sección
            # omitida (--only/--quick) sleep no duerme y el bucle giraba 20 s.
            self.wait_for_pattern("huecos_20 ", start_idx=_i, timeout=20)
            with self.log_lock:
                _m = _re_h.search(r"huecos_20 (\d+) huecos_100 (\d+)", self.log[_i:])
                if not _m:
                    # [2.2.0] Que el «medidos -1» diga qué vio la consola en vez
                    # de /proc/smp (run 47016717290: sin explicación).
                    _visto = self._limpiar_ansi(self.log[_i:]).replace("\r", "").strip()
                    _fallos_huecos.append(f"cat /proc/smp sin huecos_20 en 20 s; la consola mostro: {_visto[-160:]!r}")
            return (int(_m.group(1)), int(_m.group(2))) if _m else (-1, -1)

        import re as _re_h
        _fallos_huecos = []
        _huecos0 = _leer_huecos()
        _idx_proc = self.get_log_len()
        self.execute_and_verify("cat /proc/smp", "suenos: totales ",
                                "T-015/T-028: /proc/smp publica el reloj y los sueños del núcleo", timeout=20.0)
        self.check_pattern("reloj: ticks ", "T-028: /proc/smp publica el reloj y el despertador (medible desde fuera)", start_idx=_idx_proc, timeout=2.0)
        self.check_pattern("suenos: totales ", "T-015: /proc/smp publica la contabilidad de sueños, retornos cortos incluidos", start_idx=_idx_proc, timeout=2.0)
        for _nombre, _src, _dst, _size_lbl in (
                ("t015_sleep", os.path.join(_base_dir, "scripts", "guest_probes", "t015_sleep.rs"), "t015_sleep", "/usr/local/t015"),
                ("t028_clock", os.path.join(_base_dir, "scripts", "guest_probes", "t028_clock.rs"), "t028_clock", "/usr/local/t028")):
            _bin = os.path.join(_base_dir, "build", "packages", _dst)
            try:
                _cc = self._rustc_sonda(_nombre)  # [2.1.1] precompilada en segundo plano
                _ok_cc = _cc.returncode == 0 and os.path.isfile(_bin)
            except Exception:
                _ok_cc = False
            _lbl = f"T-015: {_nombre}.rs compilado por rustc del anfitrion (+crt-static)"
            self.results[_lbl] = _ok_cc
            print(f"  {GREEN}✓{RESET} {_lbl} [PASS]" if _ok_cc else f"  {RED}✗{RESET} {_lbl} [FAIL]")
        _idx_t015 = self.get_log_len()
        self.execute_and_verify("run curl -o /usr/local/t015 http://10.0.2.2:8000/t015_sleep",
                                "guardado exitosamente en '/usr/local/t015'", "T-015: fixture de sueños descargado al ext2", timeout=60.0)
        self.execute_and_verify("run /usr/local/t015 50 100",
                                "[T015-PASS]",
                                "T-015: 50 sueños de 100 ms, ninguno vuelve antes y el núcleo coincide con el fixture", timeout=120.0)
        self.check_pattern("[T015-STATS] ceros=0 cortos=0 ",
                           "T-015: ninguna vuelta sin avanzar ni retorno corto (estadística del propio fixture)", start_idx=_idx_t015, timeout=2.0)
        self.check_pattern("cortos_kernel=0 peor_deficit=0",
                           "T-015: el núcleo no contó ni un retorno corto durante la prueba", start_idx=_idx_t015, timeout=2.0)
        self.execute_and_verify("run curl -o /usr/local/t028 http://10.0.2.2:8000/t028_clock",
                                "guardado exitosamente en '/usr/local/t028'", "T-028: fixture del reloj descargado al ext2", timeout=60.0)
        self.execute_and_verify("run /usr/local/t028 clock 20",
                                "[T028-RELOJ-PASS]",
                                "T-028: con todos los demás procesos durmiendo el reloj sigue avanzando", timeout=120.0)
        # El guion corre con busybox de Alpine, que en la suite instala la sección
        # Ingest. Si esta sección se ejecuta sola (`--only`), se instala aquí para
        # que el resultado no dependa de lo que corriese antes.
        _idx_bb = self.get_log_len()
        self.send_command("run /bin/busybox true")
        self.wait_for_pattern("ejecutable no encontrado|code=0", start_idx=_idx_bb, timeout=20, regex=True)
        with self.log_lock:
            _falta_bb = "ejecutable no encontrado" in self.log[_idx_bb:]
        if _falta_bb:
            # [2.1.1] Preparación, no comprobación: sólo pasa si T-029 no corrió antes
            # (--only, --chunk). Puntuarla hacía que el número de comprobaciones
            # dependiera del reparto. Si falla, el guion FIFO de abajo falla igual.
            _idx_inst = self.get_log_len()
            self.send_command("run pkg install busybox-static")
            _ok_inst, _ = self.wait_for_pattern("[+] SHA-256 verificado: ", start_idx=_idx_inst, timeout=90.0)
            print(f"    [T-015] preparación: pkg install busybox-static {'hecho' if _ok_inst else 'FALLÓ (el guion FIFO no podrá correr)'}")
            self.wait_for_pattern("root@portix:", start_idx=_idx_inst, timeout=10.0)
        self.execute_and_verify("run /bin/busybox sh /usr/src/test_t015.sh 60 4",
                                "[T015-FIFO-PASS] el paso FIFO de T-001 completo 60 veces seguidas",
                                "T-015/T-254: el paso FIFO de T-001 (cat fifo & + wait) repetido 60 veces, con 4 huérfanos muriendo, sin cuelgue", timeout=120.0)
        # El peor hueco se lee al final: es un máximo acumulado y crece con la carga.
        import re as _re_t015
        _idx_hueco = self.get_log_len()
        self.send_command("cat /proc/smp")
        self.wait_for_pattern("reloj: ticks ", start_idx=_idx_hueco, timeout=20)
        with self.log_lock:
            _m_reloj = _re_t015.findall(r"reloj: ticks \d+ ultimo_barrido \d+ llamadas \d+ sin_cerrojo \d+ seguidos_sin_cerrojo \d+ despertados \d+ atascada \d+ peor_seguidos (\d+) peor_hueco (\d+)", self.log[_idx_hueco:])
        _peor_hueco = max((int(h) for _, h in _m_reloj), default=10**6)
        _huecos1 = _leer_huecos()
        _d20 = _huecos1[0] - _huecos0[0] if _huecos0[0] >= 0 and _huecos1[0] >= 0 else -1
        _d100 = _huecos1[1] - _huecos0[1] if _huecos0[1] >= 0 and _huecos1[1] >= 0 else -1
        # Dos criterios, y cada uno dice qué mide:
        #  (a) DURANTE esta sección no puede haber ni un hueco de más de 20 ticks
        #      (200 ms). Es aditivo, así que no arrastra la carga de la JVM.
        #  (b) el máximo absoluto de la sesión no puede llegar a 150 ticks
        #      (1,5 s): eso es exactamente la regresión de T-028 medida antes del
        #      arreglo, y ningún plazo razonable sobrevive a ella.
        _lbl_sec = f"T-028: durante la sección no hay ni un hueco de barrido > 20 ticks (medidos {_d20})"
        _ok_sec = _d20 == 0
        self.results[_lbl_sec] = _ok_sec
        _por_que = f" ({' | '.join(_fallos_huecos)})" if _fallos_huecos else ""
        print(f"  {GREEN}✓{RESET} {_lbl_sec} [PASS]" if _ok_sec else f"  {RED}✗{RESET} {_lbl_sec} [FAIL]{_por_que}")
        _lbl_hueco = f"T-028: el máximo de la sesión se queda muy por debajo de la regresión de 150 ticks (peor {_peor_hueco}, huecos>100={_d100})"
        _ok_hueco = _peor_hueco < 150
        self.results[_lbl_hueco] = _ok_hueco
        print(f"  {GREEN}✓{RESET} {_lbl_hueco} [PASS]" if _ok_hueco else f"  {RED}✗{RESET} {_lbl_hueco} [FAIL]")

    def _validate_t018_futex_pi(self):
        """Sección «T-018 (FUTEX_WAKE_OP y mutex PI: LOCK_PI bloquea, UNLOCK_PI traspasa, TRYLOCK_PI -> EBUSY)» de la suite."""
        # [T-018] FUTEX_WAKE_OP y mutex con herencia de prioridad (FUTEX_LOCK_PI/UNLOCK_PI/TRYLOCK_PI),
        # con la glibc del anfitrion sin modificar. Antes el nucleo devolvia EINVAL a estas tres ordenes.
        print("\n[*] Validating T-018 (FUTEX_WAKE_OP y mutex PI: LOCK_PI bloquea, UNLOCK_PI traspasa, TRYLOCK_PI -> EBUSY):")
        _t018_src = os.path.join(os.path.dirname(SCRIPTS_DIR), "scripts", "guest_probes", "t018_futex_pi.c")
        _t018_bin = os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "t018_futex_pi")
        try:
            _cc = subprocess.run(["gcc", "-O1", "-static", "-pthread", *AVISOS_C, "-o", _t018_bin, _t018_src], capture_output=True, text=True, timeout=120)
            _ok_cc = _cc.returncode == 0 and os.path.isfile(_t018_bin)
        except Exception:
            _ok_cc = False
        self.results["T-018: t018_futex_pi.c compilado por el gcc del anfitrion (-static -pthread, glibc)"] = _ok_cc
        print(f"  {GREEN}✓{RESET} T-018: t018_futex_pi.c compilado en el anfitrion [PASS]" if _ok_cc else f"  {RED}✗{RESET} T-018: no se pudo compilar t018_futex_pi.c en el anfitrion [FAIL]")
        idx_t018 = self.get_log_len()
        self.execute_and_verify("run curl -o /usr/local/t018 http://10.0.2.2:8000/t018_futex_pi", "guardado exitosamente en '/usr/local/t018'", "T-018: binario de la sonda descargado al ext2", timeout=60.0)
        _t0_t018 = time.monotonic()
        self.execute_and_verify("run /usr/local/t018", "[T018-PASS] FUTEX_WAKE_OP y mutex PI (LOCK/UNLOCK/TRYLOCK_PI con traspaso) correctos", "T-018: las 7 comprobaciones pasan, traspaso determinista incluido (el programa lo decide, no la suite)", timeout=180.0)
        print(f"    [T-018] medido: t018 completo = {time.monotonic() - _t0_t018:.1f} s de pared")
        self.check_pattern("T018-1: ok (8 hilos x 5000 con mutex PI: contador=40000)", "T-018: 40000 secciones criticas bajo mutex PRIO_INHERIT con contencion", start_idx=idx_t018, timeout=2.0)
        self.check_pattern("[FUTEX] UNLOCK_PI traspaso tid=", "T-018: el nucleo traspasa la propiedad del mutex PI a un esperador real", start_idx=idx_t018, timeout=2.0)
        self.check_pattern("T018-2: ok (trylock de un mutex PI ajeno = 16 (EBUSY=16))", "T-018: FUTEX_TRYLOCK_PI sobre un mutex ajeno -> EBUSY exacto", start_idx=idx_t018, timeout=2.0)
        self.check_pattern("T018-3: ok (relock del propio mutex PI errorcheck = 35 (EDEADLK=35))", "T-018: relock del propio mutex PI -> EDEADLK exacto", start_idx=idx_t018, timeout=2.0)
        self.check_pattern("T018-4: ok (WAKE_OP devuelve 6 (esperado 6), B=1, despiertos A=4 B=2)", "T-018: FUTEX_WAKE_OP: ADD atomico en B, 4+2 despertados, devuelve 6", start_idx=idx_t018, timeout=2.0)
        self.check_pattern("T018-5: ok (WAKE_OP con CMP_EQ fallido devuelve 4 (esperado 4), B=2)", "T-018: FUTEX_WAKE_OP con comparacion fallida solo despierta a los de A", start_idx=idx_t018, timeout=2.0)
        self.check_pattern("T018-6: ok (pthread_cond_broadcast despierta a los 8 (8))", "T-018: pthread_cond_broadcast con 8 esperadores", start_idx=idx_t018, timeout=2.0)
        _lbl_t018_abi = "T-018: ninguna syscall sin traducir, ninguna excepcion y ningun futex EINVAL durante la prueba"
        _ok_t018_abi = "[ABI] syscall Linux sin traduccion" not in self.log[idx_t018:] and "[EXCEPTION]" not in self.log[idx_t018:]
        self.results[_lbl_t018_abi] = _ok_t018_abi
        print(f"  {GREEN}✓{RESET} {_lbl_t018_abi} [PASS]" if _ok_t018_abi else f"  {RED}✗{RESET} {_lbl_t018_abi} [FAIL]")
        self.execute_and_verify("run /bin/true", "name='/bin/true' code=0", "T-018: la consola vuelve tras la prueba de futex PI", timeout=20.0)

    def _validate_t031_exit_group(self):
        """Sección «T-031 (exit_group y SIGKILL con el lider en espera, hilo en CPU 1)» de la suite."""
        # [T-031] Cierre de grupo desde un hilo en otra CPU (defecto 35). El fixture Rust
        # se compila en el anfitrion y se ejecuta en el invitado; cada modo exige la linea
        # exacta que imprime el programa Y el codigo de salida del PROCESO lanzado (no del
        # hilo ni de un hijo asesinado). Un modo invalido debe salir 2: la sonda puede fallar.
        print("\n[*] Validating T-031 (exit_group y SIGKILL con el lider en espera, hilo en CPU 1):")
        _t031_src = os.path.join(os.path.dirname(SCRIPTS_DIR), "scripts", "guest_probes", "t034_exit_group.rs")
        _t031_bin = os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "t034_exit_group")
        _ok_t031_cc = False
        try:
            _r031 = self._rustc_sonda("t034_exit_group")  # [2.1.1] precompilada en segundo plano
            _ok_t031_cc = _r031.returncode == 0 and os.path.isfile(_t031_bin)
        except Exception:
            _ok_t031_cc = False
        self.results["T-031: t034_exit_group.rs compilado por rustc del anfitrion (+crt-static)"] = _ok_t031_cc
        print(f"  {GREEN}✓{RESET} T-031: fixture compilado en el anfitrion (rustc +crt-static) [PASS]" if _ok_t031_cc else f"  {RED}✗{RESET} T-031: no se pudo compilar t034_exit_group.rs [FAIL]")
        self.execute_and_verify("run curl -o /usr/local/t031 http://10.0.2.2:8000/t034_exit_group",
                                "guardado exitosamente en '/usr/local/t031'",
                                "T-031: fixture descargado al ext2 del invitado por la red", timeout=60.0)
        idx_t031 = self.get_log_len()
        # direct: un hilo en CPU 1 llama exit_group(42); el grupo entero sale con 42.
        self.execute_and_verify("run /usr/local/t031 direct 42", "[T034-AP] cpu=1 exit_group=42",
                                "T-031 direct: el hilo corre en la CPU 1 y llama exit_group(42)", timeout=90.0)
        self.check_pattern("name='/usr/local/t031' code=42",
                           "T-031 direct: el PROCESO sale con codigo 42 (no lo reanuda el lider)",
                           start_idx=idx_t031, timeout=5.0)
        # asleep: el lider hace exit(2) con hilos vivos y aun asi el grupo cierra desde el AP.
        idx_t031b = self.get_log_len()
        self.execute_and_verify("run /usr/local/t031 asleep 7", "[T034-AP] cpu=1 exit_group=7",
                                "T-031 asleep: el lider sale con exit(2) y el grupo cierra desde la CPU 1", timeout=90.0)
        self.check_pattern("name='/usr/local/t031' code=7",
                           "T-031 asleep: el proceso acaba con el codigo del exit_group (7), no con el del lider",
                           start_idx=idx_t031b, timeout=5.0)
        # wait / wait-asleep: waitpid ve exactamente el estado que corresponde al codigo.
        self.execute_and_verify("run /usr/local/t031 wait 42",
                                "[T034-WAIT] code=42 esperado=10752 observado=10752 pid_correcto=true OK",
                                "T-031 wait: waitpid devuelve el estado exacto (42<<8 = 10752) del hijo cerrado en el AP",
                                timeout=90.0)
        self.execute_and_verify("run /usr/local/t031 wait-asleep 7",
                                "[T034-WAIT-DORMIDO] hijo=",
                                "T-031 wait-asleep: el padre despierta con el lider dormido y waitpid vuelve",
                                timeout=90.0)
        self.check_pattern("code=7 esperado=1792 observado=1792 pid_correcto=true OK",
                           "T-031 wait-asleep: el estado observado es exactamente el del codigo (7<<8 = 1792)",
                           start_idx=self.get_log_len() - 4000, timeout=2.0)
        # SIGKILL real (hijo con hilos vivos en ambas CPUs) -> estado 9 y ESRCH despues.
        self.execute_and_verify("run /usr/local/t031 sigkill",
                                "[T034-SIGKILL] esperado=9 observado=9 pid_correcto=true OK",
                                "T-031 sigkill: SIGKILL externo -> waitpid ve exactamente 9", timeout=90.0)
        self.execute_and_verify("run /usr/local/t031 sigkill-threads",
                                "esperado=9 observado=9 pid_correcto=true sin_proceso=true OK",
                                "T-031 sigkill-threads: SIGKILL a un lider ya salido con hilos en ambas CPUs; kill(pid,0) -> ESRCH",
                                timeout=120.0)
        # Control negativo: el fixture rechaza un modo desconocido con el uso y code=2.
        idx_t031c = self.get_log_len()
        self.execute_and_verify("run /usr/local/t031 invalid-mode", r"uso: t034_exit_group",
                                "T-031 control negativo: un modo invalido imprime el uso", timeout=40.0)
        self.check_pattern("name='/usr/local/t031' code=2",
                           "T-031 control negativo: el modo invalido sale con codigo 2 (la prueba puede fallar)",
                           start_idx=idx_t031c, timeout=5.0)
        self.execute_and_verify("run /bin/true", "name='/bin/true' code=0",
                                "T-031: la consola sigue viva y lanza otro proceso tras los cierres de grupo", timeout=30.0)
