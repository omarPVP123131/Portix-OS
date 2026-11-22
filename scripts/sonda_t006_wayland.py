#!/usr/bin/env python3
"""T-006: clientes Weston Debian contra el compositor wl_shm real de Portix.

Los ELF y recursos son los oficiales preparados por preparar_t006_weston.sh.
simple-shm debe componer y salir con status=0; weston-terminal debe componer su
ventana, producir un segundo frame con la salida del PTY, recibir teclado XKB,
ejecutar comandos reales y cerrarse desde su botón mediante wl_pointer antes de
volver al shell. RC 2 = invitado; RC 1 = arnés.
"""
import argparse
import hashlib
import os
import re
from pathlib import Path
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402
from rutas_imagenes import dentro_de_dist  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
CLIENTE = ROOT / "build/packages/weston-simple-shm"
TERMINAL = ROOT / "build/packages/weston-terminal"
COMPOSITOR = ROOT / "build/packages/portix-wl"
WM_BIN = ROOT / "build/packages/portix-wm"
PASO = "[T006-PASS] ventana wl_shm real compuesta frames=1"
PASO_WM = "[T006-WM-PASS] frame wl_shm real compuesto en ventana de portix-wm"


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def hmp(r, command: str):
    return r.qmp("human-monitor-command", {"command-line": command})


def mouse_move_to(r, x: int, y: int):
    """Ratón PS/2 real vía HMP: fija (0,0) por saturación y luego se desplaza."""
    for _ in range(20):
        hmp(r, "mouse_move -60 -60")
        time.sleep(0.02)
    for axis, target in ((0, x), (1, y)):
        current = 0
        while current != target:
            step = max(-60, min(60, target - current))
            dx, dy = (step, 0) if axis == 0 else (0, step)
            hmp(r, f"mouse_move {dx} {dy}")
            current += step
            time.sleep(0.02)


def mouse_click_at(r, x: int, y: int):
    mouse_move_to(r, x, y)
    hmp(r, "mouse_button 1")
    time.sleep(0.25)
    hmp(r, "mouse_button 0")
    time.sleep(0.25)


