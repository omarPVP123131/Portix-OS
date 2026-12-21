"""Hablar con el invitado por la consola: esperar patrones, mandar órdenes, detectar un núcleo parado y
las comprobaciones básicas (execute_and_verify, check_pattern) (T-272).
"""
import os
import re
import time

from .common import (
    GREEN, KERNEL_HALT_SILENCE_S, KernelHalted, RED, RESET, YELLOW, _lineas_parecidas,
    kernel_halted_from_samples, parse_cpu_states, verificar_libstdcpp)


class SerialMixin:
    """Parte de PortixHeadlessRunner (runner.py)."""

    def wait_for_pattern(self, pattern, start_idx=0, timeout=12.0, ignorar_eco=None, regex=False):
        if not self._seccion_activa():
            return False, ""  # [--only] seccion omitida: no se espera nada
        deadline = time.monotonic() + timeout
        visto = -1
        last_output = time.monotonic()
        while time.monotonic() < deadline:
            check_halt = False
            with self.log_lock:
                # Sólo se vuelve a buscar si llegó salida nueva (el registro
                # puede medir megabytes y _sin_eco lo recorre entero).
                if len(self.log) != visto:
                    visto = len(self.log)
                    last_output = time.monotonic()
                    tail = self.log[start_idx:]
                    limpio = self._sin_eco(tail, ignorar_eco)
                    if (re.search(pattern, limpio) if regex else pattern in limpio):
                        return True, tail
                elif time.monotonic() - last_output >= KERNEL_HALT_SILENCE_S and visto != self._halt_checked_at:
                    # [T-246] Serie quieta tras una excepción nueva: se mira si el núcleo
                    # sigue vivo en vez de agotar el plazo (60 s en algunas pruebas).
                    self._halt_checked_at = visto
                    check_halt = self.log.count("[EXCEPTION]") > self._exceptions_seen_alive
                if self.proc.poll() is not None:
                    break
                if not check_halt:
                    # Despierta con datos nuevos (notify del lector) o a los 0,05 s.
                    self.log_cond.wait(max(0.0, min(0.05, deadline - time.monotonic())))
            if check_halt:
                if self._kernel_halt_reason() is not None:
                    break  # quien llamó ve el fallo y `_fail_if_kernel_halted` corta la pasada
                with self.log_lock:
                    self._exceptions_seen_alive = self.log.count("[EXCEPTION]")  # excepción recuperada
        with self.log_lock:
            return False, self.log[start_idx:]

    def _stdin_write(self, datos):
        """[b190] Unica puerta hacia la consola serie del invitado. En modo --only una
        seccion omitida no debe teclear NADA (antes `_teclear`/^Z/^C se colaban aunque
        `send_command` se hubiera saltado el `run sh`, y la consola quedaba ocupada por un
        proceso leyendo stdin: la siguiente seccion activa fallaba entera)."""
        if not self._seccion_activa(): return
        self.proc.stdin.write(datos)

    def send_raw(self, text):
        """Envia bytes crudos por la consola serie (teclas sueltas para el WM)."""
        self._stdin_write(text.encode("utf-8"))
        self.proc.stdin.flush()
        time.sleep(0.05)

    def _seccion_activa(self):
        if not self.only: return True
        t = self.seccion_actual.lower()
        return self.seccion_actual in ("arranque", "cierre") or any(p in t for p in self.only)

    def send_command(self, cmd_str):
        if not self._seccion_activa(): return
        self._stdin_write(f"{cmd_str}\r\n".encode("utf-8"))
        self.proc.stdin.flush()
        time.sleep(0.05)

    def send_command_paced(self, cmd_str, pausa=0.005):
        """Alimenta una línea larga sin desbordar la UART emulada (COM1, 115200 desde 2.2.0).

        El contenido y el CRLF final son idénticos a ``send_command``; sólo se
        pauta el transporte. Las aserciones de longitud y CRC no se relajan.
        """
        if not self._seccion_activa(): return
        self._teclear(f"{cmd_str}\r\n", pausa=pausa)
        time.sleep(0.05)

    def _comando_marcado(self, cmd_str, marcador, timeout=10.0):
        """Ejecuta y sincroniza con una línea de salida, no con el eco del prompt."""
        idx = self.get_log_len()
        self._tramos.append((idx, f"control de traza: {marcador}"))
        self.send_command(cmd_str)
        found, tail = self.wait_for_pattern(
            "\n" + marcador, start_idx=idx, timeout=timeout, ignorar_eco=cmd_str,
        )
        if found:
            pos = tail.rfind("\n" + marcador)
            self.wait_for_pattern(
                "root@portix:", start_idx=idx + pos + len(marcador) + 1, timeout=5.0,
            )
            time.sleep(0.08)
        return found, tail

    def traza_serie(self, activa):
        """[T-023] Interruptor sólo para las secciones que exigen [SYS]/[RAMFS]."""
        valor = "1" if activa else "0"
        marcador = "T023-SUITE-ON" if activa else "T023-SUITE-OFF"
        cmd = f"run sh -c 'echo {valor} > /proc/sys/portix/serial_trace; echo {marcador}'"
        ok, _ = self._comando_marcado(cmd, marcador)
        return ok

    def _tramo_de(self, idx):
        """Etiqueta de la comprobación durante la cual apareció la posición idx del log."""
        etiqueta = "arranque / salida no etiquetada"
        for ini, et in self._tramos:
            if ini <= idx:
                etiqueta = et
            else:
                break
        return etiqueta

    @staticmethod
    def _limpiar_ansi(t):
        import re
        t = re.sub(r"\x1b\][^\x07\x1b]*(\x07|\x1b\\)", "", t)
        t = re.sub(r"\x1b\[[0-9;?]*[ -/]*[@-~]", "", t)
        t = re.sub(r"\x1b[()#][A-Za-z0-9]", "", t)
        return re.sub(r"\x1b.", "", t)

    def _marcos_rastreados(self):
        idx = self.get_log_len()
        self.send_command("cat /proc/frames")
        ok, tail = self.wait_for_pattern("[COW-REFCOUNT] marcos rastreados=", start_idx=idx, timeout=10.0)
        m = re.search(r"marcos rastreados=(\d+)", tail) if ok else None
        self.wait_for_pattern("root@portix:", start_idx=idx + (tail.find("marcos rastreados=") if ok else 0) + 1, timeout=5.0)
        return int(m.group(1)) if m else None

    def _verificar_top_simbolos(self):
        label = "Profiler: top de simbolos reales (quemar_fnv/quemar_collatz) coincide con TSC"
        idx = self.get_log_len()
        self.send_command("run portix-bench cpu 2")
        ok, out = self.wait_for_pattern("[CPU-BENCH-DONE]", start_idx=idx, timeout=40.0)
        msh = re.search(r"\[CPU-BENCH-SHARE\] quemar_fnv=(\d+)% quemar_collatz=(\d+)%", out) if ok else None
        share_tsc = int(msh.group(1)) if msh else -1
        self.wait_for_pattern("root@portix:", start_idx=self.get_log_len() - 1, timeout=5.0)
        idx = self.get_log_len()
        self.send_command("cat /proc/profiler")
        # [Auditoria 12-11-2026] Antes: wait_for_pattern("[EPIC-59-PASS]"). Ese
        # banner se elimino del nucleo, asi que ok2 era False SIEMPRE y el test
        # fallaba aunque las mediciones coincidieran (47% vs 46%). Ahora se espera
        # el token real del subsistema de desarrollo.
        ok2, out2 = self.wait_for_pattern("[DEVSUITE-OPERATIVO]", start_idx=idx, timeout=20.0)
        out2 = re.sub(r"\x1b\[[0-9;?]*[ -/]*[@-~]", "", out2)
        hot = {}
        for mh in re.finditer(r"^\s*(\d+)\s+(\d+)\s+\d+\s+0x[0-9a-fA-F]+\s+(\S+)\s*$", out2, re.M):
            hot.setdefault(mh.group(3), int(mh.group(1)))
        fnv, col = hot.get("quemar_fnv", 0), hot.get("quemar_collatz", 0)
        share_prof = fnv * 100 // max(1, fnv + col)
        # El orden fnv>collatz sólo es exigible si el TSC muestra una diferencia clara
        # (>=60 %); con ~200 muestras y 56 % reales el orden puede invertirse por azar
        # estadístico sin que el profiler mienta: lo que se exige siempre es que ambos
        # símbolos aparezcan y que la proporción muestreada coincida con la del TSC (±12).
        orden_ok = (fnv > col) if share_tsc >= 60 else True
        res = ok and ok2 and fnv > 0 and col > 0 and orden_ok and share_tsc >= 0 and abs(share_prof - share_tsc) <= 12
        self.results[label] = res
        print(f"  {GREEN if res else RED}{'✓' if res else '✗'}{RESET} {label:42} [{'PASS' if res else 'FAIL'}] (muestreo {share_prof}% vs TSC {share_tsc}%, n={fnv}/{col})")
        self.wait_for_pattern("root@portix:", start_idx=self.get_log_len() - 1, timeout=5.0)

    def _kernel_halt_reason(self, samples=5, interval=0.4):
        """[T-246] Motivo si el núcleo está parado (una CPU en `cli; hlt` o todas con IF=0,
        y la serie quieta unos 2 s: ver `kernel_halted_from_samples`), o None. Lo llama
        una prueba que falla, así que no cuesta nada mientras todo pasa."""
        import json as _json
        with self.log_lock:
            serial_before = len(self.log)
        collected = []
        for index in range(samples):
            try:
                raw = self.qmp("human-monitor-command", {"command-line": "info registers -a"})
                text = _json.loads(raw.decode(errors="replace")).get("return", "")
            except Exception:
                return None  # sin QMP no se puede afirmar nada: se sigue como antes
            collected.append(parse_cpu_states(text))
            if index + 1 < samples:
                time.sleep(interval)
        with self.log_lock:
            serial_grew = len(self.log) != serial_before
            exceptions = re.findall(r"\[EXCEPTION\][^\r\n]*", self.log)
        if not kernel_halted_from_samples(collected, serial_grew):
            return None
        cpus = ", ".join(f"cpu{cpu} RIP={rip:#x} IF={int(interrupts)}{' HLT' if halted else ''}"
                         for cpu, rip, interrupts, halted in collected[-1])
        last_exception = exceptions[-1][:200] if exceptions else "sin linea [EXCEPTION] en la serie"
        return f"serie quieta {samples * interval:.0f} s ({cpus}); ultima excepcion: {last_exception}"

    def _fail_if_kernel_halted(self, label):
        """[T-246] Si el núcleo está parado, la prueba falla con el motivo y la pasada se corta."""
        reason = self._kernel_halt_reason()
        if reason is None:
            return
        print(f"  {RED}✗{RESET} {label:42} [FAIL] (NUCLEO PARADO: {reason})")
        self.results[label] = False
        self.results["Nucleo vivo hasta el final de la pasada (T-246)"] = False
        try:
            with self.log_lock:
                with open(os.path.join("build", "headless_serial_fallo.log"), "w", encoding="utf-8", errors="replace") as fh:
                    fh.write(self.log)
        except OSError:
            pass
        raise KernelHalted(reason)

    def execute_and_verify(self, cmd_str, pattern, label, timeout=3.0, _reintento=True, telemetria=None, regex=False):
        if not self._seccion_activa():
            self.omitidas += 1; return True
        if not pattern:
            # [CICLO 50] Un patron vacio siempre "aparece": la prueba no podria fallar.
            self.results[label] = False
            print(f"  \x1b[31m✗\x1b[0m {label} [FAIL] (patron vacio: prueba tautologica prohibida)")
            return False
        idx = self.get_log_len()
        self._tramos.append((idx, label))
        _t_ini = time.monotonic()  # [b192 / T-024] reloj monotonico: un salto NTP no altera el plazo
        _t024_contadores = None
        if telemetria == "t024-accept4":
            with self.log_lock:
                _t024_contadores = (self._reader_lecturas, self._reader_bytes)
        self.send_command(cmd_str)
        found, tail = self.wait_for_pattern(pattern, start_idx=idx, timeout=timeout, ignorar_eco=cmd_str, regex=regex)
        # [b189] Si el propio kernel avisa de que el disco del anfitrion tarda
        # ("[ATA] el dispositivo tarda mas de lo habitual: se espera hasta 10 s")
        # la orden sigue en curso: se amplia el plazo UNA vez hasta 12 s. El
        # patron exigido no cambia, solo el tiempo; un fallo real sigue fallando.
        if not found and "[ATA] el dispositivo tarda mas de lo habitual" in tail:
            print(f"  {YELLOW}⏳{RESET} {label:42} [disco del anfitrion lento: plazo ampliado 12 s]")
            found, tail = self.wait_for_pattern(pattern, start_idx=idx, timeout=12.0, ignorar_eco=cmd_str, regex=regex)
        # [CICLO 46] Si la orden llego corrupta por el puerto serie (eco distinto
        # de lo tecleado: "ciurl", "servdor"…) se repite UNA vez. Solo se
        # reintenta cuando el eco no coincide; un fallo real nunca se enmascara.
        if not found:
            # [T-246] Un núcleo parado tampoco devuelve el eco: se mira antes de reintentar.
            self._fail_if_kernel_halted(label)
        if not found and _reintento:
            eco = tail.replace("\r", "")
            cmd_sin_eco = cmd_str not in eco
            # [CICLO 47] Tambien cuando la corrupcion no produce "no encontrado"
            # (p. ej. un argumento mutilado: "--con-serv4idor-local=845"): el
            # eco de la orden no coincide con lo enviado => se repite una vez.
            if cmd_sin_eco and len(cmd_str) > 8:
                print(f"  {YELLOW}↻{RESET} {label:42} [REINTENTO: la orden llego corrupta por el puerto serie]")
                self.wait_for_pattern("root@portix:", start_idx=idx, timeout=5.0)
                time.sleep(0.3)
                return self.execute_and_verify(cmd_str, pattern, label, timeout=timeout, _reintento=False, telemetria=telemetria, regex=regex)
        if found:
            _t024_pared = None
            if telemetria == "t024-accept4":
                _t024_pared = self._telemetria_t024_accept(idx, _t_ini, tail, _t024_contadores)
            print(f"  {GREEN}✓{RESET} {label:42} [PASS]")
            self.results[label] = True
            if regex:
                _m = re.search(pattern, tail)
                pattern_pos, _plen = (_m.start(), _m.end() - _m.start()) if _m else (-1, len(pattern))
            else:
                pattern_pos = tail.find(pattern, max(0, tail.rfind(cmd_str) + len(cmd_str)))
                _plen = len(pattern)
            if pattern_pos < 0:
                pattern_pos = tail.find(pattern) if not regex else pattern_pos
            idx_after = idx + pattern_pos + _plen
            self.wait_for_pattern("root@portix:", start_idx=idx_after, timeout=timeout)
            time.sleep(0.08)
            if _t024_pared is not None:
                self._telemetria_t024_epoch(idx, _t024_pared)
        else:
            print(f"  {RED}✗{RESET} {label:42} [FAIL]")
            # [T-024] Capturar antes de ^]/QMP, cuya salida podría contaminar la medida.
            self._diagnostico_transporte()
            # [T-025 E3d] ^] pide al nucleo un volcado SMP por serie (PID por CPU, ultima syscall,
            # dueno del cerrojo grande, estado de cada proceso): diagnostico de cuelgues con 2 CPUs.
            try:
                self._stdin_write(b"\x1d"); self.proc.stdin.flush(); time.sleep(1.0)
            except Exception:
                pass
            # [T-005b] RIP/RSP/CR3 reales de cada CPU por QMP (donde gira la CPU que cuelga):
            # el volcado del nucleo no puede dar el RIP de una CPU que no entra en su IRQ.
            try:
                _r = self.qmp("human-monitor-command", {"command-line": "info registers -a"})
                import json as _json
                _txt = _json.loads(_r.decode(errors="replace")).get("return", "")
                _res = [l.strip() for l in _txt.splitlines() if l.startswith("CPU#") or l.startswith("RIP=") or l.startswith("CR0=") or l.startswith("RSP=") or "RSP=" in l]
                for _l in _res[:12]:
                    print(f"    [QMP REGS]: {_l}")
                # Pila de núcleo de cada CPU (direcciones de retorno → `nm` del kernel): traza real.
                import re as _re
                _cpu = -1
                for _l in _txt.splitlines():
                    _m = _re.match(r"CPU#(\d+)", _l.strip())
                    if _m: _cpu = int(_m.group(1)); continue
                    _m = _re.search(r"RSP=([0-9a-f]{16})", _l)
                    if _m and _cpu >= 0:
                        _rsp = int(_m.group(1), 16)
                        if _rsp >= 0xffff800000000000:
                            self.qmp("human-monitor-command", {"command-line": f"cpu {_cpu}"})
                            _p = self.qmp("human-monitor-command", {"command-line": f"x/48gx 0x{_rsp:x}"})
                            _pt = _json.loads(_p.decode(errors="replace")).get("return", "")
                            _ret = [w for w in _re.findall(r"0x(ffffffff80[0-9a-f]{6})", _pt)]
                            print(f"    [QMP PILA cpu{_cpu}]: {' '.join(_ret[:24])}")
                        _cpu = -1
            except Exception as _e:
                print(f"    [QMP REGS]: no disponible ({_e!r})")
            with self.log_lock:
                _bytes = len(self.log) - idx
                print(f"    [DEBUG FAIL TIEMPO]: {time.monotonic() - _t_ini:.1f} s de pared esperando (plazo {timeout:.0f} s), {_bytes} bytes de serie recibidos, hora {time.strftime('%H:%M:%S')}")
                print(f"    [DEBUG FAIL LOG]: {repr(self.log[idx:])}")
                # [T-025 E3] volcado inmediato del log serie completo hasta este fallo:
                # permite diagnosticar sin esperar al cierre de la pasada (~50 min).
                try:
                    with open(os.path.join("build", "headless_serial_fallo.log"), "w", encoding="utf-8", errors="replace") as _fh:
                        _fh.write(self.log)
                except Exception:
                    pass
            self.results[label] = False
            self.wait_for_pattern("root@portix:", start_idx=idx, timeout=timeout)
        return found

    # Techo de la lectura fría de [T-011]: por encima, la cifra no es una medida. El disco es un
    # ATA emulado y no pasa de 4 GiB/s. En la ISO la raíz es un ramdisk (T-245): la lectura fría
    # es una copia de RAM, y con KVM la CI midió 4203737 KiB/s (run 49944977757); 64 GiB/s
    # queda por encima de cualquier copia de memoria de un solo hilo.
    DISK_MAX_READ_KIB_S = 4 * 1024 * 1024
    RAMDISK_MAX_READ_KIB_S = 64 * 1024 * 1024

    def max_plausible_read_kib_s(self):
        return self.RAMDISK_MAX_READ_KIB_S if self.is_iso else self.DISK_MAX_READ_KIB_S

    def check_absent(self, text, label, start_idx=0):
        """[T-245] PASS si `text` no aparece en el registro desde `start_idx`. Solo sirve
        cuando lo que podría imprimirlo ya terminó (la orden siguiente ya respondió)."""
        if not self._seccion_activa():
            self.omitidas += 1
            return True
        with self.log_lock:
            tramo = self.log[start_idx:]
        position = tramo.find(text)
        ok = position < 0
        if ok:
            print(f"  {GREEN}✓{RESET} {label:42} [PASS]")
        else:
            print(f"  {RED}✗{RESET} {label:42} [FAIL] (aparece {text!r})")
            print(f"    [DEBUG FAIL LOG]: {tramo[max(0, position - 300):position + 300]!r}")
        self.results[label] = ok
        return ok

    def check_pattern(self, pattern, label, start_idx=0, timeout=3.0, regex=False, motivo=None):
        """Comprueba un patron en el log sin enviar comando (sesiones interactivas como el WM).

        [T-027] `regex=True` para los casos en que el invitado intercala bytes entre
        dos trozos del mensaje (p. ej. las secuencias ANSI del progreso de la JVM
        entre "T010-4:" y "ok"). Sin el flag el comportamiento es el de siempre
        (subcadena literal), así que las ~3800 llamadas existentes no cambian.
        """
        if not self._seccion_activa():
            self.omitidas += 1; return True
        self._tramos.append((start_idx, label))
        if regex:
            deadline = time.monotonic() + timeout
            found = False
            while time.monotonic() < deadline:
                with self.log_lock:
                    if re.search(pattern, self._sin_eco(self.log[start_idx:], None)):
                        found = True
                        break
                if self.proc.poll() is not None:
                    break
                time.sleep(0.05)
        else:
            found, _ = self.wait_for_pattern(pattern, start_idx=start_idx, timeout=timeout)
        if found:
            print(f"  {GREEN}✓{RESET} {label:42} [PASS]")
        else:
            self._fail_if_kernel_halted(label)  # [T-246]
            # [2.2.0] `motivo`: función que explica el fallo con lo que ya está en
            # el registro; va en la misma línea, que es lo que llega a la anotación.
            explicacion = ""
            if motivo is not None:
                try:
                    explicacion = f" ({motivo()})"
                except Exception as e:  # el diagnóstico nunca tumba la suite
                    explicacion = f" (sin diagnostico: {e})"
            print(f"  {RED}✗{RESET} {label:42} [FAIL]{explicacion}")
            with self.log_lock:
                tramo = self.log[start_idx:]
                print(f"    [DEBUG FAIL LOG]: {repr(tramo[-1500:])}")
                parecidas = _lineas_parecidas(pattern, tramo, regex)
            if parecidas:
                print(f"    [DEBUG PARECIDO]: {' ⏎ '.join(parecidas)}")
        self.results[label] = found
        return found

    def verificar_libstdcpp_java(self):
        """Comprueba evidencia completa de pkg en esta pasada, no sólo un nombre en una URL."""
        if not self._seccion_activa():
            self.omitidas += 1
            return True
        label = "Java: libstdc++6 de Debian verificada e instalada en esta pasada (por rustc o Java)"
        with self.log_lock:
            ok, detalle = verificar_libstdcpp(self.log)
        self._tramos.append((0, label))
        self.results[label] = ok
        color, simbolo, estado = (GREEN, "✓", "PASS") if ok else (RED, "✗", "FAIL")
        print(f"  {color}{simbolo}{RESET} {label} [{estado}] ({detalle})")
        return ok
