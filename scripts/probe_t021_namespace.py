#!/usr/bin/env python3
"""Sonda A/B de T-021 sobre una imagen BIOS de Portix.

Prepara una copia temporal con un índice Debian local de un solo paquete real
(sin dependencias) y un fichero que deja la raíz casi llena. En modo ``after``
exige rechazo previo a la red, espacio libre inalterado y, tras borrar el
relleno, instalación correcta con caché vacía. En modo ``before`` valida que el
control antiguo sí llega a la descarga y no tiene el rechazo previo.

Todos los artefactos se crean en --work-dir, que debe estar FUERA del repo.
"""
from __future__ import annotations

import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import select
import shutil
import struct
import subprocess
import sys
import time

REPO = Path(__file__).resolve().parents[1]
INDEX_GUEST = "/var/pkg/deb/trixie_main_amd64_Packages.gz"
FILL_GUEST = "/var/pkg/t021-fill"
HELLO_FILENAME = "hello_2.10-5_amd64.deb"
HELLO_URL = f"https://deb.debian.org/debian/pool/main/h/hello/{HELLO_FILENAME}"


def run(cmd: list[str], *, check: bool = True) -> subprocess.CompletedProcess:
    p = subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
    if check and p.returncode:
        raise RuntimeError(f"{' '.join(cmd)} -> {p.returncode}\n{p.stdout}")
    return p


def field_deb(deb: Path, field: str) -> str:
    return run(["dpkg-deb", "-f", str(deb), field]).stdout.strip()


def copy_sparse(origin: Path, destination: Path) -> None:
    run(["cp", "--reflink=auto", "--sparse=auto", str(origin), str(destination)])


def partition_ext2(image: Path) -> tuple[int, int]:
    with image.open("rb") as f:
        mbr = f.read(512)
        for i in range(4):
            o = 0x1BE + i * 16
            if mbr[o + 4] != 0x83:
                continue
            start, sectors = struct.unpack_from("<II", mbr, o + 8)
            f.seek(start * 512 + 1024 + 56)
            if f.read(2) == b"\x53\xef":
                return start, sectors
    raise RuntimeError("la imagen no contiene una partición ext2 MBR reconocible")


def extract_partition(image: Path, output: Path, start: int, sectors: int) -> None:
    with image.open("rb") as src, output.open("wb") as dst:
        src.seek(start * 512)
        remaining = sectors * 512
        while remaining:
            data = src.read(min(4 * 1024 * 1024, remaining))
            if not data:
                raise RuntimeError("partición ext2 truncada")
            dst.write(data)
            remaining -= len(data)


def reinject_partition(image: Path, part: Path, start: int) -> None:
    with part.open("rb") as src, image.open("r+b") as dst:
        dst.seek(start * 512)
        while data := src.read(4 * 1024 * 1024):
            dst.write(data)
        dst.flush()
        os.fsync(dst.fileno())


def free_space(part: Path) -> tuple[int, int]:
    output = run(["dumpe2fs", "-h", str(part)]).stdout
    blocks = re.search(r"^Free blocks:\s+(\d+)", output, re.M)
    tam = re.search(r"^Block size:\s+(\d+)", output, re.M)
    if not blocks or not tam:
        raise RuntimeError("dumpe2fs no informó bloques libres/tamaño")
    return int(blocks.group(1)), int(tam.group(1))


