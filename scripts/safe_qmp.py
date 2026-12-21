#!/usr/bin/env python3
"""Peticiones QMP correlacionadas por ID, tolerando eventos asíncronos."""
import json
import socket


def query_qmp(path, command, arguments=None, deadline=3):
    """Devuelve sólo el `return` de la petición correspondiente.

    No confunde eventos STOP/RESUME ni el acuse de qmp_capabilities con la
    respuesta posterior. Levanta una excepción si el ID o formato no coinciden.
    """
    def receive(entry):
        line = entry.readline(1024 * 1024)
        if not line or not line.endswith(b"\n"):
            raise ValueError("QMP cerró o envió un objeto incompleto")
        try:
            obj = json.loads(line.decode("utf-8"))
        except (UnicodeError, json.JSONDecodeError, TypeError) as e:
            raise ValueError(f"QMP inválido: {e}") from e
        if not isinstance(obj, dict):
            raise ValueError("objeto QMP inválido")
        return obj

    with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as sk:
        sk.settimeout(deadline)
        sk.connect(path)
        with sk.makefile("rb") as entry:
            greeting = receive(entry)
            if "QMP" not in greeting:
                raise ValueError("saludo QMP ausente")
            def request(name, args, identity):
                request = {"execute": name, "arguments": args or {}, "id": identity}
                sk.sendall(json.dumps(request).encode("utf-8") + b"\n")
                for _ in range(256):
                    obj = receive(entry)
                    if "event" in obj:
                        continue
                    if obj.get("id") != identity:
                        raise ValueError("QMP devolvió un ID inesperado")
                    if "error" in obj:
                        raise ValueError(f"QMP error: {obj['error']}")
                    if "return" not in obj:
                        raise ValueError("QMP sin return")
                    return obj["return"]
                raise ValueError("demasiados eventos QMP sin respuesta")
            request("qmp_capabilities", {}, "capacidad-t033")
            return request(command, arguments, "consulta-t033")
