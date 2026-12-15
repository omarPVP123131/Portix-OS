#!/usr/bin/env python3
"""T-226 (RFC-0016): DOOM de Debian dentro de Portix, instalado dentro y medido.

Decisión del usuario: la imagen no trae DOOM. Se instala dentro de Portix, con red, con
`pkg deb-add chocolate-doom freedoom`, y se lanza desde el icono «DOOM» de portix-wm.
Esta sonda hace lo mismo que haría el usuario, sobre la imagen recién construida:

  1. El icono sin DOOM instalado: portix-wm dice cómo instalarlo ([WM-DOOM] no instalado).
  2. `pkg deb-add chocolate-doom freedoom`: binarios de Debian trixie sin modificar
     (chocolate-doom 3.1.0, SDL2, SDL2_mixer, FluidSynth...) y los IWAD de Freedoom.
  3. Timedemo bajo portix-wm: chocolate-doom compone su primer frame en una ventana
     Wayland, reproduce DEMO1 entero y sale imprimiendo «timed N gametics in M realtics»;
     de ahí salen los fps. Captura de pantalla comprobada (scripts/captura_png.py).
  4. El icono con DOOM instalado: lo lanza ([WM-DOOM] lanzado) y su ventana pinta fotogramas
     (dos capturas de la demo comparadas dentro de la ventana). Después, solo con teclas
     entregadas por el compositor (clic, q, q, Enter, y), se sale por el menú «Quit Game» y el
     proceso termina con estado 0 ([WM-DOOM] terminado ... status=0).

Nada se da por bueno sin su medición impresa ([MEDICION n]); un fallo sale con != 0.
Con KVM (la CI) tarda unos minutos; con TCG, bastante más.

    python3 scripts/sonda_doom.py --img build/dist/portix.img --cache-local --evidencias build/sonda-doom
"""
from __future__ import annotations

import argparse
import os
from pathlib import Path
import re
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402
from sonda_t006_wayland import hmp, mouse_move_to  # noqa: E402
from sonda_compilar_gui_linux import capturar_png, click_wm, esperar_deb_add, limpiar_ruido  # noqa: E402
from sonda_ecosistema_gui_linux import cerrar_sesion_wm, geometria_slot, run_espera, sha256_de  # noqa: E402
from captura_png import MIN_COLORES, colores_distintos, pixeles_distintos  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]

PKGS_DOOM = "chocolate-doom freedoom"
# EGL/GLES2 de Mesa: SDL2 por Wayland pinta siempre con una textura de GL y chocolate-doom no
# depende de ellas (sin ellas, #PF en Wayland_DestroyWindow, run 49623144315). Es la segunda orden
# que da el icono (DOOM_INSTALAR_GL en portix-wm).
PKGS_DOOM_GL = "libegl1 libgles2 libopengl0"
LIBS_GL = ("/usr/lib/x86_64-linux-gnu/libEGL.so.1", "/usr/lib/x86_64-linux-gnu/libGLESv2.so.2",
           "/usr/lib/x86_64-linux-gnu/libOpenGL.so.0")
DOOM_BIN = "/usr/games/chocolate-doom"
IWAD = "/usr/share/games/doom/freedoom1.wad"
# Lo mismo que lanza el icono (userland/bin/portix-wm/src/main.rs, doom_argumentos) más el
# timedemo, que reproduce DEMO1 a toda velocidad y sale con el resultado.
ARGS_TIMEDEMO = f"-iwad {IWAD} -window -geometry 640x480 -nosound -nogui -nograbmouse -timedemo demo1"
# Centro del sexto icono del escritorio (draw_desktop_icons: x=24, y=32+i*68, 48x44).
ICONO_DOOM = (48, 32 + 5 * 68 + 22)
# Dos capturas de la demo con 3 s de diferencia: en 640x480 cambian decenas de miles de píxeles;
# una ventana congelada, ninguno (el cursor queda fuera de la caja).
MIN_PIXELES_CAMBIADOS = 2000
RE_TIMEDEMO = re.compile(r"timed (\d+) gametics in (\d+) realtics(?: \(([\d.]+) fps\))?")


def fps_de(texto: str) -> tuple[int, int, float] | None:
    """(gametics, realtics, fps) del final de un timedemo; fps = 35 * gametics / realtics."""
    m = None
    for m in RE_TIMEDEMO.finditer(texto):
        pass
    if m is None:
        return None
    game, real = int(m[1]), int(m[2])
    fps = float(m[3]) if m[3] else (35.0 * game / real if real else 0.0)
    return game, real, fps