def prepare(image: Path, deb: Path, work: Path, leave_kib: int) -> tuple[Path, dict]:
    img = work / "sonda.img"
    copy_sparse(image, img)
    start, sectors = partition_ext2(img)
    part = work / "root-ext2.img"
    extract_partition(img, part, start, sectors)

    tam = deb.stat().st_size
    sha = hashlib.sha256(deb.read_bytes()).hexdigest()
    version = field_deb(deb, "Version")
    installed = field_deb(deb, "Installed-Size") or "0"
    package = (
        "Package: hello\n"
        f"Version: {version}\n"
        "Priority: optional\n"
        f"Installed-Size: {installed}\n"
        f"Filename: pool/main/h/hello/{HELLO_FILENAME}\n"
        f"Size: {tam}\n"
        f"SHA256: {sha}\n\n"
    ).encode()
    index = work / "Packages.gz"
    with index.open("wb") as output:
        with gzip.GzipFile(filename="", mode="wb", fileobj=output, mtime=0) as g:
            g.write(package)

    run(["debugfs", "-w", "-R", "mkdir /var/pkg/deb", str(part)], check=False)
    run(["debugfs", "-w", "-R", f"write {index} {INDEX_GUEST}", str(part)])
    free, block = free_space(part)
    leave = leave_kib * 1024
    blocks_leave = (leave + block - 1) // block

    def indirect(n: int) -> int:
        # 12 directos; un indirecto simple y, a partir de 1036 bloques, el
        # indirecto doble y sus tablas secundarias. Cuatro de margen para el
        # directorio y diferencias de asignación de e2fsprogs.
        if n <= 12:
            return 4
        tables = 1
        if n > 1036:
            tables += 1 + (n - 1036 + 1023) // 1024
        return tables + 4

    data = free - blocks_leave
    while True:
        new = free - blocks_leave - indirect(data)
        if new == data:
            break
        data = new
    if data <= 0:
        raise RuntimeError(f"quedan sólo {free * block} bytes; no cabe la sonda")
    padding = data * block
    filler = work / "filler.bin"
    # debugfs escribe los ceros como huecos; fallocate materializa después todos
    # los bloques en el ext2 invitado sin desperdiciar espacio en el anfitrión.
    with filler.open("wb") as f:
        f.truncate(padding)
    run(["debugfs", "-w", "-R", f"write {filler} {FILL_GUEST}", str(part)])
    run(["debugfs", "-w", "-R", f"fallocate {FILL_GUEST} 0 {data - 1}", str(part)])
    free_after, _ = free_space(part)
    if not 0 <= free_after * block <= leave + 4 * block:
        raise RuntimeError(f"el relleno dejó {free_after * block} bytes, se esperaban <= {leave + 4 * block}")
    reinject_partition(img, part, start)
    meta = {
        "deb_bytes": tam,
        "deb_sha256": sha,
        "installed_size_kib": int(installed),
        "free_bytes_before_probe": free_after * block,
        "filler_bytes": padding,
    }
    return img, meta


class Console:
    def __init__(self, image: Path, serial: Path):
        cmd = [
            "qemu-system-x86_64", "-cpu", "max", "-m", "512M", "-smp", "2",
            "-drive", f"format=raw,file={image},if=ide,index=0,media=disk",
            "-netdev", "user,id=u1", "-device", "e1000,netdev=u1",
            "-display", "none", "-vga", "std", "-serial", "stdio",
            "-monitor", "none", "-no-reboot",
        ]
        self.p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT, bufsize=0)
        self.serial = serial.open("w", encoding="utf-8")
        self.log = ""

    def close(self) -> None:
        if self.p.poll() is None:
            self.p.terminate()
            try:
                self.p.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.p.kill()
                self.p.wait(timeout=5)
        self.serial.close()

    def _read(self, timeout: float) -> bool:
        if self.p.poll() is not None:
            return False
        ready, _, _ = select.select([self.p.stdout], [], [], timeout)
        if not ready:
            return True
        data = os.read(self.p.stdout.fileno(), 65536)
        if not data:
            return False
        text = data.decode("utf-8", errors="replace")
        self.log += text
        self.serial.write(text)
        self.serial.flush()
        return True

    def wait_some(self, patterns: list[str], start: int, timeout: float) -> tuple[int, str]:
        limit = time.monotonic() + timeout
        while time.monotonic() < limit:
            found = [(self.log.find(p, start), p) for p in patterns if self.log.find(p, start) >= 0]
            if found:
                return min(found)
            if not self._read(min(0.2, max(0.0, limit - time.monotonic()))):
                break
        tail = self.log[start:][-3000:]
        raise TimeoutError(f"no aparecieron {patterns}; salida final: {tail!r}")

    def wait(self, patron: str, start: int, timeout: float) -> int:
        return self.wait_some([patron], start, timeout)[0]

    def command(self, command: str) -> int:
        start = len(self.log)
        self.p.stdin.write(command.encode() + b"\r\n")
        self.p.stdin.flush()
        return start

    def prompt(self, start: int, timeout: float = 20.0) -> None:
        self.wait("root@portix:", start, timeout)


