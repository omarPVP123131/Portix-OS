#!/usr/bin/env python3
"""T-248 (RFC-0015): el escritorio de una imagen sin bash ni nano (`build.py --sin-base`).

La imagen sin base sólo la construye la CI (job «Imagen sin base» de build.yml). Esta
sonda la arranca como un usuario y comprueba, con lo que portix-wm escribe en la serie
(«[WM-PTY] > <línea>» por cada línea terminada de la Terminal), que todo lo que el
escritorio dice se puede hacer en la ventana que tiene el foco:

  1. La Terminal abre la /bin/sh de Portix (no queda muerta) y avisa de cómo instalar bash.
  2. Cada tecla sale una sola vez: una orden no aparece repetida (antes, eco doble del pty).
  3. Una línea de 300 caracteres llega entera y sale dos veces (la orden y su salida).
  4. La orden del aviso, `pkg deb-add bash nano`, funciona tal cual en esa Terminal.
  5. Al salir de sh, Intro abre bash, ya instalado.

Capturas comprobadas (scripts/captura_png.py) de cada paso. Un fallo sale con != 0.

    python3 scripts/sonda_sin_base.py --img build/dist/portix.img --cache-local --evidencias build/sonda-sin-base
"""
from __future__ import annotations

import argparse
import os
from pathlib import Path
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402
from sonda_t006_wayland import hmp  # noqa: E402
from sonda_compilar_gui_linux import capturar_png, click_wm, limpiar_ruido  # noqa: E402
from sonda_ecosistema_gui_linux import sha256_de  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
INSTALL_BASE = "pkg deb-add bash nano"      # pty_session::INSTALL_BASE de portix-wm
NOTICE_WITHOUT_BASH = "Esta imagen no trae bash"
# Centro del área de la Terminal (ventana 2 de portix-wm) y la x de la Ayuda de primer arranque.
TERMINAL = (680, 250)
CLOSE_HELP = (689, 73)
KEYS = {" ": "spc", "-": "minus", ".": "dot", "/": "slash", "=": "equal", ",": "comma"}
LONG_LINE = "T248" + "abcdefghij" * 29 + "zz"   # 300 caracteres


def type_text(r: PortixHeadlessRunner, text: str) -> None:
    for ch in text:
        k = f"shift-{ch.lower()}" if ch.isupper() else KEYS.get(ch, ch)
        hmp(r, f"sendkey {k}")
        time.sleep(0.05)


def run_line(r: PortixHeadlessRunner, text: str) -> int:
    idx = r.get_log_len()
    type_text(r, text)
    hmp(r, "sendkey ret")
    return idx


def pty_lines(r: PortixHeadlessRunner, idx: int) -> list[str]:
    with r.log_lock:
        t = limpiar_ruido(r.log[idx:]).replace("\r", "")
    return [l.split("[WM-PTY] > ", 1)[1].rstrip() for l in t.splitlines() if "[WM-PTY] > " in l]


def wait_line(r: PortixHeadlessRunner, idx: int, predicate, timeout: float) -> bool:
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if any(predicate(l) for l in pty_lines(r, idx)):
            return True
        time.sleep(0.5)
    return False


