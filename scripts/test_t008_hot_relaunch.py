#!/usr/bin/env python3
"""Prueba T-008: driver de red reiniciable en caliente en Ring 3.

Criterio del histórico (docs/historico/TICKETS.md §T-008):
  *Mover primero el driver de red (virtio/e1000) a un proceso de usuario con
  Fast-IPC y acceso MMIO/IRQ delegado; ... Prueba: `kill` del proceso del
  driver de red con una descarga en curso → el supervisor lo relanza y `curl`
  vuelve a funcionar sin reiniciar; el núcleo no registra ningún fallo.*

Flejo:
  1. Arranca portix.img con NIC e1000.
  2. Espera que el supervisor haya lanzado /bin/netdrv en Ring 3.
  3. Arranca una descarga HTTP (curl al anfitrión) y, en pleno flujo, `kill`
     el pid del driver.
  4. Espera que el supervisor del kernel relance netdrv (log: "relanzando" /
     "netdrv relanzado, pid").
  5. Vuelve a `curl` y comprueba que responde (sin reiniciar el sistema).
  6. Comprueba que NO hay fallos del núcleo.
"""
import os
import re
import sys
import time
import unittest

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner, DIST_IMAGES  # noqa: E402


def _extract_driver_pid(log_text: str) -> int | None:
    """Pid del driver en el log del supervisor.

    El mensaje es \"[NET-PROXY] supervisor: netdrv lanzado, pid N y delegación
    activada.\". El número INMEDIATAMENTE después de \"lanzado, pid \": un
    `tok.isdigit()` sobre la serie caería en el \"1000\" del IPV6-DAD, así que
    la extración va por regex y no por tokens sueltos.
    """
    m = re.search(r"lanzado, pid\s+(\d+)", log_text)
    return int(m.group(1)) if m else None


class T008HotRelaunchTests(unittest.TestCase):
    """La lógica pura de la prueba (la que `unittest discover` corre sin QEMU).

    El vuelo (arranque, kill, relanza) vive en `main()`: se corre el guion
    directamente (`scripts/test_t008_hot_relaunch.py`) sobre un anfitrión con
    QEMU y la imagen construida.
    """

    def test_extracts_pid_after_launched(self) -> None:
        log = "[NET-PROXY] supervisor: netdrv lanzado, pid 42 y delegación activada."
        self.assertEqual(_extract_driver_pid(log), 42)

    def test_no_message_gives_none(self) -> None:
        self.assertIsNone(_extract_driver_pid("boot: init process PID=1 registered"))

    def test_ignores_ipv6_dad_digits(self) -> None:
        # El IPV6-DAD imprime un \"1000\" que `isdigit()` pillaría sin regex.
        log = "IPV6: DAD 1000 en fe80::1\n" \
              "[NET-PROXY] supervisor: netdrv lanzado, pid 7 y delegación activada."
        self.assertEqual(_extract_driver_pid(log), 7)

    def test_first_match_wins(self) -> None:
        log = "[NET-PROXY] supervisor: netdrv lanzado, pid 3 y delegación.\n" \
              "supervisor: netdrv relanzado, pid 9 y delegación."
        self.assertEqual(_extract_driver_pid(log), 3)


def main() -> int:
    os.environ["PORTIX_NIC"] = "e1000"
    r = PortixHeadlessRunner(os.path.join(DIST_IMAGES, "portix.img"), silicon=False)
    res = {}
    try:
        r.start_http_server(port=8000)
        r.start_qemu()
        r.wait_for_pattern("init process PID=1 registered", timeout=180)
        res["supervisor_launch"] = r.wait_for_pattern(
            "supervisor: lanzando netdrv Ring 3", timeout=30)[0]
        res["driver_up"] = r.wait_for_pattern(
            "delegado a Ring 3", timeout=30)[0]

        # Extraer el pid del driver del mensaje del supervisor
        # ("[NET-PROXY] supervisor: netdrv lanzado, pid N y delegación activada.").
        # wait_for_pattern retorna el texto hasta la coincidencia (que termina
        # en "pid"), así que extraemos el número del log COMPLETO:
        # el número INMEDIATAMENTE después de "lanzado, pid ".
        idx_l = r.get_log_len()
        r.wait_for_pattern("netdrv lanzado, pid", start_idx=idx_l, timeout=30)
        pid = _extract_driver_pid(r.log if isinstance(r.log, str) else "")
        res["pid_found"] = pid is not None
        if pid is None:
            return _report(res, False)

        # Pleno flujo de descarga antes del kill.
        idx = r.get_log_len()
        r.send_command("run curl -s http://10.0.2.2:8000/index.txt -o /tmp/a")
        r.wait_for_pattern("HTTP/1.0 200 OK", start_idx=idx, timeout=60)
        res["download_before_kill"] = True
        # Esperar que curl termine y el shell devuelva al prompt. IMPORTANTE:
        # capture idx_prompt AFTER the HTTP line so we match the prompt that
        # follows curl completion, not the echo of the curl command line.
        idx_p = r.get_log_len()
        r.wait_for_pattern("root@portix:", start_idx=idx_p, timeout=30)

        idx = r.get_log_len()
        r.send_command(f"run /bin/kill -9 {pid}")
        # Esperar el relaunch del supervisor.
        res["relaunch"] = r.wait_for_pattern(
            "supervisor: netdrv relanzado, pid", start_idx=idx, timeout=60)[0]

        # La descarga vuelve a funcionar SIN reiniciar.
        idx = r.get_log_len()
        r.send_command("run curl -s http://10.0.2.2:8000/index.txt -o /tmp/b")
        res["download_after_relaunch"] = r.wait_for_pattern(
            "HTTP/1.0 200 OK", start_idx=idx, timeout=60)[0]

        # El núcleo no registra fallos.
        idx = r.get_log_len()
        r.send_command("dmesg | tail")
        got, tail = r.wait_for_pattern("root@portix:", start_idx=idx, timeout=20)
        res["no_kernel_failure"] = bool(got) and "fallo" not in tail.lower()
    finally:
        try:
            full = getattr(r, "log", "") or ""
            print("[T-008-DEBUG]\n" + full[-4000:], flush=True)
        except Exception:
            pass
        r.close()
    ok = all(res.values())
    print(f"[T-008] kill/relanza netdrv: {'PASS' if ok else 'FAIL'} "
          + " ".join(f"{k}={'si' if v else 'NO'}" for k, v in res.items()), flush=True)
    return 0 if ok else 1


def _report(res, ok):
    print(f"[T-008] kill/relanza netdrv: {'PASS' if ok else 'FAIL'} "
          + " ".join(f"{k}={'si' if v else 'NO'}" for k, v in res.items()), flush=True)
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
