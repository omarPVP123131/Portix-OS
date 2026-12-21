"""Servidor DNS de la suite de Portix (RFC 1035, sólo registros A).

TEST 2731/2732 de test_posix resuelven nombres de verdad: el anfitrión atiende
en 127.0.0.1:10053 y la red de usuario de QEMU lo publica al invitado como
10.0.2.2:10053 (el puerto 53 exige root en el anfitrión). Así la prueba no
depende de internet ni del DNS del anfitrión y puede fallar de verdad.

Contesta sólo a consultas bien formadas (QR=0, una pregunta):
  * los nombres de ZONE, con su registro A;
  * «cname.portix-prueba.test», con un CNAME seguido del A (obliga al cliente
    a saltar un registro que no es A y a seguir punteros de compresión);
  * cualquier otro nombre, con NXDOMAIN (RCODE 3).
Lo usan scripts/headless_runner.py y scripts/kvm_profile.py.
"""
import socket
import struct
import threading

PORT = 10053
ZONE = {
    "portix-prueba.test": bytes([10, 0, 2, 2]),
    "otro.portix-prueba.test": bytes([192, 0, 2, 77]),  # TEST-NET-1 (RFC 5737)
}
CNAME = ("cname.portix-prueba.test", "otro.portix-prueba.test")
_state = {"sock": None, "consultas": 0}


def _name(data, off):
    """Lee un nombre sin compresión (las preguntas no la usan). Devuelve (nombre, fin)."""
    parts = []
    while True:
        if off >= len(data):
            raise ValueError("nombre truncado")
        n = data[off]
        if n == 0:
            return ".".join(parts).lower(), off + 1
        if n & 0xC0:
            raise ValueError("compresión en la pregunta")
        parts.append(data[off + 1:off + 1 + n].decode("ascii", "replace"))
        off += 1 + n


def _encode(name):
    return b"".join(bytes([len(p)]) + p.encode() for p in name.split(".")) + b"\0"


def respond(data):
    """Respuesta a una consulta, o None si no es una consulta válida."""
    if len(data) < 12:
        return None
    ident, flags, qd = struct.unpack("!HHH", data[:6])
    if flags & 0x8000 or qd != 1:
        return None
    name, end = _name(data, 12)
    if end + 4 > len(data):
        return None
    qtipo, qclase = struct.unpack("!HH", data[end:end + 4])
    question = data[12:end + 4]
    responses = []
    rcode = 0
    if qclase != 1:
        rcode = 4  # no implementado
    elif name == CNAME[0]:
        destination = _encode(CNAME[1])
        responses.append(b"\xc0\x0c" + struct.pack("!HHIH", 5, 1, 60, len(destination)) + destination)
        if qtipo in (1, 255):
            # El A del destino, con su nombre por puntero al RDATA del CNAME.
            ptr = 12 + len(question) + 12
            responses.append(struct.pack("!H", 0xC000 | ptr) + struct.pack("!HHIH", 1, 1, 60, 4) + ZONE[CNAME[1]])
    elif name in ZONE:
        if qtipo in (1, 255):
            responses.append(b"\xc0\x0c" + struct.pack("!HHIH", 1, 1, 60, 4) + ZONE[name])
    else:
        rcode = 3  # NXDOMAIN
    cab = struct.pack("!HHHHHH", ident, 0x8400 | 0x0100 | rcode, 1, len(responses), 0, 0)  # QR, AA, RD
    return cab + question + b"".join(responses)


def start():
    """Arranca (una vez por proceso) el servidor DNS de la suite; devuelve si escucha."""
    if _state["sock"] is not None:
        return True
    try:
        sock = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
        sock.bind(("127.0.0.1", PORT))
    except OSError as e:
        print(f"[DNS] AVISO: no se pudo abrir 127.0.0.1:{PORT}/udp ({e}); TEST 2731/2732 fallarán")
        return False
    _state["sock"] = sock

    def _serve():
        while True:
            try:
                data, origin = sock.recvfrom(512)
            except OSError:
                return
            try:
                resp = respond(data)
            except (ValueError, struct.error):
                resp = None
            if resp is None:
                continue
            try:
                sock.sendto(resp, origin)
                _state["consultas"] += 1
            except OSError:
                pass

    threading.Thread(target=_serve, daemon=True, name="dns-suite").start()
    return True


def queries():
    """Respuestas enviadas desde que arrancó el servidor."""
    return _state["consultas"]
