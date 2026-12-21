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


def campo_deb(deb: Path, campo: str) -> str:
    return run(["dpkg-deb", "-f", str(deb), campo]).stdout.strip()


def copiar_disperso(origen: Path, destino: Path) -> None:
    run(["cp", "--reflink=auto", "--sparse=auto", str(origen), str(destino)])


def particion_ext2(imagen: Path) -> tuple[int, int]:
    with imagen.open("rb") as f:
        mbr = f.read(512)
        for i in range(4):
            o = 0x1BE + i * 16
            if mbr[o + 4] != 0x83:
                continue
            inicio, sectores = struct.unpack_from("<II", mbr, o + 8)
            f.seek(inicio * 512 + 1024 + 56)
            if f.read(2) == b"\x53\xef":
                return inicio, sectores
    raise RuntimeError("la imagen no contiene una partición ext2 MBR reconocible")


def extraer_particion(imagen: Path, salida: Path, inicio: int, sectores: int) -> None:
    with imagen.open("rb") as src, salida.open("wb") as dst:
        src.seek(inicio * 512)
        restante = sectores * 512
        while restante:
            datos = src.read(min(4 * 1024 * 1024, restante))
            if not datos:
                raise RuntimeError("partición ext2 truncada")
            dst.write(datos)
            restante -= len(datos)


def reinyectar_particion(imagen: Path, parte: Path, inicio: int) -> None:
    with parte.open("rb") as src, imagen.open("r+b") as dst:
        dst.seek(inicio * 512)
        while datos := src.read(4 * 1024 * 1024):
            dst.write(datos)
        dst.flush()
        os.fsync(dst.fileno())


def espacio_libre(parte: Path) -> tuple[int, int]:
    salida = run(["dumpe2fs", "-h", str(parte)]).stdout
    bloques = re.search(r"^Free blocks:\s+(\d+)", salida, re.M)
    tam = re.search(r"^Block size:\s+(\d+)", salida, re.M)
    if not bloques or not tam:
        raise RuntimeError("dumpe2fs no informó bloques libres/tamaño")
    return int(bloques.group(1)), int(tam.group(1))


def preparar(imagen: Path, deb: Path, work: Path, leave_kib: int) -> tuple[Path, dict]:
    img = work / "sonda.img"
    copiar_disperso(imagen, img)
    inicio, sectores = particion_ext2(img)
    parte = work / "root-ext2.img"
    extraer_particion(img, parte, inicio, sectores)

    tam = deb.stat().st_size
    sha = hashlib.sha256(deb.read_bytes()).hexdigest()
    version = campo_deb(deb, "Version")
    instalado = campo_deb(deb, "Installed-Size") or "0"
    paquete = (
        "Package: hello\n"
        f"Version: {version}\n"
        "Priority: optional\n"
        f"Installed-Size: {instalado}\n"
        f"Filename: pool/main/h/hello/{HELLO_FILENAME}\n"
        f"Size: {tam}\n"
        f"SHA256: {sha}\n\n"
    ).encode()
    indice = work / "Packages.gz"
    with indice.open("wb") as salida:
        with gzip.GzipFile(filename="", mode="wb", fileobj=salida, mtime=0) as g:
            g.write(paquete)

    run(["debugfs", "-w", "-R", "mkdir /var/pkg/deb", str(parte)], check=False)
    run(["debugfs", "-w", "-R", f"write {indice} {INDEX_GUEST}", str(parte)])
    libres, bloque = espacio_libre(parte)
    dejar = leave_kib * 1024
    bloques_dejar = (dejar + bloque - 1) // bloque

    def indirectos(n: int) -> int:
        # 12 directos; un indirecto simple y, a partir de 1036 bloques, el
        # indirecto doble y sus tablas secundarias. Cuatro de margen para el
        # directorio y diferencias de asignación de e2fsprogs.
        if n <= 12:
            return 4
        tablas = 1
        if n > 1036:
            tablas += 1 + (n - 1036 + 1023) // 1024
        return tablas + 4

    datos = libres - bloques_dejar
    while True:
        nuevo = libres - bloques_dejar - indirectos(datos)
        if nuevo == datos:
            break
        datos = nuevo
    if datos <= 0:
        raise RuntimeError(f"quedan sólo {libres * bloque} bytes; no cabe la sonda")
    relleno = datos * bloque
    filler = work / "filler.bin"
    # debugfs escribe los ceros como huecos; fallocate materializa después todos
    # los bloques en el ext2 invitado sin desperdiciar espacio en el anfitrión.
    with filler.open("wb") as f:
        f.truncate(relleno)
    run(["debugfs", "-w", "-R", f"write {filler} {FILL_GUEST}", str(parte)])
    run(["debugfs", "-w", "-R", f"fallocate {FILL_GUEST} 0 {datos - 1}", str(parte)])
    libres_despues, _ = espacio_libre(parte)
    if not 0 <= libres_despues * bloque <= dejar + 4 * bloque:
        raise RuntimeError(f"el relleno dejó {libres_despues * bloque} bytes, se esperaban <= {dejar + 4 * bloque}")
    reinyectar_particion(img, parte, inicio)
    meta = {
        "deb_bytes": tam,
        "deb_sha256": sha,
        "installed_size_kib": int(instalado),
        "free_bytes_before_probe": libres_despues * bloque,
        "filler_bytes": relleno,
    }
    return img, meta


