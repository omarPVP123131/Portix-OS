"""Servidores del anfitrión para la suite: HTTP/HTTPS, eco TLS, mTLS y DNS sobre IPv6 (T-272)."""
import os
import socket
import subprocess
import sys
import threading
import time

from .common import SCRIPTS_DIR


class ServersMixin:
    """Parte de PortixHeadlessRunner (runner.py)."""

    def start_http_server(self, port=8000):
        import http.server
        import socketserver
        base_dir = os.path.dirname(SCRIPTS_DIR)
        pkg_dir = os.path.join(base_dir, "build", "packages")
        os.makedirs(pkg_dir, exist_ok=True)
        # Fichero de 256 KiB (> bufer de recepcion de 128 KiB) para la prueba de control de flujo
        ventana = os.path.join(pkg_dir, "prueba-ventana.bin")
        if not os.path.exists(ventana) or os.path.getsize(ventana) != 262144:
            with open(ventana, "wb") as f: f.write(bytes((i * 7 + (i >> 8)) & 0xFF for i in range(262144)))
        # [b188] Cache local de PAQUETES (.apk/.deb) para el desarrollo: GET /cache?u=<url real>
        # devuelve los bytes del espejo guardados en build/cache-pkgs/ (o los baja una vez).
        # El invitado los verifica igual (SHA-256 del indice firmado / firma RSA): si la cache
        # sirviera un byte falso, `pkg` lo rechaza. Los indices nunca pasan por aqui.
        cache_dir = os.path.join(base_dir, "build", "cache-pkgs")
        os.makedirs(cache_dir, exist_ok=True)
        class Handler(http.server.SimpleHTTPRequestHandler):
            # [HITO2 fix] Conexiones muertas (curl del invitado que expira) no
            # deben bloquear el servidor para siempre: socket con timeout.
            timeout = 60
            def __init__(self, *args, **kwargs):
                super().__init__(*args, directory=pkg_dir, **kwargs)
            def log_message(self, format, *args):
                pass
            def do_GET(self):
                if not self.path.startswith("/cache?u="):
                    return super().do_GET()
                # [HITO2 diag] Traza del camino TCP: un fichero grande que no
                # termina deja de dar señales, y sin esto no se sabe si el
                # anfitrion sigue enviando, si el invitado dejo de leer o si el
                # buzon del socket (unix stream) se lleno y el invitado no lo
                # vacia. Se registra cada tramo enviado y cada espera.
                try:
                    _traza = open("/home/user/diag_http_socket.log", "a", buffering=1)
                except OSError:
                    _traza = None
                import urllib.request, urllib.parse, hashlib
                url = urllib.parse.unquote(self.path[len("/cache?u="):])
                if not (url.startswith("https://") or url.startswith("http://")) or not url.rsplit("/", 1)[-1].endswith((".apk", ".deb")):
                    self.send_error(403, "solo paquetes .apk/.deb"); return
                nombre = hashlib.sha256(url.encode()).hexdigest()[:16] + "-" + url.rsplit("/", 1)[-1]
                ruta = os.path.join(cache_dir, nombre)
                if not os.path.exists(ruta):
                    try:
                        with urllib.request.urlopen(url, timeout=120) as r, open(ruta + ".parcial", "wb") as f:
                            while True:
                                t = r.read(1 << 20)
                                if not t: break
                                f.write(t)
                        os.replace(ruta + ".parcial", ruta)
                    except Exception as e:
                        try: os.unlink(ruta + ".parcial")
                        except OSError: pass
                        self.send_error(502, f"espejo: {e}"); return
                with open(ruta, "rb") as f: datos = f.read()
                if _traza:
                    import time as _t
                    _traza.write(f"{_t.strftime('%H:%M:%S')} GET {url.rsplit('/',1)[-1]} {len(datos)} B\n")
                self.send_response(200)
                self.send_header("Content-Type", "application/octet-stream")
                self.send_header("Content-Length", str(len(datos)))
                self.end_headers()
                try:
                    self.wfile.write(datos)
                    if _traza:
                        import time as _t
                        _traza.write(f"{_t.strftime('%H:%M:%S')} SENT {len(datos)} B\n")
                except Exception as _e:
                    if _traza:
                        _traza.write(f"ERROR enviando: {_e!r}\n")
                    raise
        try:
            socketserver.TCPServer.allow_reuse_address = True
            # Doble pila: slirp entrega las conexiones IPv6 del invitado (fec0::2) a ::1 del host
            # [HITO2 fix] ThreadingMixIn: una conexión bloqueada no detiene las
            # demás descargas del invitado (antes era mono-hilo y un curl muerto
            # se llevaba por delante todo el staging).
            class DualStackServer(socketserver.ThreadingMixIn, socketserver.TCPServer):
                daemon_threads = True
                address_family = socket.AF_INET6
                def server_bind(self):
                    self.socket.setsockopt(socket.IPPROTO_IPV6, socket.IPV6_V6ONLY, 0)
                    super().server_bind()
            try:
                self.httpd = DualStackServer(("::", port), Handler)
            except Exception:
                self.httpd = socketserver.TCPServer(("0.0.0.0", port), Handler)
            self.http_thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)
            self.http_thread.start()
            if self.verbose:
                print(f"[HTTP] Package server running on port {port} serving {pkg_dir}")
        except Exception as e:
            if self.verbose:
                print(f"[HTTP] Note on server port {port}: {e}")

    def start_https_server(self, port=8443, untrusted=False, ecdsa=False):
        """[FRENTE B-2] Servidor HTTPS real (TLS 1.3 de OpenSSL) con el
        certificado 'repo.portix.local' firmado por la CA generada en el
        build. El cliente TLS 1.3 de Portix debe validar la cadena contra
        /etc/ssl/certs/ca-certificates.crt; sin este servidor, las pruebas
        https fallan."""
        import http.server, socketserver, ssl
        base_dir = os.path.dirname(SCRIPTS_DIR)
        pkg_dir = os.path.join(base_dir, "build", "packages")
        tls_dir = os.path.join(pkg_dir, "tls")
        crt, key = os.path.join(tls_dir, "server.crt"), os.path.join(tls_dir, "server.key")
        if ecdsa:
            # [CIERRE B-3] Hoja P-256 firmada por 'Portix EC CA': el servidor
            # firma CertificateVerify con ecdsa_secp256r1_sha256.
            crt, key = os.path.join(tls_dir, "ec-server.crt"), os.path.join(tls_dir, "ec-server.key")
        if untrusted:
            # Certificado autofirmado que NO esta en el almacen de Portix: el
            # cliente debe rechazarlo (prueba negativa de la cadena X.509).
            crt, key = os.path.join(tls_dir, "untrusted.crt"), os.path.join(tls_dir, "untrusted.key")
            if not os.path.exists(crt):
                import subprocess
                subprocess.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-sha256", "-days", "30",
                                "-subj", "/CN=10.0.2.2", "-addext", "subjectAltName=IP:10.0.2.2",
                                "-keyout", key, "-out", crt], capture_output=True)
        if not (os.path.exists(crt) and os.path.exists(key)):
            print(f"[HTTPS] AVISO: no existe {crt}; las pruebas https fallaran")
            return
        class Handler(http.server.SimpleHTTPRequestHandler):
            timeout = 60
            def __init__(self, *args, **kwargs):
                super().__init__(*args, directory=pkg_dir, **kwargs)
            def log_message(self, format, *args):
                pass
        try:
            ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
            ctx.minimum_version = ssl.TLSVersion.TLSv1_3
            ctx.load_cert_chain(crt, key)
            socketserver.TCPServer.allow_reuse_address = True
            class ThreadingServer(socketserver.ThreadingMixIn, socketserver.TCPServer):
                daemon_threads = True
            httpsd = ThreadingServer(("0.0.0.0", port), Handler)
            httpsd.socket = ctx.wrap_socket(httpsd.socket, server_side=True)
            threading.Thread(target=httpsd.serve_forever, daemon=True).start()
            self.httpsds.append(httpsd)
            if untrusted: self.httpsd_untrusted = httpsd
            else: self.httpsd = httpsd
            if self.verbose:
                print(f"[HTTPS] TLS 1.3 server running on port {port} serving {pkg_dir}")
        except Exception as e:
            print(f"[HTTPS] AVISO: no se pudo levantar el servidor TLS en :{port}: {e}")

    def start_tls_echo_server(self, port=8446):
        """[TLS-KEYUPDATE] `openssl s_server -tls1_3` real: el cliente de Portix
        le pide KeyUpdate; el runner escribe 'fin' en su stdin y el servidor lo
        envia cifrado con la clave YA rotada. Sin este proceso la prueba falla."""
        import subprocess
        if not self._seccion_activa(): return  # [--only] no dejar un s_server huerfano escuchando
        base_dir = os.path.dirname(SCRIPTS_DIR)
        tls_dir = os.path.join(base_dir, "build", "packages", "tls")
        crt, key = os.path.join(tls_dir, "ec-server.crt"), os.path.join(tls_dir, "ec-server.key")
        if not (os.path.exists(crt) and os.path.exists(key)):
            print(f"[TLS-ECO] AVISO: no existe {crt}; la prueba de KeyUpdate fallara"); return
        try:
            self.tls_echo = subprocess.Popen(["openssl", "s_server", "-accept", str(port), "-tls1_3", "-cert", crt, "-key", key, "-naccept", "1"],
                                             stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT)
            if self.verbose: print(f"[TLS-ECO] openssl s_server -tls1_3 en :{port}")
        except Exception as e:
            print(f"[TLS-ECO] AVISO: no se pudo lanzar openssl s_server: {e}")

    def tls_echo_send_fin(self, delay=4.0):
        """Tras `delay` s escribe 'fin' en el s_server (hilo), para que llegue al cliente con la clave rotada."""
        if not self._seccion_activa(): return
        def _go():
            time.sleep(delay)
            try:
                p = getattr(self, "tls_echo", None)
                if p and p.poll() is None:
                    p.stdin.write(b"fin\n"); p.stdin.flush()
            except Exception:
                pass
        threading.Thread(target=_go, daemon=True).start()

    def https_client_to_portix(self, port=18443, delay=2.5):
        """[HTTPD-TLS] Cliente TLS 1.3 de OpenSSL (Python ssl) desde el HOST
        contra el httpd de Portix via hostfwd: 1) handshake completo (firma
        ECDSA P-256 de Portix verificada contra 'Portix EC CA'), 2) segunda
        conexion REANUDADA con el ticket emitido por Portix; en ambas, el
        KeyUpdate iniciado por Portix se procesa y el cuerpo se descifra."""
        import ssl, socket
        self.https_portix_result = None
        if not self._seccion_activa(): return
        base_dir = os.path.dirname(SCRIPTS_DIR)
        cafile = os.path.join(base_dir, "build", "packages", "tls", "ec-ca.crt")
        self.https_portix_result = None
        def _go():
            time.sleep(delay)
            res = {"ok": False}
            try:
                ctx = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
                ctx.minimum_version = ssl.TLSVersion.TLSv1_3
                ctx.load_verify_locations(cafile)
                sess = None; out = []
                for i in range(2):
                    last = None
                    for intento in range(20):
                        try:
                            raw = socket.create_connection(("127.0.0.1", port), timeout=15)
                            break
                        except OSError as e:
                            last = e; time.sleep(0.5); raw = None
                    if raw is None: raise last
                    s_ = ctx.wrap_socket(raw, server_hostname="localhost", session=sess)
                    s_.sendall(b"GET /api/status HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")
                    data = b""
                    while True:
                        try:
                            ch = s_.recv(4096)
                        except ssl.SSLError:
                            break
                        if not ch: break
                        data += ch
                        if b"\r\n\r\n" in data:
                            hdr, _, body = data.partition(b"\r\n\r\n")
                            m = [l for l in hdr.split(b"\r\n") if l.lower().startswith(b"content-length:")]
                            if m and len(body) >= int(m[0].split(b":")[1]): break
                    # OpenSSL difiere la respuesta al KeyUpdate(update_requested)
                    # de Portix hasta la siguiente escritura: forzamos una.
                    try: s_.sendall(b"ACK-KEYUPDATE\r\n"); time.sleep(0.3)
                    except Exception: pass
                    out.append((s_.version(), s_.cipher()[0], s_.session_reused, data))
                    sess = s_.session
                    try: s_.close()
                    except Exception: pass
                    time.sleep(0.5)
                res = {"ok": True, "conns": out}
            except Exception as e:
                res = {"ok": False, "error": repr(e)}
            self.https_portix_result = res
        threading.Thread(target=_go, daemon=True).start()

    def s_client_to_portix(self, extra, label, port=18443, cafile="ec-ca.crt"):
        """`openssl s_client -tls1_3` real del host contra el httpd de Portix (HRR, P-256, mTLS)."""
        base_dir = os.path.dirname(SCRIPTS_DIR)
        T = os.path.join(base_dir, "build", "packages", "tls")
        cmd = ["openssl", "s_client", "-connect", f"127.0.0.1:{port}", "-tls1_3", "-CAfile", os.path.join(T, cafile), "-servername", "localhost", "-ign_eof"] + extra
        req = b"GET /api/status HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n"
        try:
            p = subprocess.run(cmd, input=req, capture_output=True, timeout=12)
            out = (p.stdout + p.stderr).decode("latin1")
        except subprocess.TimeoutExpired as e:
            out = ((e.stdout or b"") + (e.stderr or b"")).decode("latin1")
        except Exception as e:
            out = f"EXC {e!r}"
        self.s_client_results.append((label, out))

    def mtls_clients_to_portix(self, delay=2.5):
        """Hilo: 1) sin certificado (debe ser rechazado), 2) X448:X25519 → HRR + cert, 3) P-256 + cert."""
        if not self._seccion_activa(): return  # [2.1.1] sección omitida: sin clientes contra el invitado
        base_dir = os.path.dirname(SCRIPTS_DIR)
        T = os.path.join(base_dir, "build", "packages", "tls")
        cert = ["-cert", os.path.join(T, "client.crt"), "-key", os.path.join(T, "client.key")]
        self.s_client_results = []
        def _go():
            time.sleep(delay)
            self.s_client_to_portix([], "sin-cert"); time.sleep(0.5)
            self.s_client_to_portix(["-groups", "X448:X25519"] + cert, "hrr"); time.sleep(0.5)
            self.s_client_to_portix(["-groups", "P-256"] + cert, "p256")
        threading.Thread(target=_go, daemon=True).start()

    def start_dns6_server(self):
        """[IPv6] Resolutor DNS real en [::1]:53 (scripts/dns6_server.py, con sudo) y
        'nameserver ::1' en /etc/resolv.conf para que slirp reenvíe allí las consultas
        que Portix envía por UDP/IPv6 a fec0::3. Debe llamarse ANTES de arrancar QEMU."""
        base_dir = os.path.dirname(SCRIPTS_DIR)
        script = os.path.join(base_dir, "scripts", "dns6_server.py")
        try:
            with open("/etc/resolv.conf") as f: conf = f.read()
            if "nameserver ::1" not in conf:
                subprocess.run(["sudo", "-n", "sh", "-c", "printf '\\nnameserver ::1\\n' >> /etc/resolv.conf"], check=False, capture_output=True)
            # Grupo exclusivo: se detendrá únicamente el DNS que inició esta pasada.
            self.dns6 = subprocess.Popen(["sudo", "-n", sys.executable, script], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT, start_new_session=True)
            time.sleep(0.5)
        except Exception as e:
            print(f"[DNS6] AVISO: no se pudo lanzar el resolutor IPv6 de pruebas: {e}")

    def start_mtls_echo_server(self, port=8447, naccept=2):
        """`openssl s_server -Verify 1 -www`: exige certificado de cliente firmado por 'Portix EC CA'."""
        if not self._seccion_activa():
            return
        base_dir = os.path.dirname(SCRIPTS_DIR)
        T = os.path.join(base_dir, "build", "packages", "tls")
        try:
            self.mtls_srv = subprocess.Popen(["openssl", "s_server", "-accept", str(port), "-tls1_3", "-cert", os.path.join(T, "ec-server.crt"), "-key", os.path.join(T, "ec-server.key"),
                                              "-Verify", "1", "-CAfile", os.path.join(T, "ec-ca.crt"), "-www", "-naccept", str(naccept)], stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.STDOUT)
            self.mtls_servers.append(self.mtls_srv)
        except Exception as e:
            print(f"[mTLS] AVISO: no se pudo lanzar openssl s_server -Verify: {e}")
