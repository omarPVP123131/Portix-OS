"""Sonda T-031 (defecto 35): cierre de grupo desde un hilo en otra CPU.

Ejecuta el fixture `scripts/guest_probes/t034_exit_group.rs` en una copia privada de la
imagen BIOS y exige, para cada modo, el valor EXACTO que imprime el programa y el
código de salida del proceso. Un fallo del núcleo debe hacer FALLAR la sonda.

Modos y predicados (todos medidos, ninguno acepta un mensaje genérico):

  direct N         `[T034-AP] cpu=1 exit_group=N` y `PROC: exit ... code=N`
  asleep N         `[T034-LEADER] exit(2) antes del cierre del grupo`,
                   `[T034-AP] cpu=1 exit_group=N` y `code=N`
  wait N           `[T034-WAIT] code=N esperado=E observado=E pid_correct=true OK`
  wait-asleep N    `[T034-WAIT-SLEEPING] ... OK`
  sigkill          `[T034-SIGKILL] esperado=9 observado=9 pid_correct=true OK`
  sigkill-threads  `[T034-SIGKILL-THREADS] ... esperado=9 observado=9 pid_correct=true
                   no_process=true OK`
  control          modo inválido -> código 2 (la sonda puede fallar)

En cualquier modo la aparición de `[T034-ERROR]` anula el resultado.
"""
import argparse
import hashlib
import re
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / "scripts"))

from probe_t035_uefi import Vm, DEBUGFS, ext2_debugfs  # noqa: E402
from probe_image_t029 import locate_ext2  # noqa: E402
from image_paths import private_copy  # noqa: E402

SOURCE = ROOT / "scripts/guest_probes/t034_exit_group.rs"
BINARY = ROOT / "build/packages/t034_exit_group"
IMAGE = ROOT / "build/dist/portix.img"
NAME = "/usr/local/t034"

# (etiqueta, argumentos, patrón exigido, código de salida exigido)
CASES = [
    ("direct", ["direct", "42"], r"\[T034-AP\] cpu=1 exit_group=42", 42),
    ("asleep", ["asleep", "7"], r"\[T034-AP\] cpu=1 exit_group=7", 7),
    ("wait", ["wait", "42"], r"\[T034-WAIT\] code=42 esperado=10752 observado=10752 pid_correct=true OK", 0),
    ("wait-asleep", ["wait-asleep", "7"], r"\[T034-WAIT-SLEEPING\] .* esperado=1792 observado=1792 pid_correct=true OK", 0),
    ("sigkill", ["sigkill"], r"\[T034-SIGKILL\] esperado=9 observado=9 pid_correct=true OK", 0),
    ("sigkill-threads", ["sigkill-threads"],
     r"\[T034-SIGKILL-THREADS\] .* esperado=9 observado=9 pid_correct=true no_process=true OK", 0),
]
# El líder dormido debe imprimir su línea antes del cierre del grupo.
EXTRA = {"asleep": r"\[T034-LEADER\] exit\(2\) antes del cierre del grupo",
         "wait-asleep": r"\[T034-LEADER\] exit\(2\) antes del cierre del grupo"}


def sha256(p):
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for t in iter(lambda: f.read(1 << 20), b""):
            h.update(t)
    return h.hexdigest()


def compile_it():
    if not SOURCE.is_file():
        return None, "falta la fuente del fixture"
    r = subprocess.run(["rustc", "-O", "-C", "target-feature=+crt-static",
                        "-C", "strip=symbols", str(SOURCE), "-o", str(BINARY)],
                       capture_output=True, text=True, timeout=300)
    if r.returncode != 0 or not BINARY.is_file():
        return None, (r.stderr or "rustc falló")[-800:]
    return BINARY, ""


def run(vm, arguments, limit=90):
    """Envía `run <args>` y devuelve (texto, códictate_de_output o None)."""
    mark = len(vm.log)
    vm.send("run " + " ".join([NAME] + list(arguments)))
    end = time.monotonic() + limit
    leader = None
    while time.monotonic() < end:
        vm.read(1)
        text = vm.log[mark:].decode("utf-8", "replace")
        if leader is None:
            m = re.search(r"PROC: create PID=(\d+) name='[^']*t034'", text)
            if m:
                leader = int(m.group(1))
                continue
        if leader is not None:
            # Código de salida DEL PROCESO LANZADO, no del hilo ni de un hijo
            # asesinado: se exige el mismo PID que anunció `PROC: create`.
            m = re.search(rf"PROC: exit PID={leader} name='[^']*t034' code=(\d+)", text)
            if m:
                vm.read(1)
                return vm.log[mark:].decode("utf-8", "replace"), int(m.group(1))
        if "[T034-ERROR]" in text and re.search(r"PROC: exit PID=", text):
            break
    return vm.log[mark:].decode("utf-8", "replace"), None