class Consola:
    def __init__(self, imagen: Path, serial: Path):
        cmd = [
            "qemu-system-x86_64", "-cpu", "max", "-m", "512M", "-smp", "2",
            "-drive", f"format=raw,file={imagen},if=ide,index=0,media=disk",
            "-netdev", "user,id=u1", "-device", "e1000,netdev=u1",
            "-display", "none", "-vga", "std", "-serial", "stdio",
            "-monitor", "none", "-no-reboot",
        ]
        self.p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.STDOUT, bufsize=0)
        self.serial = serial.open("w", encoding="utf-8")
        self.log = ""

    def cerrar(self) -> None:
        if self.p.poll() is None:
            self.p.terminate()
            try:
                self.p.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.p.kill()
                self.p.wait(timeout=5)
        self.serial.close()

    def _leer(self, timeout: float) -> bool:
        if self.p.poll() is not None:
            return False
        listo, _, _ = select.select([self.p.stdout], [], [], timeout)
        if not listo:
            return True
        datos = os.read(self.p.stdout.fileno(), 65536)
        if not datos:
            return False
        texto = datos.decode("utf-8", errors="replace")
        self.log += texto
        self.serial.write(texto)
        self.serial.flush()
        return True

    def esperar_alguno(self, patrones: list[str], inicio: int, timeout: float) -> tuple[int, str]:
        limite = time.monotonic() + timeout
        while time.monotonic() < limite:
            encontrados = [(self.log.find(p, inicio), p) for p in patrones if self.log.find(p, inicio) >= 0]
            if encontrados:
                return min(encontrados)
            if not self._leer(min(0.2, max(0.0, limite - time.monotonic()))):
                break
        tail = self.log[inicio:][-3000:]
        raise TimeoutError(f"no aparecieron {patrones}; salida final: {tail!r}")

    def esperar(self, patron: str, inicio: int, timeout: float) -> int:
        return self.esperar_alguno([patron], inicio, timeout)[0]

    def orden(self, comando: str) -> int:
        inicio = len(self.log)
        self.p.stdin.write(comando.encode() + b"\r\n")
        self.p.stdin.flush()
        return inicio

    def prompt(self, inicio: int, timeout: float = 20.0) -> None:
        self.esperar("root@portix:", inicio, timeout)


def disponible_df(consola: Consola) -> int:
    i = consola.orden("run df")
    pos = consola.esperar("/dev/ata0", i, 20)
    consola.prompt(pos + 1)
    segmento = consola.log[i:]
    m = re.search(r"/dev/ata0\s+(\d+)\s+(\d+)\s+(\d+)\s+(\d+)%\s+/", segmento)
    if not m:
        raise RuntimeError(f"salida df irreconocible: {segmento!r}")
    return int(m.group(3)) * 1024


def ejecutar(args: argparse.Namespace) -> dict:
    work = args.work_dir.resolve()
    if work == REPO or REPO in work.parents:
        raise ValueError("--work-dir debe estar fuera del repositorio; no se permiten artefactos en el Workspace")
    work.mkdir(parents=True, exist_ok=True)
    deb = args.deb or (work / "hello.deb")
    if not deb.exists():
        run(["curl", "-fL", "--retry", "3", "-o", str(deb), HELLO_URL])
    imagen, meta = preparar(args.image.resolve(), deb.resolve(), work, args.leave_kib)
    consola = Consola(imagen, work / "serial.log")
    resultado = {"mode": args.mode, **meta}
    try:
        # Igual que headless_runner: PID 1 registrado es el final del arranque;
        # el prompt serie aparece al enviar una primera línea vacía.
        pos = consola.esperar("init process PID=1 registered", 0, 90)
        i = consola.orden("")
        consola.prompt(i, 20)
        libre_antes = disponible_df(consola)
        i = consola.orden("run pkg deb-add hello")
        pos, marcador = consola.esperar_alguno(["[DEB-FAIL]", "[DEB-OK]"], i, args.timeout)
        consola.prompt(pos + len(marcador), 30)
        tramo = consola.log[i:]
        preflight = "faltan " in tramo and " MB en /" in tramo
        descarga = any(p in tramo for p in ("[CURL", "curl rc=", "Size OK"))
        resultado.update({"preflight": preflight, "download_attempt": descarga,
                          "free_before_reject": libre_antes})
        if args.mode == "before":
            # El control demuestra el comportamiento antiguo: no hay presupuesto
            # y sí se entra en la ruta de descarga (aunque luego falle por ENOSPC).
            resultado["ok"] = not preflight and descarga
            return resultado

        libre_despues = disponible_df(consola)
        resultado["free_after_reject"] = libre_despues
        resultado["space_unchanged"] = libre_despues == libre_antes
        if not preflight or descarga or marcador != "[DEB-FAIL]":
            resultado["ok"] = False
            return resultado

        i = consola.orden(f"rm {FILL_GUEST}")
        consola.prompt(i)
        i = consola.orden("run pkg deb-add hello")
        pos = consola.esperar("[DEB-OK] instalados: hello_", i, args.timeout)
        consola.prompt(pos + 1, 30)
        tramo_ok = consola.log[i:]
        resultado["install_after_cleanup"] = True
        resultado["cache_clean"] = "[DEB] cache sin .deb" in tramo_ok
        resultado["ok"] = bool(resultado["space_unchanged"] and resultado["cache_clean"])
        return resultado
    finally:
        consola.cerrar()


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
        resultado = ejecutar(args)
    except Exception as e:
        print(f"[T021-SONDA-ERROR] {e}", file=sys.stderr)
        return 2
    (args.work_dir / "resultado.json").write_text(json.dumps(resultado, indent=2, sort_keys=True) + "\n")
    print(json.dumps(resultado, indent=2, sort_keys=True))
    print("[T021-SONDA-PASS]" if resultado.get("ok") else "[T021-SONDA-FAIL]")
    return 0 if resultado.get("ok") else 1


if __name__ == "__main__":
    raise SystemExit(main())