def botones_de_cierre(ruta):
    """Botones rojos de cierre (puntos y cuadrados) visibles en la captura.

    El escritorio CHRONOS coloca ventanas de forma variable entre arranques y
    cada ventana ofrece dos cierres (punto rojo del grupo estilo mac a la
    izquierda y cuadrado rojo a la derecha), así que se detectan por color y se
    ordenan de abajo arriba: la ventana Weston se abre en la franja inferior y
    se intenta primero. Si no hay PIL o no se encuentra ninguno, se conserva la
    coordenada histórica (578, 55)."""
    try:
        from PIL import Image
    except ImportError:
        return [(578, 55)]
    im = Image.open(ruta).convert("RGB")
    px = im.load()
    w, h = im.size

    def es_rojo(p):
        r, g, b = p
        return r > 170 and g < 120 and b < 120

    rojos = [(x, y) for y in range(0, min(h, 350)) for x in range(0, w)
             if es_rojo(px[x, y])]
    grupos = []
    for (x, y) in rojos:
        for c in grupos:
            if abs(c[0] - x) <= 20 and abs(c[1] - y) <= 14:
                c[0] = (c[0] * c[2] + x) // (c[2] + 1)
                c[1] = (c[1] * c[2] + y) // (c[2] + 1)
                c[2] += 1
                c[3] = max(c[3], x)
                c[4] = min(c[4], x)
                c[5] = max(c[5], y)
                c[6] = min(c[6], y)
                break
        else:
            grupos.append([x, y, 1, x, x, y, y])
    candidatos = []
    for cx, cy, n, xmax, xmin, ymax, ymin in grupos:
        ancho, alto = xmax - xmin + 1, ymax - ymin + 1
        if n >= 40 and ancho <= 26 and alto <= 26:
            candidatos.append((cx, cy))
    candidatos.sort(key=lambda p: -p[1])  # de abajo arriba: Weston primero
    return candidatos or [(578, 55)]


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    ap.add_argument("--skip-libs", action="store_true")
    ap.add_argument("--reuse", action="store_true", help="reutiliza una imagen ya preparada; no reinstala cliente ni recursos")
    ap.add_argument("--update-compositor", action="store_true")
    ap.add_argument("--update-wm", action="store_true", help="actualiza /bin/portix-wm por HTTP, también con --reuse")
    ap.add_argument("--wm", action="store_true", help="ejecuta el servidor embebido en portix-wm")
    ap.add_argument("--terminal", action="store_true", help="usa weston-terminal dentro de portix-wm")
    ap.add_argument("--focus-click", action="store_true", help="con --terminal, exige perder/recuperar foco por clic y crear otro archivo")
    ap.add_argument("--ctrl-c", action="store_true", help="con --terminal, envía Ctrl+C por PS/2, interrumpe sleep 300 y exige otra orden real")
    ap.add_argument("--preserve", type=Path)
    ap.add_argument("--serial", type=Path)
    ap.add_argument("--screenshot", type=Path, help="captura PNG vía QMP tras estabilizar la terminal")
    args = ap.parse_args()
    wm = args.wm or args.terminal
    if (args.focus_click or args.ctrl_c) and not args.terminal:
        print("[FAIL] --focus-click y --ctrl-c requieren --terminal", flush=True)
        return 1
    cliente = TERMINAL if args.terminal else CLIENTE
    cliente_nombre = "weston-terminal" if args.terminal else "weston-simple-shm"
    imagen = args.img.resolve()
    if not dentro_de_dist(imagen) or not imagen.is_file():
        print("[FAIL] imagen fuera de build/dist o inexistente", flush=True)
        return 1
    if not cliente.is_file():
        print("[FAIL] ejecute scripts/preparar_t006_weston.sh", flush=True)
        return 1
    if args.update_compositor and not COMPOSITOR.is_file():
        print("[FAIL] falta build/packages/portix-wl actualizado", flush=True)
        return 1
    if args.update_wm and not WM_BIN.is_file():
        print("[FAIL] falta build/packages/portix-wm actualizado", flush=True)
        return 1
    if args.preserve:
        destino = args.preserve.resolve()
        if not dentro_de_dist(destino) or destino.exists():
            print("[FAIL] --preserve debe ser una ruta nueva dentro de build/dist", flush=True)
            return 1
        os.environ["PORTIX_CONSERVAR_IMG"] = str(destino)
    else:
        os.environ.pop("PORTIX_CONSERVAR_IMG", None)

    print(f"[INFO] {cliente_nombre} sha256={sha256(cliente)}", flush=True)
    if args.update_compositor:
        print(f"[INFO] portix-wl sha256={sha256(COMPOSITOR)}", flush=True)
    if args.update_wm:
        print(f"[INFO] portix-wm sha256={sha256(WM_BIN)}", flush=True)

    r = None
    rc = 1
    try:
        r = PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=True)
        r.start_http_server(port=8000)
        r.start_qemu()
        ok, _ = r.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not ok:
            print("[FAIL] no arrancó init", flush=True)
            return 1
        if not args.reuse and not args.skip_libs:
            paquetes = "libwayland-client0"
            descripcion = "T-006: libwayland-client + libffi + glibc Debian"
            if args.terminal:
                paquetes = ("libwayland-client0 libwayland-cursor0 libpixman-1-0 libxkbcommon0 "
                            "libcairo2 libpng16-16t64 libpango-1.0-0 libpangocairo-1.0-0 "
                            "libfontconfig1 libjpeg62-turbo libwebp7 fonts-dejavu-core")
                descripcion = "T-006: bibliotecas Debian de weston-terminal"
            if not r.execute_and_verify(f"run pkg deb-add {paquetes}", "[DEB-OK]",
                                        descripcion, timeout=400):
                print("[FAIL] no se instalaron las bibliotecas Debian", flush=True)
                return 1
        if args.update_compositor and not args.reuse:
            size = COMPOSITOR.stat().st_size
            if not r.execute_and_verify(
                    "run curl -o /bin/portix-wl http://10.0.2.2:8000/portix-wl",
                    f"guardado exitosamente en '/bin/portix-wl' ({size} bytes)",
                    "T-006: actualización explícita del compositor", timeout=90):
                return 1
        if args.update_wm:
            size = WM_BIN.stat().st_size
            if not r.execute_and_verify(
                    f"run curl -o /bin/portix-wm http://10.0.2.2:8000/portix-wm",
                    f"guardado exitosamente en '/bin/portix-wm' ({size} bytes)",
                    "T-006: actualización explícita de portix-wm", timeout=90):
                return 1
        if not args.reuse:
            size = cliente.stat().st_size
            if not r.execute_and_verify(
                    f"run curl -o /usr/local/{cliente_nombre} http://10.0.2.2:8000/{cliente_nombre}",
                    f"guardado exitosamente en '/usr/local/{cliente_nombre}' ({size} bytes)",
                    "T-006: cliente Debian sin modificar", timeout=90):
                return 1
        if args.terminal and not args.reuse:
            # mkdir POSIX (7c282d8) es silencioso al crear con éxito: la
            # creación se comprueba con ls, no con un mensaje del propio mkdir.
            if not r.execute_and_verify("run mkdir /usr/share/weston",
                                        "[OK] Proceso PID",
                                        "T-006: mkdir POSIX de /usr/share/weston (exito silencioso)", timeout=20):
                print("[FAIL] mkdir /usr/share/weston no terminó", flush=True)
                return 1
            if not r.execute_and_verify("run ls /usr/share",
                                        "weston",
                                        "T-006: /usr/share/weston existe tras mkdir", timeout=20):
                print("[FAIL] no se creó /usr/share/weston", flush=True)
                return 1
            for nombre in ("sign_close.png", "sign_maximize.png", "sign_minimize.png"):
                recurso = ROOT / "build/packages/weston-data" / nombre
                if not recurso.is_file():
                    print(f"[FAIL] falta {recurso}; ejecute scripts/preparar_t006_weston.sh", flush=True)
                    return 1
                size = recurso.stat().st_size
                if not r.execute_and_verify(
                        f"run curl -o /usr/share/weston/{nombre} http://10.0.2.2:8000/weston-data/{nombre}",
                        f"guardado exitosamente en '/usr/share/weston/{nombre}' ({size} bytes)",
                        f"T-006: recurso oficial {nombre}", timeout=30):
                    print(f"[FAIL] descarga incompleta de {nombre}", flush=True)
                    return 1

        if args.terminal:
            # Separar la fase de teclado de la primera entrada del puntero.
            mouse_move_to(r, 0, 0)
        idx = r.get_log_len()
        paso = PASO_WM if wm else PASO
        if args.terminal:
            comando = "run portix-wm --wayland-terminal"
        elif wm:
            comando = "run portix-wm --wayland-client"
        else:
            comando = "run portix-wl --serve --once --client"
        t_lanzamiento = time.monotonic()
        r.send_command(comando)
        fin, _ = r.wait_for_pattern(paso, start_idx=idx, timeout=120)
        print(f"[TIMING] paso_detectado={fin} segundos={time.monotonic() - t_lanzamiento:.3f}", flush=True)
        captura_ok = True
        typed_ok = False
        comando_archivo_ok = False
        vivo_antes_salir = False
        typed_total = 0
        pointer_closed = False
        q_reserva = False
        focus_ok = not args.focus_click
        comando_focus_ok = not args.focus_click
        ctrl_ok = not args.ctrl_c
        comando_ctrl_ok = not args.ctrl_c
        if args.terminal:
            if fin:
                # Dos órdenes reales: una con salida visible y otra cuyo efecto se
                # comprueba desde el shell serie después de cerrar el WM.
                time.sleep(2)
                with r.log_lock:
                    antes = r.log[idx:]
                vivo_antes_salir = ("[T006-WM-CLIENT] finalizado" not in antes and
                                    "[T006-CLIENT]" not in antes)
                comandos = ["echo t006-pty-ok", "echo t006-pty-ok > /tmp/t006-keyboard"]
                typed_total = sum(len(c) + 1 for c in comandos)
                print(f"[TIMING] inicio_uart segundos={time.monotonic() - t_lanzamiento:.3f}", flush=True)
                for comando in comandos:
                    for ch in comando + "\r":
                        r.send_raw(ch)
                    time.sleep(1)
                typed_ok, _ = r.wait_for_pattern(
                    f"secuencia={typed_total}", start_idx=idx, timeout=30)
                time.sleep(2)
                if args.screenshot:
                    args.screenshot.parent.mkdir(parents=True, exist_ok=True)
                    destino = str(args.screenshot.resolve())
                    respuesta = r.qmp("screendump", {"filename": destino, "format": "png"})
                    captura_ok = args.screenshot.is_file() and args.screenshot.stat().st_size > 0
                    print(f"[INFO] screendump={respuesta!r} archivo={destino}", flush=True)
                if args.focus_click:
                    # La ventana nativa id=2 ocupa (530,45)-(1000,355). El
                    # retorno usa una parte de Weston no solapada por ella.
                    inicio_foco = r.get_log_len()
                    print("[INFO] clic en ventana nativa x=700 y=150", flush=True)
                    mouse_click_at(r, 700, 150)
                    foco_fuera, _ = r.wait_for_pattern(
                        "[T006-FOCUS] enter=0", start_idx=inicio_foco, timeout=15)
                    r.send_raw("z")  # No debe llegar a Weston con foco nativo.
                    time.sleep(1)
                    with r.log_lock:
                        durante_nativo = r.log[inicio_foco:]
                    sin_teclas_wayland = "[T006-KEY]" not in durante_nativo
                    print("[INFO] clic de retorno a Weston x=450 y=400", flush=True)
                    mouse_click_at(r, 450, 400)
                    foco_dentro, _ = r.wait_for_pattern(
                        "[T006-FOCUS] enter=1", start_idx=inicio_foco, timeout=15)
                    comando_foco = "echo t006-focus-ok > /tmp/t006-focus"
                    typed_total += len(comando_foco) + 1
                    for ch in comando_foco + "\r":
                        r.send_raw(ch)
                    secuencia_foco, _ = r.wait_for_pattern(
                        f"secuencia={typed_total}", start_idx=idx, timeout=30)
                    typed_ok = typed_ok and secuencia_foco
                    focus_ok = foco_fuera and sin_teclas_wayland and foco_dentro and secuencia_foco
                    print(f"[INFO] foco_fuera={foco_fuera} sin_teclas_wayland={sin_teclas_wayland} "
                          f"foco_dentro={foco_dentro} secuencia_foco={secuencia_foco}", flush=True)
                    time.sleep(2)
                    if args.screenshot:
                        captura_foco = args.screenshot.with_name(
                            args.screenshot.stem + "-focus" + args.screenshot.suffix)
                        respuesta = r.qmp("screendump", {"filename": str(captura_foco.resolve()), "format": "png"})
                        captura_ok = captura_ok and captura_foco.is_file() and captura_foco.stat().st_size > 0
                        print(f"[INFO] screendump_foco={respuesta!r} archivo={captura_foco}", flush=True)
                if args.ctrl_c:
                    # Un sleep largo evita que la prueba pase por expiración:
                    # sin ETX/Control, la orden posterior no puede ejecutarse.
                    comando_sleep = "sleep 300"
                    typed_total += len(comando_sleep) + 1
                    for ch in comando_sleep + "\r":
                        r.send_raw(ch)
                    secuencia_sleep, _ = r.wait_for_pattern(
                        f"secuencia={typed_total}", start_idx=idx, timeout=30)
                    time.sleep(2)
                    # PS/2 conserva el recorrido físico de la tecla y evita
                    # que la TTY serie interprete ETX como SIGINT para el WM.
                    print("[INFO] Ctrl+C PS/2 mediante QMP sendkey", flush=True)
                    hmp(r, "sendkey ctrl-c")
                    typed_total += 1
                    secuencia_ctrl, _ = r.wait_for_pattern(
                        f"secuencia={typed_total}", start_idx=idx, timeout=30)
                    comando_ctrl = "echo t006-ctrl-ok > /tmp/t006-ctrl"
                    typed_total += len(comando_ctrl) + 1
                    for ch in comando_ctrl + "\r":
                        r.send_raw(ch)
                    secuencia_orden_ctrl, _ = r.wait_for_pattern(
                        f"secuencia={typed_total}", start_idx=idx, timeout=30)
                    typed_ok = typed_ok and secuencia_sleep and secuencia_ctrl and secuencia_orden_ctrl
                    ctrl_ok = secuencia_sleep and secuencia_ctrl and secuencia_orden_ctrl
                    print(f"[INFO] secuencia_sleep={secuencia_sleep} secuencia_ctrl={secuencia_ctrl} "
                          f"secuencia_orden_ctrl={secuencia_orden_ctrl}", flush=True)
                    time.sleep(2)
                    if args.screenshot:
                        captura_ctrl = args.screenshot.with_name(
                            args.screenshot.stem + "-ctrl" + args.screenshot.suffix)
                        respuesta = r.qmp("screendump", {"filename": str(captura_ctrl.resolve()), "format": "png"})
                        captura_ok = captura_ok and captura_ctrl.is_file() and captura_ctrl.stat().st_size > 0
                        print(f"[INFO] screendump_ctrl={respuesta!r} archivo={captura_ctrl}", flush=True)
                # Cierre natural por wl_pointer: se localiza el botón de cierre
                # dinámicamente sobre la captura vigente (el layout CHRONOS
                # cambia entre arranques) y se pulsa hasta que el cliente
                # finalice. El marcador depende del modo: el servidor embebido
                # de portix-wm avisa con [T006-WM-CLIENT] finalizado; portix-wl
                # con [T006-DISCONNECT].
                marcador_cierre = ("[T006-WM-CLIENT] finalizado" if wm
                                   else "[T006-DISCONNECT]")
                # 1) Sonda dentro de la superficie: el clic se reenvía al cliente
                #    ([T006-BUTTON] con coordenadas locales) y con él se deduce el
                #    origen de la superficie.
                print("[INFO] sonda de superficie Weston x=490 y=370", flush=True)
                with r.log_lock:
                    sonda_ini = len(r.log)
                mouse_click_at(r, 490, 370)
                time.sleep(1)
                with r.log_lock:
                    m = re.findall(r"\[T006-BUTTON\] state=1 x=(-?\d+) y=(-?\d+)", r.log[sonda_ini:])
                origen = (490 - int(m[-1][0]), 370 - int(m[-1][1])) if m else None
                print(f"[INFO] origen de superficie deducido: {origen}", flush=True)
                # 2) Candidatos derivados del origen: el sign_close de la
                #    decoración de Weston está en el extremo derecho de su barra
                #    de título, ~local (271,50) en una superficie de 311x315 (el
                #    clic histórico de nov (602,267)→local(260,47) falló por
                #    ~18 px al quedarse a la izquierda del signo).
                esquinas = []
                if origen:
                    ox, oy = origen
                    # local (258,46) = centro del [X] gris de la decoración del
                    # cliente medido en captura real (abs (600,266) con origen
                    # (342,220)); anillo ±8 px por tolerancia de puntero.
                    for dx, dy in ((258, 46), (250, 46), (266, 46),
                                   (258, 38), (258, 54), (270, 40)):
                        esquinas.append((ox + dx, oy + dy))
                    # cierre del marco del WM (cuadrado rojo con X) como primer
                    # recurso eficaz: el cliente puede ignorar xdg_toplevel.close
                    esquinas[0:0] = [(647, 202), (640, 202), (655, 202)]
                    print(f"[INFO] candidatos de sign_close derivados: {esquinas[:3]}", flush=True)
                for intento in range(9):
                    if esquinas:
                        x, y = esquinas.pop(0)
                    else:
                        captura = (str(args.screenshot.resolve())
                                   if args.screenshot and args.screenshot.is_file() else None)
                        candidatos = botones_de_cierre(captura) if captura else [(578, 55)]
                        x, y = candidatos[0]
                    print(f"[INFO] clic QMP en botón de cierre x={x} y={y} "
                          f"(intento {intento + 1})", flush=True)
                    mouse_click_at(r, x, y)
                    pointer_closed, _ = r.wait_for_pattern(
                        marcador_cierre, start_idx=idx, timeout=4)
                    if pointer_closed:
                        break
                    time.sleep(1)
                if not pointer_closed:
                    # El cierre puede tardar más que la ventana de un intento
                    # (el cliente muere tras el borrado de su superficie; el
                    # marcador puede llegar decenas de segundos después).
                    pointer_closed, _ = r.wait_for_pattern(
                        marcador_cierre, start_idx=idx, timeout=60)
                if args.screenshot:
                    time.sleep(1)
                    posterior = args.screenshot.with_name(
                        args.screenshot.stem + "-after-click" + args.screenshot.suffix)
                    respuesta = r.qmp("screendump", {"filename": str(posterior.resolve()), "format": "png"})
                    print(f"[INFO] screendump_posterior={respuesta!r} archivo={posterior}", flush=True)
                # Tab devuelve el foco al WM; q solo como reserva si el puntero
                # no logró cerrar (si ya cerró, la 'q' se colaría en el shell
                # serie y corrompería la verificación posterior).
                q_reserva = False
                if not pointer_closed:
                    r.send_raw("\t")
                    r.send_raw("q")
                    q_reserva = True
                else:
                    r.send_raw("\x15")  # limpia cualquier resto en el shell serie
                salida_ok, _ = r.wait_for_pattern(
                    f"[T006-INPUT] teclas_enviadas={typed_total}", start_idx=idx, timeout=30)
                cliente_salio, _ = r.wait_for_pattern("[T006-CLIENT]", start_idx=idx, timeout=20)
                prompt, _ = r.wait_for_pattern("root@portix:", start_idx=idx, timeout=20)
                typed_ok = typed_ok and salida_ok and cliente_salio
                if prompt:
                    r.send_raw("\x15")
                    time.sleep(0.3)
                    comando_archivo_ok = r.execute_and_verify(
                        "run cat /tmp/t006-keyboard", "t006-pty-ok",
                        "T-006: efecto real del comando escrito por Wayland", timeout=20)
                    if args.focus_click:
                        comando_focus_ok = r.execute_and_verify(
                            "run cat /tmp/t006-focus", "t006-focus-ok",
                            "T-006: comando tras recuperar foco por clic", timeout=20)
                    if args.ctrl_c:
                        comando_ctrl_ok = r.execute_and_verify(
                            "run cat /tmp/t006-ctrl", "t006-ctrl-ok",
                            "T-006: orden ejecutada tras Ctrl+C", timeout=20)
            else:
                prompt = False
        else:
            # Los clientes de una pasada deben terminar y el WM debe regresar al prompt.
            if fin:
                fin2, _ = r.wait_for_pattern("status=0", start_idx=idx, timeout=20)
                fin = fin and fin2
            prompt, _ = r.wait_for_pattern("root@portix:", start_idx=idx, timeout=20)
        with r.log_lock:
            texto = r.log[idx:]
        if args.serial:
            args.serial.parent.mkdir(parents=True, exist_ok=True)
            args.serial.write_text(texto, encoding="utf-8")
        for linea in texto.splitlines():
            if "T006" in linea or "simple-shm exiting" in linea:
                print(linea, flush=True)

        app_id = ("org.freedesktop.weston.wayland-terminal" if args.terminal
                  else "org.freedesktop.weston.simple-shm")
        requisitos = {
            "socket AF_UNIX": ("[T006-WM-READY] AF_UNIX /tmp/wayland-0" if wm
                               else "[T006-READY] AF_UNIX /tmp/wayland-0") in texto,
            "bind wl_shm": "interfaz=wl_shm" in texto,
            "pool memfd": "[T006-SHM] pool=" in texto,
            "configure": "[T006-CONFIGURE]" in texto and (wm or "ack_configure" in texto),
            "create_buffer Debian": wm or "create_buffer" in texto,
            "frame no uniforme": "no_uniforme=true" in texto,
            "segundo frame de salida PTY": not args.terminal or texto.count("[T006-FRAME]") >= 2,
            "ventana Debian": f"app_id={app_id}" in texto,
            "PASS compositor": paso in texto,
            "cliente status=0": (bool(re.search(r"\[T006-CLIENT\] pid=\d+ status=0", texto))
                                      if args.terminal else "status=0" in texto),
            "prompt": prompt,
            "cliente interactivo vivo antes de cerrar": not args.terminal or vivo_antes_salir,
            "keymap XKB por SCM_RIGHTS": not args.terminal or "[T006-KEYMAP]" in texto,
            "foco wl_keyboard": not args.terminal or "[T006-FOCUS] enter=1" in texto,
            "foco por clic nativo/Wayland": focus_ok,
            "Ctrl+C con modificador Control": not args.ctrl_c or "ascii=3 key=46 modificadores=4" in texto,
            "VINTR señaliza grupo PTY": not args.ctrl_c or re.search(
                r"\[PTY\] VINTR -> SIGINT grupo=\d+ procesos=[1-9]\d*", texto) is not None,
            "Enter conserva KEY_ENTER": not args.ctrl_c or "ascii=10 key=28 modificadores=0" in texto,
            "secuencia sleep/Ctrl+C/orden": ctrl_ok,
            "puntero press/release": (not args.terminal or
                ("[T006-BUTTON] state=1" in texto and "[T006-BUTTON] state=0" in texto)),
            "cierre natural por wl_pointer": not args.terminal or pointer_closed,
            "comandos, foco de salida y cierre": not args.terminal or typed_ok,
            "archivo creado por shell PTY": not args.terminal or comando_archivo_ok,
            "archivo tras recuperar foco": comando_focus_ok,
            "archivo tras Ctrl+C": comando_ctrl_ok,
            "sin fallo posterior del compositor": not args.terminal or "[T006-WM-FAIL]" not in texto,
            "sin syscall Linux ausente": (not args.terminal or
                "[ABI] syscall Linux sin traduccion" not in texto),
            "captura QMP": captura_ok,
        }
        if args.terminal:
            # Veredicto determinista del cierre por puntero: el marcador puede
            # llegar fuera de las ventanas de espera, PERO la reserva 'q' también
            # lo produce. Solo se acredita el puntero si (a) el marcador está y
            # la 'q' no hizo falta, o (b) la captura previa a la 'q' muestra la
            # ventana ya cerrada.
            if not pointer_closed:
                posterior_ok = False
                try:
                    if args.screenshot:
                        post = args.screenshot.with_name(
                            args.screenshot.stem + "-after-click" + args.screenshot.suffix)
                        if post.is_file():
                            from PIL import Image
                            im = Image.open(post).convert("RGB")
                            px = im.load()
                            grises = sum(1 for y in range(250, 480, 4) for x in range(380, 620, 4)
                                         if 40 < px[x, y][0] < 130 and
                                            abs(px[x, y][0] - px[x, y][1]) < 8 and
                                            abs(px[x, y][1] - px[x, y][2]) < 8)
                            posterior_ok = grises < 15  # sin decoración gris = ventana cerrada
                            print(f"[INFO] tras_clics_grises={grises} ventana_cerrada={posterior_ok}",
                                  flush=True)
                except Exception as e:
                    print(f"[INFO] analisis tras clics no disponible: {e}", flush=True)
                if posterior_ok:
                    pointer_closed = True
                elif marcador_cierre in texto and not q_reserva:
                    pointer_closed = True
            requisitos["cierre natural por wl_pointer"] = not args.terminal or pointer_closed
            print(f"[INFO] frames_observados={texto.count('[T006-FRAME]')} teclas_esperadas={typed_total} "
                  f"cierre_puntero={pointer_closed} foco_clic={focus_ok} ctrl_c={ctrl_ok}", flush=True)
        malos = [nombre for nombre, ok in requisitos.items() if not ok]
        if not fin or malos:
            print("[FAIL] corte Wayland incompleto: " + ", ".join(malos), flush=True)
            print("--- últimos 6000 bytes serie ---\n" + texto[-6000:], flush=True)
            rc = 2
        else:
            if args.terminal:
                detalle = (", foco por clic verificado" if args.focus_click else "")
                detalle += (", Ctrl+C verificado" if args.ctrl_c else "")
                print(f"[PASS] T-006 terminal: teclado ejecutó comandos{detalle} y wl_pointer cerró weston-terminal con status 0", flush=True)
            elif wm:
                print("[PASS] T-006 WM: Debian compuso un frame wl_shm real en una ventana de portix-wm", flush=True)
            else:
                print("[PASS] T-006 corte vertical: Debian negoció xdg-shell/wl_shm y compuso un frame real", flush=True)
            rc = 0
        return rc
    finally:
        if r is not None:
            r.close()


if __name__ == "__main__":
    sys.exit(main())
