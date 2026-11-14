#!/usr/bin/env python3
"""Aceptación literal de T-019 en el shell de Portix.

Comprueba `sleep 15 | cat` y un `cat` en primer plano sobre una FIFO sin
escritor durante 22 s, seguido de Ctrl-C. RC 0 = PASS; RC 2 = condición
fallida; RC 1 = preparación/arnés. El fixture nativo complementa esta sonda:
mide open() y evita que un read() posterior oculte una apertura prematura.
"""
import argparse
import json
import os
from pathlib import Path
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]


def imagen_valida(ruta: Path) -> bool:
    try:
        ruta.resolve().relative_to((ROOT / "build/dist").resolve())
        return ruta.is_file()
    except (ValueError, OSError):
        return False


def esperar_marca(runner, marca, idx, timeout, comando=None):
    encontrado, tail = runner.wait_for_pattern(
        "\n" + marca, start_idx=idx, timeout=timeout, ignorar_eco=comando,
    )
    return encontrado, tail


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--result", type=Path)
    args = ap.parse_args()
    imagen = args.img.resolve()
    if not imagen_valida(imagen):
        print("[FAIL] imagen fuera de build/dist o inexistente", flush=True)
        return 1

    runner = None
    resultado = {"image": str(imagen), "ok": False, "return_code": 1}
    try:
        runner = PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=False)
        runner.start_https_server(port=8443)
        runner.start_http_server(port=8000)
        runner.start_qemu()
        ok, _ = runner.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not ok:
            raise RuntimeError("no arrancó init")
        if not runner.execute_and_verify(
            "run pkg install busybox-static", "[+] SHA-256 verificado: ",
            "T-019 shell: busybox-static instalado", timeout=90,
        ):
            print("[FAIL] no se pudo instalar busybox-static", flush=True)
            resultado["return_code"] = 2
            return 2

        # La marca está en una línea distinta del eco; el tiempo se mide en el
        # anfitrión desde la orden hasta que el pipeline realmente termina.
        idx_pipe = runner.get_log_len()
        comando = "run sh -c 'sleep 15 | cat; echo T019-SHELL-PIPE-FIN'"
        inicio = time.monotonic()
        runner.send_command(comando)
        fin_pipe, seg_pipe = esperar_marca(runner, "T019-SHELL-PIPE-FIN", idx_pipe, 30, comando)
        resultado["pipe_wall_s"] = time.monotonic() - inicio
        resultado["pipe_marker"] = bool(fin_pipe)
        resultado["pipe_ok"] = bool(fin_pipe and 13.0 <= resultado["pipe_wall_s"] <= 22.0)
        print(f"[T019-SHELL-PIPE] ok={resultado['pipe_ok']} pared={resultado['pipe_wall_s']:.3f} s", flush=True)
        if fin_pipe:
            pos = seg_pipe.rfind("\nT019-SHELL-PIPE-FIN")
            runner.wait_for_pattern(
                "root@portix:", start_idx=idx_pipe + pos + 2, timeout=8,
            )

        # Shell interactivo para que Ctrl-C llegue al grupo de primer plano y
        # sea posible comprobar después que el propio shell sigue respondiendo.
        idx_shell = runner.get_log_len()
        runner.send_command("run sh")
        shell_ok, _ = runner.wait_for_pattern("Ring-3 Shell", start_idx=idx_shell, timeout=12)
        if not shell_ok:
            resultado["shell_started"] = False
            resultado["return_code"] = 2
            return 2
        resultado["shell_started"] = True
        idx_mk = runner.get_log_len()
        cmd_mk = "/bin/busybox rm -f /tmp/t019-shell-fifo; /bin/busybox mkfifo /tmp/t019-shell-fifo; echo T019-SHELL-FIFO-CREADA"
        runner.send_command(cmd_mk)
        creada, _ = esperar_marca(runner, "T019-SHELL-FIFO-CREADA", idx_mk, 12, cmd_mk)
        resultado["fifo_created"] = bool(creada)
        if not creada:
            resultado["return_code"] = 2
            return 2

        idx_cat = runner.get_log_len()
        runner.send_command("cat /tmp/t019-shell-fifo")
        inicio_cat = time.monotonic()
        started, arranque = runner.wait_for_pattern("[FORK] parent PID=", start_idx=idx_cat, timeout=12)
        # En este camino el shell hace fork/exec: no hay una línea PROC:create
        # para cat. El PID del hijo permite seguir ese proceso sin confundirlo
        # con los fork de la orden anterior ni con otro exit del shell.
        hijos = re.findall(r"\[FORK\] parent PID=\d+ created child PID=(\d+)", arranque)
        pid_cat = int(hijos[-1]) if started and hijos else None
        resultado["fifo_cat_pid"] = pid_cat
        time.sleep(max(0.0, 22.0 - (time.monotonic() - inicio_cat)))
        with runner.log_lock:
            antes_int = runner.log[idx_cat:]
        resultado["fifo_before_sigint_s"] = time.monotonic() - inicio_cat
        resultado["fifo_cat_started"] = pid_cat is not None
        salio_antes = pid_cat is not None and re.search(
            rf"PROC: exit PID={pid_cat}\b", antes_int,
        ) is not None
        resultado["fifo_exit_before_sigint"] = salio_antes
        resultado["fifo_blocked_22s"] = bool(
            resultado["fifo_cat_started"] and not salio_antes
            and resultado["fifo_before_sigint_s"] >= 22.0
        )
        print(
            f"[T019-SHELL-FIFO] bloqueado_22s={resultado['fifo_blocked_22s']} "
            f"pared={resultado['fifo_before_sigint_s']:.3f} s salida_previa={salio_antes}",
            flush=True,
        )

        runner.send_raw("\x03")
        interrumpido = False
        if pid_cat is not None:
            interrumpido, _ = runner.wait_for_pattern(
                f"PROC: exit PID={pid_cat} name='/bin/cat' code=",
                start_idx=idx_cat, timeout=12,
            )
        resultado["fifo_sigint_exit"] = bool(interrumpido)
        idx_echo = runner.get_log_len()
        cmd_echo = "echo T019-SHELL-SIGINT-OK"
        runner.send_command(cmd_echo)
        recuperado, _ = esperar_marca(runner, "T019-SHELL-SIGINT-OK", idx_echo, 12, cmd_echo)
        resultado["shell_recovered"] = bool(recuperado)
        resultado["fifo_ok"] = bool(
            resultado["fifo_blocked_22s"] and interrumpido and recuperado
        )
        print(
            f"[T019-SHELL-SIGINT] exit={bool(interrumpido)} shell={bool(recuperado)} "
            f"ok={resultado['fifo_ok']}", flush=True,
        )
        runner.send_command("exit")

        resultado["ok"] = bool(resultado["pipe_ok"] and resultado["fifo_ok"])
        resultado["return_code"] = 0 if resultado["ok"] else 2
        print(f"[T019-SHELL] ok={resultado['ok']} rc={resultado['return_code']}", flush=True)
        return resultado["return_code"]
    except BaseException as exc:
        resultado["error"] = f"{type(exc).__name__}: {exc}"
        print(f"[FAIL ARNÉS] {resultado['error']}", flush=True)
        return 1
    finally:
        if runner is not None:
            try:
                runner.close()
            except Exception as exc:  # noqa: BLE001
                resultado["close_error"] = repr(exc)
            with runner.log_lock:
                serie = runner.log
            if args.serial:
                args.serial.parent.mkdir(parents=True, exist_ok=True)
                args.serial.write_text(serie, encoding="utf-8", errors="replace")
        if args.result:
            args.result.parent.mkdir(parents=True, exist_ok=True)
            args.result.write_text(
                json.dumps(resultado, indent=2, sort_keys=True) + "\n", encoding="utf-8",
            )


if __name__ == "__main__":
    raise SystemExit(main())
