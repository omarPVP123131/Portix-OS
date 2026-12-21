"""Secciones de la suite: FAT32, módulos, protocolo de ventanas, Portix-Store, consolas y shell de Ring
3 (T-022, T-023) (T-272).
"""
from .common import GREEN, MAX_YIELD_CYCLES, RED, RESET, YIELD_COST_LABEL, keyboard_layout_check


class ConsoleSuiteMixin:
    """Parte de PortixHeadlessRunner (runner.py): run_tests llama a cada sección en orden."""

    def _validate_fat32_persistence(self):
        """Sección «FAT32 File Persistence» de la suite."""
        # Phase 3.5: VFS and FAT32 Persistence
        print("\n[*] Validating FAT32 File Persistence:")
        self.execute_and_verify("write nota.txt PortixVFS2026", "Escrito: nota.txt", "FAT32 File Write")
        self.execute_and_verify("cat nota.txt", "PortixVFS2026", "FAT32 File Read Back")
        self.execute_and_verify("cat /etc/passwd", "root:x:0:0", "FAT32: /etc/passwd Accounts")
        self.execute_and_verify("cat /etc/group", "wheel:x:10", "FAT32: /etc/group Groups")
        self.execute_and_verify("cat /etc/hostname", "portix", "FAT32: /etc/hostname Identity")
        self.execute_and_verify("cat /etc/os-release", "Portix OS", "FAT32: /etc/os-release Metadata")
        self.execute_and_verify("cat /etc/ssl/certs/ca-certificates.crt", "BEGIN CERTIFICATE", "FAT32: /etc/ssl/certs X.509 CA Trust Store")
        self.execute_and_verify("cat /var/www/html/index.html", "Portix OS Web Server", "FAT32: /var/www/html/index.html Document Root")
        self.execute_and_verify("ls /etc", "passwd", "FAT32: Directory List /etc")

    def _validate_loadable_modules(self):
        """Sección «Runtime Loadable Kernel Modules (LKM)» de la suite."""
        # Phase 3.7: Runtime Loadable Kernel Modules (LKM) & Dynamic Extensions
        print("\n[*] Validating Runtime Loadable Kernel Modules (LKM):")
        self.execute_and_verify("insmod demo_mod.ko", "cargado @", "LKM: insmod Dynamic Kernel Injection")
        self.execute_and_verify("lsmod", "demo_mod.ko", "LKM: lsmod Query Active Modules")
        self.execute_and_verify("modstatus", "HOLA DESDE EL MODULO LKM EN RUNTIME!", "LKM: Dynamic Shell Command Execution")
        self.execute_and_verify("rmmod demo_mod.ko", "descargado.", "LKM: rmmod Unload & Cleanup")
        self.execute_and_verify("run insmod /lib/modules/demo_mod.ko", "cargado con exito en Ring 0", "LKM: Ring-3 SYS_INIT_MODULE Syscall")
        self.execute_and_verify("run lsmod", "demo_mod", "LKM: Ring-3 SYS_QUERY_MODULE Syscall")
        self.execute_and_verify("run rmmod demo_mod.ko", "descargado con exito del Ring 0", "LKM: Ring-3 SYS_DELETE_MODULE Syscall")

    def _validate_window_protocol(self):
        """Sección «Decoupled Ring-3 Window Protocol & Compositor» de la suite."""
        # Phase 3.8: Decoupled Ring-3 Userland Window Server & Compositor (portix-wm)
        print("\n[*] Validating Decoupled Ring-3 Window Protocol & Compositor:")
        # [T-107] La ventana «Cliente externo» y /bin/winclient se retiraron: el menú real de
        # portix-wm, tal como lo pinta, ya no la lista.
        self.execute_and_verify("run portix-wm", r"\[PORTIX-WM\] Menu de inicio: Terminal, Archivos, Editor de texto, Portix-Store, Visor de texto, Calculadora, Monitor del Sistema, Consola de recuperaci.{1,2}n, Instalar en un disco, Ayuda\r?\n", "Ring-3 WM: menu de inicio sin la ventana Cliente externo (T-107)", regex=True)
        self.execute_and_verify("run portix-wm", "Sesion grafica finalizada", "Ring-3 Decoupled Window Server Clean Exit", timeout=12.0)
        self.verificar_ventanas_anfitrion()  # [T-111] 15 títulos de la lógica de ventanas

    def _validate_portix_store(self):
        """Sección «Portix-Store (tienda grafica real sobre /bin/pkg)» de la suite."""
        # [FRENTE B-3] Portix-Store REAL dentro de portix-wm: la tienda lee el
        # indice descargado por HTTPS y lanza /bin/pkg (fork+execve+waitpid).
        # Se conduce por teclado: F8 (teclado PS/2, QMP) abre el escritorio 4, el de la
        # Store [T-111 L2: antes 'ws 4' en la terminal del WM, que ahora es bash];
        # por la serie, la tecla N instala/quita la fila N, la de make-utils
        # según el orden del índice (self.fila_make_utils); 'u' = pkg update.
        print("\n[*] Validating Portix-Store (tienda grafica real sobre /bin/pkg):")
        self.execute_and_verify("run pkg remove make-utils", "make-utils", "Store: estado previo limpio (pkg remove make-utils)", timeout=10.0)
        idx0 = self.get_log_len()
        self.send_command("run portix-wm")
        self.check_pattern(f"Portix-Store: {self.idx_paquetes} paquetes en el indice (/var/pkg/index.txt (pkg update, HTTPS))", "Store: catalogo leido del indice HTTPS real (sin catalogo incrustado)", start_idx=idx0, timeout=12.0)
        if self._seccion_activa():
            # El WM se queda el teclado PS/2 en su primera lectura y descarta lo pulsado antes
            # (T-247): «bash listo» sale ya dentro del bucle, con el teclado tomado.
            self.wait_for_pattern("[WM-PTY] bash listo", start_idx=idx0, timeout=15.0)
            idx_f8 = self.get_log_len()
            self.qmp("human-monitor-command", {"command-line": "sendkey f8"})
            self.wait_for_pattern("[WM-ESCRITORIO] 4", start_idx=idx_f8, timeout=10.0)
        idx1 = self.get_log_len()
        self.send_raw(self.fila_make_utils)
        self.check_pattern("[+] SHA-256 verificado:", "Store: boton Instalar -> /bin/pkg descarga por TLS 1.3 y verifica SHA-256", start_idx=idx1, timeout=40.0)
        self.check_pattern("[STORE-OK] install make-utils (estado real: INSTALADO)", "Store: instalacion real reflejada desde /var/pkg/installed.db", start_idx=idx1, timeout=40.0)
        idx2 = self.get_log_len()
        self.send_raw(self.fila_make_utils)
        self.check_pattern("[STORE-OK] remove make-utils (estado real: NO instalado)", "Store: boton Quitar -> pkg remove real y estado releido", start_idx=idx2, timeout=40.0)
        idx2b = self.get_log_len()
        self.send_raw(self.fila_make_utils)
        self.check_pattern("[STORE-OK] install make-utils (estado real: INSTALADO)", "Store: reinstalacion real desde la tienda (ciclo completo)", start_idx=idx2b, timeout=40.0)
        idx3 = self.get_log_len()
        self.send_raw("u")
        self.check_pattern(f"[STORE] pkg update -> rc=0 ({self.idx_paquetes} paquetes en el indice)", "Store: boton Actualizar -> pkg update por HTTPS (rc real del hijo)", start_idx=idx3, timeout=40.0)
        self.check_pattern("Sesion grafica finalizada", "Store: sesion del WM cerrada limpiamente tras la interaccion", start_idx=idx3, timeout=15.0)
        self._esperar_shell_tras("Sesion grafica finalizada", idx3)
        # Regresión kernel: argumento de execve en los últimos bytes de la página del heap.
        self.execute_and_verify("run forkargs", "ARG-AL-BORDE-OK", "Kernel: execve copia argv al borde de pagina del heap (regresion fork+exec)", timeout=10.0)
        self.execute_and_verify("run forkargs", "[FORKARGS-DONE] hijo rc=0", "Kernel: forkargs hijo termina con rc=0", timeout=10.0)
        self.execute_and_verify("run forkargs", "[MUNMAP-TEXT-PROTEGIDO]", "Kernel: munmap sobre el texto del programa rechazado (EINVAL)", timeout=10.0)
        self.execute_and_verify("run forkargs", "[WAIT-STATUS-POSIX-OK]", "Kernel: waitpid entrega estado POSIX (WIFEXITED/WEXITSTATUS)", timeout=10.0)
        self._rafaga_teclas_otra_cpu()
        self._terminal_del_wm()
        self._recuperacion_del_wm()  # [T-111 L3]
        self._ayuda_del_wm()  # [T-112]
        self._wm_keyboard_with_stdin_reader(); keyboard_layout_check.run(self)  # [T-229] es con teclas reales
        idx_b = self.get_log_len()
        self.execute_and_verify("run portix-bench alloc", "[BENCH 2/3] alloc+free x50000", "Ring 3: asignador con listas libres (portix-bench alloc)", timeout=30.0)
        import re as _re
        with self.log_lock:
            _m = _re.search(r"alloc\+free x50000: total=\d+ ciclos, media=(\d+) ciclos", self.log[idx_b:])
        _ciclos = int(_m.group(1)) if _m else 10**9
        _label = "Ring 3: alloc+free < 5000 ciclos/op medidos por TSC (antes ~45 730)"
        self._tramos.append((idx_b, _label))
        self.results[_label] = _ciclos < 5000
        print(f"  {GREEN if _ciclos < 5000 else RED}{'✓' if _ciclos < 5000 else '✗'}{RESET} {_label:42} [{'PASS' if _ciclos < 5000 else 'FAIL'}] ({_ciclos} ciclos/op)")
        # [T-255] Coste de sched_yield sin nadie más listo: unos 16 000 ciclos en TCG.
        # Con init aparcado como Running en la espera de rt_sigsuspend cada cesión le
        # daba la CPU hasta el siguiente tick (26 M ciclos de media: 10 000 cesiones
        # tardaron 260 s y la consola quedó sorda para las comprobaciones siguientes).
        self.wait_for_pattern("[PORTIX-BENCH-", start_idx=idx_b, timeout=30.0)
        with self.log_lock:
            m_yield = _re.search(r"sched_yield x10000: total=\d+ ciclos, media=(\d+) ciclos/cesion", self.log[idx_b:])
        yield_cycles = int(m_yield.group(1)) if m_yield else None
        yield_ok = yield_cycles is not None and yield_cycles < MAX_YIELD_CYCLES
        self._tramos.append((idx_b, YIELD_COST_LABEL))
        self.results[YIELD_COST_LABEL] = yield_ok
        print(f"  {GREEN if yield_ok else RED}{'✓' if yield_ok else '✗'}{RESET} {YIELD_COST_LABEL} "
              f"[{'PASS' if yield_ok else 'FAIL'}] ({yield_cycles if yield_cycles is not None else 'sin medida en 30 s'} ciclos/cesion)")

    def _validate_kernel_text_console(self):
        """Sección «Consola de texto del nucleo (VT a pantalla completa)» de la suite."""
        # [T-112] La consola de texto del núcleo (VT a pantalla completa). Sustituye a `test_ui`, que
        # recorría el escritorio del núcleo, borrado (el escritorio es portix-wm). `test_console` se
        # lanza UNA vez y cada línea se lee de esa salida: sólo sale si su paso pasó.
        print("\n[*] Validating Consola de texto del nucleo (VT a pantalla completa):")
        self.verificar_consola_anfitrion()  # [T-112] TEST 3181, 4021, 4023 y 4024
        idx_ui = self.get_log_len()
        self.execute_and_verify("test_console", "Consola de texto del nucleo (VT a pantalla completa): 100% PASS", "Consola de texto: los 12 pasos de test_console (T-112)")
        self.check_pattern("Pantalla: la consola cubre la pantalla entera", "Consola de texto: cubre la pantalla entera", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Colores: SGR 30-37 (texto) y 40-47 (fondo) con la paleta xterm", "Consola de texto: colores SGR 30-37 y 40-47", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Cursor: CSI fila;col H y movimientos relativos A B C D", "Consola de texto: cursor CSI fila;col H y relativos", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Borrado: CSI 2J (pantalla) y CSI K (linea)", "Consola de texto: borrado CSI 2J y CSI K", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Pantalla alterna (?1049) y region de desplazamiento", "Consola de texto: pantalla alterna y region de desplazamiento", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Consola del nucleo: cada linea llega a la pantalla con su color", "Consola de texto: las lineas del nucleo llegan con su color", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Prompt y eco de lo tecleado, con retroceso", "Consola de texto: prompt y eco de lo tecleado", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Paso a graficos y vuelta al texto: se repinta entera", "Consola de texto: paso a graficos y vuelta al texto", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Repintado: una linea nueva mueve la pantalla y no repinta el resto", "Consola de texto: repintado por diferencias", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Programas: la salida de /bin/uname llega a la pantalla", "Consola de texto: la salida de un programa llega a la pantalla", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Informes: CSI 6n responde la posicion del cursor", "Consola de texto: CSI 6n responde la posicion", start_idx=idx_ui, timeout=2.0)
        self.check_pattern("Autoajuste y tabulador OK", "Consola de texto: autoajuste y tabulador", start_idx=idx_ui, timeout=2.0)
        self._escritorio_de_init()  # [T-112 L2] Ctrl+Alt+F1/F2, reinicios de init y `escritorio`

    def _validate_advanced_terminal(self):
        """Sección «Advanced Terminal Commands» de la suite."""
        # Phase 3.8c: Advanced Terminal Commands
        print("\n[*] Validating Advanced Terminal Commands:")
        self.execute_and_verify("cow", "[COW] Fallos resueltos", "Terminal: 'cow' Advanced VM Telemetry")
        self.execute_and_verify("usb", "[XHCI] CONTROLADOR USB 3.x", "Terminal: 'usb' xHCI real (medido, sin automontaje simulado)")
        self.execute_and_verify("ip6", "[IPV6] enlace: fe80::5054:ff:fe12:3456/64", "Terminal: 'ip6' direccion de enlace EUI-64 de la MAC real (sin datos inventados)")
        self.execute_and_verify("run id", "uid=0", "ELF: /bin/id User Identity")
        self.execute_and_verify("run uname", "Portix", "ELF: /bin/uname Kernel Release Name")

    def _validate_shell_vfs(self):
        """Sección «Unified Kernel Shell VFS (RamFS Operations)» de la suite."""
        # Phase 3.9: Unified Kernel Shell VFS & RamFS Direct Interoperability
        print("\n[*] Validating Unified Kernel Shell VFS (RamFS Operations):")
        self.execute_and_verify("write /tmp/shell_vfs.txt PureRust_KernelVFS_Operational", "Escrito: /tmp/shell_vfs.txt", "Kernel VFS: write into RamFS")
        self.execute_and_verify("cat /tmp/shell_vfs.txt", "PureRust_KernelVFS_Operational", "Kernel VFS: cat from RamFS")
        self.execute_and_verify("stat /tmp/shell_vfs.txt", "Archivo en memoria (RamFS)", "Kernel VFS: stat RamFS Metadata")
        self.execute_and_verify("ls /tmp", "shell_vfs.txt", "Kernel VFS: ls RamFS Directory")
        self.execute_and_verify("rm /tmp/shell_vfs.txt", "Eliminado: /tmp/shell_vfs.txt", "Kernel VFS: rm from RamFS")

    def _validate_ring3_cli_arguments(self):
        """Sección «Ring-3 CLI Arguments (AMD64 Initial Stack)» de la suite."""
        # Phase 3.10: Ring-3 CLI Argument Passing (AMD64 ABI Initial Stack)
        print("\n[*] Validating Ring-3 CLI Arguments (AMD64 Initial Stack):")
        self.execute_and_verify("run echo Hola Portix Ring3 Shell", "Hola Portix Ring3 Shell", "ELF CLI: Argument Passing (/bin/echo)")
        self.execute_and_verify("run cat /etc/hostname", "portix", "ELF CLI: Target Path Argument (/bin/cat)")
        self.execute_and_verify("run ls /etc", "passwd", "ELF CLI: Dirent Traversal (/bin/ls /etc)")

    def _validate_ring3_shell(self):
        """Sección «Ring-3 Interactive & Batch Shell (/bin/sh v3.0)» de la suite."""
        # Phase 3.11: Ring-3 Interactive & Batch Shell (/bin/sh v3.0)
        print("\n[*] Validating Ring-3 Interactive & Batch Shell (/bin/sh v3.0):")
        self.execute_and_verify("run sh -c uname", "Portix", "Ring-3 Shell: Built-in uname")
        self.execute_and_verify("run sh -c pwd", "/", "Ring-3 Shell: Built-in pwd")
        self.execute_and_verify("run sh -c whoami", "root", "Ring-3 Shell: Built-in whoami")
        self.execute_and_verify("run sh -c help", "Comandos integrados", "Ring-3 Shell: Built-in help")

    def _validate_t022_long_lines(self):
        """Sección «T-022 (lineas de 4 KiB y argumentos sin truncamiento)» de la suite."""
        print("\n[*] Validating T-022 (lineas de 4 KiB y argumentos sin truncamiento):")
        self.t022_lineas_largas()

    def _validate_t023_serial_traces(self):
        """Sección «T-023 (trazas serie apagadas y controlables en runtime)» de la suite."""
        print("\n[*] Validating T-023 (trazas serie apagadas y controlables en runtime):")
        self.t023_control_trazas()

        # [CICLO 41] Control de trabajos POSIX (grupos de procesos, &, jobs, wait, ^Z/fg)
        self.execute_and_verify("run sh -c 'sleep 1 & jobs ; wait ; echo fin-jobs'", "Hecho(0)", "Job control: sleep & / jobs / wait", timeout=8.0)
        self.execute_and_verify("run sh -c 'sleep 1 & jobs ; wait ; echo fin-jobs'", "fin-jobs", "Job control: wait reanuda al shell", timeout=8.0)
        self.job_control_interactivo()
        # [CICLO 44] SIGTTIN/SIGTTOU, sueño interrumpible y huérfanos detenidos
        self.job_control_ttin_ttou()
        self.sleep_interrumpible()