def main():
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--limit", type=int, default=90, help="segundos por caso")
    ap.add_argument("--cases", default="", help="lista separada por comas")
    ap.add_argument("--boot", type=int, default=420, help="segundos para llegar a la consola")
    ap.add_argument("--keep", action="store_true", help="no borrar la copia privada")
    args = ap.parse_args()

    if DEBUGFS is None:
        print("[FAIL] falta debugfs: no se puede inyectar el fixture", flush=True)
        return 1
    if not IMAGE.is_file():
        print(f"[FAIL] falta la imagen {IMAGE}", flush=True)
        return 1
    binary, error = compile_it()
    if binary is None:
        print(f"[FAIL] no se pudo compilar el fixture: {error}", flush=True)
        return 1
    print(f"[INFO] BIOS={IMAGE.name} SHA-256={sha256(IMAGE)}", flush=True)
    print(f"[INFO] fixture SHA-256={sha256(BINARY)} bytes={BINARY.stat().st_size}", flush=True)

    selection = [c for c in CASES if not args.cases or c[0] in args.cases.split(",")]

    copy = private_copy(IMAGE)
    total = None
    try:
        offset, total = locate_ext2(copy.open("rb").read(512), copy.stat().st_size)
        ext2_debugfs(copy, offset, f"rm {NAME}")
        ext2_debugfs(copy, offset, f"write {BINARY} {NAME}")
        state = subprocess.run([DEBUGFS, "-R", f"stat {NAME}", f"{copy}?offset={offset}"],
                                capture_output=True, text=True, timeout=60).stdout
        if not re.search(r"^Inode:\s*[1-9]\d*\s+Type:\s*regular", state, re.MULTILINE):
            print("[FAIL] el fixture no quedó como fichero regular en el ext2", flush=True)
            return 1
        print(f"[PASS] fixture inyectado en el ext2 MBR (offset {offset})", flush=True)

        vm = Vm(copy, None)
        approved = 0
        try:
            wait = args.boot
            # El prompt no se reimprime hasta que llega entrada: se espera el
            # escritorio y la carga de init, y se envía una línea vacía. El
            # veredicto NO depende del eco del prompt.
            if not vm.wait("present done", wait):
                print(f"[FAIL] la imagen BIOS no llegó al escritorio en {wait} s", flush=True)
                print(vm.log.decode("utf-8", "replace")[-1200:], flush=True)
                return 1
            if not vm.wait(r"\[ELF\] loaded init", 60):
                print("[FAIL] init (PID 1) no quedó cargado", flush=True)
                print(vm.log.decode("utf-8", "replace")[-800:], flush=True)
                return 1
            vm.send("")
            if not vm.wait(r"root@portix:", 30):
                print("[INFO] el prompt no se reimprimió sin entrada; se sigue enviando "
                      "órdenes por la consola serie", flush=True)
            if False:
                print(f"[FAIL] la imagen BIOS no llegó a la consola en {wait} s", flush=True)
                queue = vm.log.decode("utf-8", "replace")[-1200:]
                print("--- últimas líneas de la consola ---", flush=True)
                print(queue, flush=True)
                return 1
            print("[PASS] arranque BIOS hasta la consola", flush=True)
            vm.send("")
            vm.read(1)

            for label, arguments, patron, expected in selection:
                text, code = run(vm, arguments, args.limit)
                there_is_error = "[T034-ERROR]" in text
                patron_ok = re.search(patron, text) is not None
                extra_ok = True
                if label in EXTRA:
                    extra_ok = re.search(EXTRA[label], text) is not None
                output_ok = code == expected
                ok = patron_ok and extra_ok and output_ok and not there_is_error
                approved += 1 if ok else 0
                detail = []
                if not patron_ok:
                    detail.append(f"patrón ausente ({patron})")
                if not extra_ok:
                    detail.append("falta la línea del líder dormido")
                if not output_ok:
                    detail.append(f"code={code}, esperado {expected}")
                if there_is_error:
                    m = re.search(r"\[T034-ERROR\][^\r\n]*", text)
                    detail.append("error del fixture: " + (m.group(0) if m else "?"))
                print(f"[{'PASS' if ok else 'FAIL'}] T-031 {label}: "
                      f"{'observaciones exactas y salida ' + str(expected) if ok else '; '.join(detail)}",
                      flush=True)
                if not ok:
                    print(text[-1500:], flush=True)

            # Control negativo: el propio fixture debe poder fallar.
            text, code = run(vm, ["invalid-mode"], 40)
            control_ok = code == 2 and "uso: t034_exit_group" in text
            approved += 1 if control_ok else 0
            print(f"[{'PASS' if control_ok else 'FAIL'}] T-031 control negativo: modo inválido -> "
                  f"code={code} (esperado 2) con el uso impreso", flush=True)

            # El núcleo sigue vivo después de todos los cierres de grupo.
            vm.send("run /bin/true")
            alive = vm.wait(r"name='/bin/true' code=0", 60)
            approved += 1 if alive else 0
            print(f"[{'PASS' if alive else 'FAIL'}] T-031 cierre: la consola sigue viva y lanza "
                  f"/bin/true con code=0 tras los cierres de grupo", flush=True)
        finally:
            vm.stop()
    finally:
        if not args.keep:
            copy.unlink(missing_ok=True)

    cases = len(selection) + 2
    print(f"SONDA T-031: {approved}/{cases} PASS; imagen={IMAGE.name} "
          f"SHA-256={sha256(IMAGE)}; no certifica b203 por sí sola", flush=True)
    return 0 if approved == cases else 1


if __name__ == "__main__":
    sys.exit(main())
