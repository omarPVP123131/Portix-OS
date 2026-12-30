"""El escritorio: teclado PS/2 y ratón por QMP, la Terminal y el menú de portix-wm, la recuperación del
WM y la sesión que abre init (T-272).
"""
import re
import time

from .common import GREEN, RED, RESET, font_check


class DesktopMixin:
    """Parte de PortixHeadlessRunner (runner.py)."""

    # [T-247] Texto que se teclea por el 8042 con `portix-wm` abierto: lleva
    # Mayúsculas (una suelta que se llevara otro lector la dejaba pegada).
    WM_TYPED_TEXT = "pkg deb-add Chocolate-DOOM freedoom"
    WM_TEXT_LABEL = "T-247: portix-wm recibe entero el texto tecleado por el 8042 con un lector de stdin bloqueado"
    STDIN_UNTOUCHED_LABEL = "T-247: el lector de stdin bloqueado no se lleva ninguna tecla mientras portix-wm tiene el teclado"

    @staticmethod
    def sendkey_names(text):
        """Nombres de `sendkey` (monitor de QEMU) para teclear `text` con un teclado US."""
        special = {" ": "spc", "-": "minus"}
        names = []
        for ch in text:
            if ch in special:
                names.append(special[ch])
            elif ch.isupper():
                names.append(f"shift-{ch.lower()}")
            elif ch.isalnum():
                names.append(ch)
            else:
                raise ValueError(f"sin tecla para {ch!r}")
        return names

    def _type_on_ps2_keyboard(self, text, pause=0.15):
        """Teclea por el controlador 8042 emulado (IRQ1), no por la serie."""
        for name in self.sendkey_names(text):
            self.qmp("human-monitor-command", {"command-line": f"sendkey {name}"})
            time.sleep(pause)

    def _wm_keyboard_with_stdin_reader(self):
        """[T-247] Un solo dueño del teclado: con `portix-wm` abierto y un lector
        de stdin bloqueado en `read(0)`, todo lo tecleado por el 8042 llega al WM
        y nada al lector. Antes los dos sacaban scancodes del mismo anillo con
        traducciones distintas (el WM recibió `'run kg e-a codo feoo'`)."""
        if not self._section_active():
            self.omitidas += 2
            return
        idx = self.get_log_len()
        self.send_command("run portix-bench wm-keyboard")
        ready, _ = self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=15.0)
        if ready:
            self._type_on_ps2_keyboard(self.WM_TYPED_TEXT)
        expected = f"pending_line='{self.WM_TYPED_TEXT}'"
        self.check_pattern(expected, self.WM_TEXT_LABEL, start_idx=idx, timeout=30.0,
                           reason=lambda: self._wm_input_reason(idx, ready, 0.0))
        self.check_pattern("[T247-RESULT] wm_rc=0 bytes_stolen_by_stdin=0 ''", self.STDIN_UNTOUCHED_LABEL,
                           start_idx=idx, timeout=10.0, reason=lambda: self._t247_result_line(idx))
        self._wait_shell_after("[T247-RESULT]", idx, timeout=10.0)

    def _t247_result_line(self, idx):
        with self.log_lock:
            tail = self.log[idx:]
        m = re.search(r"\[T247-[A-Z]+\][^\r\n]*", tail)
        return m.group(0) if m else "sin [T247-RESULT]"

    def _wm_terminal(self):
        """[T-111 L2] La Terminal de portix-wm es bash en un pty con un emulador VT
        (kernel/src/ui/vt.rs, el de la consola del núcleo). Lo tecleado va al pty; cada línea que bash deja en la
        pantalla normal sale por la serie como «[WM-PTY] > …». Las órdenes van con un
        solo \\r (Enter, como el teclado): el \\r\\n de send_command son dos Enter y
        el segundo le llegaría a nano."""
        if not self._section_active():
            self.omitidas += 10  # las 10 comprobaciones de abajo (2 de T-227, en font_check.py)
            return
        idx_t = self.get_log_len()
        t_run = time.monotonic()
        self.send_command("run portix-wm")
        ready, _ = self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx_t, timeout=12.0)
        t_ready = time.monotonic() - t_run
        self.wait_for_pattern("[WM-PTY] bash listo", start_idx=idx_t, timeout=20.0)
        reason = lambda: self._wm_terminal_reason(idx_t, ready, t_ready)
        idx_u = self.get_log_len()
        self.send_raw("uname -a; echo rc=$?\r")
        self.check_pattern("[WM-PTY] > Portix", "WM: la Terminal es bash en un pty: la salida de 'uname -a' se pinta en la ventana", start_idx=idx_u, timeout=15.0, reason=reason)
        self.check_pattern("[WM-PTY] > rc=0", "WM: bash da el rc de la orden en la Terminal (echo rc=$?)", start_idx=idx_u, timeout=15.0, reason=reason)
        # El tamaño que ve bash es el de la rejilla del VT (TIOCSWINSZ por pty, TEST 5028).
        idx_s = self.get_log_len()
        self.send_raw("stty size\r")
        self.wait_for_pattern(r"\[WM-PTY\] > \d+ \d+\r?\n", start_idx=idx_s, timeout=10.0, regex=True)
        with self.log_lock:
            span_t, span_s = self.log[idx_t:], self.log[idx_s:]
        grids = re.findall(r"\[WM-PTY\] rejilla (\d+)x(\d+)", span_t)
        seen = re.search(r"\[WM-PTY\] > (\d+) (\d+)\r?\n", span_s)
        label = "WM: bash ve el tamano real de la ventana (stty size = filas y columnas del VT)"
        ok = bool(grids) and seen is not None and seen.groups() == grids[-1]
        self._spans.append((idx_s, label))
        self.results[label] = ok
        detail = f"stty size={seen.groups() if seen else None} rejilla={grids[-1] if grids else None}"
        print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {label} [{'PASS' if ok else 'FAIL'}] ({detail})")
        # La q, y cualquier tecla, son de bash: antes la q cerraba el escritorio.
        font_check.run(self, idx_t); idx_q = self.get_log_len()  # [T-227] antes, la fuente y los acentos
        self.send_raw("echo quiero-q\r")
        self.check_pattern("[WM-PTY] > quiero-q", "WM: la q llega a bash (antes cerraba el escritorio)", start_idx=idx_q, timeout=10.0, reason=reason)
        # Flecha arriba por el teclado PS/2 real (QMP): el historial de bash repite la orden.
        idx_h = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey up"})
        time.sleep(0.5)
        self.send_raw("\r")
        label = "WM: la flecha arriba del teclado llega a bash (historial)"
        ok, _ = self.wait_for_pattern("[WM-PTY] > quiero-q", start_idx=idx_h, timeout=10.0)
        self._spans.append((idx_h, label))
        self.results[label] = bool(ok)
        print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {label} [{'PASS' if ok else 'FAIL'}]" + ("" if ok else f" ({reason()})"))
        # nano edita y guarda: Ctrl+O, Enter (nombre), Ctrl+X; cat lo lee después.
        idx_n = self.get_log_len()
        self.send_raw("nano /tmp/t111-nano.txt\r")
        opened, _ = self.wait_for_pattern("[WM-PTY] pantalla alterna activada", start_idx=idx_n, timeout=20.0)
        time.sleep(1.5)
        self.send_raw("hola desde nano")
        time.sleep(0.5)
        self.send_raw("\x0f")
        time.sleep(1.5)
        self.send_raw("\r")
        time.sleep(1.5)
        self.send_raw("\x18")
        self.wait_for_pattern("[WM-PTY] pantalla alterna desactivada", start_idx=idx_n, timeout=15.0)
        idx_c = self.get_log_len()
        self.send_raw("cat /tmp/t111-nano.txt\r")
        self.check_pattern("[WM-PTY] > hola desde nano", "WM: nano edita y guarda un fichero en la Terminal (Ctrl+O, Enter, Ctrl+X)", start_idx=idx_c, timeout=15.0,
                           reason=lambda: ("nano no abrio la pantalla alterna; " if not opened else "") + reason())
        # Cierre por inactividad: bash recibe SIGHUP y se recoge.
        self.check_pattern("Sesion grafica finalizada", "WM: cierre limpio tras la terminal real", start_idx=idx_c, timeout=20.0, reason=reason)
        self.check_pattern("[WM-PTY] bash terminado", "WM: al cerrar, bash recibe SIGHUP y el WM lo recoge (sin procesos sueltos)", start_idx=idx_c, timeout=5.0, reason=reason)
        self._wait_shell_after("Sesion grafica finalizada", idx_c)

    # ── [T-111 L3] Recuperación e instalación desde el menú de portix-wm ──────────

    def _mouse_click(self, x, y):
        """Ratón PS/2 real por HMP (como las sondas): el puntero a (x, y) y clic izquierdo."""
        self._mouse_move(x, y)
        self._mouse_press()

    def _mouse_press(self):
        hmp = lambda c: self.qmp("human-monitor-command", {"command-line": c})
        hmp("mouse_button 1")
        time.sleep(0.25)
        hmp("mouse_button 0")
        time.sleep(0.25)

    def _mouse_move(self, x, y):
        """El puntero a (0,0) saturando y luego a (x, y) en pasos de 60 (~1 s)."""
        hmp = lambda c: self.qmp("human-monitor-command", {"command-line": c})
        for _ in range(20):
            hmp("mouse_move -60 -60")
            time.sleep(0.02)
        for axis, destination in ((0, x), (1, y)):
            actual = 0
            while actual != destination:
                step = max(-60, min(60, destination - actual))
                hmp(f"mouse_move {step} 0" if axis == 0 else f"mouse_move 0 {step}")
                actual += step
                time.sleep(0.02)

    def _wm_screen(self, idx):
        """(ancho, alto) del framebuffer que mapeó portix-wm desde `idx`."""
        with self.log_lock:
            span = self.log[idx:]
        m = re.search(r"\[PORTIX-WM\] Framebuffer mapeado: (\d+)x(\d+)", span)
        return (int(m.group(1)), int(m.group(2))) if m else (1024, 768)

    def _start_button(self, idx):
        """Clic en el botón de inicio (barra de tareas: x 16-126, desde alto-46)."""
        _, height = self._wm_screen(idx)
        self._mouse_click(60, height - 25)

    def _wm_menu(self, idx, prefix):
        """Abre el menú de inicio con el ratón y pulsa la fila que empieza por `prefijo`. La
        fila sale de la lista «Menu de inicio:» que imprime el WM (window_logic::start_menu_rect:
        arriba en alto-376, filas de 22 px desde +76). El registro va en latin-1: por eso
        prefijos ASCII («Consola de recuperaci»)."""
        _, height = self._wm_screen(idx)
        with self.log_lock:
            span = self.log[idx:]
        m = re.search(r"\[PORTIX-WM\] Menu de inicio: ([^\r\n]*)", span)
        rows = m.group(1).split(", ") if m else []
        row = next((i for i, n in enumerate(rows) if n.startswith(prefix)), None)
        if row is None:
            return f"sin la fila {prefix!r} en el menu ({rows})"
        idx_m = self.get_log_len()
        self._start_button(idx)
        opened, _ = self.wait_for_pattern("[WM-MENU] abierto", start_idx=idx_m, timeout=5.0)
        if not opened:
            return "el clic en el boton de inicio no abrio el menu"
        self._mouse_click(100, height - 376 + 76 + row * 22 + 11)
        ok, _ = self.wait_for_pattern(f"[WM-MENU] {prefix}", start_idx=idx_m, timeout=5.0)
        return None if ok else f"el clic en la fila {row} no abrio {prefix!r}"

    def _recovery_reason(self, idx, extra=""):
        with self.log_lock:
            span = self.log[idx:]
        lines = re.findall(r"\[(?:WM-RECOVERY|WM-MENU|RECUPERACION)\][^\r\n]*", span)[-5:]
        return (extra + " | " if extra else "") + " / ".join(lines)

    def _wm_recovery(self):
        """[T-111 L3] Las dos filas nuevas del menú de portix-wm, con el ratón de verdad:
        «Consola de recuperación» abre /bin/recovery en su pty y ejecuta una orden por
        /dev/recovery; «Instalar en un disco» abre el asistente, que lista los discos y se
        cancela con Intro sin tocar ninguno (instalar de verdad va en un arranque aparte con un
        disco vacío: check_install_from_desktop)."""
        if not self._section_active():
            self.omitidas += 3
            return
        idx = self.get_log_len()
        self.send_command("run portix-wm")
        self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=12.0)
        self.wait_for_pattern("[WM-PTY] bash listo", start_idx=idx, timeout=20.0)
        menu_failure = self._wm_menu(idx, "Consola de recuperaci")
        self.check_pattern("[WM-RECOVERY] consola de recuperacion listo",
                           "WM: la fila Consola de recuperacion del menu abre /bin/recovery en su pty",
                           start_idx=idx, timeout=15.0, reason=lambda: self._recovery_reason(idx, menu_failure or ""))
        idx_o = self.get_log_len()
        self.send_raw("persistence\r")
        self.check_pattern("[WM-RECOVERY] > Discos:",
                           "WM: la consola de recuperacion ejecuta la orden por /dev/recovery (persistence lista los discos)",
                           start_idx=idx_o, timeout=15.0, reason=lambda: self._recovery_reason(idx_o))
        self.send_raw("exit\r")
        self.wait_for_pattern("[WM-RECOVERY] consola de recuperacion termino por su cuenta", start_idx=idx_o, timeout=10.0)
        idx_i = self.get_log_len()
        menu_failure = self._wm_menu(idx, "Instalar en un disco")
        self.wait_for_pattern("[WM-RECOVERY] > Discos:", start_idx=idx_i, timeout=15.0)
        time.sleep(1.5)
        self.send_raw("\r")
        self.check_pattern("[WM-RECOVERY] > Cancelado: no se ha tocado ningun disco.",
                           "WM: la fila Instalar en un disco abre el asistente: lista los discos y se cancela sin tocar ninguno",
                           start_idx=idx_i, timeout=15.0, reason=lambda: self._recovery_reason(idx_i, menu_failure or ""))
        idx_f = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey f12"})
        self.wait_for_pattern("Sesion grafica finalizada", start_idx=idx_f, timeout=15.0)
        self._wait_shell_after("Sesion grafica finalizada", idx_f)

    def _desktop_session(self, idx, timeout=40.0):
        """[T-112 L2] Pid de la última sesión de escritorio de init registrada desde `idx`."""
        ok, _ = self.wait_for_pattern("[DESKTOP] sesion de escritorio pid=", start_idx=idx, timeout=timeout)
        if not ok:
            return None
        with self.log_lock:
            span = self.log[idx:]
        pids = re.findall(r"\[DESKTOP\] sesion de escritorio pid=(\d+)", span)
        return int(pids[-1]) if pids else None

    def _console_in_front(self):
        """[T-112 L2] Ctrl+Alt+F2: el escritorio se para y la consola vuelve a la pantalla."""
        idx = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey ctrl-alt-f2"})
        ok, _ = self.wait_for_pattern("[DESKTOP] consola al frente", start_idx=idx, timeout=10.0)
        return ok

    def _record(self, label, passed, reason=""):
        mark = f"{GREEN}✓{RESET}" if passed else f"{RED}✗{RESET}"
        print(f"  {mark} {label:42} [{'PASS' if passed else 'FAIL'}]  {'' if passed else reason}")
        self.results[label] = passed

    def _init_desktop(self):
        """[T-112 L2] El escritorio lo abre init y la consola es Ctrl+Alt+F2. Con el teclado de QEMU:
        F2 lo para (SIGSTOP) y repinta la consola, F1 lo reanuda (SIGCONT), la serie sigue siendo
        de la consola con el escritorio delante, init lo abre otra vez si muere, tras 3 fallos en
        un minuto deja la consola con un aviso, y la orden `escritorio` lo abre de nuevo."""
        if not self._section_active():
            self.omitidas += 7
            return
        pid = self.desktop_at_boot
        with self.log_lock:
            boot = self.log[:]
        self._record("Escritorio: init lo abre al arrancar (portix-wm --session)",
                     bool(pid) and "[PORTIX-WM] sesion de escritorio de init" in boot,
                     "no aparecio [DESKTOP] sesion de escritorio" if not pid else "portix-wm no dijo que era la sesion")
        self._record("Escritorio: Ctrl+Alt+F2 lo para y la consola vuelve a la pantalla",
                     self.console_at_boot and bool(pid) and f"consola al frente; sesion pid={pid} parada" in boot,
                     "sin [DESKTOP] consola al frente ... parada tras Ctrl+Alt+F2")
        # Ctrl+Alt+F1: vuelve el escritorio.
        idx = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey ctrl-alt-f1"})
        front, _ = self.wait_for_pattern(f"[DESKTOP] escritorio al frente; sesion pid={pid} reanudada", start_idx=idx, timeout=10.0)
        resumed, _ = self.wait_for_pattern(rf"\[JOB\] SIGCONT -> PID {pid} reanudado", start_idx=idx, timeout=3.0, regex=True)
        self._record("Escritorio: Ctrl+Alt+F1 lo reanuda (SIGCONT) con la pantalla",
                     bool(pid) and front and resumed,
                     "sin escritorio al frente" if not front else "el proceso no salio de la parada")
        # Con el escritorio delante, lo que llega por la serie sigue siendo de la consola.
        idx = self.get_log_len()
        self.send_command("uname")
        serial, _ = self.wait_for_pattern("PORTIX 2.2.0", start_idx=idx, timeout=5.0)
        self._record("Escritorio: con el escritorio delante, la serie sigue en la consola", serial,
                     "la orden uname por la serie no obtuvo respuesta de la consola")
        self._console_in_front()
        # Si muere, init lo abre otra vez.
        idx = self.get_log_len()
        self.send_command(f"run kill -9 {pid}")
        notice, _ = self.wait_for_pattern("init: el escritorio termino de forma inesperada", start_idx=idx, timeout=10.0)
        new = self._desktop_session(idx, timeout=40.0) if notice else None
        self._record("Escritorio: si muere, init lo abre otra vez", bool(notice and new and new != pid),
                     "init no aviso" if not notice else "no aparecio una sesion nueva")
        # Dos fallos más en menos de un minuto: init se para y avisa.
        for _ in range(2):
            if not new:
                break
            self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=30.0)
            idx = self.get_log_len()
            self.send_command(f"run kill -9 {new}")
            ok, _ = self.wait_for_pattern(f"[DESKTOP] la sesion de escritorio pid={new} termino", start_idx=idx, timeout=10.0)
            new = self._desktop_session(idx, timeout=20.0) if ok else None
        gave_up, _ = self.wait_for_pattern("init: el escritorio fallo 3 veces en un minuto", start_idx=idx, timeout=10.0)
        time.sleep(2.0)
        with self.log_lock:
            span = self.log[idx:]
        without_other = "[DESKTOP] sesion de escritorio pid=" not in span
        self._record("Escritorio: tras 3 fallos en un minuto, init para y la consola avisa", gave_up and without_other,
                     "sin el aviso de init" if not gave_up else "init lo abrio una cuarta vez")
        # `desktop` en la consola: init lo intenta otra vez.
        idx = self.get_log_len()
        self.send_command("desktop")
        opening, _ = self.wait_for_pattern("Abriendo el escritorio...", start_idx=idx, timeout=5.0)
        other = self._desktop_session(idx, timeout=40.0) if opening else None
        self._record("Escritorio: la orden desktop lo abre otra vez", bool(opening and other),
                     "la consola no lo pidio" if not opening else "init no lo abrio")
        if other:
            self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=30.0)
            self._console_in_front()
        idx_p = self.get_log_len()
        self.send_command("")
        self.wait_for_pattern("root@portix:", start_idx=idx_p, timeout=5.0)

    def _wm_help(self):
        """[T-112] La Ayuda, que era del escritorio del núcleo, ahora es de portix-wm: la sesión que
        lanza init (`--session`) la abre sola mientras no exista /var/lib/portix/help-seen; cerrarla
        con el botón derecho de la barra de título (T-297) crea la marca, y la
        sesión siguiente ya no la abre."""
        if not self._section_active():
            self.omitidas += 3
            return
        # Sin la marca (otra pasada de la suite sobre la misma imagen pudo dejarla).
        self.send_command("rm /var/lib/portix/help-seen")
        time.sleep(1.0)
        idx = self.get_log_len()
        self.send_command("run portix-wm --session")
        self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=12.0)
        self.wait_for_pattern("[WM-PTY] bash listo", start_idx=idx, timeout=20.0)
        self.check_pattern("[PORTIX-WM] Ayuda de primer arranque abierta", "WM: la Ayuda se abre sola en la primera sesion (T-112)",
                           start_idx=idx, timeout=5.0)
        # Botón de cerrar de la Ayuda: el de la derecha desde T-297
        # (window_logic::title_button(34): 26 px desde x+ancho-34, en
        # y+4..y+24). El ancho de la ventana es min(68*cell_w+40, fb_w-24)
        # (main.rs) y cell_w lo imprime el WM al arrancar («celda de N px»).
        # El clic apuntaba al círculo rojo izquierdo (+8..+24), que desde
        # T-297 ya no cierra: el fallo de T-299 en CI era ese [T-299].
        fb_w, _fb_h = self._wm_screen(idx)
        with self.log_lock:
            _m = re.search(r"celda de (\d+) px", self.log[idx:])
        cell_w = int(_m.group(1)) if _m else 8
        help_w = min(68 * cell_w + 40, fb_w - 24)
        self._mouse_click(120 + help_w - 34 + 13, 60 + 14)
        self.check_pattern("[PORTIX-WM] Ayuda vista: /var/lib/portix/help-seen", "WM: cerrar la Ayuda crea la marca help-seen (T-112)",
                           start_idx=idx, timeout=8.0)
        idx_f = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey f12"})
        self.wait_for_pattern("Sesion grafica finalizada", start_idx=idx_f, timeout=15.0)
        self._wait_shell_after("Sesion grafica finalizada", idx_f)
        # La sesión siguiente, con la marca, no la abre.
        idx2 = self.get_log_len()
        self.send_command("run portix-wm --session")
        ready, _ = self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx2, timeout=12.0)
        self.wait_for_pattern("[WM-PTY] bash listo", start_idx=idx2, timeout=20.0)
        idx_f = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey f12"})
        end, _ = self.wait_for_pattern("Sesion grafica finalizada", start_idx=idx_f, timeout=15.0)
        with self.log_lock:
            span = self.log[idx2:]
        label = "WM: con la marca, la sesion siguiente no abre la Ayuda (T-112)"
        passed = bool(ready and end) and "Ayuda de primer arranque abierta" not in span
        reason = "" if passed else ("la sesion no arranco o no termino" if not (ready and end) else "la Ayuda se abrio otra vez")
        mark = f"{GREEN}✓{RESET}" if passed else f"{RED}✗{RESET}"
        print(f"  {mark} {label:42} [{'PASS' if passed else 'FAIL'}]  {reason}")
        self.results[label] = passed
        self._wait_shell_after("Sesion grafica finalizada", idx_f)

    def _wait_shell_after(self, mark, idx, timeout=5.0):
        """[T-111 L2] Espera el prompt de la consola DESPUÉS de `marca` (la salida del WM). La
        Terminal del WM es bash y repite sus líneas por la serie («[WM-PTY] > root@portix:~# …»):
        buscar «root@portix:» desde antes daría por libre la consola con el WM aún abierto."""
        if not self._section_active():
            return
        with self.log_lock:
            pos = self.log.rfind(mark, idx)
        self.wait_for_pattern("root@portix:", start_idx=(pos + len(mark)) if pos >= 0 else idx, timeout=timeout)

    def _wm_terminal_reason(self, idx_t, ready, t_ready):
        """[T-111 L2] Las últimas líneas de la Terminal (y la contabilidad de la entrada)
        para ver qué recibió bash si una comprobación falla."""
        with self.log_lock:
            span = self.log[idx_t:]
        lines = re.findall(r"\[WM-(?:PTY|SH)\][^\r\n]*", span)[-4:]
        return self._wm_input_reason(idx_t, ready, t_ready) + " | " + " / ".join(lines)

    def _wm_input_reason(self, idx_t, ready, t_ready):
        """[2.2.0] Por qué el WM no ejecutó la orden (run 47016717290): ¿se envió
        antes de que estuviera listo?, ¿le llegaron las teclas?, ¿con el foco
        en la terminal?, ¿se quedó la línea a medias?"""
        with self.log_lock:
            span = self.log[idx_t:]
        m = re.search(r"\[WM-INPUT\][^\r\n]*", span)
        ready_txt = f"listo a los {t_ready:.1f} s" if ready else f"SIN 'listo' en {t_ready:.1f} s: la orden se envio igual"
        entry = m.group(0) if m else "sin [WM-INPUT] (el WM no salio)"
        return f"{ready_txt}; {entry}; [FORK] tras run: {span.count('[FORK]')}"

    def _check_whole_serial_lines(self):
        label = "Serie: las trazas del nucleo de varias escrituras salen en una sola linea"
        bad_ones = self.split_serial_lines(self.log)
        n_sched = len(re.findall(r"(?m)^SCHED\[", self.log))
        if not bad_ones and n_sched > 0:
            print(f"  {GREEN}✓{RESET} {label:52} [PASS] ({n_sched} lineas SCHED revisadas)")
            self.results[label] = True
        else:
            reason = "no hay lineas SCHED[ en el registro" if not bad_ones else \
                f"{len(bad_ones)} partidas; la primera: {bad_ones[0][:160]!r}"
            print(f"  {RED}✗{RESET} {label:52} [FAIL] {reason}")
            self.results[label] = False
