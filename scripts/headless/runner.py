"""PortixHeadlessRunner: une las partes del paquete y ordena la suite (T-272). Cada parte es una clase
de métodos en su módulo; aquí quedan el constructor y run_tests, que arranca la máquina, valida el
arranque y llama a las secciones en el orden de siempre. DIST_IMAGENES se lee de este módulo: las
pruebas lo parchean en PortixHeadlessRunner.__module__.
"""

import os
import threading
import time

from .common import BOLD, DIST_IMAGENES, GREEN, RED, RESET, SCRIPTS_DIR, YELLOW, copia_privada, print_banner
from .servers import ServersMixin
from .machine import MachineMixin
from .serial_io import SerialMixin
from .interactive import InteractiveMixin
from .desktop import DesktopMixin
from .host_checks import HostChecksMixin
from .shutdown import ShutdownMixin
from .suite_shell import ShellSuiteMixin
from .suite_packages import PackageSuiteMixin
from .suite_glibc import GlibcSuiteMixin
from .suite_console import ConsoleSuiteMixin
from .suite_threads import ThreadSuiteMixin
from .suite_languages import LanguageSuiteMixin
from .suite_posix import PosixSuiteMixin
from .suite_closing import ClosingSuiteMixin


class PortixHeadlessRunner(
        ServersMixin, MachineMixin, SerialMixin, InteractiveMixin, DesktopMixin, HostChecksMixin,
        ShutdownMixin, ShellSuiteMixin, PackageSuiteMixin, GlibcSuiteMixin, ConsoleSuiteMixin,
        ThreadSuiteMixin, LanguageSuiteMixin, PosixSuiteMixin, ClosingSuiteMixin):
    def __init__(self, img_path, is_iso=False, timeout=30, verbose=False, silicon=True, conservar=True):
        self.img_path = img_path
        self._img_original = img_path
        self.conservar = conservar
        # [T-246] Estado de `wait_for_pattern` para no muestrear QMP dos veces por el
        # mismo silencio ni por una excepción de la que el núcleo ya se recuperó.
        self._halt_checked_at = -1
        self._exceptions_seen_alive = 0
        # También al arrancar desde ISO hay un disco de datos escribible; se
        # aísla ese disco, mientras la ISO se monta sólo como CD-ROM.
        if is_iso and not os.path.isfile(img_path):
            raise RuntimeError(f"no existe la ISO: {img_path}")
        origen_disco = os.path.join(DIST_IMAGENES, "portix.img") if is_iso else img_path
        try:
            copia = str(copia_privada(origen_disco))
        except (OSError, ValueError) as e:
            raise RuntimeError(f"no se pudo copiar la imagen a build/dist: {e}") from e
        # Sincronizar antes de QEMU evita atribuir al invitado el vaciado de la
        # caché de la copia en el primer fdatasync.
        _t_sync = time.monotonic()
        try:
            with open(copia, "rb") as _fh:
                os.fsync(_fh.fileno())
        except OSError:
            pass
        print(f"[*] copia de la imagen sincronizada en el anfitrion: {time.monotonic() - _t_sync:.1f} s")
        self._img_copia = copia
        if is_iso:
            self._disco_iso = copia
        else:
            self.img_path = copia
        self.is_iso = is_iso
        self.timeout = timeout
        self.verbose = verbose
        # Silicio real expuesto en QEMU (NVMe, AHCI/SATA, xHCI y HDA). Con
        # silicon=False la máquina arranca SIN esos dispositivos, de modo que la
        # suite puede comprobar que el kernel NO informa de hardware ausente.
        self.silicon = silicon
        self.silicon_discs = {}
        self.proc = None
        self.log = ""
        # [b188] `--only patron[,patron]`: ejecuta solo las secciones "[*] Validating ..."
        # cuyo titulo contenga alguno de los patrones (mas el arranque). Herramienta de
        # desarrollo: el resultado NO certifica nada; la suite completa sigue siendo
        # obligatoria antes de cerrar un lote.
        self.only = None
        self.quick = False  # [2.1.1] --quick: lista fija de secciones rápidas para cada push
        self.chunk = None    # [2.1.1] --chunk: parte de la completa (ver TROZOS)
        # Omitir las comprobaciones que dependen de secciones que no corren aquí
        # (rápida y trozos sin "dependientes"): ni PASS ni FAIL, cuentan como omitidas.
        self.omitir_dependientes = False
        self.seccion_actual = "arranque"
        self.omitidas = 0
        # [CICLO 50] Tamaño y número de paquetes del índice REAL del repo servido
        # (build/packages/index.txt): las pruebas exigen el valor exacto, no una cifra congelada.
        try:
            with open(os.path.join(SCRIPTS_DIR, "..", "build", "packages", "index.txt"), "rb") as _fidx:
                _idx = _fidx.read()
        except OSError:
            _idx = b""
        self.idx_len = len(_idx)
        _nombres_idx = [l.split()[0] for l in _idx.decode("utf-8", "replace").splitlines() if l.strip()]
        self.idx_paquetes = len(_nombres_idx)
        # Fila de make-utils en la Portix-Store (tecla 1-9, en el orden del índice).
        self.fila_make_utils = str(_nombres_idx.index("make-utils") + 1) if "make-utils" in _nombres_idx else "0"
        self._tramos = []   # (offset en self.log, etiqueta) por comprobación
        self.log_lock = threading.Lock()
        # [2.1.1] El lector avisa al llegar datos: las esperas despiertan al
        # instante en vez de sondear cada 0,05 s (~0,1 s por orden de la suite).
        self.log_cond = threading.Condition(self.log_lock)
        # [T-024] Latido del lector para distinguir pipe sin datos de lector
        # bloqueado. Son diagnósticos, no alteran ningún plazo ni veredicto.
        self._reader_lecturas = 0
        self._reader_bytes = 0
        self._reader_ultima = time.monotonic()
        self.stop_thread = False
        self.reader_thread = None
        # [b188] En modo --only, las secciones omitidas no registran resultados (ni PASS ni
        # FAIL): algunas comprobaciones del anfitrion escriben self.results[...] directamente.
        _runner = self
        class _Resultados(dict):
            def __setitem__(self, k, v):
                if not _runner._seccion_activa():
                    _runner.omitidas += 1; return
                # [2.1.1] sección en la que se registró cada comprobación (para
                # build/resultados.json y el reparto de la suite en trozos)
                _runner.seccion_de.setdefault(k, _runner.seccion_actual)
                super().__setitem__(k, v)
        self.seccion_de = {}
        self.results = _Resultados()
        self.httpd = None
        self.http_thread = None
        self.httpsds = []
        self.mtls_servers = []
        self.dns6 = None
        self._cerrado = False

    def run_tests(self):
        print_banner()
        self.start_dns6_server()
        self.start_http_server(port=8000)
        self.start_https_server(port=8443)
        self.start_https_server(port=8444, untrusted=True)
        self.start_https_server(port=8445, ecdsa=True)
        print(f"[*] Booting Portix image: {BOLD}{self.img_path}{RESET}")
        self.start_qemu()

        # Phase 1: Boot Verification
        print("[*] Waiting for kernel boot...")
        booted, boot_log = self.wait_for_pattern("present done", timeout=20.0)
        if not booted:
            print(f"{RED}[FAIL] System failed to boot within timeout.{RESET}")
            self.close()
            return False

        # [b192 / T-016] `present done` NO es el final del arranque: init (PID 1) se carga desde la
        # raíz ext2 después. Si se mandaban órdenes antes, `certify` veía 0 procesos y fallaban el
        # selftest IPC y el trazador (intermitente según la carga del anfitrión).
        listo_init, _ = self.wait_for_pattern("init process PID=1 registered", timeout=30.0)
        if not listo_init:
            degradado, _ = self.wait_for_pattern("[MODO DEGRADADO]", timeout=1.0)
            if not degradado:
                print(f"{RED}[FAIL] El arranque no llego a PID 1 ni declaro [MODO DEGRADADO].{RESET}")
                self.close()
                return False
        print(f"{GREEN}[ OK ] Portix kernel booted successfully!{RESET}")
        # [T-112 L2] init abre el escritorio (portix-wm --session) al arrancar. La suite habla con
        # la consola del núcleo: Ctrl+Alt+F2 la pone al frente y el escritorio queda parado (sin
        # teclado ni CPU) hasta que `_escritorio_de_init` lo prueba.
        self.escritorio_al_arrancar = None
        self.consola_al_arrancar = False
        if listo_init:
            self.escritorio_al_arrancar = self._sesion_escritorio(0, timeout=60.0)
            if self.escritorio_al_arrancar:
                self.wait_for_pattern("Servidor de ventanas listo", timeout=30.0)
                self.consola_al_arrancar = self._consola_al_frente()
            if not self.consola_al_arrancar:
                print(f"{YELLOW}[WARN] El escritorio de init no aparecio o Ctrl+Alt+F2 no dejo la consola al frente.{RESET}")
        # [b188] Cache local de paquetes (ver start_http_server). Activa salvo PORTIX_NO_CACHE=1.
        # `pkg deb-add hello` (T-004) se ejecuta SIN cache: es la prueba de red real de extremo a extremo.
        self.cache_pkgs = os.environ.get("PORTIX_NO_CACHE", "") != "1"
        if self.cache_pkgs:
            self.send_command("mkdir /etc/pkg")
            time.sleep(0.3)
            self.send_command("write /etc/pkg/cache-local http://10.0.2.2:8000/cache?u=")
            time.sleep(0.3)
            print(f"[*] Cache local de paquetes ACTIVA (build/cache-pkgs/): los .apk/.deb ya descargados se sirven desde el anfitrion y se verifican igual")

        # Check Kernel subsystems in boot log
        # [CICLO 51] el tamaño del disco se exige EXACTO pero se calcula de la
        # imagen real (crecio de 72 a 83 MiB al anadir la particion ext2).
        try:
            _mib = os.path.getsize(self._img_original) // 1048576
        except OSError:
            _mib = 0
        # [T-244] Con --iso no hay disco ATA: arranca de un CD-ROM ATAPI. Antes se pedía un
        # disco del tamaño de la ISO («ATA Controller (21MB)») y esa prueba fallaba siempre.
        if self.is_iso:
            storage_check = ("ATAPI CD-ROM (ISO)", "ATAPI LBA28  0 MiB  QEMU DVD-ROM")
        else:
            storage_check = (f"ATA Controller ({_mib}MB)", f"ATA   LBA48  {_mib} MiB")
        subsystems = {
            "Buddy Allocator (64MB)": "65536 KiB",
            "Paging Infrastructure": "PAGING: ready",
            "PIT Timer 100Hz": "PIT  temporizador 100 Hz",
            "VBE LFB modo real (1024x768, bpp/pitch del HW)": "[VBE] framebuffer activo 1024x768x",
            storage_check[0]: storage_check[1],
            "FAT32 Filesystem": "FS  FAT32 montado correctamente",
            "Intel e1000 Gigabit NIC": "e1000 initialized successfully",
            "DHCP Client Broadcast": "Broadcasting DHCP Discover",
            "Loadable Kernel Modules (LKM)": "Loadable Kernel Module subsystem ready",
        }

        print("\n[*] Validating Kernel Boot Subsystems:")
        for name, pattern in subsystems.items():
            if pattern in boot_log:
                print(f"  {GREEN}✓{RESET} {name:42} [PASS]")
                self.results[name] = True
            else:
                print(f"  {RED}✗{RESET} {name:42} [FAIL]")
                self.results[name] = False

        # Wake up terminal prompt with a newline
        time.sleep(0.3)
        idx = self.get_log_len()
        self.send_command("")
        self.wait_for_pattern("root@portix:", start_idx=idx, timeout=3.0)

        # [T-025 E3d] PORTIX_SMP_ON=1: toda la suite corre con la planificacion en los AP encendida
        # desde el primer mandato (exploracion de E3d: que se rompe cuando los procesos de verdad
        # corren en paralelo). La seccion E3c lo apaga y enciende ella misma.
        # [85ª, b199] Desde la build 71 el nucleo arranca con la planificacion SMP ENCENDIDA: la suite ya
        # no manda `smp on`; comprueba que lo esta sin pedirlo (la build 70 fallaria esta prueba) y
        # PORTIX_SMP_ON=0 la apaga para una pasada de control en un nucleo.
        self.smp_on_global = os.environ.get("PORTIX_SMP_ON", "1") == "1"
        _n0 = int(os.environ.get("PORTIX_SMP", "2"))
        print("\n[*] Validating T-025 85a (planificacion SMP encendida por defecto, sin `smp on`):")
        if self.smp_on_global:
            self.execute_and_verify("smp", "[SMP] planificacion_en_ap=on nucleos_en_linea=%d nproc=%d" % (_n0, _n0),
                "T-025 85a: el nucleo arranca con planificacion_en_ap=on y nproc=%d SIN que nadie mande `smp on`" % _n0, timeout=5.0)
            self.execute_and_verify("run nproc", "%d" % _n0, "T-025 85a: /bin/nproc (binario sin modificar) ve %d CPU al arrancar" % _n0, timeout=10.0)
        else:
            self.execute_and_verify("smp off", "[SMP] planificacion_en_ap=off", "T-025 85a: PORTIX_SMP_ON=0 apaga la planificacion SMP para la pasada de control", timeout=5.0)

        self._validate_terminal_commands()
        self._validate_ring3_elf_loader()
        self._validate_http_toolchain_install()
        self._validate_t029_busybox()
        self._validate_t1_alpine_ext2()
        self._validate_t1b_dynamic_musl()
        self._validate_t1c_tcc()
        self._validate_b1_user_zone()
        self._validate_t002_apk_install()
        self._validate_t003_gcc()
        self._validate_t004_glibc_deb()
        self._validate_t005b_rustc()
        self._validate_fat32_persistence()
        self._validate_loadable_modules()
        self._validate_window_protocol()
        self._validate_portix_store()
        self._validate_kernel_text_console()
        self._validate_advanced_terminal()
        self._validate_shell_vfs()
        self._validate_ring3_cli_arguments()
        self._validate_ring3_shell()
        self._validate_t022_long_lines()
        self._validate_t023_serial_traces()
        self._validate_t005_threads()
        self._validate_t017_exec_from_thread()
        self._validate_t015_wait_clock()
        self._validate_t018_futex_pi()
        self._validate_t031_exit_group()
        self._validate_cpp_threads()
        self._validate_rust_threads()
        self._validate_nasm()
        self._validate_python()
        self._validate_java()
        self._validate_posix_suite()
        self._validate_real_silicon()
        return self._close_and_report()
