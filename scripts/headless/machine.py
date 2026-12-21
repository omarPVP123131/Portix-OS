"""La máquina virtual: lector de la consola, discos de silicio, QMP, arranque de QEMU, vigilante de
pausas y sondas Rust precompiladas (T-272).
"""
import os
import socket
import subprocess
import sys
import threading
import time

from .common import (
    DISCOS_SILICIO, SCRIPTS_DIR, _aceleracion, consultar_qmp, crear_disco_patron, crear_disco_t090,
    crear_disco_t209, create_t105_gpt_disk, dns_suite, ntp_suite, qemu_console)


class MachineMixin:
    """Parte de PortixHeadlessRunner (runner.py)."""

    def _consumir_salida(self, fd):
        """Lee TODO lo que haya en el pipe del puerto serie, en trozos de 64 KiB.

        [b204] `_reader` leía de 4 KiB en 4 KiB mientras el invitado escribía
        megabytes (test_posix son ~4,4 MB de serie). El pipe del anfitrión
        (64 KiB) se llenaba, QEMU se bloqueaba escribiendo y la salida del
        invitado llegaba tarde: la suite la declaraba ausente (2312 fallos en
        cascada sobre un binario que sí había impreso sus líneas). Los
        patrones se buscan en `self.log` completo, así que leer más por vuelta
        no cambia ninguna comprobación; sólo evita perder caudal.
        """
        while True:
            try:
                data = os.read(fd, 1 << 16)
            except BlockingIOError:
                return
            except OSError:
                return
            if not data:
                return
            text = data.decode("latin1", errors="replace")
            with self.log_lock:
                self._reader_lecturas += 1
                self._reader_bytes += len(data)
                self._reader_ultima = time.monotonic()
                self.log += text
                self.log_cond.notify_all()
            if self.verbose:
                sys.stdout.write(text)
                sys.stdout.flush()
            if len(data) < (1 << 16):
                return

    def _reader(self):
        fd = self.proc.stdout.fileno()
        # [T-048] El pipe de `subprocess.PIPE` sale BLOQUEANTE y `_consumir_salida`
        # hace `os.read` en bucle. Si una ráfaga deja justo 65536 bytes disponibles,
        # la lectura los devuelve todos, la condición `len(data) < 1<<16` es falsa y
        # el bucle repite: el segundo `os.read` se queda esperando datos que pueden
        # no llegar nunca. El hilo lector moría ahí, `self.log` dejaba de crecer y
        # TODA comprobación posterior recibía `''` hasta agotar su plazo (los 6
        # breakpoints condicionales de `dbg_probe` en 26/64). Se marca el fd como
        # no bloqueante para que `os.read` levante BlockingIOError -que sí se
        # captura- en vez de dormir el hilo. Nunca se pierde caudal: sólo se lee
        # lo que ya está en el pipe.
        os.set_blocking(fd, False)
        while not self.stop_thread and self.proc and self.proc.poll() is None:
            try:
                self._consumir_salida(fd)
                time.sleep(0.005)
            except Exception:
                time.sleep(0.01)

    # ── Silicio verificado: discos con patrón conocido y dispositivos QEMU ────
    # El kernel lee estos discos por DMA; el host escribe el patrón, así que una
    # lectura correcta en el invitado es evidencia de que el camino MMIO/DMA
    # funciona de verdad (no una tabla de constantes).
    SILICIO_DISCOS = DISCOS_SILICIO

    def _crear_disco_patron(self, ruta, mib: int, firma: bytes) -> None:
        """No sobrescribe discos existentes con contenido inesperado."""
        crear_disco_patron(ruta, mib, firma)
        self.silicon_discs[ruta] = mib * 1024 * 1024

    def _silicon_args(self):
        """Discos con patrón + controladores NMVe/AHCI/xHCI/HDA expuestos por QEMU."""
        if not self.silicon:
            return []
        args = []
        for qid, ruta, mib, firma in self.SILICIO_DISCOS:
            self._crear_disco_patron(ruta, mib, firma)
            args += ["-drive", f"file={ruta},format=raw,if=none,id=drive-{qid}"]
        args += [
            # [T-209] El controlador con sus namespaces aparte: el 1 es el
            # disco de silicio (512 B); el 2, de 4096 B, se añade abajo.
            "-device", "nvme,id=nvme0,serial=PORTIXNVME01",
            "-device", "nvme-ns,bus=nvme0,nsid=1,drive=drive-nvme0",
            "-device", "ich9-ahci,id=ahci",
            "-device", "ide-hd,bus=ahci.0,drive=drive-sata0",
            "-device", "qemu-xhci,id=xhci",
            "-device", "usb-storage,bus=xhci.0,drive=drive-usb0",
            "-audiodev", "none,id=snd0",
            "-device", "intel-hda,id=hda",
            "-device", "hda-duplex,bus=hda.0,audiodev=snd0",
        ]
        # [T-090] Puerto 1 del AHCI: disco con MBR y tres particiones ext2/ext4
        # hechas con el mke2fs del anfitrion (el kernel lo ve como /dev/sdc).
        # Nuevo en cada pasada: las pruebas de mount(2) escriben en el.
        if getattr(self, "_disco_t090", None) is None:
            try:
                self._disco_t090 = crear_disco_t090()
            except (OSError, ValueError, RuntimeError) as e:
                print(f"[T-090] sin disco de prueba de mount: {e}")
                self._disco_t090 = None
        if self._disco_t090:
            args += ["-drive", f"file={self._disco_t090},format=raw,if=none,id=drive-sata1",
                     "-device", "ide-hd,bus=ahci.1,drive=drive-sata1"]
        # [T-209] Namespace 2 del NVMe, de bloques de 4096: MBR en bloques de
        # 4096 y una ext2 de 1 KiB (el kernel lo ve como /dev/nvme0n2p1).
        if getattr(self, "_disco_t209", None) is None:
            try:
                self._disco_t209 = crear_disco_t209()
            except (OSError, ValueError, RuntimeError) as e:
                print(f"[T-209] sin disco de 4 KiB: {e}")
                self._disco_t209 = None
        if self._disco_t209:
            args += ["-drive", f"file={self._disco_t209},format=raw,if=none,id=drive-nvme1",
                     "-device", "nvme-ns,bus=nvme0,nsid=2,drive=drive-nvme1,"
                                "logical_block_size=4096,physical_block_size=4096"]
        # [T-105, lote 5] Namespace 3 del NVMe: disco GPT con MBR protectora y
        # las entradas 1 y 5 (el kernel lo ve como /dev/nvme0n3; TEST 3031).
        if getattr(self, "_gpt_disk", None) is None:
            try:
                self._gpt_disk = create_t105_gpt_disk()
            except (OSError, ValueError) as e:
                print(f"[T-105] sin disco GPT de prueba: {e}")
                self._gpt_disk = None
        if self._gpt_disk:
            args += ["-drive", f"file={self._gpt_disk},format=raw,if=none,id=drive-nvme2",
                     "-device", "nvme-ns,bus=nvme0,nsid=3,drive=drive-nvme2"]
        return args

    def qmp(self, cmd, args=None):
        """Envía QMP correlacionando IDs; conserva la interfaz de bytes histórica."""
        import json
        try:
            resultado = consultar_qmp(self.qmp_path, cmd, args)
            return (json.dumps({"return": resultado}) + "\n").encode("utf-8")
        except Exception as e:
            return f"ERR {e!r}".encode()

    def inyectar_trama(self, trama):
        """Entrega una trama Ethernet cruda al invitado por el filter-redirector de QEMU (cola RX)."""
        import socket, struct
        # Conexion persistente: al cerrar el socket el redirector retira su lector
        # (CHR_EVENT_CLOSED) y la trama siguiente puede perderse al reconectar.
        sk = getattr(self, "_iny_sock", None)
        if sk is None:
            sk = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM); sk.settimeout(3); sk.connect(self.iny_path)
            self._iny_sock = sk; time.sleep(0.3)
        sk.sendall(struct.pack(">I", len(trama)) + trama); time.sleep(0.05)

    @staticmethod
    def _icmpv6_frame(src_mac, dst_mac, src6, dst6, icmp):
        """Trama Ethernet/IPv6/ICMPv6 con suma de verificacion real (hop limit 255)."""
        import struct
        def csum(b):
            if len(b) % 2: b += b"\0"
            t = sum(struct.unpack("!%dH" % (len(b) // 2), b))
            while t >> 16: t = (t & 0xffff) + (t >> 16)
            return (~t) & 0xffff
        pseudo = src6 + dst6 + struct.pack("!IxxxB", len(icmp), 58)
        ck = csum(pseudo + icmp)
        icmp = icmp[:2] + struct.pack("!H", ck) + icmp[4:]
        ip6 = struct.pack("!IHBB", 0x60000000, len(icmp), 58, 255) + src6 + dst6
        return dst_mac + src_mac + b"\x86\xdd" + ip6 + icmp

    def inyectar_ra_prefijo(self, prefijo16):
        """RA de un router ficticio (vida de router 0: no es pasarela) con prefijo autonomo /64."""
        import struct
        src_mac = bytes.fromhex("02005e005301"); src6 = bytes.fromhex("fe80000000000000") + bytes.fromhex("00005efffe005301")
        dst6 = bytes.fromhex("ff020000000000000000000000000001"); dst_mac = b"\x33\x33\x00\x00\x00\x01"
        icmp = struct.pack("!BBHBBHII", 134, 0, 0, 64, 0, 0, 0, 0)
        icmp += b"\x01\x01" + src_mac
        icmp += struct.pack("!BBBBIII", 3, 4, 64, 0xC0, 86400, 14400, 0) + prefijo16
        self.inyectar_trama(self._icmpv6_frame(src_mac, dst_mac, src6, dst6, icmp))

    def inyectar_na_defensor(self, objetivo16):
        """NA de OTRO nodo ficticio que reclama la direccion objetivo (defensa de DAD, RFC 4862 5.4.4)."""
        import struct
        src_mac = bytes.fromhex("02005e005302"); src6 = objetivo16
        dst6 = bytes.fromhex("ff020000000000000000000000000001"); dst_mac = b"\x33\x33\x00\x00\x00\x01"
        icmp = struct.pack("!BBHI", 136, 0, 0, 0x20000000) + objetivo16 + b"\x02\x01" + src_mac
        self.inyectar_trama(self._icmpv6_frame(src_mac, dst_mac, src6, dst6, icmp))

    def retener_red(self, activo):
        """Activa/desactiva el filtro que retiene las tramas transmitidas por el invitado."""
        return self.qmp("qom-set", {"path": "/objects/retenedor", "property": "status", "value": "on" if activo else "off"})

    def start_qemu(self, qemu_args=()):
        ntp_suite.iniciar()  # [2.1.1] NTP real para TEST 2754/2755 (antes del arranque)
        dns_suite.iniciar()  # [2.2.0] DNS real para TEST 2731/2732 (10.0.2.2:10053)
        # Argumentos adicionales de diagnóstico del anfitrión (p. ej. trazas
        # del controlador); la suite normal no cambia sus opciones de QEMU.
        self.qmp_path = f"/tmp/portix-qmp-{os.getpid()}.sock"
        self.iny_path = f"/tmp/portix-iny-{os.getpid()}.sock"
        # Sólo se detiene la VM previa de este ejecutor; nunca se buscan ni
        # terminan procesos ajenos, aunque el sistema los considere huérfanos.
        if self.proc is not None and self.proc.poll() is None:
            try: self.proc.kill(); self.proc.wait(timeout=3)
            except Exception: pass
        time.sleep(0.2)

        # [Defecto 6] Si una pasada anterior mató al runner a secas, su QEMU puede
        # seguir vivo con el hostfwd 18443 ocupado ("Could not set up host forwarding
        # rule"). Sólo se retiran QEMU que lleven la marca EXACTA de este arnés
        # (el hostfwd fijo de Portix): jamás procesos ajenos.
        try:
            _s = socket.socket()
            _ocupado = _s.connect_ex(("127.0.0.1", 18443)) == 0
            _s.close()
        except Exception:
            _ocupado = False
        if _ocupado:
            import signal as _signal
            _marca = "hostfwd=tcp:127.0.0.1:18443-10.0.2.15:8443"
            _ps = subprocess.run(["ps", "-eo", "pid=,args="], capture_output=True, text=True).stdout
            _limpiados = []
            for _linea in _ps.splitlines():
                if "qemu-system" in _linea and _marca in _linea:
                    _pid = int(_linea.split(None, 1)[0])
                    try:
                        os.kill(_pid, _signal.SIGTERM)
                        _limpiados.append(_pid)
                    except Exception:
                        pass
            if _limpiados:
                time.sleep(1.0)
                for _pid in _limpiados:
                    try: os.kill(_pid, _signal.SIGKILL)
                    except Exception: pass
                print(f"[RUNNER] QEMU huérfano(s) del arnés retirado(s) {_limpiados}: puerto 18443 libre")
            else:
                print("[RUNNER] AVISO: el puerto 18443 está ocupado por un proceso AJENO al arnés; el arranque puede fallar")

        if getattr(self, "raiz_nvme", False):
            # [T-209] portix.img sólo en un NVMe, sin disco IDE: la BIOS
            # arranca de él y el kernel monta la raíz ext2 desde nvme0n1p3.
            drive_args = [
                "-drive", f"file={self.img_path},format=raw,if=none,id=drive-raiz",
                "-device", "nvme,serial=PORTIXRAIZ01,drive=drive-raiz,bootindex=0",
            ]
        elif self.is_iso:
            drive_args = [
                "-drive", f"file={self._disco_iso},format=raw,index=0,media=disk",
                "-cdrom", self.img_path,
                "-boot", "d",
            ]
        else:
            drive_args = [
                "-drive", f"file={self.img_path},format=raw,if=ide,index=0,media=disk",
            ]

        qemu_cmd = [
            "qemu-system-x86_64",
            "-m", "512M",
            # T-025: 2 vCPU por defecto (SMP real); PORTIX_SMP=1|4 para las sondas.
            "-smp", os.environ.get("PORTIX_SMP", "2"),
            *drive_args,
            *self._silicon_args(),
            "-netdev", "user,id=u1,hostfwd=tcp:127.0.0.1:18443-10.0.2.15:8443",
            # [2.1.1] PORTIX_NIC=e1000|pcnet|virtio-net-pci: la misma suite
            # sobre las tres tarjetas que reconoce el núcleo.
            "-device", f"{os.environ.get('PORTIX_NIC', 'e1000')},netdev=u1",
            # [CIERRE TCP] filtro de red REAL de QEMU (desactivado por defecto):
            # al activarlo por QMP retiene las tramas que el invitado transmite,
            # lo que obliga a la pila TCP de Portix a retransmitir de verdad.
            "-object", "filter-buffer,id=retenedor,netdev=u1,queue=tx,interval=1000000000,status=off",
            # [TRIGÉSIMA NOVENA-B] inyector REAL de tramas: lo que el anfitrion escriba en
            # este socket (longitud BE32 + trama Ethernet) entra en el invitado (cola "tx" del netdev = backend->NIC)
            # como si lo hubiera enviado otro nodo del enlace (DAD duplicada, etc.).
            "-chardev", f"socket,id=inyector,path={self.iny_path},server=on,wait=off",
            "-object", "filter-redirector,id=redirector,netdev=u1,queue=tx,indev=inyector",
            "-qmp", f"unix:{self.qmp_path},server,nowait",
            *(["-object", f"filter-dump,id=volcado,netdev=u1,file={os.environ['PORTIX_PCAP']}"] if os.environ.get("PORTIX_PCAP") else []),
            "-display", "none",
            # [2.2.0] UART y virtio-console en el mismo stdio (scripts/qemu_console.py).
            *qemu_console.console_args(),
            *_aceleracion(),
            *qemu_args,
        ]

        if self.verbose:
            print(f"[CMD] {' '.join(qemu_cmd)}")

        self.proc = subprocess.Popen(
            qemu_cmd,
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            bufsize=0,
        )

        self.reader_thread = threading.Thread(target=self._reader, daemon=True)
        self.reader_thread.start()
        self._arrancar_vigilante_pausas()

    def get_log_len(self):
        with self.log_lock:
            return len(self.log)

    # ── [T-024] Vigilante de pausas: cinco canales en el momento del silencio ──
    # El ticket pide "combinar bytes, pipe, pila del lector, QMP y reloj". Los
    # tres primeros solo se volcaban AL FALLAR, que llega tarde: a los 60 s el
    # invitado ya se ha recuperado y todo parece normal. Este hilo muestrea
    # mientras ocurre y deja la evidencia fechada.
    UMBRAL_PAUSA_S = 4.0    # silencio de serie que ya no se explica por una prueba
    _vigilante = None
    _pausas = None

    def _marca_relojes(self, etiqueta):
        """Reloj del anfitrion y del invitado en el mismo instante.

        `INFO registers` de QMP no para la VM (a diferencia de `stop`, que
        falsearia justo lo que se quiere medir). El TSC solo se puede leer ahi;
        el epoch y el uptime del invitado salen de ficheros de /proc que no
        consumen su consola. Un TSC y un uptime parados con el anfitrion
        avanzando = QEMU pausado o vCPU sin ejecutar. Todos avanzando con el
        pipe quieto = el que no avanza es el lector.
        """
        import json
        marca = {"t": time.monotonic(), "etiqueta": etiqueta}
        # QEMU en x86 no imprime el TSC en `info registers`, pero sí el RIP de
        # cada CPU: si el invitado ejecuta, cambia. Junto con query-status (que
        # distingue "paused" de "running") basta para separar las dos hipotesis.
        try:
            texto = self.qmp("human-monitor-command", {"command-line": "info registers"})
            if isinstance(texto, bytes):
                texto = texto.decode("utf-8", "replace")
            elif not isinstance(texto, str):
                texto = str(texto)
            huellas = _re.findall(r"RIP=([0-9a-fA-F]+)", texto)
            marca["rips"] = tuple(huellas)
        except Exception as exc:
            marca["rips"] = None
            marca["registros_error"] = repr(exc)
        try:
            estado = self.qmp("query-status")
            if isinstance(estado, bytes):
                estado = estado.decode("utf-8", "replace")
            # self.qmp() ya devuelve el objeto parseado y envuelto; si viniera en
            # texto, se acepta tambien (no se asume una sola forma).
            if isinstance(estado, dict):
                interno = estado.get("return", estado)
                marca["estado"] = interno.get("status") if isinstance(interno, dict) else None
            elif isinstance(estado, str):
                interno = json.loads(estado).get("return") if estado.strip().startswith("{") else None
                marca["estado"] = interno.get("status") if isinstance(interno, dict) else None
            else:
                marca["estado"] = None
        except Exception:
            marca["estado"] = None
        with self.log_lock:
            marca["bytes"] = self._reader_bytes
            marca["lecturas"] = self._reader_lecturas
            marca["ultima"] = self._reader_ultima
        return marca

    def _vigilar_pausas(self):
        """Hilo de fondo: detecta silencios anormales y los documenta en el acto."""
        while not self.stop_thread and self.proc is not None and self.proc.poll() is None:
            time.sleep(0.5)
            try:
                with self.log_lock:
                    ultima = self._reader_ultima
                    bytes_ahora = self._reader_bytes
                silencio = time.monotonic() - ultima
                if silencio < self.UMBRAL_PAUSA_S:
                    # ¿Se acaba de cerrar una pausa abierta? Se informa su duracion
                    # real: un PASS tras 20 s de silencio no es un PASS normal.
                    for clave, datos in list(self._pausas.items()):
                        if "fin" not in datos:
                            datos["fin"] = time.monotonic()
                            print(f"    [T024-PAUSA-FIN] duro={datos['fin']-datos['inicio']:.1f}s "
                                  f"bytes_tras_reanudar={bytes_ahora}")
                    continue
                # Una misma pausa se identifica por los bytes acumulados: si no
                # entran bytes nuevos, sigue siendo la misma y no se repite.
                if bytes_ahora in self._pausas:
                    continue
                self._pausas[bytes_ahora] = {"inicio": time.monotonic() - silencio}
                t0 = time.monotonic()
                a = self._marca_relojes("inicio")
                time.sleep(1.0)
                b = self._marca_relojes("un-segundo-despues")
                # Veredicto del reloj: ¿avanzo el invitado mientras el pipe callaba?
                if a.get("rips") is None or b.get("rips") is None:
                    veredicto = "rip-no-disponible"
                elif a["rips"] and b["rips"] and a["rips"] != b["rips"]:
                    veredicto = "INVITADO-AVANZA (lector o consola, no la VM)"
                elif a["estado"] == "paused" or b["estado"] == "paused":
                    veredicto = "QEMU-PAUSADO"
                else:
                    veredicto = "INVITADO-QUIETO (VM o vCPU sin ejecutar)"
                print(f"    [T024-PAUSA] silencio={silencio:.1f}s")
                print(f"      canales: lecturas={a['lecturas']} bytes={a['bytes']} "
                      f"lector_vivo={self.reader_thread.is_alive()} qemu={a['estado']}")
                print(f"      reloj: host=1.000s rip_inicio={a['rips']} rip_fin={b['rips']} "
                      f"-> {veredicto}")
                self._diagnostico_transporte()
            except Exception as exc:
                print(f"    [T024-PAUSA] vigilante: {exc!r}")
                time.sleep(1.0)

    def _arrancar_vigilante_pausas(self):
        self._pausas = {}
        self._vigilante = threading.Thread(target=self._vigilar_pausas, daemon=True)
        self._vigilante.start()

    def _diagnostico_transporte(self):
        """[T-024] Inspecciona el pipe sin consumirlo ni alterar la prueba."""
        import select
        with self.log_lock:
            lecturas = self._reader_lecturas
            recibidos = self._reader_bytes
            silencio = time.monotonic() - self._reader_ultima
        try:
            pendiente = bool(select.select([self.proc.stdout.fileno()], [], [], 0)[0])
            detalle_pipe = "si" if pendiente else "no"
        except Exception as exc:
            detalle_pipe = f"desconocido ({exc!r})"
        vivo = self.reader_thread is not None and self.reader_thread.is_alive()
        print(
            f"    [DEBUG TRANSPORTE]: lector_vivo={vivo} lecturas={lecturas} "
            f"bytes={recibidos} sin_bytes={silencio:.1f}s pipe_con_datos={detalle_pipe}"
        )
        # Vivo no equivale a avanzando: la pila separa os.read, log_lock y una
        # escritura de stdout bloqueada. Es introspectiva y sólo se emite al FAIL.
        try:
            import traceback
            ident = self.reader_thread.ident if self.reader_thread is not None else None
            frame = sys._current_frames().get(ident) if ident is not None else None
            if frame is None:
                pila = "no disponible"
            else:
                lineas = traceback.format_stack(frame, limit=8)
                pila = " | ".join(linea.strip().replace("\n", " ; ") for linea in lineas[-4:])
            print(f"    [DEBUG LECTOR PILA]: {pila}")
        except Exception as exc:
            print(f"    [DEBUG LECTOR PILA]: no disponible ({exc!r})")

    @staticmethod
    def _sin_eco(tail, cmd_str):
        """[CICLO 50] Devuelve `tail` sin las lineas que son eco de la orden
        tecleada (eco crudo del puerto serie y linea de prompt). Asi un patron
        que aparezca en la propia orden ("run grep portix ..." -> "portix") no
        puede dar la prueba por buena: solo cuenta la SALIDA del sistema."""
        if not cmd_str:
            return tail
        # Solo se descartan lineas de eco: las que TERMINAN en la orden tecleada
        # ("orden\r" o "root@portix:...$ orden\r"); una linea de salida que
        # contenga la palabra ("[FUSE] Canal /dev/fuse") sigue contando.
        return "\n".join(l for l in tail.split("\n") if not l.rstrip("\r ").endswith(cmd_str))

    # ── [2.1.1] Sondas Rust que compila el rustc del anfitrión ───────────────
    # Se compilaban en serie, a mitad de la suite y con la VM parada esperando
    # (~80 s sólo t015/t028 en un anfitrión de 2 CPU), y también cuando su
    # sección estaba omitida (--quick, --only). Ahora `precompilar_sondas`
    # lanza al empezar, en segundo plano, las de las secciones que van a
    # correr, y cada sección recoge su resultado. Mismos argumentos de rustc y
    # misma comprobación (código de salida y binario presente).
    _SECCIONES_SONDA = {
        "t015_sleep": "[*] Validating T-015/T-028 (el reloj de las esperas: despertador en cada tick, sueños exactos, FIFO+wait sin cuelgues):",
        "t028_clock": "[*] Validating T-015/T-028 (el reloj de las esperas: despertador en cada tick, sueños exactos, FIFO+wait sin cuelgues):",
        "t034_exit_group": "[*] Validating T-031 (exit_group y SIGKILL con el lider en espera, hilo en CPU 1):",
        "t007_rust": "[*] Validating Rust con hilos (rustc +crt-static: std::thread, Condvar, mpsc, scope, panic en hilo):",
    }

    def _args_sonda(self, nombre):
        base = os.path.dirname(SCRIPTS_DIR)
        src = os.path.join(base, "scripts", "guest_probes", nombre + ".rs")
        out = os.path.join(base, "build", "packages", nombre)
        if nombre in ("t015_sleep", "t028_clock"):
            return ["rustc", "-O", "-C", "target-feature=+crt-static", "-C", "strip=symbols", src, "-o", out], 180
        if nombre == "t034_exit_group":
            return ["rustc", "-O", "-C", "target-feature=+crt-static", "-C", "strip=symbols", "-o", out, src], 300
        return ["rustc", "--edition", "2021", "-O", "-C", "target-feature=+crt-static", "-o", out, src], 300

    def precompilar_sondas(self):
        import concurrent.futures as _cf
        import shutil as _sh
        self._rustc_futuros = {}
        if not _sh.which("rustc"):
            return
        pendientes = [n for n, t in self._SECCIONES_SONDA.items()
                      if not self.only or any(pat in t.lower() for pat in self.only)]
        if not pendientes:
            return
        ex = _cf.ThreadPoolExecutor(max_workers=1)  # una CPU: no frenar a la VM
        for n in pendientes:
            args, plazo = self._args_sonda(n)
            self._rustc_futuros[n] = ex.submit(subprocess.run, args, capture_output=True, text=True, timeout=plazo)
        ex.shutdown(wait=False)

    def _rustc_sonda(self, nombre):
        """Resultado (CompletedProcess) de compilar la sonda; lanza la excepción
        de subprocess.run si la hubo, como antes. Sección omitida: no compila."""
        if not self._seccion_activa():
            raise RuntimeError("seccion omitida: la sonda no se compila")
        fut = getattr(self, "_rustc_futuros", {}).pop(nombre, None)
        if fut is not None:
            return fut.result()
        args, plazo = self._args_sonda(nombre)
        return subprocess.run(args, capture_output=True, text=True, timeout=plazo)
