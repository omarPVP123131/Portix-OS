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
    from .image_paths import inside_dist
    from .probe_ata_b203 import (arguments_trace, classify_boot,
                                  switch_alternative_state, sha256,
                                  trace_includes_primary_reset)
else:
    from headless_runner import PortixHeadlessRunner
    from image_paths import inside_dist
    from probe_ata_b203 import (arguments_trace, classify_boot,
                                 switch_alternative_state, sha256,
                                 trace_includes_primary_reset)

ROOT = Path(__file__).resolve().parents[1]
EVIDENCE = ROOT / "docs/evidencias/t032"
KERNEL_SHA256 = "d4d0bd9d9dc65e48682d8826f29d756ae4ac5fa6410d5e5001e834fe6214ac7b"
KERNEL_BYTES = 3_397_416
KERNEL_OFFSET = 68 * 512
BP = 0xffffffff8027e2ee       # test al,al en AtaBus::scan, con kernel v52 exacto
INSTRUCTIONS = bytes.fromhex("84c00f846aff")
LIMIT_TRACE = 128 * 1024 * 1024


class RemoteGdb:
    """Subconjunto con ACK y checksum del protocolo GDB remoto de QEMU."""
    def __init__(self, path, timeout=25):
        self.sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.sock.settimeout(timeout)
        try:
            self.sock.connect(str(path))
        except BaseException:
            self.sock.close()
            raise

    def close(self):
        self.sock.close()

    def _receive(self, n):
        blocks = bytearray()
        while len(blocks) < n:
            b = self.sock.recv(n - len(blocks))
            if not b:
                raise ConnectionError("GDB cerró la conexión")
            blocks.extend(b)
        return bytes(blocks)

    def command(self, content, wait=True):
        datum = content.encode("ascii")
        if b"#" in datum or b"$" in datum:
            raise ValueError("comando GDB inválido")
        self.sock.sendall(b"$" + datum + b"#" + f"{sum(datum) & 255:02x}".encode())
        if self._receive(1) != b"+":
            raise RuntimeError("GDB no confirmó el paquete")
        if not wait:
            return None
        if self._receive(1) != b"$":
            raise RuntimeError("respuesta GDB sin cabecera")
        response = bytearray()
        while True:
            c = self._receive(1)
            if c == b"#":
                break
            response.extend(c)
            if len(response) > 16384:
                raise RuntimeError("respuesta GDB demasiado grande")
        received = int(self._receive(2), 16)
        if received != sum(response) & 255:
            self.sock.sendall(b"-")
            raise RuntimeError("checksum GDB incorrecto")
        self.sock.sendall(b"+")
        return response.decode("ascii")

    def record(self, index, size=8):
        datum = self.command(f"p{index:x}")
        try:
            b = bytes.fromhex(datum)
        except ValueError as e:
            raise RuntimeError(f"registro GDB {index:x} inválido: {datum}") from e
        if len(b) != size:
            raise RuntimeError(f"registro GDB {index:x} mide {len(b)}, no {size}")
        return int.from_bytes(b, "little")

    def memory(self, address, n):
        datum = self.command(f"m{address:x},{n:x}")
        try:
            b = bytes.fromhex(datum)
        except ValueError as e:
            raise RuntimeError(f"memoria GDB inválida: {datum}") from e
        if len(b) != n:
            raise RuntimeError("lectura GDB truncada")
        return b

    def write_rax(self, value):
        r = self.command("P0=" + value.to_bytes(8, "little").hex())
        if r != "OK" or self.record(0) != value:
            raise RuntimeError("no se pudo verificar RAX inyectado")


def qmp(runner, command, arguments=None):
    datum = runner.qmp(command, arguments)
    try:
        obj = json.loads(datum)
    except (TypeError, ValueError, UnicodeError) as e:
        raise RuntimeError(f"QMP {command}: respuesta inválida {datum!r}") from e
    if "return" not in obj:
        raise RuntimeError(f"QMP {command}: {obj}")
    return obj["return"]


