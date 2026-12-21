"""Pruebas interactivas de la consola: líneas largas, trazas, control de trabajos, esperas
interrumpibles, banco de pruebas y ráfagas de teclas (T-272).
"""
import re
import time

from .common import GREEN, RED, RESET


class InteractiveMixin:
    """Parte de PortixHeadlessRunner (runner.py)."""

    def _type_keys(self, text, pause=0.12):
        for ch in text:
            self._stdin_write(ch.encode("utf-8") if isinstance(ch, str) else ch)
            self.proc.stdin.flush()
            time.sleep(pause)

    def t022_long_lines(self):
        """[T-022] 1000 bytes íntegros por consola, `sh -c` y shell interactivo.

        El patrón ABCDEFGHIJ... no contiene espacios ni metacaracteres. El CRC
        POSIX y 1001 (1000 bytes + LF) detectan recorte y también corrupción.
        """
        if not self._section_active():
            self.omitidas += 5
            return
        arg = "".join(chr(ord("A") + i % 26) for i in range(1000))
        long_crc = "56084283 1001"  # cotejado con cksum(1) del anfitrión
        self.execute_and_verify(
            f"run sh -c 'echo {arg} | cksum'", long_crc,
            "T-022: consola + sh -c conservan 1000 bytes y su CRC POSIX",
            timeout=15.0,
        )
        self.execute_and_verify(
            "x" * 4100, "Linea demasiado larga (maximo 4096 bytes); orden descartada",
            "T-022: la consola rechaza >4 KiB sin ejecutar el prefijo",
            timeout=10.0,
        )

        idx = self.get_log_len()
        self._spans.append((idx, "T-022: shell interactivo con lineas largas"))
        self.send_command("run sh")
        shell_ok, _ = self.wait_for_pattern("Ring-3 Shell", start_idx=idx, timeout=10.0)
        labels = [
            "T-022: shell interactivo conserva 1000 bytes y su CRC POSIX",
            "T-022: shell interactivo rechaza >4 KiB sin ejecutar el prefijo",
            "T-022: shell interactivo sigue operativo tras rechazar la linea",
        ]
        if not shell_ok:
            for label in labels:
                self.results[label] = False
                print(f"  {RED}✗{RESET} {label:42} [FAIL] (no arranco el shell interactivo)")
            self.send_command("exit")
            self.wait_for_pattern("root@portix:", start_idx=idx, timeout=8.0)
            return

        # La lectura es por lotes desde T-022; se conservan plazos amplios
        # para que TCG lento no convierta el transporte en un falso fallo.
        idx = self.get_log_len()
        self.send_command_paced(f"echo {arg} | cksum")
        self.check_pattern(long_crc, labels[0], start_idx=idx, timeout=120.0)
        idx = self.get_log_len()
        self.send_command_paced("x" * 4100)
        self.check_pattern(
            "Linea demasiado larga o sin memoria (maximo 4096 bytes); orden descartada",
            labels[1], start_idx=idx, timeout=480.0,
        )
        idx = self.get_log_len()
        self.send_command("echo T022-interactivo-ok | cksum")
        self.check_pattern("2588374668 20", labels[2], start_idx=idx, timeout=10.0)
        self.send_command("exit")
        self.wait_for_pattern("ext2 sincronizado: prompt en camino", start_idx=idx, timeout=10.0)

    def t023_trace_control(self):
        """[T-023] Nodo runtime apagado por defecto, con reactivación real."""
        if not self._section_active():
            self.omitidas += 6
            return
        node = "/proc/sys/portix/serial_trace"
        prefixes = ("[SYS]", "[RAMFS]", "SCHED:")

        def registrar(label, ok, detail=""):
            self.results[label] = bool(ok)
            color, mark, state = (GREEN, "✓", "PASS") if ok else (RED, "✗", "FAIL")
            print(f"  {color}{mark}{RESET} {label:42} [{state}]" + (f" ({detail})" if detail else ""))

        def value(tail, expected):
            return re.search(rf"(?m)^{expected}\r*$", tail) is not None

        cmd = f"run sh -c 'cat {node}; echo T023-DEFAULT'"
        ok, tail = self._marked_command(cmd, "T023-DEFAULT")
        registrar("T-023: /proc/sys/portix/serial_trace inicia apagado", ok and value(tail, "0"))
        registrar("T-023: no emite SYS/RAMFS/SCHED por defecto", ok and not any(p in tail for p in prefixes))

        self.serial_trace(True)
        cmd = f"run sh -c 'cat {node}; ls /tmp >/dev/null; echo T023-ON'"
        ok, tail = self._marked_command(cmd, "T023-ON")
        registrar("T-023: escritura 1 activa el nodo", ok and value(tail, "1"))
        registrar(
            "T-023: la activacion reactiva SYS y RAMFS",
            ok and "[SYS]" in tail and "[RAMFS]" in tail,
            f"SYS={tail.count('[SYS]')} RAMFS={tail.count('[RAMFS]')}",
        )

        self.serial_trace(False)
        cmd = f"run sh -c 'cat {node}; ls /tmp >/dev/null; echo T023-OFF'"
        ok, tail = self._marked_command(cmd, "T023-OFF")
        registrar("T-023: escritura 0 devuelve el nodo a apagado", ok and value(tail, "0"))
        registrar(
            "T-023: la desactivacion suprime SYS/RAMFS/SCHED",
            ok and not any(p in tail for p in prefixes),
            f"SYS={tail.count('[SYS]')} RAMFS={tail.count('[RAMFS]')} SCHED={tail.count('SCHED:')}",
        )

    def job_control_interactive(self):
        """[CICLO 41] Sesión interactiva real: sleep en primer plano, ^Z (SIGTSTP
        al grupo de primer plano), jobs, fg (SIGCONT), orden posterior y exit."""
        idx = self.get_log_len()
        self._spans.append((idx, "Job control interactivo"))
        self.send_command("run sh")
        self.wait_for_pattern("Ring-3 Shell", start_idx=idx, timeout=8.0)
        time.sleep(1.5)
        self._type_keys("sleep 4\r\n"); time.sleep(1.5)
        self._stdin_write(b"\x1a"); self.proc.stdin.flush()
        ok_stop, _ = self.wait_for_pattern("Detenido (SIGTSTP)", start_idx=idx, timeout=6.0)
        self._type_keys("jobs\r\n"); time.sleep(1.0)
        self._type_keys("fg\r\n")
        ok_cont, _ = self.wait_for_pattern("[JOB] SIGCONT", start_idx=idx, timeout=6.0)
        self.wait_for_pattern("name='/bin/sleep' code=0", start_idx=idx, timeout=10.0)
        self._type_keys("echo tras-fg\r\n")
        ok_fg, _ = self.wait_for_pattern("tras-fg", start_idx=idx, timeout=6.0)
        self._type_keys("exit\r\n")
        self.wait_for_pattern("root@portix:", start_idx=idx + 20, timeout=8.0)
        for ok, label in ((ok_stop, "Job control: ^Z detiene el primer plano (SIGTSTP)"),
                          (ok_cont, "Job control: fg reanuda con SIGCONT"),
                          (ok_fg,   "Job control: shell operativo tras fg")):
            self.results[label] = bool(ok)
            if ok:
                print(f"  {GREEN}✓{RESET} {label:42} [PASS]")
            else:
                print(f"  {RED}✗{RESET} {label:42} [FAIL]")

    def job_control_ttin_ttou(self):
        """[CICLO 44] Sesión interactiva: un trabajo en segundo plano que lee la
        terminal recibe SIGTTIN; un subshell en segundo plano que intenta
        `tcsetpgrp` recibe SIGTTOU; al salir el shell, los detenidos huérfanos
        reciben SIGHUP+SIGCONT y mueren."""
        idx = self.get_log_len()
        self._spans.append((idx, "Job control SIGTTIN/SIGTTOU"))
        self.send_command("run sh")
        self.wait_for_pattern("Ring-3 Shell", start_idx=idx, timeout=8.0)
        time.sleep(1.0)
        self._type_keys("rev &\r\n")
        ok_ttin, _ = self.wait_for_pattern("SIGTTIN al grupo", start_idx=idx, timeout=6.0)
        time.sleep(0.5)
        self._type_keys("jobs\r\n")
        ok_notice, _ = self.wait_for_pattern("Detenido (SIGTTIN)", start_idx=idx, timeout=6.0)
        self._type_keys("kill -9 %1\r\n"); time.sleep(0.8)
        j = self.get_log_len()
        self._type_keys("sh &\r\n")
        ok_ttou, _ = self.wait_for_pattern("SIGTTOU al grupo", start_idx=j, timeout=6.0)
        time.sleep(0.5)
        self._type_keys("jobs\r\n")
        ok_notice2, _ = self.wait_for_pattern("Detenido (SIGTTOU)", start_idx=j, timeout=6.0)
        self._type_keys("exit\r\n")
        ok_huer, _ = self.wait_for_pattern("huerfano PID", start_idx=j, timeout=8.0)
        ok_hup, _ = self.wait_for_pattern("SIGHUP -> terminacion", start_idx=j, timeout=8.0)
        self.wait_for_pattern("root@portix:", start_idx=j + 20, timeout=8.0)
        for ok, label in ((ok_ttin, "Job control: lectura en bg -> SIGTTIN (kernel)"),
                          (ok_notice, "Job control: shell avisa Detenido (SIGTTIN)"),
                          (ok_ttou, "Job control: tcsetpgrp en bg -> SIGTTOU"),
                          (ok_notice2, "Job control: shell avisa Detenido (SIGTTOU)"),
                          (ok_huer and ok_hup, "Job control: huerfano detenido -> SIGHUP+SIGCONT")):
            self.results[label] = bool(ok)
            print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {label:42} [{'PASS' if ok else 'FAIL'}]")

    def sleep_interrumpible(self):
        """[CICLO 44] Un `sleep 8` lanzado desde la consola debe morir en cuanto
        llega ^C (antes el núcleo esperaba a que venciera el temporizador) y
        un ^Z sobre un proceso sin shell de control de trabajos se ignora."""
        idx = self.get_log_len()
        self._spans.append((idx, "Sleep interrumpible"))
        self.send_command("run sleep 8")
        # [2.2.0] El plazo se cuenta desde ahora, no desde el ultimo tick: 800 u 801 ticks.
        self.wait_for_pattern(r"SYS_SLEEP 80[01] ticks", start_idx=idx, timeout=8.0, regex=True)
        time.sleep(0.5)
        t0 = time.monotonic()
        self._stdin_write(b"\x03"); self.proc.stdin.flush()
        ok_c, _ = self.wait_for_pattern("Proceso PID", start_idx=idx, timeout=10.0)
        dt = time.monotonic() - t0
        ok_c = ok_c and dt < 3.0
        self.wait_for_pattern("root@portix:", start_idx=idx + 20, timeout=5.0)
        idx2 = self.get_log_len()
        self.send_command("run sleep 2")
        self.wait_for_pattern(r"SYS_SLEEP 20[01] ticks", start_idx=idx2, timeout=8.0, regex=True)
        time.sleep(0.3)
        self._stdin_write(b"\x1a"); self.proc.stdin.flush()
        ok_z, _ = self.wait_for_pattern("^Z ignorado", start_idx=idx2, timeout=5.0)
        ok_z2, _ = self.wait_for_pattern("Proceso PID", start_idx=idx2, timeout=8.0)
        self.wait_for_pattern("root@portix:", start_idx=idx2 + 20, timeout=5.0)
        for ok, label in ((ok_c, f"Sleep: ^C interrumpe el sueño ({dt:.2f}s)"),
                          (ok_z and ok_z2, "Sleep: ^Z sin shell de trabajos se ignora")):
            self.results[label] = bool(ok)
            print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {label:42} [{'PASS' if ok else 'FAIL'}]")


    # ── [T-011] Mediciones reales: una prueba que acepte constantes no es prueba ──
    def check_real_bench(self, cmd_str, label, timeout=10.0):
        """Ejecuta `bench` DOS veces y exige: (1) las 4 lineas [BENCH-REAL];
        (2) arranque entre 200 ms y 120 s; (3) RAM usada > 0 y < total;
        (4) lectura ext2 > 0 bytes y entre 100 KiB/s y 4 GiB/s;
        (5) los microsegundos de lectura de ambas ejecuciones NO son identicos
        (una constante cableada siempre coincidiria)."""
        import re as _re
        res = []
        for _ in range(2):
            idx = self.get_log_len()
            self.send_command(cmd_str)
            found, tail = self.wait_for_pattern("latencia de syscall", start_idx=idx, timeout=timeout, ignore_echo=cmd_str)
            if not found:
                print(f"  {RED}✗{RESET} {label:42} [FAIL] (sin lineas [BENCH-REAL])", flush=True)
                self.results[label] = False
                return False
            self.wait_for_pattern("root@portix:", start_idx=idx, timeout=timeout)
            m_arr = _re.search(r"arranque hasta escritorio: (\d+) ms", tail)
            m_ram = _re.search(r"memoria fisica en uso: (\d+) KiB de (\d+) KiB", tail)
            m_ext = _re.search(r"(\d+) bytes en (\d+) us = (\d+) KiB/s", tail)
            m_cac = _re.search(r"segunda pasada (\d+) us = (\d+) KiB/s; cache de bloques (\d+) KiB: (\d+) aciertos, (\d+) fallos", tail)
            m_heap = _re.search(r"monticulo de (\d+) KiB con (\d+) KiB ocupados en (\d+) asignaciones vivas y (\d+) KiB libres", tail)
            if not (m_arr and m_ram and m_ext and m_heap and m_cac):
                print(f"  {RED}✗{RESET} {label:42} [FAIL] (medida ausente o no disponible)", flush=True)
                print(f"     [DEBUG LOG]: {repr(tail[-400:])}", flush=True)
                self.results[label] = False
                return False
            arr = int(m_arr.group(1)); used, total = int(m_ram.group(1)), int(m_ram.group(2))
            by, us, kbps = int(m_ext.group(1)), int(m_ext.group(2)), int(m_ext.group(3))
            h_tot, h_us, h_viv, h_lib = (int(m_heap.group(i)) for i in (1, 2, 3, 4))
            reason = None
            us2, kbps2, c_kib, c_ac, c_fa = (int(m_cac.group(i)) for i in (1, 2, 3, 4, 5))
            # [T-001] la cache de bloques debe existir y notarse: la pasada
            # caliente ha de ser >= 3x mas rapida que la fria y con aciertos.
            if c_kib < 1024 or c_ac == 0: reason = f"cache de bloques ausente ({c_kib} KiB, {c_ac} aciertos)"
            # (la "fria" de la segunda ejecucion ya viene de la cache: se compara
            # siempre contra la fria de la PRIMERA ejecucion)
            elif not (kbps2 >= 3 * (res[0][5] if res else int(m_ext.group(3)))): reason = f"cache sin efecto: {int(m_ext.group(3))} -> {kbps2} KiB/s"
            # Invariante del buddy: ocupado + libre == tamano del monticulo (con
            # tolerancia de 64 KiB por asignaciones en vuelo entre dos lecturas).
            elif h_viv <= 0 or h_us <= 0: reason = f"monticulo sin asignaciones ({h_us} KiB, {h_viv} vivas)"
            elif abs((h_us + h_lib) - h_tot) > 64: reason = f"contadores del buddy incoherentes: {h_us}+{h_lib} != {h_tot} KiB"
            elif not (200 <= arr <= 120000): reason = f"arranque implausible {arr} ms"
            elif not (0 < used < total): reason = f"RAM implausible {used}/{total} KiB"
            elif by <= 0 or not (100 <= kbps <= self.max_plausible_read_kib_s()): reason = f"ext2 implausible {kbps} KiB/s"
            if reason:
                print(f"  {RED}✗{RESET} {label:42} [FAIL] ({reason})", flush=True)
                self.results[label] = False
                return False
            res.append((arr, used, total, by, us, kbps, us2))
        # [T-221] La RAM usada es la misma en las dos (nada cambia entre ellas), así que antes esto
        # era comparar un solo número: los µs de la lectura fría, que con KVM pueden repetirse
        # (falló así en la run 49651514776). Una constante cableada repite todas las cifras; dos
        # medidas reales no repiten a la vez la fría y la de la caché, en µs.
        if res[0][4] == res[1][4] and res[0][6] == res[1][6] and res[0][1] == res[1][1]:
            print(f"  {RED}✗{RESET} {label:42} [FAIL] (dos ejecuciones identicas: cifra constante, no medida; fria {res[0][4]} us y cache {res[0][6]} us las dos)", flush=True)
            self.results[label] = False
            return False
        a, u, t, b, us, k, _us2 = res[1]
        print(f"  {GREEN}✓{RESET} {label:42} [PASS] (arranque {a} ms, RAM {u}/{t} KiB, heap {h_us}+{h_lib}={h_tot} KiB, ext2 {k} KiB/s frio / {kbps2} KiB/s cache, {c_ac}/{c_fa} aciertos/fallos; 2 ejecuciones distintas)", flush=True)
        self.results[label] = True
        return True

    def _telemetria_t024_accept(self, start, t0, tail, initial_counters):
        """Mide el accept en PASS sin alterar el veredicto ni esperar al prompt."""
        now = time.monotonic()
        with self.log_lock:
            reads = self._reader_reads - initial_counters[0]
            bytes_read = self._reader_bytes - initial_counters[1]
            last = self._reader_last
        age = max(0.0, now - last) if last else None
        wall = now - t0
        age_txt = f"{age:.3f}" if age is not None else "sin-datos"
        print(
            f"    [T024-ACCEPT] pared={wall:.3f}s bytes_orden={len(tail)} "
            f"lector_lecturas=+{reads} lector_bytes=+{bytes_read} "
            f"lector_edad={age_txt}s",
            flush=True,
        )
        return wall

    def _telemetria_t024_epoch(self, start, wall_accept):
        """El epoch de TLS aparece después del accept; se lee tras el prompt."""
        with self.log_lock:
            segment = self.log[start:]
        epochs = re.findall(r"\bepoch=(\d+)\)", segment)
        epoch = epochs[-1] if epochs else "no-disponible"
        print(
            f"    [T024-EPOCH] epoch={epoch} accept_pared={wall_accept:.3f}s",
            flush=True,
        )

    # [2.2.0] Trazas del núcleo que se escriben en varias llamadas y que ahora
    # salen con `serial::bloque()` (turno de la serie + IF=0 en esa CPU). Antes,
    # con dos CPU reales (KVM), otra traza se colaba en mitad y la suite fallaba
    # por el transporte. La guarda revisa el registro COMPLETO del trozo.
    _ATOMIC_LABELS = (
        "[ABI]", "[ATA]", "[ELF]", "[EXT2]", "[FUTEX]", "[HH]", "[IPV6-DAD]", "[IPV6]",
        "[JOB]", "[MARCOS]", "[R3-EXC]", "[RAMFS]", "[SIG]", "[SILICIO-NVME-LBA0]",
        "[SILICIO-SATA-LBA0]", "[SILICIO-USB-LBA0]", "[SMP]", "[SYS]", "[T-005]",
        "[TCP-PRUEBA]", "[TCP-SACK]", "[TCP]", "[VBE]",
    )
    _WHOLE_SCHED = re.compile(
        r"^SCHED\[\d+\]: (?:PID \d+ \S+ \d+|switch_away -> PID \d+|exit switch to PID \d+|ocioso -> PID \d+)$")

    @classmethod
    def split_serial_lines(cls, log):
        """Líneas de traza del núcleo partidas por otra escritura (lista de str)."""
        bad_ones = []
        intrusas = ("SCHED[",) + cls._ATOMIC_LABELS
        for raw in log.split("\n"):
            line = re.sub(r"\x1b\[[0-9;?]*[A-Za-z]", "", raw).replace("\r", "").rstrip()
            if line.startswith("SCHED["):
                if not cls._WHOLE_SCHED.match(line):
                    bad_ones.append(line)
                continue
            if not line.startswith(cls._ATOMIC_LABELS):
                continue
            rest = line[line.index("]") + 1:]
            if any(t in rest for t in intrusas):
                bad_ones.append(line)
        return bad_ones

    _KEYS_PATTERN = "abcdefghijklmnoprstuvwxyz0123456789"

    def _key_burst_other_cpu(self, n=2000):
        """[2.2.0] Guarda del anillo de la terminal entre CPUs. `portix-bench
        teclas` deja un hijo fijado a la CPU 1 leyendo con `poll_key` mientras
        el temporizador del BSP vacía la misma UART; se envía de golpe una
        ráfaga conocida y tiene que llegar entera, una vez y en orden. Sin el
        cerrojo del anillo fallaban 7 de cada 9 ráfagas (bytes perdidos y
        cientos releídos de vueltas anteriores)."""
        label = f"Terminal serie: rafaga de {n} bytes leida desde la CPU 1 sin perdidas ni repetidos"
        if not self._section_active():
            self.omitidas += 1
            return
        idx = self.get_log_len()
        self._spans.append((idx, label))
        self.send_command(f"run portix-bench keys {n}")
        ready, _ = self.wait_for_pattern("[TECLAS] listo", start_idx=idx, timeout=30.0)
        if ready:
            self.send_raw("".join(self._KEYS_PATTERN[i % len(self._KEYS_PATTERN)] for i in range(n)))
        ok, span = self.wait_for_pattern(r"\[TECLAS-(OK|FALLO)\][^\r\n]*\n", start_idx=idx, timeout=60.0, regex=True)
        clean = self._strip_ansi(span).replace("\r", "")
        m = re.search(r"\[TECLAS-(OK|FALLO)\][^\n]*", clean)
        cpu = re.search(r"\[TECLAS\] listo n=\d+ cpu=(\d+)", clean)
        passed = bool(m) and m.group(1) == "OK"
        self.results[label] = passed
        if passed:
            print(f"  {GREEN}✓{RESET} {label} [PASS] (lector en la cpu {cpu.group(1) if cpu else '?'})")
        else:
            reason = m.group(0) if m else ("sin '[TECLAS] listo' en 30 s" if not ready else "sin resultado en 60 s")
            print(f"  {RED}✗{RESET} {label} [FAIL] ({reason[:180]})")
        self.wait_for_pattern("root@portix:", start_idx=idx + 1, timeout=10.0)
