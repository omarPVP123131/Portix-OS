#!/usr/bin/env python3
"""Prueba de red con cada tarjeta que reconoce el núcleo (2.2.0-alpha.19).

Arranca portix.img con la tarjeta pedida y comprueba, como lo haría un
usuario: driver inicializado, concesión DHCP, /etc/resolv.conf escrito con el
DNS del DHCP, `curl` al anfitrión (HTTP) y a un nombre real (DNS + HTTP), e
`ifconfig` con la tarjeta en uso.

Uso:  python3 scripts/network_test.py [e1000|pcnet|virtio-net-pci ...]
      (sin argumentos: las tres)
"""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner, DIST_IMAGENES  # noqa: E402

MARCA = {"e1000": "e1000 initialized", "pcnet": "PCnet inicializada", "virtio-net-pci": "virtio-net inicializada"}


def probar(nic: str) -> bool:
    os.environ["PORTIX_NIC"] = nic
    r = PortixHeadlessRunner(os.path.join(DIST_IMAGENES, "portix.img"), silicon=False)
    try:
        r.start_http_server(port=8000)
        r.start_qemu()
        res = {"pid1": r.wait_for_pattern("init process PID=1 registered", timeout=180)[0]}
        res["tarjeta"] = r.wait_for_pattern(MARCA[nic], timeout=5)[0]
        res["dhcp"] = r.wait_for_pattern("Lease Bound", timeout=60)[0]
        res["resolv.conf"] = r.wait_for_pattern("/etc/resolv.conf actualizado", timeout=30)[0]
        for orden, patron, clave in [
            ("run curl http://10.0.2.2:8000/index.txt", "HTTP/1.0 200 OK", "http_anfitrion"),
            ("run curl http://deb.debian.org/debian/", "registro A recibido", "dns_real"),
            ("ifconfig", "RX packets", "ifconfig"),
        ]:
            i = r.get_log_len()
            r.send_command(orden)
            res[clave] = r.wait_for_pattern(patron, start_idx=i, timeout=60)[0]
            time.sleep(2)
    finally:
        r.close()
    ok = all(res.values())
    print(f"[RED] {nic}: {'PASS' if ok else 'FAIL'} " + " ".join(f"{k}={'si' if v else 'NO'}" for k, v in res.items()), flush=True)
    return ok


def main() -> int:
    nics = sys.argv[1:] or list(MARCA)
    resultados = [probar(n) for n in nics]
    return 0 if all(resultados) else 1


if __name__ == "__main__":
    sys.exit(main())