def check_image(image, expected):
    if not inside_dist(image) or not image.is_file():
        raise ValueError("imagen fuera de build/dist o inexistente")
    if not re.fullmatch(r"[0-9a-f]{64}", expected) or sha256(image) != expected:
        raise ValueError("SHA-256 de imagen incorrecto")
    with image.open("rb") as f:
        f.seek(KERNEL_OFFSET)
        digest = hashlib.sha256(f.read(KERNEL_BYTES)).hexdigest()
    if digest != KERNEL_SHA256:
        raise ValueError("la imagen no contiene el kernel v52 exacto")


def compress_y_verify(original):
    """Nunca elimina la fuente hasta verificar su SHA tras descomprimir."""
    destination = original.with_name(original.name + ".gz")
    if destination.exists():
        raise FileExistsError(destination)
    before = sha256(original)
    try:
        with original.open("rb") as src, destination.open("xb") as raw:
            with gzip.GzipFile(filename="", mode="wb", fileobj=raw, compresslevel=9, mtime=0) as z:
                shutil.copyfileobj(src, z, 1024 * 1024)
        h = hashlib.sha256()
        with gzip.open(destination, "rb") as z:
            for block in iter(lambda: z.read(1024 * 1024), b""):
                h.update(block)
        if h.hexdigest() != before:
            raise RuntimeError("la traza comprimida no conserva sus bytes")
    except BaseException:
        # Conservar la traza original y el archivo parcial para diagnóstico.
        raise
    compressed = sha256(destination)
    original.unlink()
    return {"archivo": str(destination), "sha256_contenido": before, "sha256_gzip": compressed}


def verify_output(mode, serial_text, hits):
    ok, concluded, detail = classify_boot(serial_text)
    if len(hits) != 2 or [h["slot"] for h in hits] != [0, 1]:
        return False, "faltan paradas verificadas en los dos slots primarios"
    if hits[0]["al_real"] != 0x58:
        return False, "el disco no devolvió el estado 0x58 esperado en master"
    if mode == "control":
        if any(h["al_despues"] != h["al_real"] for h in hits):
            return False, "el control modificó AL"
        if not (ok and concluded):
            return False, f"control no arrancó: {detail}"
        return True, "control sin inyección: ATA primario + ext2 + PID 1"
    if mode != "inject":
        return False, "modo desconocido"
    s = serial_text.replace("\r", "")
    conditions = (
        all(h["al_despues"] == 0 for h in hits),
        not ok and concluded,
        "[ INF ] ATA  ningun drive detectado" in s,
        "[FS] dev0_kind=0" in s,
        "[FS] After mount block, mount_ok=0" in s,
        "[MODO DEGRADADO] raiz ext2 no montada o sin /bin/init: sin PID 1" in s,
        "[EXT2] montado en / (raiz):" not in s,
        "[R3] init process PID=1 registered" not in s,
    )
    if not all(conditions):
        return False, f"inyección sin fenotipo completo: condiciones={conditions}; {detail}"
    return True, "fallo INYECTADO observado: sin ATA, sin raíz y sin PID 1"