def available_df(console: Console) -> int:
    i = console.command("run df")
    pos = console.wait("/dev/ata0", i, 20)
    console.prompt(pos + 1)
    segment = console.log[i:]
    m = re.search(r"/dev/ata0\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)%\s+/", segment)
    if not m:
        raise RuntimeError(f"salida df irreconocible: {segment!r}")
    return int(m.group(3)) * 1024


def execute(args: argparse.Namespace) -> dict:
    work = args.work_dir.resolve()
    if work == REPO or REPO in work.parents:
        raise ValueError("--work-dir debe estar fuera del repositorio; no se permiten artefactos en el Workspace")
    work.mkdir(parents=True, exist_ok=True)
    deb = args.deb or (work / "hello.deb")
    if not deb.exists():
        run(["curl", "-fL", "--retry", "3", "-o", str(deb), HELLO_URL])
    image, meta = prepare(args.image.resolve(), deb.resolve(), work, args.leave_kib)
    console = Console(image, work / "serial.log")
    result = {"mode": args.mode, **meta}
    try:
        # Igual que headless_runner: PID 1 registrado es el final del arranque;
        # el prompt serie aparece al enviar una primera línea vacía.
        pos = console.wait("init process PID=1 registered", 0, 90)
        i = console.command("")
        console.prompt(i, 20)
        free_before = available_df(console)
        i = console.command("run pkg deb-add hello")
        pos, marker = console.wait_some(["[DEB-FAIL]", "[DEB-OK]"], i, args.timeout)
        console.prompt(pos + len(marker), 30)
        span = console.log[i:]
        preflight = "faltan " in span and " MB en /" in span
        download = any(p in span for p in ("[CURL", "curl rc=", "Size OK"))
        result.update({"preflight": preflight, "download_attempt": download,
                          "free_before_reject": free_before})
        if args.mode == "before":
            # El control demuestra el comportamiento antiguo: no hay presupuesto
            # y sí se entra en la ruta de descarga (aunque luego falle por ENOSPC).
            result["ok"] = not preflight and download
            return result

        free_after = available_df(console)
        result["free_after_reject"] = free_after
        result["space_unchanged"] = free_after == free_before
        if not preflight or download or marker != "[DEB-FAIL]":
            result["ok"] = False
            return result

        i = console.command(f"rm {FILL_GUEST}")
        console.prompt(i)
        i = console.command("run pkg deb-add hello")
        pos = console.wait("[DEB-OK] instalados: hello_", i, args.timeout)
        console.prompt(pos + 1, 30)
        span_ok = console.log[i:]
        result["install_after_cleanup"] = True
        result["cache_clean"] = "[DEB] cache sin .deb" in span_ok
        result["ok"] = bool(result["space_unchanged"] and result["cache_clean"])
        return result
    finally:
        console.close()


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--image", type=Path, required=True, help="build/dist/portix.img de la build a ensayar")
    ap.add_argument("--work-dir", type=Path, required=True, help="directorio de artefactos FUERA del repositorio")
    ap.add_argument("--mode", choices=["before", "after"], required=True)
    ap.add_argument("--deb", type=Path, help="hello.deb ya descargado; por defecto se obtiene del espejo")
    ap.add_argument("--leave-kib", type=int, default=256)
    ap.add_argument("--timeout", type=float, default=150.0)
    args = ap.parse_args()
    try:
        result = execute(args)
    except Exception as e:
        print(f"[T021-PROBE-ERROR] {e}", file=sys.stderr)
        return 2
    (args.work_dir / "resultado.json").write_text(json.dumps(result, indent=2, sort_keys=True) + "\n")
    print(json.dumps(result, indent=2, sort_keys=True))
    print("[T021-PROBE-PASS]" if result.get("ok") else "[T021-PROBE-FAIL]")
    return 0 if result.get("ok") else 1


if __name__ == "__main__":
    raise SystemExit(main())
