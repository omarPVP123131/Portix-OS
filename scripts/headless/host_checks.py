"""Comprobaciones que arrancan otra máquina o miran desde el anfitrión: raíz degradada, guarda de la
pila del núcleo, instalar desde el escritorio, ventanas, consola y ext2 (T-272).
"""
import os
import re
import subprocess
import sys
import time

from .common import GREEN, RED, RESET, RUN_IMAGES, SCRIPTS_DIR, YELLOW, copy_sparse, clone_file_range


class HostChecksMixin:
    """Parte de PortixHeadlessRunner (runner.py)."""

    def check_degraded_root(self):
        """[T-001] Arranque sin raíz ext2: el núcleo declara [DEGRADED MODE], no registra
        PID 1 y la consola sigue viva. [T-245] Arranca una imagen de disco, así que en la ISO
        se omite (la cubre la suite del disco)."""
        # ── [T-001] PRUEBA NEGATIVA DE RAÍZ: arranque SIN raíz ext2 ──────────
        # Se arranca una copia de la imagen con el superbloque ext2 de P3 a cero.
        # Antes el núcleo caía en la FAT de rescate (o formateaba el disco y
        # cargaba un hello.elf embebido fingiendo un PID 1). Ahora debe declarar
        # [MODO DEGRADADO], NO registrar ningún PID 1, y la consola del núcleo
        # debe seguir respondiendo. Si el ext2 se montara pese a la corrupción,
        # o apareciera un PID 1, la prueba falla.
        degraded_label = "T-001 modo degradado: sin raiz ext2 -> [DEGRADED MODE], sin PID 1, consola viva"
        print(f"\n[*] Prueba negativa de raiz (arranque con superbloque ext2 destruido):")
        if self.is_iso:
            # [T-245] La prueba arranca una imagen de DISCO con la raíz rota; no mide la ISO
            # (que siempre trae su raíz en RAM). La cubre la suite del disco.
            print(f"  {YELLOW}[ISO] omitida: {degraded_label} (arranca una imagen de disco; la cubre la suite del disco){RESET}")
            self.omitidas += 1
            return
        img_deg = os.path.join(RUN_IMAGES, f"portix-degradado-{os.getpid()}.img")
        ok_deg = False
        deg = None
        try:
            os.makedirs(RUN_IMAGES, exist_ok=True)
            if os.path.isfile(self._img_original):
                # En modo snapshot (desarrollo local) el clon CoW evita leer la
                # imagen entera desde el FS del anfitrión en cada pasada; sin clon
                # en servidor, la copia dispersa deja los mismos bytes.
                if not (getattr(self, "_img_snapshot", False)
                        and clone_file_range(self._img_original, img_deg)):
                    copy_sparse(self._img_original, img_deg)
                # [b191] El LBA de P3 (raíz ext2) se lee de la tabla MBR (3ª entrada,
                # tipo 0x83) en vez de suponer 73728: al crecer /boot o la raíz la
                # prueba destruía un sector equivocado y la raíz montaba igual.
                # El superbloque está en el byte 1024 de la partición = sectores +2 y +3.
                import struct as _st
                with open(img_deg, "r+b") as f:
                    f.seek(446 + 2 * 16)
                    ent = f.read(16)
                    if ent[4] != 0x83:
                        raise RuntimeError(f"la 3a entrada MBR no es ext2 (tipo {ent[4]:#x})")
                    lba_p3 = _st.unpack_from("<I", ent, 8)[0]
                    f.seek(lba_p3 * 512 + 1024)
                    if _st.unpack_from("<H", f.read(1024), 56)[0] != 0xEF53:
                        raise RuntimeError(f"sin firma ext2 en P3@{lba_p3}")
                    f.seek(lba_p3 * 512 + 1024)
                    f.write(b"\x00" * 1024)
                from .runner import PortixHeadlessRunner  # [T-272] runner.py importa esta parte
                deg = PortixHeadlessRunner(img_deg, is_iso=False, timeout=self.timeout, verbose=False, silicon=False, keep=False)
                deg.start_qemu()
                t_lim = time.monotonic() + 150.0
                while time.monotonic() < t_lim:
                    with deg.log_lock:
                        log_deg = deg.log
                    if "[DEGRADED MODE]" in log_deg or "PID=1 registered" in log_deg:
                        break
                    time.sleep(0.5)
                time.sleep(2.0)
                with deg.log_lock:
                    idx_deg = len(deg.log)
                deg.send_command("echo DEGRADED-CONSOLE-ALIVE")
                alive, _ = deg.wait_for_pattern("DEGRADED-CONSOLE-ALIVE", start_idx=idx_deg, timeout=10.0, ignore_echo="echo DEGRADED-CONSOLE-ALIVE")
                with deg.log_lock:
                    log_deg = deg.log
                deg.close()
                mounted = "[EXT2] montado en /" in log_deg
                pid1 = "PID=1 registered" in log_deg
                declared = "[DEGRADED MODE]" in log_deg
                ok_deg = declared and (not pid1) and (not mounted) and alive
                if not ok_deg:
                    print(f"    [DEBUG FAIL LOG]: declarado={declared} pid1={pid1} montado={mounted} viva={alive} cola={log_deg[-1200:]!r}")
            else:
                print(f"    --> no existe la imagen de disco {self._img_original}")
        except Exception as exc:
            print(f"    --> excepción en la prueba de modo degradado: {exc}")
            ok_deg = False
        finally:
            if deg is not None:
                deg.close()
            try: os.remove(img_deg)
            except OSError: pass
        if deg is not None and any(v is False for v in deg.results.values()):
            ok_deg = False
        if ok_deg:
            print(f"  {GREEN}✓{RESET} {degraded_label} [PASS]")
        else:
            print(f"  {RED}✗{RESET} {degraded_label} [FAIL]")
        self.results[degraded_label] = ok_deg

    KERNEL_STACK_LABEL = "T-251 pila de nucleo: desbordarla a proposito acaba en su guarda ([STACK-OVERFLOW]) sin pisar nada antes"

    def check_kernel_stack_guard(self):
        """[T-251] En una arrancada aparte (la prueba deja el núcleo parado), un proceso de root
        escribe `overflow_stack` en /proc/dbg: el núcleo recursa sobre la pila de núcleo de ese
        proceso hasta desbordarla. Pasa si el primer acceso fuera de la pila es a su guarda:
        `[STACK-OVERFLOW]` con CR2 dentro de la página de guarda de la MISMA pila que anunció
        `[STACK-TEST]` (base y tope), y ninguna otra excepción entre las dos líneas (otra
        antes querría decir que algo se pisó primero). Sin guarda (antes de T-251) la recursión
        escribía debajo de la pila y no salía ninguna de las dos garantías."""
        label = self.KERNEL_STACK_LABEL
        print("\n[*] Desbordamiento a proposito de una pila de nucleo (arranque aparte, T-251):")
        ok = False
        probe = None
        idx = None
        detail = ""
        try:
            from .runner import PortixHeadlessRunner  # [T-272] runner.py importa esta parte
            probe = PortixHeadlessRunner(self._img_original, is_iso=self.is_iso, timeout=self.timeout,
                                         verbose=False, silicon=False, keep=False)
            probe.start_qemu()
            booted, _ = probe.wait_for_pattern("init process PID=1 registered", timeout=150.0)
            if not booted:
                raise RuntimeError("la arrancada aparte no llego a PID 1")
            time.sleep(2.0)
            with probe.log_lock:
                idx = len(probe.log)
            command = "run sh -c 'echo overflow_stack > /proc/dbg'"
            probe.send_command(command)
            probe.wait_for_pattern("[STACK-OVERFLOW]", start_idx=idx, timeout=30.0, ignore_echo=command)
            time.sleep(1.0)
            with probe.log_lock:
                tail = probe.log[idx:]
            ok, detail = self.kernel_stack_overflow_verdict(tail)
        except Exception as exc:
            tail = ""
            if probe is not None:
                with probe.log_lock:
                    tail = probe.log[idx:] if idx is not None else probe.log
            detail = f"excepcion: {exc}; cola={tail[-1200:]!r}"
        finally:
            if probe is not None:
                probe.close()
        if ok:
            print(f"  {GREEN}✓{RESET} {label} [PASS] ({detail})")
        else:
            print(f"  {RED}✗{RESET} {label} [FAIL] ({detail})")
        self.results[label] = ok

    @staticmethod
    def kernel_stack_overflow_verdict(tail):
        """Juzga la serie de `check_kernel_stack_guard` desde la orden. Devuelve (ok, detalle)."""
        import re as _re
        start = _re.search(r"\[STACK-TEST\] [^\n]*?base=0x([0-9a-fA-F]+) tope=0x([0-9a-fA-F]+)", tail)
        if not start:
            return False, f"sin [STACK-TEST]; cola={tail[-800:]!r}"
        report = _re.search(r"\[STACK-OVERFLOW\] [^\n]*?cr2=0x([0-9a-fA-F]+) guarda=\[0x([0-9a-fA-F]+),0x([0-9a-fA-F]+)\) rsp=0x([0-9a-fA-F]+)",
                            tail[start.end():])
        if not report:
            return False, f"la recursion no acabo en una guarda (sin [STACK-OVERFLOW]); cola={tail[-800:]!r}"
        base, top = int(start.group(1), 16), int(start.group(2), 16)
        cr2, guard_lo, guard_hi, rsp = (int(report.group(i), 16) for i in (1, 2, 3, 4))
        between = tail[start.end():start.end() + report.start()]
        others = [l.strip() for l in between.splitlines() if "[EXCEPTION]" in l and "[EXCEPTION] #DF" not in l]
        if top - base != 32 * 1024:
            return False, f"la pila no es de 32 KiB: base=0x{base:x} tope=0x{top:x}"
        if (guard_lo, guard_hi) != (base, base + 4096):
            return False, f"la guarda [0x{guard_lo:x},0x{guard_hi:x}) no es la de esta pila (base=0x{base:x})"
        if not guard_lo <= cr2 < guard_hi:
            return False, f"CR2=0x{cr2:x} fuera de la guarda"
        if others:
            return False, f"otra excepcion antes de la guarda: {others[0][:200]}"
        return True, f"CR2=0x{cr2:x} en la guarda [0x{guard_lo:x},0x{guard_hi:x}) de la pila 0x{base:x}-0x{top:x}, RSP=0x{rsp:x}"

    INSTALL_LABELS = (
        "T-111 instalar desde el escritorio: Instalar en un disco instala Portix en el disco vacio (Instalacion completada)",
        "T-111 instalar desde el escritorio: el escritorio responde mientras copia (el menu se abre antes de que acabe)",
        "T-111 instalar desde el escritorio: el disco lleva la zona de arranque de portix.img y e2fsck -fn acepta la raiz copiada",
    )
    INSTALL_SECTION = "instalar en un disco desde el menu de portix-wm"

    def check_install_from_desktop(self):
        """[T-111 L3] En una arrancada aparte con un disco IDE vacío: la fila «Instalar en un
        disco» del menú abre el asistente; se elige el único disco libre, se confirma y se
        instala. El hijo de `recovery` se queda en su `write` a /dev/recovery y el núcleo
        suelta el cerrojo grande cada MiB: un clic en el botón de inicio durante la copia tiene
        que abrir el menú ANTES de que el núcleo diga «[INSTALL] completado» (si el WM estuviera
        congelado, su «[WM-MENU] abierto» saldría después). Al final, en el anfitrión: la zona de
        arranque del disco es la de portix.img (install_check.boot_zone_mismatch) y e2fsck -fn
        acepta la ext2 copiada."""
        print(f"\n[*] Instalar en un disco desde el menu de portix-wm (arranque aparte con un disco vacio, T-111 L3):")
        sys.path.insert(0, SCRIPTS_DIR)
        import install_check as _ic
        from pathlib import Path as _Path
        import shutil as _sh
        e_inst, e_resp, disk_label = self.INSTALL_LABELS
        res = {e_inst: (False, "no llego"), e_resp: (False, "no llego"), disk_label: (False, "no llego")}
        probe = None
        os.makedirs(RUN_IMAGES, exist_ok=True)
        disk = os.path.join(RUN_IMAGES, f"portix-instalar-{os.getpid()}.img")
        part = os.path.join(RUN_IMAGES, f"portix-instalar-ext2-{os.getpid()}.img")
        img = _Path(self._img_original)
        try:
            with open(disk, "wb") as f:
                f.truncate(_ic.required_disk_bytes(img))  # disperso
            from .runner import PortixHeadlessRunner  # [T-272] runner.py importa esta parte
            probe = PortixHeadlessRunner(self._img_original, is_iso=False, timeout=self.timeout,
                                         verbose=False, silicon=False, keep=False)
            probe.start_qemu(["-drive", f"file={disk},format=raw,if=ide,index=1,media=disk"])
            ok, _ = probe.wait_for_pattern("init process PID=1 registered", timeout=150.0)
            if not ok:
                raise RuntimeError("la arrancada aparte no llego a PID 1")
            time.sleep(2.0)
            idx = probe.get_log_len()
            probe.send_command("run portix-wm")
            probe.wait_for_pattern("Servidor de ventanas listo", start_idx=idx, timeout=20.0)
            probe.wait_for_pattern("[WM-PTY] bash listo", start_idx=idx, timeout=20.0)
            fail = probe._wm_menu(idx, "Instalar en un disco")
            if fail:
                raise RuntimeError(fail)
            probe.wait_for_pattern("[WM-RECOVERY] > Discos:", start_idx=idx, timeout=20.0)
            time.sleep(1.5)
            with probe.log_lock:
                span = probe.log[idx:]
            items = "\n".join(l.split("[WM-RECOVERY] > ", 1)[1] for l in span.splitlines() if "[WM-RECOVERY] > " in l)
            destination = _ic.pick_target_disk(items)
            if destination is None:
                raise RuntimeError(f"el asistente no lista un unico disco libre: {items[-300:]!r}")
            probe.send_raw(f"{destination}\r")
            probe.wait_for_pattern(f"Se BORRARA todo el disco {destination}", start_idx=idx, timeout=15.0)
            time.sleep(1.0)
            # El puntero espera sobre el botón de inicio: al salir «[1/3]» sólo falta pulsar
            # (la copia dura ~1,5 s en local y ~9 s en la CI; llevar el puntero tarda ~1 s).
            _, height = probe._wm_screen(idx)
            probe._mouse_move(60, height - 25)
            idx_c = probe.get_log_len()
            t0 = time.monotonic()
            probe.send_raw("confirm\r")
            probe.wait_for_pattern("[WM-RECOVERY] > [1/3]", start_idx=idx_c, timeout=30.0)
            idx_r = probe.get_log_len()
            probe._mouse_press()
            end, _ = probe.wait_for_pattern("[WM-RECOVERY] > Instalacion completada", start_idx=idx_c, timeout=180.0)
            dur = time.monotonic() - t0
            with probe.log_lock:
                span_c = probe.log[idx_c:]
                span_r = probe.log[idx_r:]
            m_k = re.search(r"\[INSTALL\] completado; cesiones=(\d+)", span_c)
            progress = re.findall(r"\[WM-RECOVERY\] > (\[\d/3\][^\r\n]*|\s+\d+ MiB copiados)", span_c)
            if end:
                res[e_inst] = (True, f"disco {destination} en {dur:.1f} s; progreso en la ventana: {' / '.join(p.strip() for p in progress)}")
            else:
                res[e_inst] = (False, self._reason_of(probe, idx_c))
            # Posiciones en el registro desde «confirm»: el clic es posterior a «[1/3]» en la ventana.
            since = len(span_c) - len(span_r)
            p_menu = span_r.find("[WM-MENU] abierto")
            p_menu = since + p_menu if p_menu >= 0 else -1
            p_end = span_c.find("[INSTALL] completado")
            if p_menu >= 0 and p_end > p_menu:
                res[e_resp] = (True, f"menu abierto durante la copia; el nucleo cedio {m_k.group(1) if m_k else '?'} veces")
            elif 0 <= p_end < since:
                res[e_resp] = (False, "el nucleo acabo la copia antes de que la ventana mostrara [1/3]: el escritorio estuvo parado mientras copiaba")
            else:
                res[e_resp] = (False, f"menu={p_menu} completado={p_end} (el menu se abrio despues de acabar la copia o no se abrio)")
            probe.qmp("human-monitor-command", {"command-line": "sendkey f12"})
            probe.wait_for_pattern("Sesion grafica finalizada", start_idx=idx_c, timeout=15.0)
        except Exception as exc:
            detail = f"excepcion: {exc}" + (f"; {self._reason_of(probe, 0)}" if probe is not None else "")
            res = {k: (v[0], detail) if not v[0] else v for k, v in res.items()}
        finally:
            if probe is not None:
                probe.close()
        # El disco, en el anfitrión.
        if res[e_inst][0]:
            try:
                wrong = _ic.boot_zone_mismatch(_Path(disk), img)
                ini, n = _ic.ext2_partition(img)
                with open(disk, "rb") as f, open(part, "wb") as g:
                    f.seek(ini * 512)
                    remaining, zero = n * 512, bytes(8 << 20)
                    while remaining > 0:
                        chunk = f.read(min(remaining, 8 << 20))
                        if not chunk:
                            break
                        if chunk == zero[:len(chunk)]:
                            g.seek(len(chunk), os.SEEK_CUR)
                        else:
                            g.write(chunk)
                        remaining -= len(chunk)
                    g.truncate()
                e2fsck = _sh.which("e2fsck") or next((p for p in ("/sbin/e2fsck", "/usr/sbin/e2fsck") if os.path.exists(p)), None)
                if not e2fsck:
                    res[disk_label] = (False, "e2fsprogs no instalado en el anfitrion")
                else:
                    r = subprocess.run([e2fsck, "-fn", part], capture_output=True, text=True, timeout=120)
                    last = (r.stdout.strip().splitlines() or [""])[-1]
                    if wrong:
                        res[disk_label] = (False, wrong)
                    elif r.returncode != 0:
                        res[disk_label] = (False, f"e2fsck salida {r.returncode}: {r.stdout.strip()[-300:]}")
                    else:
                        res[disk_label] = (True, f"zona de arranque igual a portix.img; e2fsck: {last}")
            except Exception as exc:
                res[disk_label] = (False, f"excepcion revisando el disco: {exc}")
        else:
            res[disk_label] = (False, "no se instalo")
        for p in (disk, part):
            try: os.unlink(p)
            except OSError: pass
        for label, (ok, detail) in res.items():
            print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {label} [{'PASS' if ok else 'FAIL'}] ({detail})")
            self.results[label] = ok

    @staticmethod
    def _reason_of(probe, idx):
        with probe.log_lock:
            span = probe.log[idx:]
        lines = re.findall(r"\[(?:WM-RECOVERY|WM-MENU|RECUPERACION|INSTALAR)\][^\r\n]*", span)[-6:]
        return " / ".join(lines) or f"cola={span[-400:]!r}"

    def check_windows_on_host(self):
        """[T-111] La lógica de ventanas de portix-wm (window_logic.rs) compilada y probada en el
        anfitrión: 15 títulos (los que T-105 L6 borró por nombrarla sin probarla), cada uno con
        sus pruebas de scripts/test_t111_windows_host.py. No usa la VM."""
        if not self._section_active():
            return
        sys.path.insert(0, SCRIPTS_DIR)
        import test_t111_windows_host as _t111
        state, output = _t111.results()
        if state is None:
            print(f"  {RED}[T-111] el arnes de ventanas no corrio: {output[-600:]}{RESET}")
        for title, passed, detail in _t111.by_title(state):
            mark = f"{GREEN}✓{RESET}" if passed else f"{RED}✗{RESET}"
            print(f"  {mark} {title:42} [{'PASS' if passed else 'FAIL'}]  ({detail})")
            self.results[title] = passed

    def check_console_on_host(self):
        """[T-112] El intérprete VT de la consola de texto (ui/vt.rs) y su repintado por diferencias
        (ui/vt_screen.rs) compilados y probados en el anfitrión: TEST 3181, 4021, 4023 y 4024 (los
        que T-105 L6 borró por nombrarlos sin probarlos), con scripts/test_t112_console_host.py."""
        if not self._section_active():
            return
        sys.path.insert(0, SCRIPTS_DIR)
        import test_t112_console_host as _t112
        state, output = _t112.results()
        if state is None:
            print(f"  {RED}[T-112] el arnes de la consola no corrio: {output[-600:]}{RESET}")
        for title, passed, detail in _t112.by_title(state):
            mark = f"{GREEN}✓{RESET}" if passed else f"{RED}✗{RESET}"
            print(f"  {mark} {title:42} [{'PASS' if passed else 'FAIL'}]  ({detail})")
            self.results[title] = passed

    def check_ext2_on_host(self):
        """[CICLO 51 / L2] Extrae la particion ext2 (MBR tipo 0x83 con magia) de la
        imagen en uso y la somete a e2fsprogs del anfitrion. Falla si no hay
        e2fsprogs, si no hay particion, si e2fsck -fn devuelve != 0 o si la
        huella escrita por Portix no es byte a byte la esperada."""
        import struct as _st, subprocess as _sp, shutil as _sh
        fsck_label = "L2: e2fsck -fn del anfitrion sobre el ext2 escrito por Portix (salida 0)"
        fingerprint_label = "L2: debugfs del anfitrion lee la huella exacta escrita por Portix en ext2"
        def fail(et, msg):
            print(f"  {RED}✗{RESET} {et:42} [FAIL]  ({msg})")
            self.results[et] = False
        def succeed(et, msg=""):
            print(f"  {GREEN}✓{RESET} {et:42} [PASS]  {msg}")
            self.results[et] = True
        if getattr(self, "_img_snapshot", False):
            # Sin copia privada (snapshot QEMU) no hay ext2 escrito por el invitado
            # que inspeccionar en el anfitrión: la huella, T-001 y L2b viven en el
            # overlay temporal y e2fsck solo vería la imagen prístina. Se omiten
            # las cuatro, como ya hace --quick/--chunk con las dependientes.
            print(f"  {YELLOW}[snapshot] omitidas: e2fsck, huella L2, T-001 y L2b (sin copia privada){RESET}")
            self.omitidas += 4
            return
        e2fsck = _sh.which("e2fsck") or next((p for p in ("/sbin/e2fsck", "/usr/sbin/e2fsck") if os.path.exists(p)), None)
        debugfs = _sh.which("debugfs") or next((p for p in ("/sbin/debugfs", "/usr/sbin/debugfs") if os.path.exists(p)), None)
        if not e2fsck or not debugfs:
            fail(fsck_label, "e2fsprogs no instalado en el anfitrion"); fail(fingerprint_label, "e2fsprogs no instalado"); return
        try:
            with open(self.img_path, "rb") as f:
                mbr = f.read(512)
                ini = n = 0
                for i in range(4):
                    o = 0x1BE + i * 16
                    if mbr[o + 4] != 0x83: continue
                    s0, s1 = _st.unpack_from("<II", mbr, o + 8)
                    f.seek(s0 * 512 + 1024 + 56)
                    if f.read(2) == b"\x53\xEF": ini, n = s0, s1; break
                if not n:
                    fail(fsck_label, "sin particion ext2 en la imagen"); fail(fingerprint_label, "sin particion"); return
                # [b191/T-030] La raiz no cabe en /tmp; se copia por trozos a build/dist/.
                os.makedirs(RUN_IMAGES, exist_ok=True)
                part = os.path.join(RUN_IMAGES, f"portix-ext2-{os.getpid()}.img")
                f.seek(ini * 512)
                remaining = n * 512
                with open(part, "wb") as g:
                    _zero = bytes(8 << 20)
                    while remaining > 0:
                        chunk = f.read(min(remaining, 8 << 20))
                        if not chunk: break
                        # [2.1.1] los trozos de ceros quedan como huecos (se leen como ceros)
                        if chunk == _zero[:len(chunk)]: g.seek(len(chunk), os.SEEK_CUR)
                        else: g.write(chunk)
                        remaining -= len(chunk)
                    g.truncate()
            r = _sp.run([e2fsck, "-fn", part], capture_output=True, text=True, timeout=120)
            last = (r.stdout.strip().splitlines() or [""])[-1]
            if r.returncode == 0: succeed(fsck_label, last)
            else: fail(fsck_label, f"e2fsck salida {r.returncode}: {last} {r.stderr.strip()[:200]}")
            if self.skip_dependents:
                # Huella, T-001 y L2b leen lo que escriben secciones que la suite
                # rápida no ejecuta: se omiten (no cuentan ni como PASS ni como FAIL).
                print(f"  {YELLOW}[--quick/--chunk] omitidas: huella L2, T-001 y L2b (dependen de secciones de otro trozo){RESET}")
                self.omitidas += 3
                try: os.unlink(part)
                except OSError: pass
                return
            r2 = _sp.run([debugfs, "-R", "cat /usr/local/pkg/huella-4912.txt", part], capture_output=True, text=True, timeout=60)
            if r2.stdout == "portix escribio esto en ext2\n": succeed(fingerprint_label, "pkg/huella-4912.txt")
            else: fail(fingerprint_label, f"contenido {r2.stdout!r}")
            # [T-001] El anfitrion ve el triple indirecto (TIND) y el chown en los inodos.
            et_t = "T-001: debugfs del anfitrion ve TIND, uid/gid y la FIFO escritos por Portix"
            r3 = _sp.run([debugfs, "-R", "stat /var/t001/disperso", part], capture_output=True, text=True, timeout=60)
            r4 = _sp.run([debugfs, "-R", "stat /var/t001/b", part], capture_output=True, text=True, timeout=60)
            import re as _re_t
            ok_tind = "(TIND)" in r3.stdout and _re_t.search(r"Size: 4831838214", r3.stdout) is not None
            ok_own = _re_t.search(r"User:\s+1234\s+Group:\s+5678", r4.stdout) is not None and _re_t.search(r"Links: 1\b", r4.stdout) is not None
            r5 = _sp.run([debugfs, "-R", "stat /var/t001/fifo", part], capture_output=True, text=True, timeout=60)
            ok_fifo = "Type: FIFO" in r5.stdout and _re_t.search(r"Blockcount: 0\b", r5.stdout) is not None
            if ok_tind and ok_own and ok_fifo: succeed(et_t, "TIND presente, uid 1234 gid 5678, Links 1, FIFO sin bloques")
            else: fail(et_t, f"tind={ok_tind} own={ok_own} fifo={ok_fifo} {r3.stdout[:120]!r} {r4.stdout[:120]!r} {r5.stdout[:120]!r}")
            # [L2b] TODOS los paquetes del indice servido deben estar en el almacen ext2
            # con el SHA-256 EXACTO del indice (fueron descargados por red desde Portix).
            import hashlib as _hl
            storage_label = "L2b: almacen ext2 /usr/local/pkg/cache: todos los .pkg del indice con SHA-256 exacto (debugfs del anfitrion)"
            try:
                idx_txt = open(os.path.join(SCRIPTS_DIR, "..", "build", "packages", "index.txt"), "r").read()
            except OSError:
                idx_txt = ""
            expected_values = [(l.split()[0], l.split()[2]) for l in idx_txt.splitlines() if len(l.split()) >= 3]
            bad = []
            for name, sha in expected_values:
                output = f"/tmp/portix-pkg-{os.getpid()}-{name}.pkg"
                try: os.unlink(output)
                except OSError: pass
                _sp.run([debugfs, "-R", f"dump /usr/local/pkg/cache/{name}.pkg {output}", part], capture_output=True, text=True, timeout=60)
                if not os.path.exists(output): bad.append(f"{name}: ausente"); continue
                h = _hl.sha256(open(output, "rb").read()).hexdigest()
                if h != sha: bad.append(f"{name}: sha {h[:12]} != {sha[:12]}")
                try: os.unlink(output)
                except OSError: pass
            if expected_values and not bad: succeed(storage_label, f"{len(expected_values)}/{len(expected_values)} paquetes")
            else: fail(storage_label, "; ".join(bad)[:300] if bad else "indice vacio")
            try: os.unlink(part)
            except OSError: pass
        except Exception as exc:
            fail(fsck_label, f"excepcion {exc}"); fail(fingerprint_label, f"excepcion {exc}")