def run(image, expected_sha, mode, label, deadline=30):
    if mode not in ("control", "inject") or not re.fullmatch(r"[a-z0-9-]{1,40}", label):
        raise ValueError("modo o etiqueta inválidos")
    if not 10 <= deadline <= 45:
        raise ValueError("plazo fuera de 10–45 s")
    image = image.resolve()
    check_image(image, expected_sha)
    EVIDENCE.mkdir(parents=True, exist_ok=True)
    prefix = EVIDENCE / f"{label}-{mode}"
    serial = prefix.with_name(prefix.name + "-serial.log")
    metadata = prefix.with_name(prefix.name + "-resultado.json")
    trace = prefix.with_name(prefix.name + "-ide.log")
    compressed = trace.with_name(trace.name + ".gz")
    if any(p.exists() for p in (serial, metadata, trace, compressed)):
        raise FileExistsError("la etiqueta ya tiene evidencia; no se sobrescribe")
    data = {"modo": mode, "imagen": str(image), "sha256_imagen": expected_sha,
             "sha256_kernel_v52": KERNEL_SHA256, "direccion_test": f"0x{BP:016x}",
             "naturaleza": "pausas de GDB" + (" y AL forzado; NO es fallo natural" if mode == "inject" else " sin inyección"),
             "hits": [], "resultado_experimento": "FAIL", "resultado_arranque": "desconocido"}
    r = None
    g = None
    serial_text = ""
    alternative_active = False
    alternative_disabled = False
    full = False
    detail = "no ejecutado"
    # El directorio propio protege el socket frente a rutas de otras pruebas.
    with tempfile.TemporaryDirectory(prefix="portix-t032-gdb-") as temporal:
        sock = Path(temporal) / "gdb.sock"
        try:
            r = PortixHeadlessRunner(str(image), verbose=False, silicon=True, keep=False)
            r.start_qemu(qemu_args=arguments_trace(trace) + ["-gdb", f"unix:{sock},server=on,wait=off"])
            data["qemu"] = r.proc.args
            if not r.wait_for_pattern("[ INF ] HW", timeout=15)[0]:
                raise RuntimeError("no se alcanzó HW antes de instalar el breakpoint")
            qmp(r, "stop")
            if qmp(r, "query-status").get("status") != "paused":
                raise RuntimeError("QEMU no se pausó antes de conectar GDB")
            g = RemoteGdb(sock)
            data["gdb_capacidades"] = g.command("qSupported:multiprocess+")
            if not g.command("?").startswith("T05"):
                raise RuntimeError("GDB no informó una pausa comprobable")
            instruction = g.memory(BP, len(INSTRUCTIONS))
            data["instruccion_en_memoria"] = instruction.hex()
            if instruction != INSTRUCTIONS:
                raise RuntimeError("la instrucción en memoria no coincide con el kernel v52")
            if not switch_alternative_state(r, True):
                raise RuntimeError("QMP no activó lecturas de estado alternativo")
            alternative_active = True
            if g.command(f"Z0,{BP:x},1") != "OK":
                raise RuntimeError("no se pudo instalar breakpoint")
            for slot in (0, 1):
                stop = g.command("c")
                if not stop.startswith("T05"):
                    raise RuntimeError(f"parada inesperada GDB: {stop}")
                rax, rbp, rsp, r12, rip = (g.record(i) for i in (0, 6, 7, 12, 16))
                slot_real = int.from_bytes(g.memory(rsp + 0x20, 8), "little")
                if (rip, r12, rbp, slot_real) != (BP, 0x1f0, 0x3f6, slot):
                    raise RuntimeError(f"breakpoint fuera del slot esperado: rip={rip:x} base={r12:x} ctrl={rbp:x} slot={slot_real}")
                if slot == 0 and rax & 0xff != 0x58:
                    raise RuntimeError(f"estado real master inesperado: AL={rax & 0xff:02x}")
                after = rax & ~0xff if mode == "inject" else rax
                if mode == "inject":
                    g.write_rax(after)
                if g.command(f"z0,{BP:x},1") != "OK":
                    raise RuntimeError("no se pudo retirar breakpoint para single-step")
                if not g.command("s").startswith("T05") or g.record(16) != BP + 2:
                    raise RuntimeError("single-step no ejecutó test al,al")
                eflags = g.record(17, 4)
                zf = bool(eflags & 0x40)
                if zf != ((after & 0xff) == 0):
                    raise RuntimeError("ZF no refleja el valor de AL después de test")
                data["hits"].append({"slot": slot, "rip": f"0x{rip:016x}",
                    "base": f"0x{r12:04x}", "control": f"0x{rbp:04x}",
                    "al_real": rax & 0xff, "al_despues": after & 0xff, "zf": zf})
                if slot == 0 and g.command(f"Z0,{BP:x},1") != "OK":
                    raise RuntimeError("no se pudo reinstalar breakpoint para el segundo slot")
            g.command("c", wait=False)
            end = time.monotonic() + deadline
            while time.monotonic() < end:
                with r.log_lock:
                    serial_text = r.log
                if trace.exists() and trace.stat().st_size > LIMIT_TRACE:
                    raise RuntimeError("traza superó 128 MiB")
                if alternative_active and ("[FS] dev0_kind=" in serial_text or "[MODO DEGRADADO]" in serial_text):
                    if not switch_alternative_state(r, False):
                        raise RuntimeError("QMP no desactivó lecturas de estado alternativo")
                    alternative_active = False
                    alternative_disabled = True
                ok, concluded, _ = classify_boot(serial_text)
                if mode == "control" and ok and concluded:
                    break
                if mode == "inject" and "[MODO DEGRADADO] raiz ext2 no montada o sin /bin/init: sin PID 1" in serial_text:
                    break
                if r.proc.poll() is not None:
                    raise RuntimeError("QEMU terminó antes del resultado esperado")
                time.sleep(0.05)
            else:
                raise RuntimeError(f"agotado el plazo de {deadline:g} s")
            full, detail = verify_output(mode, serial_text, data["hits"])
            data["resultado_arranque"] = "PASS" if ok else "FAIL_DELIBERADO" if mode == "inject" else "FAIL"
        except Exception as e:
            detail = f"{type(e).__name__}: {e}"
        finally:
            if g is not None:
                g.close()
            if r is not None:
                try:
                    r.close()
                except Exception as e:
                    full = False
                    detail += f"; error al cerrar: {e}"
                with r.log_lock:
                    serial_text = r.log
                if any(v is False for v in r.results.values()):
                    full = False
                    detail += "; error al cerrar recursos del runner"
            data["traza_alternativa_desactivada"] = alternative_disabled
            if not trace.is_file() or not trace.stat().st_size:
                full = False
                detail += "; traza ausente o vacía"
            elif not alternative_disabled or not trace_includes_primary_reset(trace):
                full = False
                detail += "; traza no cubrió el reset primario"
            try:
                final_sha = sha256(image)
                data["sha256_imagen_al_final"] = final_sha
                if final_sha != expected_sha:
                    full = False
                    detail += "; imagen de entrada cambió"
            except OSError as e:
                full = False
                data["sha256_imagen_al_final"] = None
                detail += f"; no se pudo verificar la imagen de entrada: {e}"
            if trace.is_file() and trace.stat().st_size:
                try:
                    data["traza_comprimida"] = compress_y_verify(trace)
                except Exception as e:
                    full = False
                    detail += f"; compresión de traza: {e}"
            data["resultado_experimento"] = "PASS" if full else "FAIL"
            data["detalle"] = detail
            with serial.open("x", encoding="utf8") as f:
                f.write(serial_text)
            with metadata.open("x", encoding="utf8") as f:
                json.dump(data, f, ensure_ascii=False, indent=2)
                f.write("\n")
    return full, data


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, required=True)
    ap.add_argument("--sha256", required=True)
    ap.add_argument("--mode", required=True, choices=("control", "inject"))
    ap.add_argument("--label", required=True)
    ap.add_argument("--timeout", type=float, default=30)
    args = ap.parse_args()
    try:
        ok, data = run(args.img, args.sha256, args.mode, args.label, args.timeout)
    except Exception as e:
        print(f"[FAIL] {type(e).__name__}: {e}")
        return 1
    print(json.dumps(data, ensure_ascii=False, indent=2))
    return 0 if ok else 1


if __name__ == "__main__":
    raise SystemExit(main())
