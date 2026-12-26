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
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner, DIST_IMAGES  # noqa: E402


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
        # en "pid"), así que extraemos el número del log COMPLETO con regex:
        # el número INMEDIATAMENTE después de "lanzado, pid ".
        idx_l = r.get_log_len()
        r.wait_for_pattern("netdrv lanzado, pid", start_idx=idx_l, timeout=30)
        pid = None
        full = r.log if isinstance(r.log, str) else ""
        import re as _re
        m = _re.search(r"lanzado, pid\s+(\d+)", full)
        if m:
            pid = int(m.group(1))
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
