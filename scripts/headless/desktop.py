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
        if not self._seccion_activa():
            self.omitidas += 2
            return
        idx = self.get_log_len()
        self.send_command("run portix-bench wm-keyboard")
        ready, _ = self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=15.0)
        if ready:
            self._type_on_ps2_keyboard(self.WM_TYPED_TEXT)
        expected = f"linea_pendiente='{self.WM_TYPED_TEXT}'"
        self.check_pattern(expected, self.WM_TEXT_LABEL, start_idx=idx, timeout=30.0,
                           motivo=lambda: self._motivo_entrada_wm(idx, ready, 0.0))
        self.check_pattern("[T247-RESULTADO] wm_rc=0 bytes_robados_por_stdin=0 ''", self.STDIN_UNTOUCHED_LABEL,
                           start_idx=idx, timeout=10.0, motivo=lambda: self._t247_result_line(idx))
        self._esperar_shell_tras("[T247-RESULTADO]", idx, timeout=10.0)

    def _t247_result_line(self, idx):
        with self.log_lock:
            tail = self.log[idx:]
        m = re.search(r"\[T247-[A-Z]+\][^\r\n]*", tail)
        return m.group(0) if m else "sin [T247-RESULTADO]"

    def _terminal_del_wm(self):
        """[T-111 L2] La Terminal de portix-wm es bash en un pty con un emulador VT
        (kernel/src/ui/vt.rs, el de la consola del núcleo). Lo tecleado va al pty; cada línea que bash deja en la
        pantalla normal sale por la serie como «[WM-PTY] > …». Las órdenes van con un
        solo \\r (Enter, como el teclado): el \\r\\n de send_command son dos Enter y
        el segundo le llegaría a nano."""
        if not self._seccion_activa():
            self.omitidas += 10  # las 10 comprobaciones de abajo (2 de T-227, en font_check.py)
            return
        idx_t = self.get_log_len()
        t_run = time.monotonic()
        self.send_command("run portix-wm")
        listo, _ = self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx_t, timeout=12.0)
        t_listo = time.monotonic() - t_run
        self.wait_for_pattern("[WM-PTY] bash listo", start_idx=idx_t, timeout=20.0)
        motivo = lambda: self._motivo_terminal_wm(idx_t, listo, t_listo)
        idx_u = self.get_log_len()
        self.send_raw("uname -a; echo rc=$?\r")
        self.check_pattern("[WM-PTY] > Portix", "WM: la Terminal es bash en un pty: la salida de 'uname -a' se pinta en la ventana", start_idx=idx_u, timeout=15.0, motivo=motivo)
        self.check_pattern("[WM-PTY] > rc=0", "WM: bash da el rc de la orden en la Terminal (echo rc=$?)", start_idx=idx_u, timeout=15.0, motivo=motivo)
        # El tamaño que ve bash es el de la rejilla del VT (TIOCSWINSZ por pty, TEST 5028).
        idx_s = self.get_log_len()
        self.send_raw("stty size\r")
        self.wait_for_pattern(r"\[WM-PTY\] > \d+ \d+\r?\n", start_idx=idx_s, timeout=10.0, regex=True)
        with self.log_lock:
            tramo_t, tramo_s = self.log[idx_t:], self.log[idx_s:]
        rejillas = re.findall(r"\[WM-PTY\] rejilla (\d+)x(\d+)", tramo_t)
        visto = re.search(r"\[WM-PTY\] > (\d+) (\d+)\r?\n", tramo_s)
        etiqueta = "WM: bash ve el tamano real de la ventana (stty size = filas y columnas del VT)"
        ok = bool(rejillas) and visto is not None and visto.groups() == rejillas[-1]
        self._tramos.append((idx_s, etiqueta))
        self.results[etiqueta] = ok
        detalle = f"stty size={visto.groups() if visto else None} rejilla={rejillas[-1] if rejillas else None}"
        print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {etiqueta} [{'PASS' if ok else 'FAIL'}] ({detalle})")
        # La q, y cualquier tecla, son de bash: antes la q cerraba el escritorio.
        font_check.run(self, idx_t); idx_q = self.get_log_len()  # [T-227] antes, la fuente y los acentos
        self.send_raw("echo quiero-q\r")
        self.check_pattern("[WM-PTY] > quiero-q", "WM: la q llega a bash (antes cerraba el escritorio)", start_idx=idx_q, timeout=10.0, motivo=motivo)
        # Flecha arriba por el teclado PS/2 real (QMP): el historial de bash repite la orden.
        idx_h = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey up"})
        time.sleep(0.5)
        self.send_raw("\r")
        etiqueta = "WM: la flecha arriba del teclado llega a bash (historial)"
        ok, _ = self.wait_for_pattern("[WM-PTY] > quiero-q", start_idx=idx_h, timeout=10.0)
        self._tramos.append((idx_h, etiqueta))
        self.results[etiqueta] = bool(ok)
        print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {etiqueta} [{'PASS' if ok else 'FAIL'}]" + ("" if ok else f" ({motivo()})"))
        # nano edita y guarda: Ctrl+O, Enter (nombre), Ctrl+X; cat lo lee después.
        idx_n = self.get_log_len()
        self.send_raw("nano /tmp/t111-nano.txt\r")
        abierto, _ = self.wait_for_pattern("[WM-PTY] pantalla alterna activada", start_idx=idx_n, timeout=20.0)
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
                           motivo=lambda: ("nano no abrio la pantalla alterna; " if not abierto else "") + motivo())
        # Cierre por inactividad: bash recibe SIGHUP y se recoge.
        self.check_pattern("Sesion grafica finalizada", "WM: cierre limpio tras la terminal real", start_idx=idx_c, timeout=20.0, motivo=motivo)
        self.check_pattern("[WM-PTY] bash terminado", "WM: al cerrar, bash recibe SIGHUP y el WM lo recoge (sin procesos sueltos)", start_idx=idx_c, timeout=5.0, motivo=motivo)
        self._esperar_shell_tras("Sesion grafica finalizada", idx_c)

    # ── [T-111 L3] Recuperación e instalación desde el menú de portix-wm ──────────

    def _raton_clic(self, x, y):
        """Ratón PS/2 real por HMP (como las sondas): el puntero a (x, y) y clic izquierdo."""
        self._raton_mover(x, y)
        self._raton_pulsar()

    def _raton_pulsar(self):
        hmp = lambda c: self.qmp("human-monitor-command", {"command-line": c})
        hmp("mouse_button 1")
        time.sleep(0.25)
        hmp("mouse_button 0")
        time.sleep(0.25)

    def _raton_mover(self, x, y):
        """El puntero a (0,0) saturando y luego a (x, y) en pasos de 60 (~1 s)."""
        hmp = lambda c: self.qmp("human-monitor-command", {"command-line": c})
        for _ in range(20):
            hmp("mouse_move -60 -60")
            time.sleep(0.02)
        for eje, destino in ((0, x), (1, y)):
            actual = 0
            while actual != destino:
                paso = max(-60, min(60, destino - actual))
                hmp(f"mouse_move {paso} 0" if eje == 0 else f"mouse_move 0 {paso}")
                actual += paso
                time.sleep(0.02)

    def _pantalla_wm(self, idx):
        """(ancho, alto) del framebuffer que mapeó portix-wm desde `idx`."""
        with self.log_lock:
            tramo = self.log[idx:]
        m = re.search(r"\[PORTIX-WM\] Framebuffer mapeado: (\d+)x(\d+)", tramo)
        return (int(m.group(1)), int(m.group(2))) if m else (1024, 768)

    def _boton_inicio(self, idx):
        """Clic en el botón de inicio (barra de tareas: x 16-126, desde alto-46)."""
        _, alto = self._pantalla_wm(idx)
        self._raton_clic(60, alto - 25)

    def _menu_wm(self, idx, prefijo):
        """Abre el menú de inicio con el ratón y pulsa la fila que empieza por `prefijo`. La
        fila sale de la lista «Menu de inicio:» que imprime el WM (window_logic::start_menu_rect:
        arriba en alto-376, filas de 22 px desde +76). El registro va en latin-1: por eso
        prefijos ASCII («Consola de recuperaci»)."""
        _, alto = self._pantalla_wm(idx)
        with self.log_lock:
            tramo = self.log[idx:]
        m = re.search(r"\[PORTIX-WM\] Menu de inicio: ([^\r\n]*)", tramo)
        filas = m.group(1).split(", ") if m else []
        fila = next((i for i, n in enumerate(filas) if n.startswith(prefijo)), None)
        if fila is None:
            return f"sin la fila {prefijo!r} en el menu ({filas})"
        idx_m = self.get_log_len()
        self._boton_inicio(idx)
        abierto, _ = self.wait_for_pattern("[WM-MENU] abierto", start_idx=idx_m, timeout=5.0)
        if not abierto:
            return "el clic en el boton de inicio no abrio el menu"
        self._raton_clic(100, alto - 376 + 76 + fila * 22 + 11)
        ok, _ = self.wait_for_pattern(f"[WM-MENU] {prefijo}", start_idx=idx_m, timeout=5.0)
        return None if ok else f"el clic en la fila {fila} no abrio {prefijo!r}"

    def _motivo_recuperacion(self, idx, extra=""):
        with self.log_lock:
            tramo = self.log[idx:]
        lineas = re.findall(r"\[(?:WM-RECUPERACION|WM-MENU|RECUPERACION)\][^\r\n]*", tramo)[-5:]
        return (extra + " | " if extra else "") + " / ".join(lineas)

    def _recuperacion_del_wm(self):
        """[T-111 L3] Las dos filas nuevas del menú de portix-wm, con el ratón de verdad:
        «Consola de recuperación» abre /bin/recovery en su pty y ejecuta una orden por
        /dev/recovery; «Instalar en un disco» abre el asistente, que lista los discos y se
        cancela con Intro sin tocar ninguno (instalar de verdad va en un arranque aparte con un
        disco vacío: check_instalar_desde_escritorio)."""
        if not self._seccion_activa():
            self.omitidas += 3
            return
        idx = self.get_log_len()
        self.send_command("run portix-wm")
        self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=12.0)
        self.wait_for_pattern("[WM-PTY] bash listo", start_idx=idx, timeout=20.0)
        fallo_menu = self._menu_wm(idx, "Consola de recuperaci")
        self.check_pattern("[WM-RECUPERACION] consola de recuperacion listo",
                           "WM: la fila Consola de recuperacion del menu abre /bin/recovery en su pty",
                           start_idx=idx, timeout=15.0, motivo=lambda: self._motivo_recuperacion(idx, fallo_menu or ""))
        idx_o = self.get_log_len()
        self.send_raw("persistence\r")
        self.check_pattern("[WM-RECUPERACION] > Discos:",
                           "WM: la consola de recuperacion ejecuta la orden por /dev/recovery (persistence lista los discos)",
                           start_idx=idx_o, timeout=15.0, motivo=lambda: self._motivo_recuperacion(idx_o))
        self.send_raw("exit\r")
        self.wait_for_pattern("[WM-RECUPERACION] consola de recuperacion termino por su cuenta", start_idx=idx_o, timeout=10.0)
        idx_i = self.get_log_len()
        fallo_menu = self._menu_wm(idx, "Instalar en un disco")
        self.wait_for_pattern("[WM-RECUPERACION] > Discos:", start_idx=idx_i, timeout=15.0)
        time.sleep(1.5)
        self.send_raw("\r")
        self.check_pattern("[WM-RECUPERACION] > Cancelado: no se ha tocado ningun disco.",
                           "WM: la fila Instalar en un disco abre el asistente: lista los discos y se cancela sin tocar ninguno",
                           start_idx=idx_i, timeout=15.0, motivo=lambda: self._motivo_recuperacion(idx_i, fallo_menu or ""))
        idx_f = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey f12"})
        self.wait_for_pattern("Sesion grafica finalizada", start_idx=idx_f, timeout=15.0)
        self._esperar_shell_tras("Sesion grafica finalizada", idx_f)

    def _sesion_escritorio(self, idx, timeout=40.0):
        """[T-112 L2] Pid de la última sesión de escritorio de init registrada desde `idx`."""
        ok, _ = self.wait_for_pattern("[ESCRITORIO] sesion de escritorio pid=", start_idx=idx, timeout=timeout)
        if not ok:
            return None
        with self.log_lock:
            tramo = self.log[idx:]
        pids = re.findall(r"\[ESCRITORIO\] sesion de escritorio pid=(\d+)", tramo)
        return int(pids[-1]) if pids else None

    def _consola_al_frente(self):
        """[T-112 L2] Ctrl+Alt+F2: el escritorio se para y la consola vuelve a la pantalla."""
        idx = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey ctrl-alt-f2"})
        ok, _ = self.wait_for_pattern("[ESCRITORIO] consola al frente", start_idx=idx, timeout=10.0)
        return ok

    def _anotar(self, etiqueta, bien, motivo=""):
        marca = f"{GREEN}✓{RESET}" if bien else f"{RED}✗{RESET}"
        print(f"  {marca} {etiqueta:42} [{'PASS' if bien else 'FAIL'}]  {'' if bien else motivo}")
        self.results[etiqueta] = bien

    def _escritorio_de_init(self):
        """[T-112 L2] El escritorio lo abre init y la consola es Ctrl+Alt+F2. Con el teclado de QEMU:
        F2 lo para (SIGSTOP) y repinta la consola, F1 lo reanuda (SIGCONT), la serie sigue siendo
        de la consola con el escritorio delante, init lo abre otra vez si muere, tras 3 fallos en
        un minuto deja la consola con un aviso, y la orden `escritorio` lo abre de nuevo."""
        if not self._seccion_activa():
            self.omitidas += 7
            return
        pid = self.escritorio_al_arrancar
        with self.log_lock:
            arranque = self.log[:]
        self._anotar("Escritorio: init lo abre al arrancar (portix-wm --session)",
                     bool(pid) and "[PORTIX-WM] sesion de escritorio de init" in arranque,
                     "no aparecio [ESCRITORIO] sesion de escritorio" if not pid else "portix-wm no dijo que era la sesion")
        self._anotar("Escritorio: Ctrl+Alt+F2 lo para y la consola vuelve a la pantalla",
                     self.consola_al_arrancar and bool(pid) and f"consola al frente; sesion pid={pid} parada" in arranque,
                     "sin [ESCRITORIO] consola al frente ... parada tras Ctrl+Alt+F2")
        # Ctrl+Alt+F1: vuelve el escritorio.
        idx = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey ctrl-alt-f1"})
        frente, _ = self.wait_for_pattern(f"[ESCRITORIO] escritorio al frente; sesion pid={pid} reanudada", start_idx=idx, timeout=10.0)
        reanudado, _ = self.wait_for_pattern(rf"\[JOB\] SIGCONT -> PID {pid} reanudado", start_idx=idx, timeout=3.0, regex=True)
        self._anotar("Escritorio: Ctrl+Alt+F1 lo reanuda (SIGCONT) con la pantalla",
                     bool(pid) and frente and reanudado,
                     "sin escritorio al frente" if not frente else "el proceso no salio de la parada")
        # Con el escritorio delante, lo que llega por la serie sigue siendo de la consola.
        idx = self.get_log_len()
        self.send_command("uname")
        serie, _ = self.wait_for_pattern("PORTIX 2.2.0", start_idx=idx, timeout=5.0)
        self._anotar("Escritorio: con el escritorio delante, la serie sigue en la consola", serie,
                     "la orden uname por la serie no obtuvo respuesta de la consola")
        self._consola_al_frente()
        # Si muere, init lo abre otra vez.
        idx = self.get_log_len()
        self.send_command(f"run kill -9 {pid}")
        aviso, _ = self.wait_for_pattern("init: el escritorio termino de forma inesperada", start_idx=idx, timeout=10.0)
        nuevo = self._sesion_escritorio(idx, timeout=40.0) if aviso else None
        self._anotar("Escritorio: si muere, init lo abre otra vez", bool(aviso and nuevo and nuevo != pid),
                     "init no aviso" if not aviso else "no aparecio una sesion nueva")
        # Dos fallos más en menos de un minuto: init se para y avisa.
        for _ in range(2):
            if not nuevo:
                break
            self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=30.0)
            idx = self.get_log_len()
            self.send_command(f"run kill -9 {nuevo}")
            ok, _ = self.wait_for_pattern(f"[ESCRITORIO] la sesion de escritorio pid={nuevo} termino", start_idx=idx, timeout=10.0)
            nuevo = self._sesion_escritorio(idx, timeout=20.0) if ok else None
        rendido, _ = self.wait_for_pattern("init: el escritorio fallo 3 veces en un minuto", start_idx=idx, timeout=10.0)
        time.sleep(2.0)
        with self.log_lock:
            tramo = self.log[idx:]
        sin_otra = "[ESCRITORIO] sesion de escritorio pid=" not in tramo
        self._anotar("Escritorio: tras 3 fallos en un minuto, init para y la consola avisa", rendido and sin_otra,
                     "sin el aviso de init" if not rendido else "init lo abrio una cuarta vez")
        # `desktop` en la consola: init lo intenta otra vez.
        idx = self.get_log_len()
        self.send_command("desktop")
        abriendo, _ = self.wait_for_pattern("Abriendo el escritorio...", start_idx=idx, timeout=5.0)
        otra = self._sesion_escritorio(idx, timeout=40.0) if abriendo else None
        self._anotar("Escritorio: la orden desktop lo abre otra vez", bool(abriendo and otra),
                     "la consola no lo pidio" if not abriendo else "init no lo abrio")
        if otra:
            self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=30.0)
            self._consola_al_frente()
        idx_p = self.get_log_len()
        self.send_command("")
        self.wait_for_pattern("root@portix:", start_idx=idx_p, timeout=5.0)

    def _ayuda_del_wm(self):
        """[T-112] La Ayuda, que era del escritorio del núcleo, ahora es de portix-wm: la sesión que
        lanza init (`--session`) la abre sola mientras no exista /var/lib/portix/help-seen; cerrarla
        con el círculo rojo (ventana en x 120, y 60: el botón en +8..24, +6..22) crea la marca, y la
        sesión siguiente ya no la abre."""
        if not self._seccion_activa():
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
        self._raton_clic(120 + 16, 60 + 14)
        self.check_pattern("[PORTIX-WM] Ayuda vista: /var/lib/portix/help-seen", "WM: cerrar la Ayuda crea la marca help-seen (T-112)",
                           start_idx=idx, timeout=8.0)
        idx_f = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey f12"})
        self.wait_for_pattern("Sesion grafica finalizada", start_idx=idx_f, timeout=15.0)
        self._esperar_shell_tras("Sesion grafica finalizada", idx_f)
        # La sesión siguiente, con la marca, no la abre.
        idx2 = self.get_log_len()
        self.send_command("run portix-wm --session")
        listo, _ = self.wait_for_pattern("Servidor de ventanas listo", start_idx=idx2, timeout=12.0)
        self.wait_for_pattern("[WM-PTY] bash listo", start_idx=idx2, timeout=20.0)
        idx_f = self.get_log_len()
        self.qmp("human-monitor-command", {"command-line": "sendkey f12"})
        fin, _ = self.wait_for_pattern("Sesion grafica finalizada", start_idx=idx_f, timeout=15.0)
        with self.log_lock:
            tramo = self.log[idx2:]
        etiqueta = "WM: con la marca, la sesion siguiente no abre la Ayuda (T-112)"
        bien = bool(listo and fin) and "Ayuda de primer arranque abierta" not in tramo
        motivo = "" if bien else ("la sesion no arranco o no termino" if not (listo and fin) else "la Ayuda se abrio otra vez")
        marca = f"{GREEN}✓{RESET}" if bien else f"{RED}✗{RESET}"
        print(f"  {marca} {etiqueta:42} [{'PASS' if bien else 'FAIL'}]  {motivo}")
        self.results[etiqueta] = bien
        self._esperar_shell_tras("Sesion grafica finalizada", idx_f)

    def _esperar_shell_tras(self, marca, idx, timeout=5.0):
        """[T-111 L2] Espera el prompt de la consola DESPUÉS de `marca` (la salida del WM). La
        Terminal del WM es bash y repite sus líneas por la serie («[WM-PTY] > root@portix:~# …»):
        buscar «root@portix:» desde antes daría por libre la consola con el WM aún abierto."""
        if not self._seccion_activa():
            return
        with self.log_lock:
            pos = self.log.rfind(marca, idx)
        self.wait_for_pattern("root@portix:", start_idx=(pos + len(marca)) if pos >= 0 else idx, timeout=timeout)

    def _motivo_terminal_wm(self, idx_t, listo, t_listo):
        """[T-111 L2] Las últimas líneas de la Terminal (y la contabilidad de la entrada)
        para ver qué recibió bash si una comprobación falla."""
        with self.log_lock:
            tramo = self.log[idx_t:]
        lineas = re.findall(r"\[WM-(?:PTY|SH)\][^\r\n]*", tramo)[-4:]
        return self._motivo_entrada_wm(idx_t, listo, t_listo) + " | " + " / ".join(lineas)

    def _motivo_entrada_wm(self, idx_t, listo, t_listo):
        """[2.2.0] Por qué el WM no ejecutó la orden (run 47016717290): ¿se envió
        antes de que estuviera listo?, ¿le llegaron las teclas?, ¿con el foco
        en la terminal?, ¿se quedó la línea a medias?"""
        with self.log_lock:
            tramo = self.log[idx_t:]
        m = re.search(r"\[WM-ENTRADA\][^\r\n]*", tramo)
        listo_txt = f"listo a los {t_listo:.1f} s" if listo else f"SIN 'listo' en {t_listo:.1f} s: la orden se envio igual"
        entrada = m.group(0) if m else "sin [WM-ENTRADA] (el WM no salio)"
        return f"{listo_txt}; {entrada}; [FORK] tras run: {tramo.count('[FORK]')}"

    def _verificar_lineas_serie_enteras(self):
        etiqueta = "Serie: las trazas del nucleo de varias escrituras salen en una sola linea"
        malas = self.lineas_serie_partidas(self.log)
        n_sched = len(re.findall(r"(?m)^SCHED\[", self.log))
        if not malas and n_sched > 0:
            print(f"  {GREEN}✓{RESET} {etiqueta:52} [PASS] ({n_sched} lineas SCHED revisadas)")
            self.results[etiqueta] = True
        else:
            motivo = "no hay lineas SCHED[ en el registro" if not malas else \
                f"{len(malas)} partidas; la primera: {malas[0][:160]!r}"
            print(f"  {RED}✗{RESET} {etiqueta:52} [FAIL] {motivo}")
            self.results[etiqueta] = False
