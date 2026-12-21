"""Servidor NTP de la suite de Portix (RFC 5905, modo servidor).

TEST 2754/2755 de test_posix consultan NTP de verdad: el anfitrión atiende en
127.0.0.1:10123 y la red de usuario de QEMU lo publica al invitado como
10.0.2.2:10123 (el puerto 123 exige root en el anfitrión). Sólo contesta a
peticiones de cliente bien formadas (48 bytes, modo 3) y copia su «transmit» en
«originate», que es lo que comprueba portix_rt::net::ntp_query_port.
Lo usan scripts/headless_runner.py y scripts/kvm_profile.py.
"""
import socket
import struct
import threading
import time

PORT = 10123
_state = {"sock": None, "consultas": 0}


def start():
    """Arranca (una vez por proceso) el servidor NTP de la suite; devuelve si escucha."""
    if _state["sock"] is not None:
        return True
    try:
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sock.bind(("127.0.0.1", PORT))
    except OSError as e:
        print(f"[NTP] AVISO: no se pudo abrir 127.0.0.1:{PORT}/udp ({e}); TEST 2754/2755 fallarán")
        return False
    _state["sock"] = sock

    def _ntp_now():
        t = time.time() + 2_208_988_800
        seg = int(t)
        return struct.pack("!II", seg & 0xFFFFFFFF, int((t - seg) * (1 << 32)) & 0xFFFFFFFF)

    def _serve():
        while True:
            try:
                data, origin = sock.recvfrom(512)
            except OSError:
                return
            if len(data) < 48 or (data[0] & 0x07) != 3:
                continue  # no es una petición de cliente NTP
            received = _ntp_now()
            vn = (data[0] >> 3) & 0x07 or 4
            header = struct.pack("!BBbb", (vn << 3) | 4, 2, data[2], -20)  # LI=0, modo 4, stratum 2
            header += struct.pack("!II", 0, 0) + b"PRTX"  # retardo/dispersión raíz, refid
            resp = header + received + data[40:48] + received + _ntp_now()
            try:
                sock.sendto(resp, origin)
                _state["consultas"] += 1
            except OSError:
                pass

    threading.Thread(target=_serve, daemon=True, name="ntp-suite").start()
    return True


def queries():
    """Respuestas enviadas desde que arrancó el servidor."""
    return _state["consultas"]

