"""Servidor NTP de la suite de Portix (RFC 5905, modo servidor).

TEST 2754/2755 de test_posix consultan NTP de verdad: el anfitrión atiende en
127.0.0.1:10123 y la red de usuario de QEMU lo publica al invitado como
10.0.2.2:10123 (el puerto 123 exige root en el anfitrión). Sólo contesta a
peticiones de cliente bien formadas (48 bytes, modo 3) y copia su «transmit» en
«originate», que es lo que comprueba portix_rt::net::ntp_query_puerto.
Lo usan scripts/headless_runner.py y scripts/perfil_kvm.py.
"""
import socket
import struct
import threading
import time

PUERTO = 10123
_estado = {"sock": None, "consultas": 0}


def iniciar():
    """Arranca (una vez por proceso) el servidor NTP de la suite; devuelve si escucha."""
    if _estado["sock"] is not None:
        return True
    try:
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sock.bind(("127.0.0.1", PUERTO))
    except OSError as e:
        print(f"[NTP] AVISO: no se pudo abrir 127.0.0.1:{PUERTO}/udp ({e}); TEST 2754/2755 fallarán")
        return False
    _estado["sock"] = sock

    def _ntp_ahora():
        t = time.time() + 2_208_988_800
        seg = int(t)
        return struct.pack("!II", seg & 0xFFFFFFFF, int((t - seg) * (1 << 32)) & 0xFFFFFFFF)

    def _atender():
        while True:
            try:
                datos, origen = sock.recvfrom(512)
            except OSError:
                return
            if len(datos) < 48 or (datos[0] & 0x07) != 3:
                continue  # no es una petición de cliente NTP
            recibido = _ntp_ahora()
            vn = (datos[0] >> 3) & 0x07 or 4
            cabecera = struct.pack("!BBbb", (vn << 3) | 4, 2, datos[2], -20)  # LI=0, modo 4, stratum 2
            cabecera += struct.pack("!II", 0, 0) + b"PRTX"  # retardo/dispersión raíz, refid
            resp = cabecera + recibido + datos[40:48] + recibido + _ntp_ahora()
            try:
                sock.sendto(resp, origen)
                _estado["consultas"] += 1
            except OSError:
                pass

    threading.Thread(target=_atender, daemon=True, name="ntp-suite").start()
    return True


def consultas():
    """Respuestas enviadas desde que arrancó el servidor."""
    return _estado["consultas"]

