#!/usr/bin/env python3
"""Control e inyección EXPLÍCITA sobre v52 para estudiar T-032, no para repararlo.

En dos máquinas aisladas se detiene el BSP tras los IDENTIFY de los dos slots
primarios. La variante inyectada cambia AL a cero DESPUÉS de la lectura real
pero antes de su comprobación; el control hace las mismas pausas sin cambiar AL.
La traza IDE de QEMU registra el valor real ANTERIOR a la inyección. El núcleo
ni las imágenes originales se modifican. Sólo funciona con el kernel v52 y el
ensamblado verificado abajo; un cambio de bytes, dirección o slot aborta.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import socket
import tempfile
import time

if __package__:
    from .headless_runner import PortixHeadlessRunner
    from .rutas_imagenes import dentro_de_dist
    from .sonda_ata_b203 import (argumentos_traza, clasificar_arranque,
                                  conmutar_estado_alternativo, sha256,
                                  traza_incluye_reset_primario)
else:
    from headless_runner import PortixHeadlessRunner
    from rutas_imagenes import dentro_de_dist
    from sonda_ata_b203 import (argumentos_traza, clasificar_arranque,
                                 conmutar_estado_alternativo, sha256,
                                 traza_incluye_reset_primario)

ROOT = Path(__file__).resolve().parents[1]
EVIDENCIA = ROOT / "docs/evidencias/t032"
KERNEL_SHA256 = "d4d0bd9d9dc65e48682d8826f29d756ae4ac5fa6410d5e5001e834fe6214ac7b"
KERNEL_BYTES = 3_397_416
KERNEL_OFFSET = 68 * 512
BP = 0xffffffff8027e2ee       # test al,al en AtaBus::scan, con kernel v52 exacto
INSTRUCCIONES = bytes.fromhex("84c00f846aff")
LIMITE_TRAZA = 128 * 1024 * 1024


class GdbRemoto:
    """Subconjunto con ACK y checksum del protocolo GDB remoto de QEMU."""
    def __init__(self, ruta, timeout=25):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(timeout)
        try:
            self.sock.connect(str(ruta))
        except BaseException:
            self.sock.close()
            raise

    def cerrar(self):
        self.sock.close()

    def _recibir(self, n):
        bloques = bytearray()
        while len(bloques) < n:
            b = self.sock.recv(n - len(bloques))
            if not b:
                raise ConnectionError("GDB cerró la conexión")
            bloques.extend(b)
        return bytes(bloques)

    def comando(self, contenido, esperar=True):
        dato = contenido.encode("ascii")
        if b"#" in dato or b"$" in dato:
            raise ValueError("comando GDB inválido")
        self.sock.sendall(b"$" + dato + b"#" + f"{sum(dato) & 255:02x}".encode())
        if self._recibir(1) != b"+":
            raise RuntimeError("GDB no confirmó el paquete")
        if not esperar:
            return None
        if self._recibir(1) != b"$":
            raise RuntimeError("respuesta GDB sin cabecera")
        respuesta = bytearray()
        while True:
            c = self._recibir(1)
            if c == b"#":
                break
            respuesta.extend(c)
            if len(respuesta) > 16384:
                raise RuntimeError("respuesta GDB demasiado grande")
        recibida = int(self._recibir(2), 16)
        if recibida != sum(respuesta) & 255:
            self.sock.sendall(b"-")
            raise RuntimeError("checksum GDB incorrecto")
        self.sock.sendall(b"+")
        return respuesta.decode("ascii")

    def registro(self, indice, tamano=8):
        dato = self.comando(f"p{indice:x}")
        try:
            b = bytes.fromhex(dato)
        except ValueError as e:
            raise RuntimeError(f"registro GDB {indice:x} inválido: {dato}") from e
        if len(b) != tamano:
            raise RuntimeError(f"registro GDB {indice:x} mide {len(b)}, no {tamano}")
        return int.from_bytes(b, "little")

    def memoria(self, direccion, n):
        dato = self.comando(f"m{direccion:x},{n:x}")
        try:
            b = bytes.fromhex(dato)
        except ValueError as e:
            raise RuntimeError(f"memoria GDB inválida: {dato}") from e
        if len(b) != n:
            raise RuntimeError("lectura GDB truncada")
        return b

    def escribir_rax(self, valor):
        r = self.comando("P0=" + valor.to_bytes(8, "little").hex())
        if r != "OK" or self.registro(0) != valor:
            raise RuntimeError("no se pudo verificar RAX inyectado")


def qmp(runner, comando, argumentos=None):
    dato = runner.qmp(comando, argumentos)
    try:
        obj = json.loads(dato)
    except (TypeError, ValueError, UnicodeError) as e:
        raise RuntimeError(f"QMP {comando}: respuesta inválida {dato!r}") from e
    if "return" not in obj:
        raise RuntimeError(f"QMP {comando}: {obj}")
    return obj["return"]


def comprobar_imagen(imagen, esperado):
    if not dentro_de_dist(imagen) or not imagen.is_file():
        raise ValueError("imagen fuera de build/dist o inexistente")
    if not re.fullmatch(r"[0-9a-f]{64}", esperado) or sha256(imagen) != esperado:
        raise ValueError("SHA-256 de imagen incorrecto")
    with imagen.open("rb") as f:
        f.seek(KERNEL_OFFSET)
        digest = hashlib.sha256(f.read(KERNEL_BYTES)).hexdigest()
    if digest != KERNEL_SHA256:
        raise ValueError("la imagen no contiene el kernel v52 exacto")


def comprimir_y_verificar(original):
    """Nunca elimina la fuente hasta verificar su SHA tras descomprimir."""
    destino = original.with_name(original.name + ".gz")
    if destino.exists():
        raise FileExistsError(destino)
    antes = sha256(original)
    try:
        with original.open("rb") as src, destino.open("xb") as raw:
            with gzip.GzipFile(filename="", mode="wb", fileobj=raw, compresslevel=9, mtime=0) as z:
                shutil.copyfileobj(src, z, 1024 * 1024)
        h = hashlib.sha256()
        with gzip.open(destino, "rb") as z:
            for bloque in iter(lambda: z.read(1024 * 1024), b""):
                h.update(bloque)
        if h.hexdigest() != antes:
            raise RuntimeError("la traza comprimida no conserva sus bytes")
    except BaseException:
        # Conservar la traza original y el archivo parcial para diagnóstico.
        raise
    comprimido = sha256(destino)
    original.unlink()
    return {"archivo": str(destino), "sha256_contenido": antes, "sha256_gzip": comprimido}


def verificar_salida(modo, serie, hits):
    ok, concluido, detalle = clasificar_arranque(serie)
    if len(hits) != 2 or [h["slot"] for h in hits] != [0, 1]:
        return False, "faltan paradas verificadas en los dos slots primarios"
    if hits[0]["al_real"] != 0x58:
        return False, "el disco no devolvió el estado 0x58 esperado en master"
    if modo == "control":
        if any(h["al_despues"] != h["al_real"] for h in hits):
            return False, "el control modificó AL"
        if not (ok and concluido):
            return False, f"control no arrancó: {detalle}"
        return True, "control sin inyección: ATA primario + ext2 + PID 1"
    if modo != "inyectar":
        return False, "modo desconocido"
    s = serie.replace("\r", "")
    condiciones = (
        all(h["al_despues"] == 0 for h in hits),
        not ok and concluido,
        "[ INF ] ATA  ningun drive detectado" in s,
        "[FS] dev0_kind=0" in s,
        "[FS] After mount block, mount_ok=0" in s,
        "[MODO DEGRADADO] raiz ext2 no montada o sin /bin/init: sin PID 1" in s,
        "[EXT2] montado en / (raiz):" not in s,
        "[R3] init process PID=1 registered" not in s,
    )
    if not all(condiciones):
        return False, f"inyección sin fenotipo completo: condiciones={condiciones}; {detalle}"
    return True, "fallo INYECTADO observado: sin ATA, sin raíz y sin PID 1"


def ejecutar(imagen, sha_esperado, modo, etiqueta, plazo=30):
    if modo not in ("control", "inyectar") or not re.fullmatch(r"[a-z0-9-]{1,40}", etiqueta):
        raise ValueError("modo o etiqueta inválidos")
    if not 10 <= plazo <= 45:
        raise ValueError("plazo fuera de 10–45 s")
    imagen = imagen.resolve()
    comprobar_imagen(imagen, sha_esperado)
    EVIDENCIA.mkdir(parents=True, exist_ok=True)
    prefijo = EVIDENCIA / f"{etiqueta}-{modo}"
    serial = prefijo.with_name(prefijo.name + "-serial.log")
    metadatos = prefijo.with_name(prefijo.name + "-resultado.json")
    traza = prefijo.with_name(prefijo.name + "-ide.log")
    comprimido = traza.with_name(traza.name + ".gz")
    if any(p.exists() for p in (serial, metadatos, traza, comprimido)):
        raise FileExistsError("la etiqueta ya tiene evidencia; no se sobrescribe")
    datos = {"modo": modo, "imagen": str(imagen), "sha256_imagen": sha_esperado,
             "sha256_kernel_v52": KERNEL_SHA256, "direccion_test": f"0x{BP:016x}",
             "naturaleza": "pausas de GDB" + (" y AL forzado; NO es fallo natural" if modo == "inyectar" else " sin inyección"),
             "hits": [], "resultado_experimento": "FAIL", "resultado_arranque": "desconocido"}
    r = None
    g = None
    serie = ""
    alternativo_activo = False
    alternativo_desactivado = False
    completo = False
    detalle = "no ejecutado"
    # El directorio propio protege el socket frente a rutas de otras pruebas.
    with tempfile.TemporaryDirectory(prefix="portix-t032-gdb-") as temporal:
        sock = Path(temporal) / "gdb.sock"
        try:
            r = PortixHeadlessRunner(str(imagen), verbose=False, silicon=True, conservar=False)
            r.start_qemu(qemu_args=argumentos_traza(traza) + ["-gdb", f"unix:{sock},server=on,wait=off"])
            datos["qemu"] = r.proc.args
            if not r.wait_for_pattern("[ INF ] HW", timeout=15)[0]:
                raise RuntimeError("no se alcanzó HW antes de instalar el breakpoint")
            qmp(r, "stop")
            if qmp(r, "query-status").get("status") != "paused":
                raise RuntimeError("QEMU no se pausó antes de conectar GDB")
            g = GdbRemoto(sock)
            datos["gdb_capacidades"] = g.comando("qSupported:multiprocess+")
            if not g.comando("?").startswith("T05"):
                raise RuntimeError("GDB no informó una pausa comprobable")
            instruccion = g.memoria(BP, len(INSTRUCCIONES))
            datos["instruccion_en_memoria"] = instruccion.hex()
            if instruccion != INSTRUCCIONES:
                raise RuntimeError("la instrucción en memoria no coincide con el kernel v52")
            if not conmutar_estado_alternativo(r, True):
                raise RuntimeError("QMP no activó lecturas de estado alternativo")
            alternativo_activo = True
            if g.comando(f"Z0,{BP:x},1") != "OK":
                raise RuntimeError("no se pudo instalar breakpoint")
            for slot in (0, 1):
                parada = g.comando("c")
                if not parada.startswith("T05"):
                    raise RuntimeError(f"parada inesperada GDB: {parada}")
                rax, rbp, rsp, r12, rip = (g.registro(i) for i in (0, 6, 7, 12, 16))
                slot_real = int.from_bytes(g.memoria(rsp + 0x20, 8), "little")
                if (rip, r12, rbp, slot_real) != (BP, 0x1f0, 0x3f6, slot):
                    raise RuntimeError(f"breakpoint fuera del slot esperado: rip={rip:x} base={r12:x} ctrl={rbp:x} slot={slot_real}")
                if slot == 0 and rax & 0xff != 0x58:
                    raise RuntimeError(f"estado real master inesperado: AL={rax & 0xff:02x}")
                despues = rax & ~0xff if modo == "inyectar" else rax
                if modo == "inyectar":
                    g.escribir_rax(despues)
                if g.comando(f"z0,{BP:x},1") != "OK":
                    raise RuntimeError("no se pudo retirar breakpoint para single-step")
                if not g.comando("s").startswith("T05") or g.registro(16) != BP + 2:
                    raise RuntimeError("single-step no ejecutó test al,al")
                eflags = g.registro(17, 4)
                zf = bool(eflags & 0x40)
                if zf != ((despues & 0xff) == 0):
                    raise RuntimeError("ZF no refleja el valor de AL después de test")
                datos["hits"].append({"slot": slot, "rip": f"0x{rip:016x}",
                    "base": f"0x{r12:04x}", "control": f"0x{rbp:04x}",
                    "al_real": rax & 0xff, "al_despues": despues & 0xff, "zf": zf})
                if slot == 0 and g.comando(f"Z0,{BP:x},1") != "OK":
                    raise RuntimeError("no se pudo reinstalar breakpoint para el segundo slot")
            g.comando("c", esperar=False)
            fin = time.monotonic() + plazo
            while time.monotonic() < fin:
                with r.log_lock:
                    serie = r.log
                if traza.exists() and traza.stat().st_size > LIMITE_TRAZA:
                    raise RuntimeError("traza superó 128 MiB")
                if alternativo_activo and ("[FS] dev0_kind=" in serie or "[MODO DEGRADADO]" in serie):
                    if not conmutar_estado_alternativo(r, False):
                        raise RuntimeError("QMP no desactivó lecturas de estado alternativo")
                    alternativo_activo = False
                    alternativo_desactivado = True
                ok, concluido, _ = clasificar_arranque(serie)
                if modo == "control" and ok and concluido:
                    break
                if modo == "inyectar" and "[MODO DEGRADADO] raiz ext2 no montada o sin /bin/init: sin PID 1" in serie:
                    break
                if r.proc.poll() is not None:
                    raise RuntimeError("QEMU terminó antes del resultado esperado")
                time.sleep(0.05)
            else:
                raise RuntimeError(f"agotado el plazo de {plazo:g} s")
            completo, detalle = verificar_salida(modo, serie, datos["hits"])
            datos["resultado_arranque"] = "PASS" if ok else "FAIL_DELIBERADO" if modo == "inyectar" else "FAIL"
        except Exception as e:
            detalle = f"{type(e).__name__}: {e}"
        finally:
            if g is not None:
                g.cerrar()
            if r is not None:
                try:
                    r.close()
                except Exception as e:
                    completo = False
                    detalle += f"; error al cerrar: {e}"
                with r.log_lock:
                    serie = r.log
                if any(v is False for v in r.results.values()):
                    completo = False
                    detalle += "; error al cerrar recursos del runner"
            datos["traza_alternativa_desactivada"] = alternativo_desactivado
            if not traza.is_file() or not traza.stat().st_size:
                completo = False
                detalle += "; traza ausente o vacía"
            elif not alternativo_desactivado or not traza_incluye_reset_primario(traza):
                completo = False
                detalle += "; traza no cubrió el reset primario"
            try:
                final_sha = sha256(imagen)
                datos["sha256_imagen_al_final"] = final_sha
                if final_sha != sha_esperado:
                    completo = False
                    detalle += "; imagen de entrada cambió"
            except OSError as e:
                completo = False
                datos["sha256_imagen_al_final"] = None
                detalle += f"; no se pudo verificar la imagen de entrada: {e}"
            if traza.is_file() and traza.stat().st_size:
                try:
                    datos["traza_comprimida"] = comprimir_y_verificar(traza)
                except Exception as e:
                    completo = False
                    detalle += f"; compresión de traza: {e}"
            datos["resultado_experimento"] = "PASS" if completo else "FAIL"
            datos["detalle"] = detalle
            with serial.open("x", encoding="utf8") as f:
                f.write(serie)
            with metadatos.open("x", encoding="utf8") as f:
                json.dump(datos, f, ensure_ascii=False, indent=2)
                f.write("\n")
    return completo, datos


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    ap.add_argument("--modo", required=True, choices=("control", "inyectar"))
    ap.add_argument("--etiqueta", required=True)
    ap.add_argument("--plazo", type=float, default=30)
    args = ap.parse_args()
    try:
        ok, datos = ejecutar(args.img, args.sha256, args.modo, args.etiqueta, args.plazo)
    except Exception as e:
        print(f"[FAIL] {type(e).__name__}: {e}")
        return 1
    print(json.dumps(datos, ensure_ascii=False, indent=2))
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