def slot_de_frame(texto: str) -> int | None:
    """Ranura Wayland del primer frame compuesto ([T006-WM-PASS] ... slot=N)."""
    m = re.search(r"\[T006-WM-PASS\] frame wl_shm real compuesto en ventana de portix-wm slot=(\d+)", texto)
    return int(m[1]) if m else None


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--cache-local", action="store_true",
                    help="los .deb se sirven y guardan en el anfitrión (build/cache-pkgs)")
    ap.add_argument("--evidencias", type=Path, default=ROOT / "build/sonda-doom")
    ap.add_argument("--timeout-instalacion", type=float, default=2400.0)
    ap.add_argument("--timeout-timedemo", type=float, default=900.0)
    args = ap.parse_args()

    imagen = args.img.resolve()
    if not dentro_de_dist(imagen) or not imagen.is_file():
        print("[FAIL] --img debe apuntar a un archivo existente en build/dist", flush=True)
        return 1
    print(f"[IMG-SHA256] {imagen} {sha256_de(imagen)}", flush=True)
    os.environ.pop("PORTIX_CONSERVAR_IMG", None)
    evid = args.evidencias.resolve()
    evid.mkdir(parents=True, exist_ok=True)
    serial_path = evid / "SONDA-DOOM.serial.log"

    r = None
    v: dict[str, bool] = {}
    try:
        r = PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=True)
        r.start_https_server(port=8443)
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=120)
        if not ok:
            print("[FAIL] no arrancó init", flush=True)
            return 2
        if args.cache_local:
            r.send_command("write /etc/pkg/cache-local http://10.0.2.2:8000/cache?u=")
            time.sleep(0.3)
        idx = r.get_log_len()
        r.send_command("run pkg install busybox-static")
        r.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=idx, timeout=120)
        with r.log_lock:
            t = r.log[idx:]
        if "[+] SHA-256 verificado:" not in t and "ya esta instalado" not in t:
            print("[FAIL] no se pudo instalar busybox-static", flush=True)
            return 2

        # ── 1. El icono sin DOOM: dice cómo instalarlo ──────────────────────
        mouse_move_to(r, 0, 0)
        idx = r.get_log_len()
        r.send_command("run portix-wm")
        r.wait_for_pattern("[PORTIX-WM] Menu de inicio:", start_idx=idx, timeout=60)
        time.sleep(1.0)
        click_wm(r, *ICONO_DOOM)
        aviso, _ = r.wait_for_pattern("[WM-DOOM] no instalado", start_idx=idx, timeout=30)
        cerrar_sesion_wm(r, idx)
        with r.log_lock:
            t1 = limpiar_ruido(r.log[idx:])
        v["1_icono_sin_doom"] = (bool(aviso) and DOOM_BIN in t1 and PKGS_DOOM in t1
                                 and PKGS_DOOM_GL in t1)
        print(f"[MEDICION 1] icono_sin_doom={v['1_icono_sin_doom']}", flush=True)
        if not v["1_icono_sin_doom"]:
            print("[DIAG ICONO SIN DOOM]\n" + t1[-2500:], flush=True)

        # ── 2. pkg deb-add chocolate-doom freedoom ───────────────────────────
        t0 = time.monotonic()
        inst = esperar_deb_add(r, f"run pkg deb-add {PKGS_DOOM}", "chocolate-doom + Freedoom",
                               args.timeout_instalacion)
        inst_gl = inst and esperar_deb_add(r, f"run pkg deb-add {PKGS_DOOM_GL}", "EGL/GLES2 de Mesa",
                                           args.timeout_instalacion)
        dt_inst = time.monotonic() - t0
        t_ls = run_espera(r, f"run /bin/busybox ls -l {DOOM_BIN} /usr/share/games/doom/ {' '.join(LIBS_GL)}", 30)
        v["2_instalado_dentro"] = (inst and inst_gl and DOOM_BIN in t_ls and "freedoom1.wad" in t_ls
                                   and "freedoom2.wad" in t_ls and all(l in t_ls for l in LIBS_GL)
                                   and "No such file" not in t_ls)
        print(f"[MEDICION 2] instalado_dentro={v['2_instalado_dentro']} ({dt_inst:.0f}s)", flush=True)
        if not v["2_instalado_dentro"]:
            print("[DIAG INSTALACION]\n" + t_ls[-2000:], flush=True)
            return 2

        # ── 3. Timedemo bajo portix-wm: frame, captura y fps ────────────────
        idx = r.get_log_len()
        r.send_command_paced(f"run portix-wm --wayland-exec {DOOM_BIN} {ARGS_TIMEDEMO}")
        frame, _ = r.wait_for_pattern("[T006-WM-PASS]", start_idx=idx, timeout=300)
        snap = False
        if frame:
            time.sleep(3.0)  # en plena demo, no en la pantalla de carga
            snap = capturar_png(r, evid / "DOOM-TIMEDEMO.png")
        fin_demo, _ = r.wait_for_pattern("realtics", start_idx=idx, timeout=args.timeout_timedemo)
        time.sleep(1.0)
        cerrar_sesion_wm(r, idx, timeout=60)
        with r.log_lock:
            t3_raw = r.log[idx:]
        t3 = limpiar_ruido(t3_raw)
        res = fps_de(t3_raw)
        for line in t3.splitlines():
            if any(k in line for k in ("I_InitGraphics", "W_Init", "IWAD", "timed ", "Error", "[T006-CLIENT")):
                print("  " + line.strip()[:200], flush=True)
        v["3_timedemo"] = bool(frame) and snap and bool(fin_demo) and res is not None and res[0] > 0
        detalle = f"gametics={res[0]} realtics={res[1]} fps={res[2]:.1f}" if res else "sin resultado"
        print(f"[MEDICION 3] timedemo={v['3_timedemo']} frame={bool(frame)} captura={snap} {detalle}",
              flush=True)
        if not v["3_timedemo"]:
            print("[DIAG TIMEDEMO]\n" + t3[-4000:], flush=True)

        # ── 4. El icono con DOOM instalado: pinta, responde a teclas y sale limpio ──
        mouse_move_to(r, 0, 0)
        idx = r.get_log_len()
        r.send_command("run portix-wm")
        r.wait_for_pattern("[PORTIX-WM] Menu de inicio:", start_idx=idx, timeout=60)
        time.sleep(1.0)
        click_wm(r, *ICONO_DOOM)
        lanzado, _ = r.wait_for_pattern("[WM-DOOM] lanzado", start_idx=idx, timeout=30)
        frame4, bruto = (r.wait_for_pattern("[T006-WM-PASS]", start_idx=idx, timeout=300)
                         if lanzado else (False, ""))
        caja, pintando, colores, cambios = None, False, None, None
        if frame4:
            time.sleep(6.0)  # la pantalla de título ya dio paso a la demo
            with r.log_lock:
                t4a = limpiar_ruido(r.log[idx:])
            slot = slot_de_frame(t4a)
            geo = geometria_slot(t4a, slot) if slot is not None else None
            if geo:
                x, y, w, h = geo
                caja = (x + 2, y + 30, max(1, w - 4), max(1, h - 32))  # superficie, sin marco
            a, b = evid / "DOOM-ESCRITORIO.png", evid / "DOOM-ESCRITORIO-2.png"
            snap_a = capturar_png(r, a)
            time.sleep(3.0)
            snap_b = capturar_png(r, b)
            if caja and snap_a and snap_b:
                colores = colores_distintos(a, caja=caja)
                cambios = pixeles_distintos(a, b, caja)
                pintando = (colores or 0) >= MIN_COLORES and (cambios or 0) >= MIN_PIXELES_CAMBIADOS
        print(f"[INFO] ventana DOOM caja={caja} colores={colores} pixeles_cambiados={cambios}", flush=True)

        terminado, estado = False, None
        if frame4 and caja:
            # Teclas, como un usuario: el clic en la superficie la enfoca (y en la demo abre el
            # menú); «q» abre el menú o salta a «Quit Game» si ya estaba abierto; la segunda
            # «q» deja el cursor en «Quit Game» en los dos casos; Enter pide confirmación; «y».
            x, y, w, h = caja
            idx_k = r.get_log_len()
            click_wm(r, x + w // 2, y + h // 2)
            for tecla, pausa in (("q", 1.0), ("q", 1.0), ("ret", 1.5), ("y", 0.5)):
                hmp(r, f"sendkey {tecla}")
                time.sleep(pausa)
            terminado, bruto_t = r.wait_for_pattern("[WM-DOOM] terminado", start_idx=idx_k, timeout=90)
            with r.log_lock:
                t_k = limpiar_ruido(r.log[idx_k:])
            m = re.search(r"\[WM-DOOM\] terminado pid=\d+ status=(-?\d+)", t_k)
            estado = int(m[1]) if m else None
            teclas = len(re.findall(r"\[T006-KEY\] fd=", t_k))
            descartadas = len(re.findall(r"\[T006-KEY-DROP\]", t_k))
            print(f"[INFO] teclas entregadas a DOOM={teclas} descartadas={descartadas} "
                  f"terminado={bool(terminado)} status={estado}", flush=True)
        cerrar_sesion_wm(r, idx, timeout=60)
        with r.log_lock:
            t4 = limpiar_ruido(r.log[idx:])
        v["4a_icono_lanza_y_pinta"] = bool(lanzado) and bool(frame4) and pintando
        v["4b_teclas_y_salida_limpia"] = bool(terminado) and estado == 0
        print(f"[MEDICION 4a] icono_lanza_y_pinta={v['4a_icono_lanza_y_pinta']} frame={bool(frame4)} "
              f"colores={colores} pixeles_cambiados={cambios}", flush=True)
        print(f"[MEDICION 4b] teclas_y_salida_limpia={v['4b_teclas_y_salida_limpia']} status={estado}",
              flush=True)
        if not (v["4a_icono_lanza_y_pinta"] and v["4b_teclas_y_salida_limpia"]):
            print("[DIAG ICONO CON DOOM]\n" + t4[-3500:], flush=True)

        with r.log_lock:
            serial_path.write_text(r.log, encoding="utf-8", errors="replace")
        resumen = " ".join(f"{k}={val}" for k, val in v.items())
        print(f"[RESUMEN DOOM] {resumen}" + (f" fps={res[2]:.1f}" if res else ""), flush=True)
        return 0 if all(v.values()) else 3
    finally:
        if r is not None:
            try:
                with r.log_lock:
                    serial_path.write_text(r.log, encoding="utf-8", errors="replace")
            except Exception:
                pass
            try:
                r.close()
            except Exception:
                pass


if __name__ == "__main__":
    raise SystemExit(main())
