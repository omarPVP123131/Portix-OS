"""Servidor DNS de la suite de Portix (RFC 1035, sólo registros A).

TEST 2731/2732 de test_posix resuelven nombres de verdad: el anfitrión atiende
en 127.0.0.1:10053 y la red de usuario de QEMU lo publica al invitado como
10.0.2.2:10053 (el puerto 53 exige root en el anfitrión). Así la prueba no
depende de internet ni del DNS del anfitrión y puede fallar de verdad.

Contesta sólo a consultas bien formadas (QR=0, una pregunta):
  * los nombres de ZONA, con su registro A;
  * «cname.portix-prueba.test», con un CNAME seguido del A (obliga al cliente
    a saltar un registro que no es A y a seguir punteros de compresión);
  * cualquier otro nombre, con NXDOMAIN (RCODE 3).
Lo usan scripts/headless_runner.py y scripts/kvm_profile.py.
"""
import socket
import struct
import threading

PUERTO = 10053
ZONA = {
    "portix-prueba.test": bytes([10, 0, 2, 2]),
    "otro.portix-prueba.test": bytes([192, 0, 2, 77]),  # TEST-NET-1 (RFC 5737)
}
CNAME = ("cname.portix-prueba.test", "otro.portix-prueba.test")
_estado = {"sock": None, "consultas": 0}


def _nombre(datos, off):
    """Lee un nombre sin compresión (las preguntas no la usan). Devuelve (nombre, fin)."""
    partes = []
    while True:
        if off >= len(datos):
            raise ValueError("nombre truncado")
        n = datos[off]
        if n == 0:
            return ".".join(partes).lower(), off + 1
        if n & 0xC0:
            raise ValueError("compresión en la pregunta")
        partes.append(datos[off + 1:off + 1 + n].decode("ascii", "replace"))
        off += 1 + n


def _codificar(nombre):
    return b"".join(bytes([len(p)]) + p.encode() for p in nombre.split(".")) + b"\0"


def responder(datos):
    """Respuesta a una consulta, o None si no es una consulta válida."""
    if len(datos) < 12:
        return None
    ident, banderas, qd = struct.unpack("!HHH", datos[:6])
    if banderas & 0x8000 or qd != 1:
        return None
    nombre, fin = _nombre(datos, 12)
    if fin + 4 > len(datos):
        return None
    qtipo, qclase = struct.unpack("!HH", datos[fin:fin + 4])
    pregunta = datos[12:fin + 4]
    respuestas = []
    rcode = 0
    if qclase != 1:
        rcode = 4  # no implementado
    elif nombre == CNAME[0]:
        destino = _codificar(CNAME[1])
        respuestas.append(b"\xc0\x0c" + struct.pack("!HHIH", 5, 1, 60, len(destino)) + destino)
        if qtipo in (1, 255):
            # El A del destino, con su nombre por puntero al RDATA del CNAME.
            ptr = 12 + len(pregunta) + 12
            respuestas.append(struct.pack("!H", 0xC000 | ptr) + struct.pack("!HHIH", 1, 1, 60, 4) + ZONA[CNAME[1]])
    elif nombre in ZONA:
        if qtipo in (1, 255):
            respuestas.append(b"\xc0\x0c" + struct.pack("!HHIH", 1, 1, 60, 4) + ZONA[nombre])
    else:
        rcode = 3  # NXDOMAIN
    cab = struct.pack("!HHHHHH", ident, 0x8400 | 0x0100 | rcode, 1, len(respuestas), 0, 0)  # QR, AA, RD
    return cab + pregunta + b"".join(respuestas)


def iniciar():
    """Arranca (una vez por proceso) el servidor DNS de la suite; devuelve si escucha."""
    if _estado["sock"] is not None:
        return True
    try:
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sock.bind(("127.0.0.1", PUERTO))
    except OSError as e:
        print(f"[DNS] AVISO: no se pudo abrir 127.0.0.1:{PUERTO}/udp ({e}); TEST 2731/2732 fallarán")
        return False
    _estado["sock"] = sock

    def _atender():
        while True:
            try:
                datos, origen = sock.recvfrom(512)
            except OSError:
                return
            try:
                resp = responder(datos)
            except (ValueError, struct.error):
                resp = None
            if resp is None:
                continue
            try:
                sock.sendto(resp, origen)
                _estado["consultas"] += 1
            except OSError:
                pass

    threading.Thread(target=_atender, daemon=True, name="dns-suite").start()
    return True


def consultas():
    """Respuestas enviadas desde que arrancó el servidor."""
    return _estado["consultas"]
