"""[T-238] `install` desde la ISO a un disco vacío, como lo haría un usuario.

`scripts/ci_arranque.py` arranca la ISO (BIOS) con un disco IDE vacío del tamaño
que pide `install`, escribe por el puerto serie `install` (para ver el número del
disco) e `install N confirmar`, y espera «Instalacion completada». Después
comprueba en el anfitrión que la zona de arranque del disco es, byte a byte, la de
`portix.img` (la compuso el núcleo con las piezas de la raíz, T-238) y que la ext2
tiene su firma, y arranca ese disco en BIOS y en UEFI (casos `inst-bios` e
`inst-uefi`).
"""
from __future__ import annotations

import re
import struct
import subprocess
import threading
import time
from dataclasses import dataclass
from pathlib import Path

DISK_SECTOR = 512
EXT2_PARTITION_ENTRY = 0x1BE + 2 * 16        # P3 de portix.img
EXT2_MAGIC_OFFSET = 1024 + 56
DISK_MARGIN_MIB = 8
READY_MARKER = "init process PID=1 registered"
DONE_MARKER = "Instalacion completada"
ERROR_MARKER = "install:"
DISK_LINE = re.compile(r"^\s*(\d+)\s+(\d+) MiB\s+(.*?)\s*$")


@dataclass(frozen=True)
class InstallResult:
    ok: bool
    reason: str
    seconds: float


def ext2_partition(image: Path) -> tuple[int, int]:
    """(LBA, sectores) de la ext2 en la tabla MBR de `image`."""
    with open(image, "rb") as f:
        mbr = f.read(DISK_SECTOR)
    if mbr[510:512] != b"\x55\xAA":
        raise RuntimeError(f"{image.name} no tiene tabla MBR")
    start, count = struct.unpack_from("<II", mbr, EXT2_PARTITION_ENTRY + 8)
    if mbr[EXT2_PARTITION_ENTRY + 4] != 0x83 or not start or not count:
        raise RuntimeError(f"{image.name} no tiene la partición ext2 en P3")
    return start, count


def required_disk_bytes(image: Path) -> int:
    start, count = ext2_partition(image)
    return (start + count) * DISK_SECTOR + DISK_MARGIN_MIB * (1 << 20)


def pick_target_disk(listing: str) -> int | None:
    """El número del único disco de la lista de `install` que no es la raíz ni la persistencia."""
    candidates = [int(m.group(1)) for line in listing.splitlines()
                  if (m := DISK_LINE.match(line)) and "[" not in m.group(3)]
    return candidates[0] if len(candidates) == 1 else None


def boot_zone_mismatch(disk: Path, image: Path) -> str | None:
    """None si la zona de arranque del disco es la de `image` y la ext2 tiene firma."""
    start, _ = ext2_partition(image)
    zone_size = start * DISK_SECTOR
    with open(disk, "rb") as installed, open(image, "rb") as reference:
        for offset in range(0, zone_size, 1 << 20):
            size = min(1 << 20, zone_size - offset)
            if installed.read(size) != reference.read(size):
                return f"la zona de arranque del disco difiere de portix.img cerca del byte {offset}"
        installed.seek(zone_size + EXT2_MAGIC_OFFSET)
        if installed.read(2) != b"\x53\xEF":
            return "la ext2 del disco instalado no tiene la firma 0xEF53"
    return None


class _SerialConsole:
    """QEMU con el puerto serie en stdin/stdout; lo que llega se copia a `log`."""

    def __init__(self, command: list[str], log: Path):
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=subprocess.STDOUT)
        self.output = bytearray()
        self.log = open(log, "wb")
        self.reader = threading.Thread(target=self._read, daemon=True)
        self.reader.start()

    def _read(self):
        while chunk := self.process.stdout.read1(4096):
            self.output.extend(chunk)
            self.log.write(chunk)
            self.log.flush()

    def text(self, start: int = 0) -> str:
        return self.output[start:].decode(errors="replace")

    def send(self, line: str) -> int:
        start = len(self.output)
        self.process.stdin.write(line.encode() + b"\r\n")
        self.process.stdin.flush()
        return start

    def send_raw(self, data: bytes) -> int:
        """Bytes tal cual, sin fin de línea (p. ej. ^] para el volcado SMP del núcleo)."""
        start = len(self.output)
        self.process.stdin.write(data)
        self.process.stdin.flush()
        return start

    def wait_for(self, markers: tuple[str, ...], deadline: float, start: int = 0) -> str | None:
        while time.monotonic() < deadline:
            text = self.text(start)
            found = next((m for m in markers if m in text), None)
            if found:
                return found
            if self.process.poll() is not None:
                return None
            time.sleep(0.5)
        return None

    def close(self):
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(10)
            except subprocess.TimeoutExpired:
                self.process.kill()
        self.reader.join(5)
        self.log.close()


def install_from_iso(base_command: list[str], iso: Path, image: Path, disk: Path, log: Path,
                     timeout: float, failure_markers: tuple[str, ...]) -> InstallResult:
    """Arranca la ISO con `disk` vacío, ejecuta `install N confirmar` y comprueba el disco."""
    started = time.monotonic()
    deadline = started + timeout
    disk.unlink(missing_ok=True)
    with open(disk, "wb") as f:
        f.truncate(required_disk_bytes(image))        # disperso: no ocupa lo que mide
    command = [*base_command, "-serial", "stdio",
               "-drive", f"format=raw,file={iso},media=cdrom", "-boot", "order=d",
               "-drive", f"format=raw,file={disk},if=ide,index=1,media=disk"]
    print(f"[ARRANQUE] instalar: {' '.join(command)}", flush=True)
    console = _SerialConsole(command, log)
    try:
        found = console.wait_for((READY_MARKER, *failure_markers), deadline)
        if found != READY_MARKER:
            return InstallResult(False, f"la ISO no llegó a PID 1 ({found or 'plazo agotado'})",
                                 time.monotonic() - started)
        time.sleep(2)
        start = console.send("install")
        console.wait_for(("Discos:",), deadline, start)
        time.sleep(2)
        target = pick_target_disk(console.text(start))
        if target is None:
            return InstallResult(False, "`install` no lista un único disco libre", time.monotonic() - started)
        start = console.send(f"install {target} confirmar")
        found = console.wait_for((DONE_MARKER, ERROR_MARKER, *failure_markers), deadline, start)
        if found != DONE_MARKER:
            detail = next((l.strip() for l in console.text(start).splitlines() if ERROR_MARKER in l), found)
            return InstallResult(False, f"install {target} no terminó: {detail or 'plazo agotado'}",
                                 time.monotonic() - started)
    finally:
        console.close()
    mismatch = boot_zone_mismatch(disk, image)
    if mismatch:
        return InstallResult(False, mismatch, time.monotonic() - started)
    return InstallResult(True, "instalado; zona de arranque igual a la de portix.img y ext2 con firma",
                         time.monotonic() - started)