def click_confirmed(r: PortixHeadlessRunner, x: int, y: int, pattern: str, attempts: int = 5) -> int:
    """Clic en (x, y) hasta que la serie diga `pattern`; devuelve el intento que valió (0: ninguno).

    El primer clic tras el arranque a veces no llega al WM con KVM (runs 50672505801 y
    50693136632: la Ayuda no se cerró y lo tecleado no fue a la Terminal), así que se confirma
    con su línea en la serie y se repite.
    """
    for n in range(1, attempts + 1):
        idx = r.get_log_len()
        click_wm(r, x, y)
        ok, _ = r.wait_for_pattern(pattern, start_idx=idx, timeout=5)
        if ok:
            return n
        print(f"[REINTENTO] clic en ({x}, {y}) sin «{pattern}» (intento {n})", flush=True)
    return 0


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--cache-local", action="store_true",
                    help="los .deb se sirven y guardan en el anfitrión (build/cache-pkgs)")
    ap.add_argument("--evidencias", dest="evidence_dir", type=Path, default=ROOT / "build/sonda-sin-base")
    ap.add_argument("--timeout-instalacion", dest="install_timeout", type=float, default=1500.0)
    args = ap.parse_args()

    image = args.img.resolve()
    if not dentro_de_dist(image) or not image.is_file():
        print("[FAIL] --img debe apuntar a un archivo existente en build/dist", flush=True)
        return 1
    print(f"[IMG-SHA256] {image} {sha256_de(image)}", flush=True)
    os.environ.pop("PORTIX_CONSERVAR_IMG", None)
    evidence = args.evidence_dir.resolve()
    evidence.mkdir(parents=True, exist_ok=True)
    v: dict[str, bool] = {}
    r = None
    try:
        r = PortixHeadlessRunner(str(image), verbose=False, silicon=True, conservar=True)
        r.start_https_server(port=8443)
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=180)
        if not ok:
            print("[FAIL] no arrancó init", flush=True)
            return 2
        if args.cache_local:
            r.send_command("write /etc/pkg/cache-local http://10.0.2.2:8000/cache?u=")
            time.sleep(0.3)

        # ── 1. La Terminal abre /bin/sh y avisa ─────────────────────────────
        opened, _ = r.wait_for_pattern("[WM-PTY] sh en /dev/pts/", timeout=180)
        ready, _ = r.wait_for_pattern("[WM-PTY] sh listo", timeout=60)
        time.sleep(3)
        with r.log_lock:
            t = r.log
        notice = any(NOTICE_WITHOUT_BASH in l and INSTALL_BASE in l for l in t.splitlines() if "[WM-PTY] aviso: " in l)
        v["1_terminal_sh"] = bool(opened and ready) and "[WM-PTY] no se pudo abrir" not in t and notice
        capturar_png(r, evidence / "1-escritorio-ayuda.png")
        help_closed = click_confirmed(r, *CLOSE_HELP, "[PORTIX-WM] Ayuda vista")
        time.sleep(2)
        capturar_png(r, evidence / "1-terminal-sh.png")
        print(f"[MEDICION 1] terminal_sh={v['1_terminal_sh']} abierta={bool(opened)} listo={bool(ready)} aviso={notice} "
              f"ayuda_cerrada_al_intento={help_closed}", flush=True)

        # ── 2. Sin eco doble ─────────────────────────────────────────────────
        focused = click_confirmed(r, *TERMINAL, f"[WM-CLICK] x={TERMINAL[0]} y={TERMINAL[1]} ws=1 consumido=false top=Some(1)")
        print(f"[FOCO] terminal_al_intento={focused}", flush=True)
        time.sleep(1)
        idx = run_line(r, "echo T248 una vez")
        wait_line(r, idx, lambda l: l == "T248 una vez", 20)
        time.sleep(1)
        ls = pty_lines(r, idx)
        v["2_eco_simple"] = ls.count("T248 una vez") == 1 and not any(l == "echo T248 una vez" for l in ls) \
            and sum(1 for l in ls if l.endswith("echo T248 una vez")) == 1
        print(f"[MEDICION 2] eco_simple={v['2_eco_simple']} lineas={ls[:6]!r}", flush=True)

        # ── 3. Línea de 300 caracteres ───────────────────────────────────────
        # Las filas de la rejilla (80 columnas) se escriben una a una: unidas, la línea sale
        # dos veces (la orden y lo que imprime echo), ni una más ni una menos.
        idx = run_line(r, f"echo {LONG_LINE}")
        end = time.monotonic() + 60
        while time.monotonic() < end and "".join(pty_lines(r, idx)).count(LONG_LINE) < 2:
            time.sleep(0.5)
        time.sleep(1)
        times = "".join(pty_lines(r, idx)).count(LONG_LINE)
        v["3_linea_300"] = times == 2
        capturar_png(r, evidence / "3-linea-larga.png")
        print(f"[MEDICION 3] linea_300={v['3_linea_300']} veces={times} (2 esperadas)", flush=True)

        # ── 4. La orden del aviso, tal cual, en esa Terminal ─────────────────
        idx = run_line(r, INSTALL_BASE)
        end = time.monotonic() + args.install_timeout
        state = "plazo"
        while time.monotonic() < end:
            ls = pty_lines(r, idx)
            if any("[DEB-OK] instalados:" in l or "[DEB-OK] nada que instalar" in l for l in ls):
                state = "ok"
                break
            if any("[DEB-FAIL]" in l or "command not found" in l or "no encontrado" in l for l in ls):
                state = "fallo"
                break
            time.sleep(1)
        v["4_orden_del_aviso"] = state == "ok"
        time.sleep(3)
        capturar_png(r, evidence / "4-pkg-deb-add.png")
        print(f"[MEDICION 4] orden_del_aviso={v['4_orden_del_aviso']} estado={state} "
              f"ultimas={pty_lines(r, idx)[-4:]!r}", flush=True)

        # ── 5. exit + Intro: bash ────────────────────────────────────────────
        idx = run_line(r, "exit")
        r.wait_for_pattern("[WM-PTY] sh termino", start_idx=idx, timeout=20)
        time.sleep(1)
        hmp(r, "sendkey ret")
        bash_ready, _ = r.wait_for_pattern("[WM-PTY] bash listo", start_idx=idx, timeout=60)
        v["5_bash_tras_instalar"] = bool(bash_ready)
        time.sleep(2)
        capturar_png(r, evidence / "5-terminal-bash.png")
        print(f"[MEDICION 5] bash_tras_instalar={v['5_bash_tras_instalar']}", flush=True)
    finally:
        if r is not None:
            with r.log_lock:
                (evidence / "SONDA-SIN-BASE.serial.log").write_text(r.log, errors="replace")
            r.close()
    ok = len(v) == 5 and all(v.values())
    print(f"[RESUMEN SIN BASE] {'PASS' if ok else 'FAIL'} " + " ".join(f"{k}={x}" for k, x in v.items()), flush=True)
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
