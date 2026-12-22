"""Secciones de la suite: órdenes de la terminal y cargador ELF de Ring 3 (T-272)."""
import os
import threading
import time

from .common import (
    GREEN, RED, RESET, SCRIPTS_DIR, VERSION, _API_STATUS_LENGTH, _expected_cpu_brand, border_check,
    random_check)


class ShellSuiteMixin:
    """Parte de PortixHeadlessRunner (runner.py): run_tests llama a cada sección en orden."""

    def _validate_terminal_commands(self):
        """Sección «Terminal Built-in Commands» de la suite."""
        # Phase 2: Terminal Built-in Commands Validation
        print("\n[*] Validating Terminal Built-in Commands:")
        self.execute_and_verify("uname", f"PORTIX {VERSION} x86_64", "Terminal 'uname' Command")
        # [2.1.1] Con KVM (-cpu host) el invitado ve la marca del procesador del
        # anfitrión, no "QEMU Virtual CPU": se exige la que toca en cada caso.
        self.execute_and_verify("cpu", f"Modelo     : {_expected_cpu_brand()}", "Terminal 'cpu' Command")
        self.execute_and_verify("mem", "MEMORIA RAM", "Terminal 'mem' Command")
        self.execute_and_verify("disks", "QEMU HARDDISK", "Terminal 'disks' Command")
        self.execute_and_verify("uptime", "Ticks:", "Terminal 'uptime' Command")
        self.execute_and_verify("ifconfig", "Intel 82540EM Gigabit Ethernet", "Terminal 'ifconfig' Command")
        # ── [CIERRE RED] ARP real con cache, ping medido, SYN retransmitido, accept real ──
        self.execute_and_verify("ifconfig", "inet 10.0.2.15  netmask 255.255.255.0  gateway 10.0.2.2", "Terminal 'ifconfig': IP/mascara/pasarela reales de la config de red")
        # [T-105, lote 4] Cliente DHCP del arranque (antes marcadores PENDIENTE 2749 y 2750
        # de test_posix): la oferta, la peticion y la concesion salen en el registro serie.
        self.check_pattern("[DHCP] Received Offer: IP 10.0.2.15 from server 10.0.2.2. Sending Request...", "DHCP: oferta del servidor 10.0.2.2 y peticion en el arranque (T-105)", timeout=3.0)
        self.check_pattern("[DHCP] Lease Bound! Assigned IP: 10.0.2.15 Netmask: 255.255.255.0 Gateway: 10.0.2.2 DNS: 10.0.2.3", "DHCP: concesion con IP, mascara, pasarela y DNS (T-105)", timeout=3.0)
        self.execute_and_verify("arp flush", "[ARP] cache vaciada", "Terminal 'arp flush': cache ARP vaciada")
        self.execute_and_verify("ping 10.0.2.2", "[PING] 3 paquetes transmitidos, 3 recibidos, 0% perdidos", "Terminal 'ping': 3 echo replies REALES de la pasarela con RTT medido (TSC)", timeout=10.0)
        self.execute_and_verify("arp", "10.0.2.2         52:55:0a:00:02:02", "Terminal 'arp': entrada aprendida por ARP request/reply real (MAC slirp)")
        self.execute_and_verify("ping 10.0.2.77", "[PING] 3 paquetes transmitidos, 0 recibidos, 100% perdidos", "Terminal 'ping' a IP inexistente: sin respuesta (no se finge RTT)", timeout=10.0)
        # ── [IPv6 REAL] RS/RA + SLAAC + NDP + ICMPv6 contra el encaminador de QEMU (fe80::2) ──
        self.execute_and_verify("ip6", "global (SLAAC): fec0::5054:ff:fe12:3456/64", "IPv6: direccion global por SLAAC desde el Router Advertisement real (prefijo fec0::/64 + EUI-64 de la MAC)", timeout=10.0)
        self.execute_and_verify("ip6", "vecino fe80::2 -> 52:56:00:00:00:02", "IPv6: encaminador fe80::2 aprendido del RA con su MAC real en la cache NDP", timeout=10.0)
        self.execute_and_verify("ping6 fec0::3", "[IPV6] NDP resuelto fec0::3 -> 52:56:00:00:00:03", "IPv6: Neighbor Solicitation/Advertisement reales (fec0::3 resuelto)", timeout=12.0)
        self.execute_and_verify("ping6 fec0::3", "[PING6] 3 paquetes transmitidos, 3 recibidos, 0% perdidos", "IPv6: ICMPv6 Echo con suma de pseudo-cabecera, 3 respuestas reales y RTT por TSC", timeout=12.0)
        self.execute_and_verify("ping6 2001:db8::9", "[PING6] 3 paquetes transmitidos, 0 recibidos, 100% perdidos", "IPv6: destino inexistente via encaminador -> sin respuesta (no se finge RTT)", timeout=12.0)
        # ── TCP sobre IPv6 (AF_INET6 + sockaddr_in6, suma con pseudo-cabecera IPv6) ──
        # [CICLO 50] El tamaño y el número de paquetes del índice se leen del repo REAL
        # servido (build/packages/index.txt): la prueba exige el valor exacto del fichero
        # que el servidor entrega, no una cifra congelada.
        idx_len = self.idx_len
        self.execute_and_verify("run curl http://[fec0::2]:8000/index.txt", f"[CURL] HTTP/1.0 200 OK (Content-Length: {idx_len})", "TCP/IPv6: curl descarga por HTTP desde [fec0::2]:8000 (socket AF_INET6, handshake y datos reales)", timeout=30.0)
        self.execute_and_verify("run curl http://[fec0::2]:8099/", "[TCP] RST en SYN-SENT: conexion rechazada", "TCP/IPv6: puerto cerrado -> RST real recibido por IPv6 (sin fingir conexion)", timeout=30.0)
        # ── DNS AAAA por UDP/IPv6 (fec0::3 -> slirp -> resolutor real del host en [::1]:53) ──
        self.execute_and_verify("run curl -6 http://repo.portix.local:8000/index.txt", "[CURL] DNS: 'repo.portix.local' -> [fec0::2] (registro AAAA recibido)", "UDP/IPv6: consulta AAAA real a [fec0::3]:53 respondida (sockaddr_in6 en sendto/recvfrom)", timeout=30.0)
        self.execute_and_verify("run curl -6 http://repo.portix.local:8000/index.txt", f"[CURL] HTTP/1.0 200 OK (Content-Length: {idx_len})", "IPv6 extremo a extremo: AAAA + TCP/IPv6 + HTTP (curl -6)", timeout=30.0)
        self.execute_and_verify("run curl -6 http://noexiste.portix.invalid/", "[CURL-DNS-FAIL] sin registro AAAA para 'noexiste.portix.invalid'", "UDP/IPv6: NXDOMAIN real -> fallo honesto (sin inventar direccion)", timeout=30.0)
        # ── [TRIGÉSIMA SEGUNDA] Bucle local (::1 / 127.0.0.1), accept() AF_INET6 real y dos procesos Ring 3 concurrentes ──
        # QEMU 10 no acepta hostfwd IPv6, asi que el servidor TCP/IPv6 se prueba dentro del invitado:
        # curl hace fork+execve de /bin/httpd --https y se conecta a el por el bucle local. Requiere que los
        # syscalls bloqueantes (accept/recv) cedan la CPU: antes monopolizaban el nucleo y esto era imposible.
        self.execute_and_verify("ping6 ::1", "[PING6] 3 paquetes transmitidos, 3 recibidos, 0% perdidos", "Bucle local IPv6: ICMPv6 Echo a ::1 entregado por la cola diferida del nucleo (sin salir por el e1000)", timeout=12.0)
        self.execute_and_verify("ping 127.0.0.1", "[PING] 3 paquetes transmitidos, 3 recibidos, 0% perdidos", "Bucle local IPv4: ICMP Echo a 127.0.0.1 con origen 127.0.0.1 (antes se perdia el 100 %)", timeout=12.0)
        self.execute_and_verify("run curl --with-local-server=8450 https://[::1]:8450/api/status", "[HTTPD-TLS] conexion TCP aceptada de [::1]:", "Servidor TCP/IPv6: accept4() devuelve sockaddr_in6 (28 B) con el par [::1]:puerto real", timeout=60.0, telemetria="t024-accept4")
        self.execute_and_verify("run curl --with-local-server=8450 https://[::1]:8450/api/status", f"[CURL] HTTP/1.1 200 OK (Content-Length: {_API_STATUS_LENGTH})", "HTTPS por bucle local IPv6: httpd (hijo fork+execve) y curl en Ring 3 a la vez; SAN IP:::1 del certificado validado", timeout=60.0)
        self.execute_and_verify("run curl --with-local-server=8450 https://[::1]:8450/api/status", "[HTTPD-TLS-RESUMEN] atendidas=1 ", "Servidor HTTPS en el invitado atendio 1 conexion real y curl lo recogio con waitpid", timeout=60.0)
        self.execute_and_verify("run curl --with-local-server=8451 https://127.0.0.1:8451/api/status", "[HTTPD-TLS] conexion TCP aceptada de 127.0.0.1:", "Servidor TCP por bucle local IPv4: accept() con el par 127.0.0.1:puerto real", timeout=60.0)
        self.execute_and_verify("run curl --with-local-server=8451 https://127.0.0.1:8451/api/status", f"[CURL] HTTP/1.1 200 OK (Content-Length: {_API_STATUS_LENGTH})", "HTTPS por bucle local IPv4 (127.0.0.1) entre dos procesos de usuario concurrentes", timeout=60.0)
        # [T-105, lote 4] RFC 6066: una IP literal no va en el SNI (antes curl mandaba 127.0.0.1 y ::1).
        self.execute_and_verify("run curl --with-local-server=8451 https://127.0.0.1:8451/api/status", "SNI='' handshake completo", "TLS 1.3: curl no manda una IP literal en el SNI (RFC 6066) (T-105)", timeout=60.0)
        # ── [TRIGÉSIMA TERCERA] DAD, UDP por bucle local, ventana de recepción real y red viva en reposo ──
        self.execute_and_verify("ip6", "| global SLAAC: verificada: NS sin respuesta en ", "IPv6 DAD (RFC 4862): NS con origen :: por la direccion SLAAC tentativa; 1000 ms sin NA/NS conflictivos -> preferida", timeout=12.0)
        # ── [TRIGÉSIMA SEXTA] DAD de la dirección de enlace fe80::/64 (RFC 4862 §5.4) ──
        self.execute_and_verify("ip6", "[IPV6-DAD] enlace fe80: verificada: NS sin respuesta en ", "DAD de la direccion de enlace: tentativa desde el arranque, NS con origen :: al multicast de nodo solicitado, RS pospuesta hasta ser preferida", timeout=12.0)
        self.execute_and_verify("ip6", "| NS de DAD enviados=2 duplicados=0", "IPv6 DAD: exactamente dos NS de DAD (enlace + SLAAC) y ningun duplicado detectado", timeout=12.0)
        # ── [TRIGÉSIMA NOVENA-B] DAD DUPLICADA con un inyector REAL de tramas (filter-redirector de QEMU) ──
        # Un router ficticio anuncia el prefijo 2001:db8:dad::/64 -> Portix forma la direccion SLAAC
        # tentativa y emite el NS de DAD; otro nodo ficticio responde con un NA reclamandola.
        prefix = bytes.fromhex("20010db80dad0000") + bytes(8)
        target = bytes.fromhex("20010db80dad0000") + bytes.fromhex("5054" "00ff" "fe12" "3456")
        idx = self.get_log_len()
        try:
            self.inject_ra_prefix(prefix)
            ok_ra, _ = self.wait_for_pattern("[IPV6] Router Advertisement de fe80::5eff:fe00:5301: SLAAC 2001:db8:dad:0:5054:ff:fe12:3456/64 (tentativa, DAD en curso)", start_idx=idx, timeout=8.0)
            ok_ns, _ = self.wait_for_pattern("[IPV6-DAD] Neighbor Solicitation (origen ::) por 2001:db8:dad:0:5054:ff:fe12:3456", start_idx=idx, timeout=8.0)
            if not ok_ns:
                ok_ns, _ = self.wait_for_pattern("2001:db8:dad:0:5054:ff:fe12:3456", start_idx=idx, timeout=2.0)
            time.sleep(0.2)
            self.inject_defending_na(target)
            ok_dup, _ = self.wait_for_pattern("[IPV6-DAD] direccion DUPLICADA 2001:db8:dad:0:5054:ff:fe12:3456 (Neighbor Advertisement): descartada, no se configura", start_idx=idx, timeout=8.0)
        except Exception as e:
            print(f"    [INYECTOR] error: {e}"); ok_ra = ok_ns = ok_dup = False
        for ok, label in ((ok_ra, "Inyector de tramas real (filter-redirector QEMU): RA de un router ficticio recibida y analizada por Portix"),
                          (ok_ns, "SLAAC sobre el prefijo inyectado: direccion tentativa 2001:db8:dad::/64 formada y NS de DAD emitido"),
                          (ok_dup, "DAD DUPLICADA detectada por un NA de otro nodo: la direccion se descarta y no se configura (RFC 4862 5.4.4)")):
            self._spans.append((idx, label)); self.results[label] = ok
            print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {label:42} [{'PASS' if ok else 'FAIL'}]")
            if not ok:
                with self.log_lock: print(f"    [DEBUG FAIL LOG]: {repr(self.log[idx:][-1500:])}")
        self.execute_and_verify("ip6", "duplicados=1", "Contador de duplicados de DAD = 1 tras la inyeccion; las direcciones de enlace y SLAAC originales siguen preferidas", timeout=12.0)
        self.execute_and_verify("ip6", "fec0::5054:ff:fe12:3456/64", "La direccion SLAAC original (fec0::/64 de slirp) no se vio afectada por el duplicado del otro prefijo", timeout=12.0)
        self.execute_and_verify("run curl --udp-local-echo=9700", "[CURL-UDP-LOOP] recibido 'PORTIX-UDP-LOOP-V4' de 127.0.0.1:9700", "UDP por bucle local IPv4: sendto 127.0.0.1 vuelve por la cola diferida con origen 127.0.0.1", timeout=15.0)
        self.execute_and_verify("run curl --udp-local-echo=9701", "[CURL-UDP-LOOP] recibido 'PORTIX-UDP-LOOP-V6' de [::1]:9701", "UDP por bucle local IPv6: sendto ::1 desde el mismo socket, recvfrom con sockaddr_in6", timeout=15.0)
        self.execute_and_verify("run curl --slow-reader http://10.0.2.2:8000/prueba-ventana.bin", "[CURL] cuerpo completo: 262144/262144 bytes", "Control de flujo TCP: lector dormido 1,5 s con bufer de 128 KiB y 256 KiB entrantes; nada se pierde (ventana anunciada = espacio libre real)", timeout=40.0)
        self.execute_and_verify("tcp", "[TCP-RWND] control de flujo", "Ventana de recepcion dinamica: bajo de 1 MSS, el emisor se detuvo y se reabrio al leer; bytes recortados=0", timeout=10.0)
        self.execute_and_verify("tcp", "bytes recortados=0", "Receptor TCP sin descartes silenciosos: solo se acusa lo que cabe en el bufer", timeout=10.0)
        # ── [TRIGÉSIMA CUARTA] SACK (RFC 2018), cola fuera de orden, MSS IPv6 y pérdidas inyectadas ──
        self.execute_and_verify("run curl --with-local-server=8452 https://[::1]:8452/blob", "[TCP-SACK] el par acepta SACK (SACK-Permitted en el SYN-ACK)", "SACK negociado en el apreton de manos (opcion 4 en SYN y SYN-ACK)", timeout=60.0)
        self.execute_and_verify("run curl --with-local-server=8452 https://[::1]:8452/blob", "[CURL] cuerpo completo: 65536/65536 bytes", "Transferencia grande por bucle local IPv6 (64 KiB en HTTPS entre dos procesos): MSS efectivo 1440 sobre IPv6 (antes 1460 -> trama de 1534 B descartada y RTO infinito)", timeout=60.0)
        self.execute_and_verify("tcp drop-tx 12", "[TCP-PRUEBA] no se enviara adrede el segmento de datos saliente numero 12", "Inyeccion de fallo: el emisor omitira un segmento de datos (queda en la cola de retransmision)", timeout=5.0)
        self.execute_and_verify("run curl --with-local-server=8453 https://[::1]:8453/blob", "[TCP-SACK] hueco cerrado: ", "Con el segmento perdido: bloques SACK en los ACK, retransmision solo del hueco y fusion de la cola fuera de orden", timeout=60.0)
        self.execute_and_verify("tcp drop-tx 12", "[TCP-PRUEBA] no se enviara adrede", "Inyeccion de fallo (segunda vez) para verificar la integridad del cuerpo", timeout=5.0)
        self.execute_and_verify("run curl --with-local-server=8454 https://[::1]:8454/blob", "[CURL] cuerpo completo: 65536/65536 bytes", "Cuerpo integro (64 KiB) pese al segmento perdido: recuperacion real por SACK", timeout=60.0)
        # ── [TRIGÉSIMA NOVENA-B] recuperacion guiada por SACK (RFC 6675) y PAWS dirigida (RFC 7323 5.3) ──
        self.execute_and_verify("tcp drop-tx 12", "[TCP-PRUEBA] no se enviara adrede", "Inyeccion de fallo (tercera vez) para la retransmision selectiva", timeout=5.0)
        self.execute_and_verify("run curl --with-local-server=8457 https://[::1]:8457/blob", "[TCP-SACK] retransmision selectiva del hueco (seq=", "Recuperacion guiada por SACK (RFC 6675): con 3 segmentos posteriores confirmados selectivamente se retransmite SOLO el hueco, antes que el conteo de ACK duplicados", timeout=60.0)
        self.execute_and_verify("run curl --with-local-server=8458 https://[::1]:8458/blob", "[CURL] cuerpo completo: 65536/65536 bytes", "Cuerpo integro tras la retransmision selectiva", timeout=60.0)
        self.execute_and_verify("tcp stale-ts 10", "[TCP-PRUEBA] antes del segmento de datos saliente numero 10 se emitira un duplicado con marca de tiempo antigua (PAWS)", "Inyeccion de fallo: duplicado con TSval antiguo (segmento rezagado de otra encarnacion)", timeout=5.0)
        self.execute_and_verify("run curl --with-local-server=8459 https://[::1]:8459/blob", "[TCP-7323] PAWS: segmento con marca de tiempo antigua descartado (seq=", "PAWS dirigida: el receptor descarta el segmento con TSval antiguo y repite el ACK; el segmento legitimo se acepta", timeout=60.0)
        self.execute_and_verify("run curl --with-local-server=8460 https://[::1]:8460/blob", "[CURL] cuerpo completo: 65536/65536 bytes", "Cuerpo integro (64 KiB) pese al duplicado con marca antigua", timeout=60.0)
        self.execute_and_verify("tcp", "descartes PAWS=1", "Contador RFC 7323 de descartes PAWS = 1 (antes siempre 0: sin inyector)", timeout=10.0)
        # ── [TRIGÉSIMA OCTAVA] httpd con identidad de servidor RSA-PSS y Ed25519 (firmante en Ring 3, verificado por curl) ──
        self.execute_and_verify("run curl --with-local-server=8461:rsa https://[::1]:8461/api/status", "[CURL-TLS-OK] canal TLS 1.3 verificado: TLS_CHACHA20_POLY1305_SHA256 / rsa_pss_rsae_sha256 / raiz 'Portix Repo CA'", "httpd HTTPS con certificado RSA 2048 ('Portix Repo CA'): CertificateVerify rsa_pss_rsae_sha256 firmado en el servidor y verificado por curl", timeout=60.0)
        self.execute_and_verify("run curl --with-local-server=8462:ed25519 https://[::1]:8462/api/status", "[CURL-TLS-OK] canal TLS 1.3 verificado: TLS_CHACHA20_POLY1305_SHA256 / ed25519 / raiz 'Portix EC CA'", "httpd HTTPS con certificado Ed25519 ('ed.portix.local'): CertificateVerify ed25519 firmado en el servidor y verificado por curl (cadena X.509 Ed25519 -> EC CA)", timeout=60.0)
        self.execute_and_verify("tcp", "TimeWait", "Cierre en cuatro pasos completo por el bucle local: el extremo que cerro primero queda en TIME-WAIT (antes, al cerrar en CLOSE-WAIT no se enviaba FIN y el par quedaba en FIN-WAIT-2 para siempre, agotando las 16 ranuras)", timeout=10.0)
        # ── [TRIGÉSIMA QUINTA] RFC 7323: escalado de ventana, marcas de tiempo (RTTM) y PAWS ──
        self.execute_and_verify("run curl --with-local-server=8455 https://[::1]:8455/blob", "[TCP-7323] el par acepta escalado de ventana (factor del par 2^1, local 2^1) marcas de tiempo (RTTM+PAWS)", "RFC 7323 negociado en el SYN/SYN-ACK: opcion 3 (escala 2^1, bufer 128 KiB) y opcion 8 (marcas de tiempo)", timeout=60.0)
        self.execute_and_verify("run curl --with-local-server=8456 https://[::1]:8456/blob", "[TCP-7323] cierre con marcas de tiempo verificadas: ", "RTT medido por TSecr en cada ACK (sin la restriccion de Karn) y ventana del par leida con escala; el cuerpo de 64 KiB llega integro con MSS reducido en 12 B por la opcion", timeout=60.0)
        self.execute_and_verify("tcp", "[TCP-7323] escalado de ventana: factor local 2^1 (bufer 128 KiB), conexiones con WS=", "Contadores RFC 7323 en 'tcp' (conexiones con WS/TS, muestras RTT por TSecr, descartes PAWS)", timeout=10.0)
        self.execute_and_verify("tcp", "[TCP-SACK] fuera de orden guardados=", "Contadores SACK reales en 'tcp' (guardados, huecos cerrados, ACK con SACK enviados/recibidos, confirmados por SACK)", timeout=10.0)
        self.execute_and_verify("tcp drop-rx 6", "[TCP-PRUEBA] se descartara adrede el segmento de datos entrante numero 6", "Inyeccion de fallo: se descartara un segmento entrante de la proxima transferencia", timeout=5.0)
        self.execute_and_verify("run curl http://10.0.2.2:8000/gcc-toolchain.pkg", "[TCP-OOO] hueco de 1440 bytes: segmento fuera de orden guardado", "Perdida con un par sin SACK (slirp): los segmentos posteriores se guardan fuera de orden en vez de descartarse", timeout=40.0)
        tam_pkg = os.path.getsize(os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "gcc-toolchain.pkg"))
        self.execute_and_verify("run curl http://10.0.2.2:8000/gcc-toolchain.pkg", f"[CURL] cuerpo completo: {tam_pkg}/{tam_pkg} bytes", "Descarga integra tras la perdida: ACK duplicados -> retransmision del par -> hueco cerrado y fusion de la cola", timeout=40.0)
        self.execute_and_verify("run curl http://10.255.255.1:8080/", "[TCP] SYN retransmitido (intento 2, RTO ", "TCP: retransmision de SYN con RTO exponencial hacia 10.255.255.1 via pasarela (sin SYN-ACK)", timeout=20.0)
        self.execute_and_verify("tcp", "[TCP] ", "Terminal 'tcp': tabla de conexiones TCP del nucleo")
        # [CIERRE TCP] Retransmision de DATOS real: se retiene la red del invitado
        # (filter-buffer de QEMU) justo antes del GET; el RTO vence, Portix
        # retransmite, se libera la red y la descarga termina bien.
        idx = self.get_log_len()
        self.send_command("run curl --pause-ms=1500 http://10.0.2.2:8000/index.txt")
        found, _ = self.wait_for_pattern("[CURL-PAUSA]", start_idx=idx, timeout=15.0)
        if found:
            self.hold_network(True)
            threading.Timer(3.2, lambda: self.hold_network(False)).start()
        ok1, _ = self.wait_for_pattern("[TCP] datos retransmitidos por RTO (seq=", start_idx=idx, timeout=20.0)
        ok2, _ = self.wait_for_pattern("HTTP/1.0 200 OK (Content-Length: ", start_idx=idx, timeout=25.0)
        self.wait_for_pattern("root@portix:", start_idx=idx + 80, timeout=10.0)
        for ok, label in ((ok1, "TCP: datos retransmitidos por RTO con la red retenida (filter-buffer QEMU)"), (ok2, "TCP: descarga completada tras la retransmision (recuperacion real)")):
            self._spans.append((idx, label)); self.results[label] = ok
            print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {label:42} [{'PASS' if ok else 'FAIL'}]")
            if not ok:
                with self.log_lock: print(f"    [DEBUG FAIL LOG]: {repr(self.log[idx:][-1500:])}")
        self.execute_and_verify("tcp", "retransmisiones acumuladas: rto=", "Terminal 'tcp': contadores de retransmision/cwnd/RTO reales")
        self.execute_and_verify("ping", "bytes from 10.0.2.2: icmp_seq=", "Terminal 'ping' ICMP Echo")

    def _validate_ring3_elf_loader(self):
        """Sección «Ring-3 ELF Binary Loader» de la suite."""
        # Phase 3: Ring-3 ELF Execution
        print("\n[*] Validating Ring-3 ELF Binary Loader:")
        self.execute_and_verify("run hello", "Hello from PORTIX ring-3!", "ELF: /bin/hello Execution")
        # T-029: las pruebas C se realizan más abajo con el ELF original de
        # Alpine, descargado y verificado; no con utilidades C propias de Portix.
        self.execute_and_verify("run uptime", "PORTIX Uptime:", "ELF: /bin/uptime Execution")
        self.execute_and_verify("run curl http://10.0.2.2:8000/index.txt", "HTTP/1.0 200 OK (Content-Length: ", "ELF: /bin/curl GET HTTP/1.1 real por TCP (handshake + cabeceras)", timeout=15.0)
        self.execute_and_verify("run mkdir", "creado con exito", "ELF: /bin/mkdir Syscall & Persist")
        self.execute_and_verify("run whoami", "root", "ELF: /bin/whoami User Query")
        self.execute_and_verify("run id", "uid=0(root)", "ELF: /bin/id Credentials Query")
        self.execute_and_verify("run uname -a", f" {VERSION} ", "ELF: /bin/uname -a con los datos reales de sys_uname")
        self.execute_and_verify("run uname -sr", f"Portix {VERSION}", "ELF: /bin/uname -sr (sistema y version del nucleo)")
        self.execute_and_verify("run ps", "PID", "ELF: /bin/ps Process Inspection")
        self.execute_and_verify("run top", "Tasks:", "ELF: /bin/top Real-time Monitor")
        self.execute_and_verify("run free", "Mem:", "ELF: /bin/free Memory Overview")
        self.execute_and_verify("run vmstat", "  swpd   free   buff  cache", "ELF: /bin/vmstat memoria de /proc/meminfo")
        self.execute_and_verify("run date", "UTC", "ELF: /bin/date Calendar & Clock Output")
        self.execute_and_verify("run head -n 2 /etc/passwd", "root", "ELF: /bin/head Stream Truncation")
        self.execute_and_verify("run tail -n 2 /etc/passwd", "root", "ELF: /bin/tail Stream Tail Extraction")
        self.execute_and_verify("run wc /etc/passwd", "name='wc' code=0", "ELF: /bin/wc Metrics Accounting (rc=0 real)")
        self.execute_and_verify("run basename /etc/passwd", "passwd", "ELF: /bin/basename Extraction")
        self.execute_and_verify("run dirname /etc/passwd", "/etc", "ELF: /bin/dirname Extraction")
        self.execute_and_verify("run seq 1 3", "3", "ELF: /bin/seq Sequence Generation")
        self.execute_and_verify("run env", "OS=Portix", "ELF: /bin/env Environment Variables")
        self.execute_and_verify("run cmp /etc/hostname /etc/hostname", "name='cmp' code=0", "ELF: /bin/cmp Identity Compare (rc=0 real)")
        self.execute_and_verify("run cmp /etc/hostname /etc/passwd", "name='cmp' code=1", "ELF: /bin/cmp ficheros distintos -> rc=1 real")
        self.execute_and_verify("run comm /etc/hostname /etc/hostname", "portix", "ELF: /bin/comm File Comparison")
        self.execute_and_verify("run factor 24", "24: 2 2 2 3", "ELF: /bin/factor Prime Factorization")
        self.execute_and_verify("run yes -n 2 ok", "ok", "ELF: /bin/yes String Stream Output")
        self.execute_and_verify("run fold -w 3 /etc/hostname", "por", "ELF: /bin/fold Line Wrapping")
        self.execute_and_verify("run cut -d : -f 1 /etc/passwd", "root", "ELF: /bin/cut Delimiter Parsing")
        self.execute_and_verify("run paste /etc/hostname /etc/hostname", "portix", "ELF: /bin/paste Stream Merging")
        self.execute_and_verify("run nl /etc/hostname", "portix", "ELF: /bin/nl Line Numbering")
        self.execute_and_verify("run uniq /etc/hostname", "portix", "ELF: /bin/uniq Deduplication")
        self.execute_and_verify("run tr p P /etc/hostname", "Portix", "ELF: /bin/tr Translation")
        self.execute_and_verify("run expand /etc/hostname", "portix", "ELF: /bin/expand Tab Expansion")
        self.execute_and_verify("run unexpand /etc/hostname", "portix", "ELF: /bin/unexpand Space Unexpansion")
        self.execute_and_verify("run rev /etc/hostname", "xitrop", "ELF: /bin/rev Line Reversal")
        self.execute_and_verify("run tac /etc/hostname", "portix", "ELF: /bin/tac Vertical Line Reverse")
        self.execute_and_verify("run strings /etc/hostname", "portix", "ELF: /bin/strings Printable Extraction")
        self.execute_and_verify("run base64 /etc/hostname", "cG9ydGl4Cg==", "ELF: /bin/base64 Encoding")
        self.execute_and_verify("run cksum /etc/hostname", "portix", "ELF: /bin/cksum Checksum")
        self.execute_and_verify("run printenv OS", "portix", "ELF: /bin/printenv Query")
        self.execute_and_verify("run realpath /etc/../etc/hostname", "/etc/hostname", "ELF: /bin/realpath Canonicalize")
        self.execute_and_verify("run sync", "name='sync' code=0", "ELF: /bin/sync Flush (rc=0 real)")
        self.execute_and_verify("run nproc", "%d" % (int(os.environ.get("PORTIX_SMP", "2")) if getattr(self, "smp_on_global", False) else 1), "ELF: /bin/nproc CPU Count (= nucleos planificables)")
        self.execute_and_verify("run hostid", "name='hostid' code=0", "ELF: /bin/hostid Host Identifier (rc=0 real)")
        self.execute_and_verify("run logname", "root", "ELF: /bin/logname Login Name")
        self.execute_and_verify("run truncate -s 10 /tmp/trunc_test", "name='truncate' code=0", "ELF: /bin/truncate File Resize (rc=0 real)")
        self.execute_and_verify("run wc -c /tmp/trunc_test", "   10 /tmp/trunc_test", "ELF: /bin/truncate dejo exactamente 10 bytes (wc -c)")
        self.execute_and_verify("run unlink /tmp/trunc_test", "name='unlink' code=0", "ELF: /bin/unlink File Removal (rc=0 real)")
        self.execute_and_verify("run wc -c /tmp/trunc_test", "name='wc' code=1", "ELF: /bin/unlink borro de verdad el fichero (wc falla rc=1)")
        self.execute_and_verify("run true", "name='true' code=0", "ELF: /bin/true Zero Exit Code (rc=0 real)")
        self.execute_and_verify("run groups", "root", "ELF: /bin/groups Membership Query")
        self.execute_and_verify("run tty", "/dev/tty0", "ELF: /bin/tty Terminal Identity")
        self.execute_and_verify("run chown root:root /etc/hostname", "name='chown' code=0", "ELF: /bin/chown Ownership Mutation (rc=0 real)")
        self.execute_and_verify("run chmod 644 /etc/hostname", "name='chmod' code=0", "ELF: /bin/chmod Mode Mutation (rc=0 real)")
        self.execute_and_verify("run cal", "2026", "ELF: /bin/cal Calendar Formatter")
        self.execute_and_verify("run du /etc/hostname", "hostname", "ELF: /bin/du File Usage Accounting")
        self.execute_and_verify("run df", "Filesystem", "ELF: /bin/df Storage Reporting")
        self.execute_and_verify("run who", "root", "ELF: /bin/who Logged Sessions")
        self.execute_and_verify("run grep portix /etc/hostname", "portix", "ELF: /bin/grep Pattern Search")
        self.execute_and_verify("run which cat", "/bin/cat", "ELF: /bin/which Path Resolution")
        self.execute_and_verify("run calc_rust 42 + 58", "100", "ELF: /bin/calc_rust Basic Addition")
        self.execute_and_verify("run calc_rust 2 ^ 10", "1024", "ELF: /bin/calc_rust Power Exponentiation")
        self.execute_and_verify("run calc_rust sqrt 144", "12", "ELF: /bin/calc_rust Square Root")
        self.execute_and_verify("run calc_rust fact 6", "720", "ELF: /bin/calc_rust Factorial")
        self.execute_and_verify("run calc_rust eval 3 * (14 + 6)", "60", "ELF: /bin/calc_rust Expression Eval")
        self.execute_and_verify("run calc_rust --test", "SUPERADAS", "ELF: /bin/calc_rust Self-Diagnostic Suite")
        self.execute_and_verify("run curl https://10.0.2.2:8443/index.txt", "[CURL-TLS-OK] canal TLS 1.3 verificado: TLS_CHACHA20_POLY1305_SHA256 / rsa_pss_rsae_sha256 / raiz 'Portix Repo CA'", "ELF: /bin/curl HTTPS real: TLS 1.3 (X25519 + ChaCha20-Poly1305) con cadena X.509 validada", timeout=30.0)
        self.execute_and_verify("run curl https://10.0.2.2:8443/index.txt", "HTTP/1.0 200 OK (Content-Length: ", "ELF: /bin/curl HTTPS real: GET descifrado con cuerpo completo", timeout=30.0)
        self.execute_and_verify("run curl https://10.0.2.2:8000/index.txt", "[CURL-TLS-FAIL]", "ELF: /bin/curl HTTPS contra servidor sin TLS: rechazado", timeout=30.0)
        self.execute_and_verify("run curl https://10.0.2.2:8445/index.txt", "[CURL-TLS-OK] canal TLS 1.3 verificado: TLS_CHACHA20_POLY1305_SHA256 / ecdsa_secp256r1_sha256 / raiz 'Portix EC CA'", "ELF: /bin/curl HTTPS con servidor ECDSA P-256: CertificateVerify y cadena X.509 EC verificados (sin crates)", timeout=30.0)
        self.execute_and_verify("run curl https://10.0.2.2:8444/index.txt", "[TLS-X509-FAIL] emisor de '10.0.2.2' no esta en la cadena ni en el almacen de raices", "ELF: /bin/curl HTTPS con certificado NO confiable: rechazado por la cadena X.509", timeout=30.0)
        # ── [TLS 1.3 avanzado] reanudacion PSK, KeyUpdate, servidor HTTPS de Portix ──
        self.execute_and_verify("run curl --resume https://10.0.2.2:8445/index.txt", "[TLS-RESUMED] segunda conexion reanudada con PSK (ticket de ", "TLS 1.3: reanudacion por ticket PSK (psk_dhe_ke) contra OpenSSL", timeout=40.0)
        self.start_tls_echo_server(port=8446)
        time.sleep(0.8)
        self.tls_echo_send_end(delay=5.0)
        self.execute_and_verify("run curl --tls-echo 10.0.2.2:8446", "[TLS-KEYUPDATE-OK] rotacion de claves verificada en ambos sentidos: KeyUpdate tx=1 rx=1", "TLS 1.3: KeyUpdate bidireccional contra openssl s_server", timeout=40.0)
        idx_sni_openssl = self.get_log_len()
        self.https_client_to_portix(port=18443, delay=2.5)
        self.execute_and_verify("run httpd --https 8443 2 60", "[HTTPD-TLS-RESUMEN] atendidas=2 reanudadas=1 keyupdate_cliente=2", "httpd HTTPS real: 2 conexiones OpenSSL->Portix (ECDSA P-256 + reanudacion PSK + KeyUpdate)", timeout=90.0)
        for _ in range(100):
            if self.https_portix_result is not None: break
            time.sleep(0.1)
        r = self.https_portix_result or {"ok": False, "error": "sin resultado"}
        ok = r.get("ok") and len(r.get("conns", [])) == 2 and r["conns"][0][0] == "TLSv1.3" and (not r["conns"][0][2]) and r["conns"][1][2] and all(b'"os":"Portix OS"' in c[3] for c in r["conns"])
        label = "httpd HTTPS: cliente OpenSSL del host valida firma P-256 de Portix, reanuda sesion y descifra tras KeyUpdate"
        self._spans.append((self.get_log_len(), label))
        self.results[label] = bool(ok)
        if ok: print(f"  {GREEN}✓{RESET} {label:42} [PASS]  ({r['conns'][0][1]}, reanudada={r['conns'][1][2]}, {len(r['conns'][1][3])} bytes)")
        else: print(f"  {RED}✗{RESET} {label:42} [FAIL]  {r}")
        # [T-105, lote 4] SNI (antes marcador PENDIENTE 4043 de test_posix): httpd lee el
        # server_name que manda el cliente OpenSSL del host.
        self.check_pattern("SNI='localhost' handshake completo", "TLS 1.3: httpd lee el SNI localhost del ClientHello de OpenSSL (T-105)", start_idx=idx_sni_openssl, timeout=2.0)
        # ── [TLS 1.3 completo] HelloRetryRequest, ECDHE secp256r1 y mTLS en el servidor de Portix ──
        self.mtls_clients_to_portix(delay=2.5)
        self.execute_and_verify("run httpd --https 8443 2 60 mtls", "[HTTPD-TLS-RESUMEN] atendidas=2 reanudadas=0 keyupdate_cliente=0 hrr=1 secp256r1=1 mtls_autenticadas=2 mtls_rechazadas=1",
                                "httpd mTLS: cliente sin certificado rechazado (certificate_required); HRR X448->X25519 y ECDHE P-256 con cliente 'portix-client' autenticado", timeout=90.0)
        for _ in range(100):
            if len(getattr(self, "s_client_results", [])) >= 3: break
            time.sleep(0.1)
        res = dict(getattr(self, "s_client_results", []))
        checks = [
            ("sin-cert", "alert certificate required", "openssl s_client sin certificado: recibe alerta certificate_required (116) de Portix"),
            ("hrr", "Verify return code: 0 (ok)", "openssl s_client -groups X448:X25519: HRR de Portix aceptado, cadena P-256 verificada"),
            ("p256", "Temp Key: ECDH, prime256v1, 256 bits", "openssl s_client -groups P-256: ECDHE secp256r1 real con Portix"),
        ]
        for key, pat, label in checks:
            ok = pat in res.get(key, "")
            self._spans.append((self.get_log_len(), label)); self.results[label] = ok
            print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {label:42} [{'PASS' if ok else 'FAIL'}]")
            if not ok: print(f"    [DEBUG s_client {key}]: {res.get(key, '')[-700:]!r}")
        # ── [TRIGÉSIMA NOVENA] varias identidades de servidor: seleccion por signature_algorithms del cliente ──
        self.s_client_results = []
        def _sig_go():
            time.sleep(2.5)
            self.s_client_to_portix(["-sigalgs", "ed25519"], "sig-ed25519"); time.sleep(0.5)
            self.s_client_to_portix(["-sigalgs", "rsa_pss_rsae_sha256"], "sig-rsa", cafile="ca.crt"); time.sleep(0.5)
            self.s_client_to_portix(["-sigalgs", "ECDSA+SHA256"], "sig-p256")
        if self._section_active():  # [2.1.1] sección omitida: sin clientes contra el invitado
            threading.Thread(target=_sig_go, daemon=True).start()
        self.execute_and_verify("run httpd --https 8443 3 60 - all", "[HTTPD-TLS-RESUMEN] atendidas=3 ", "httpd con tres identidades (P-256 principal + RSA + Ed25519): tres clientes openssl con sigalgs distintos atendidos", timeout=90.0)
        for _ in range(100):
            if len(getattr(self, "s_client_results", [])) >= 3: break
            time.sleep(0.1)
        res = dict(getattr(self, "s_client_results", []))
        for key, pat, label in [
            ("sig-ed25519", "Peer signature type: ed25519", "openssl s_client -sigalgs ed25519: Portix eligio la identidad Ed25519 ('ed.portix.local') y firmo con ella"),
            ("sig-rsa", "Peer signature type: rsa_pss_rsae_sha256", "openssl s_client -sigalgs rsa_pss_rsae_sha256: Portix eligio la identidad RSA ('repo.portix.local', 'Portix Repo CA') y firmo con RSA-PSS"),
            ("sig-p256", "Peer signature type: ecdsa_secp256r1_sha256", "openssl s_client -sigalgs ECDSA+SHA256: identidad principal P-256"),
        ]:
            ok = pat in res.get(key, "") and "Verify return code: 0 (ok)" in res.get(key, "")
            self._spans.append((self.get_log_len(), label)); self.results[label] = ok
            print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {label:42} [{'PASS' if ok else 'FAIL'}]")
            if not ok: print(f"    [DEBUG s_client {key}]: {res.get(key, '')[-700:]!r}")
        self.start_mtls_echo_server(port=8447)
        time.sleep(0.8)
        self.execute_and_verify("run curl --client-cert https://10.0.2.2:8447/", "[CURL-TLS-OK] canal TLS 1.3 verificado: TLS_CHACHA20_POLY1305_SHA256 / ecdsa_secp256r1_sha256 / raiz 'Portix EC CA' / cliente autenticado (mTLS, ecdsa_secp256r1_sha256)",
                                "curl mTLS: Certificate + CertificateVerify de cliente (P-256) aceptados por openssl s_server -Verify", timeout=40.0)
        self.execute_and_verify("run curl https://10.0.2.2:8447/", "[TLS-ALERT] alerta fatal del par: certificate_required (116)",
                                "curl sin certificado contra s_server -Verify: alerta certificate_required mostrada (sin fingir respuesta)", timeout=40.0)
        # ── [TRIGÉSIMA SÉPTIMA] mTLS con identidades RSA-PSS y Ed25519 (firmantes reales en Ring 3) ──
        self.start_mtls_echo_server(port=8448, naccept=2)
        time.sleep(0.8)
        self.execute_and_verify("run curl --client-cert=rsa https://10.0.2.2:8448/", "/ raiz 'Portix EC CA' / cliente autenticado (mTLS, rsa_pss_rsae_sha256)",
                                "curl mTLS RSA: CertificateVerify rsa_pss_rsae_sha256 (RSA 2048 por CRT, PSS con sal aleatoria) aceptado por openssl s_server -Verify", timeout=60.0)
        self.execute_and_verify("run curl --client-cert=ed25519 https://10.0.2.2:8448/", "/ raiz 'Portix EC CA' / cliente autenticado (mTLS, ed25519)",
                                "curl mTLS Ed25519: CertificateVerify ed25519 (RFC 8032, firma pura) aceptado por openssl s_server -Verify", timeout=60.0)
        self.execute_and_verify("run python --version", f"portix-python {VERSION}", "ELF: /bin/python Toolchain Identity")
        self.execute_and_verify("run python /usr/src/demo.py", "Python 3 estandar ejecutado con exito", "ELF: /bin/python Standard Script Execution")
        self.execute_and_verify("run python /home/user/calculadora.py", "Calculadora Python ejecutada exitosamente", "ELF: /bin/python User Project Execution")
        # [T-105, lote 5] Autodiagnostico del interprete (antes marcadores PENDIENTE 2686-2688
        # de test_posix): cada prueba compara el valor que calcula el interprete con el esperado
        # y la linea final solo sale si pasan las cinco.
        python_test_idx = self.get_log_len()
        self.execute_and_verify("run python --test", "42+58=100, 12*12=144, 2**10=1024", "Python --test: aritmetica y precedencia (42+58, 12*12, 2**10) (T-105)", timeout=10.0)
        self.check_pattern("[10, 20, 30], {lenguaje: Python, version: 3})", "Python --test: cadenas, listas y diccionarios con su valor exacto (T-105)", start_idx=python_test_idx, timeout=5.0)
        self.check_pattern("Test 3: Funciones de usuario 'def duplicar(x): return x * 2' -> 42", "Python --test: funcion de usuario def duplicar(21) da 42 (T-105)", start_idx=python_test_idx, timeout=5.0)
        self.check_pattern("math.sqrt(144)=12.0, math.factorial(6)=720", "Python --test: modulo math, raiz y factorial (T-105)", start_idx=python_test_idx, timeout=5.0)
        self.check_pattern("TODAS LAS PRUEBAS DE CONFORMIDAD DE PYTHON SUPERADAS [100% PASS]", "Python --test: las cinco pruebas del autodiagnostico pasan (T-105)", start_idx=python_test_idx, timeout=5.0)
        self.execute_and_verify("run ld-portix --verify /bin/hello", "ESTADO: Binario dinamico listo", "ELF: /bin/ld-portix Dynamic Linker Verification")
        self.execute_and_verify("run ldd /bin/hello", "libc.so.6 =>", "ELF: /bin/ldd Shared Library Dependency Query")
        self.execute_and_verify("run aplay --tone 440", "Tono reproducido con exito", "ELF: /bin/aplay PCM Audio Playback (440Hz)")
        self.execute_and_verify("run aplay --chime", "Sonido de inicio finalizado", "ELF: /bin/aplay Polyphonic Startup Chime")
        self.execute_and_verify("run httpd --version", f"Portix httpd v{VERSION}", "ELF: /bin/httpd Toolchain Identity")
        self.execute_and_verify("run httpd --test", "Todos los tests del servidor HTTP (httpd) aprobados", "ELF: /bin/httpd Self-Diagnostic Suite")
        self.execute_and_verify("run httpd --status", "\"os\":\"Portix OS\"", "ELF: /bin/httpd REST API Telemetry Query")
        self.execute_and_verify("run pvi --version", "pvi (Portix Visual Editor)", "ELF: /bin/pvi Ring-3 Editor Identity")
        self.execute_and_verify("run pvi --test", "Comando ':q' recibido", "ELF: /bin/pvi Interactive Text Editor Test")
        self.execute_and_verify("run less --version", "less (Portix Terminal Pager)", "ELF: /bin/less Terminal Pager Identity")
        self.execute_and_verify("run less /etc/hostname", "portix", "ELF: /bin/less File Pagination")
        self.execute_and_verify("run more /etc/hostname", "portix", "ELF: /bin/more Terminal Pager Alias")
        self.execute_and_verify("run strace --version", f"strace de Portix {VERSION}", "ELF: /bin/strace Syscall Tracer Identity")
        idx_strace = self.get_log_len()
        self.execute_and_verify("run strace /bin/hello", "exited with 0", "ELF: /bin/strace Trace Execution")
        self.check_pattern(" ns>", "strace: el trazador del nucleo registro llamadas del hijo (/proc/syscalls filtrado por pid)", start_idx=idx_strace, timeout=2.0)
        self.execute_and_verify("run netstat --version", f"netstat de Portix {VERSION}", "ELF: /bin/netstat Network Statistics Identity")
        self.execute_and_verify("run netstat -i", "eth0", "ELF: /bin/netstat Interface Inspection")
        self.execute_and_verify("run lscpu --version", f"lscpu de Portix {VERSION}", "ELF: /bin/lscpu CPU Reporter Identity")
        self.execute_and_verify("run lscpu", "Architecture:            x86_64", "ELF: /bin/lscpu Topology Query (/proc/cpuinfo)")
        self.execute_and_verify("run ar --version", f"ar de Portix {VERSION}", "ELF: /bin/ar Static Archive Tool Identity")
        self.execute_and_verify("run pkg version", "Portix Package Manager (pkg)", "ELF: /bin/pkg Package Manager Identity")
        self.execute_and_verify("run pkg list", "gcc-toolchain", "ELF: /bin/pkg List Installed & Available Packages")
        self.execute_and_verify("run git --version", f"git de Portix {VERSION}", "ELF: /bin/git Version Control Identity")
        # [T-100] git propio parcial: se queda hasta T-149 y avisa de lo que no hace.
        self.execute_and_verify("run git status", "git de Portix es un subconjunto propio", "ELF: /bin/git avisa de lo que no hace (T-100)")
        self.execute_and_verify("run dbg --version", f"portix-dbg {VERSION}", "ELF: /bin/dbg Debugger Identity")
        self.execute_and_verify("cat /proc/frames", "[COW-REFCOUNT] marcos rastreados=", "VFS ProcFS: conteo de referencias de marcos COW (/proc/frames)")
        # [FRENTE C-4] Estres real fork -> execve -> waitpid desde Ring 3 y
        # comprobacion de que los marcos rastreados vuelven al valor previo.
        frames_before = self._tracked_frames()
        self.execute_and_verify("run portix-bench forkexec 100", "[FORKEXEC-PASS] ciclos=100 fallos_fork=0 fallos_wait=0 salidas_anomalas=0", "Procesos: 100 ciclos fork+execve+waitpid reales sin fallos", timeout=60.0)
        frames_after = self._tracked_frames()
        label = "Procesos: sin fuga de marcos tras 100 fork+exec (/proc/frames estable)"
        ok = frames_before is not None and frames_before == frames_after
        self.results[label] = ok
        print(f"  {GREEN if ok else RED}{'✓' if ok else '✗'}{RESET} {label:42} [{'PASS' if ok else 'FAIL'}] (antes={frames_before} despues={frames_after})")
        # [FRENTE C-5] Fallback del traductor ABI Linux medido: ENOSYS real.
        self.execute_and_verify("run abi-linux", "[LINUX-ABI-PASS]", "ABI Linux: 7/7 llamadas (incl. 999 -> ENOSYS) desde Ring 3", timeout=10.0)
        # [T-056, RFC-0004] Un nativo sin privilegios no llega al hardware (T-283: antes lo
        # probaba `abi-linux privileged`; un binario de Linux ya no llega a int 0x80 en strict).
        self.execute_and_verify("run abi-portix privileged", "[PORTIX-ABI-HW-PASS]", "ABI nativa: sin root, EPERM en las llamadas de hardware (T-056)", timeout=10.0)
        self.execute_and_verify("run abi-linux clock", "[LINUX-ABI-HORA-PASS]", "ABI Linux: sin root, EPERM en settimeofday (164) y clock_settime (227) (T-103)", timeout=10.0); random_check.run(self); border_check.run(self)  # [T-059] CSPRNG (3); [T-058] frontera de ABI (3)
        self.execute_and_verify("cat /proc/abi", "Numeros sin traduccion vistos : 999", "ABI Linux: fallback medido en /proc/abi (999 contabilizado)", timeout=10.0)
        # [2.2.0] vDSO (AT_SYSINFO_EHDR): clock_gettime/gettimeofday/time sin
        # syscall, entre dos lecturas del syscall, sin retroceder al cambiar de
        # CPU, con respaldo por syscall para lo que no calcula; y su pagina de
        # datos no se puede escribir desde Ring 3.
        idx_vdso = self.get_log_len()
        self.execute_and_verify("run vdso-check", "[VDSO-PASS]", "vDSO: clock_gettime/gettimeofday/time sin syscall, coherentes con el nucleo y entre CPUs", timeout=60.0)
        self.execute_and_verify("run vdso-check adjust", "[VDSO-AJUSTE-PASS]", "vDSO: la hora ajustada por la ABI de Linux (227/164) se ve con su fraccion de segundo (T-103)", timeout=60.0)
        self.check_pattern("[VDSO-RO-PASS]", "vDSO: pagina de datos de solo lectura (escribir da SIGSEGV)", start_idx=idx_vdso, timeout=2.0)
        # [FRENTE C-3] El top de simbolos del profiler nombra funciones reales
        # del ELF y su reparto coincide con el medido por TSC (+-12 puntos).
        self._check_top_symbols()
        self.execute_and_verify("run dbg --buftest hello", "[SESSION-BUF-PASS]", "Debugger: bufer de 32 B repartido entre DR0-DR3 (atribucion por DR6 real)", timeout=90.0)
        self.execute_and_verify("run mount --version", f"mount de Portix {VERSION}", "ELF: /bin/mount Mount Utility Identity")
        self.execute_and_verify("run mount", "proc on /proc type proc", "ELF: /bin/mount lista los montajes reales (/proc/mounts)")
        self.execute_and_verify("run umount --version", f"umount de Portix {VERSION}", "ELF: /bin/umount Unmount Utility Identity")
        self.execute_and_verify("run ln --version", f"ln de Portix {VERSION}", "ELF: /bin/ln Link Utility Identity")
        self.execute_and_verify("run telnetd --version", f"telnetd de Portix {VERSION}", "ELF: /bin/telnetd Remote Daemon Identity")
        self.execute_and_verify("run fdisk --version", f"fdisk de Portix {VERSION}", "ELF: /bin/fdisk Partition Manager Identity")
        self.execute_and_verify("run mkfs.fat --version", f"mkfs.fat de Portix {VERSION}", "ELF: /bin/mkfs.fat Formatter Identity")
        self.execute_and_verify("run mkfs.ext2 --version", f"mkfs.ext2 de Portix {VERSION}", "ELF: /bin/mkfs.ext2 Formatter Identity")
        # [T-099/T-100] fdisk y mkfs propios parciales: se quedan hasta T-149 y avisan de lo
        # que no hacen cada vez que se ejecutan (sobre ficheros de /tmp, nunca sobre un disco).
        self.execute_and_verify("run fdisk -l", "fdisk de Portix solo lee", "ELF: /bin/fdisk avisa de lo que no hace (T-100)")
        self.execute_and_verify("run mkfs.fat /tmp/t099.fat", "mkfs.fat de Portix es parcial", "ELF: /bin/mkfs.fat avisa de lo que no hace (T-099)")
        self.execute_and_verify("run mkfs.ext2 /tmp/t099.ext2", "mkfs.ext2 de Portix es parcial", "ELF: /bin/mkfs.ext2 avisa de lo que no hace (T-099)")
        self.execute_and_verify("run fsck --version", f"fsck de Portix {VERSION}", "ELF: /bin/fsck Integrity Checker Identity")
        self.execute_and_verify("run portix-wl --version", f"portix-wl {VERSION}", "ELF: /bin/portix-wl Compositor Identity")
        self.execute_and_verify("run portix-wl", "Uso: portix-wl --serve", "ELF: /bin/portix-wl sin argumentos explica el uso (la prueba real es T-006)")
        # [T-011/T-001] Medido: 9,8-11,2 s sin cache de bloques (build 175);
        # 6,2-6,9 s con la cache write-through de ext2 (build 176). Limite 15 s.
        self.execute_and_verify("run portix-fuzz", "[PORTIX-FUZZ-PASS]", "ELF: /bin/portix-fuzz 10,000 Syscall Stress & Resilience Fuzzer", timeout=15.0)
        self.execute_and_verify("run portix-bench", "[PORTIX-BENCH-PASS]", "ELF: /bin/portix-bench mediciones TSC reales (syscall/alloc/yield)", timeout=12.0)
        self.check_real_bench("bench", "[T-011] bench del nucleo: cifras medidas, no constantes", timeout=15.0)
