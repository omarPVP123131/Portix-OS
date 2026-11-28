#!/usr/bin/env python3
"""Empaqueta TODAS las imágenes de `build/dist/` y el código fuente para publicar.

Lo usa la CI (.github/workflows/build.yml) y sirve igual en local:

    python3 scripts/build.py --no-run
    python3 scripts/empaquetar_release.py --salida /tmp/portix-release

Qué produce en --salida (fuera del repositorio):

  * portix*.img.xz      imágenes de disco crudas (BIOS, UEFI, dual, ventoy-sim)
                        comprimidas: los .img son de 2 GB casi vacíos y GitHub
                        limita cada asset a 2 GiB. Rufus/Etcher leen .xz directo.
  * portix*.iso         ISO híbrida BIOS+UEFI e ISO solo-UEFI.
  * portix*.vdi/.vmdk   discos de VirtualBox / VMware.
  * portix-os-<ver>-src.tar.gz y .zip   `git archive` del commit construido.
  * SHA256SUMS          sumas de todo lo anterior.
  * LEEME-ARTEFACTOS.md qué es cada fichero y cómo arrancarlo.

Si falta alguna imagen que build.py debería haber generado, termina con error:
una release no se publica a medias.
"""
from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
from pathlib import Path

RAIZ = Path(__file__).resolve().parents[1]
DIST = RAIZ / "build" / "dist"

# (fichero, ¿comprimir?, descripción). Es el inventario de build.py sin --no-iso/--no-vm.
INVENTARIO = [
    ("portix.img", True, "Disco crudo BIOS (MBR). `dd`/Rufus/Etcher a USB, o QEMU: -drive format=raw,file=portix.img"),
    ("portix-uefi.img", True, "Disco crudo UEFI (GPT + ESP). QEMU con OVMF o USB en equipos UEFI"),
    ("portix-dual.img", True, "Disco crudo BIOS legacy para el modo --mode=dual"),
    ("portix-ventoy-sim.img", True, "Simulación de arranque desde Ventoy (imagen en LBA 2048)"),
    ("portix.iso", False, "ISO híbrida BIOS+UEFI (CD/DVD, Ventoy). Lleva la raíz con bash y nano cargada en RAM (cambios no persistentes; VM con 512 MB de RAM o más)"),
    ("portix-uefi.iso", False, "ISO solo UEFI (como portix.iso: raíz con bash y nano en RAM, cambios no persistentes)"),
    ("portix.vdi", False, "VirtualBox, BIOS (controlador IDE/SATA)"),
    ("portix-uefi.vdi", False, "VirtualBox, UEFI (activar EFI en la VM)"),
    ("portix.vmdk", False, "VMware / VirtualBox, BIOS"),
    ("portix-uefi.vmdk", False, "VMware / VirtualBox, UEFI"),
]


def log(msg: str) -> None:
    print(f"[EMPAQUETAR] {msg}", flush=True)


def sha256(ruta: Path) -> str:
    h = hashlib.sha256()
    with open(ruta, "rb") as f:
        for bloque in iter(lambda: f.read(1 << 20), b""):
            h.update(bloque)
    return h.hexdigest()


def comprimir_xz(origen: Path, destino: Path) -> None:
    xz = shutil.which("xz")
    if xz:
        with open(destino, "wb") as out:
            subprocess.run([xz, "-T0", "-6", "-c", str(origen)], stdout=out, check=True)
    else:
        import lzma
        with open(origen, "rb") as f, lzma.open(destino, "wb", preset=6) as out:
            shutil.copyfileobj(f, out, 1 << 20)


def version() -> str:
    texto = (RAIZ / "kernel" / "src" / "version.rs").read_text(encoding="utf-8")
    for linea in texto.splitlines():
        if linea.startswith("pub const PORTIX_VERSION:"):
            return linea.split('"')[1]
    return "desconocida"


def git(*args: str) -> str:
    return subprocess.run(["git", *args], cwd=RAIZ, capture_output=True, text=True, check=True).stdout.strip()


def main() -> int:
    ap = argparse.ArgumentParser(description="Empaqueta imágenes y código fuente de Portix OS")
    ap.add_argument("--salida", required=True, type=Path, help="directorio de salida (fuera del repo)")
    ap.add_argument("--etiqueta", help="nombre de la versión en los ficheros (defecto: versión del núcleo + commit)")
    ap.add_argument("--permitir-faltantes", action="store_true", help="no fallar si falta alguna imagen")
    a = ap.parse_args()

    salida: Path = a.salida.resolve()
    dentro_repo = salida == RAIZ or RAIZ in salida.parents
    dentro_build = salida == RAIZ / "build" or (RAIZ / "build") in salida.parents
    if dentro_repo and not dentro_build:
        print("[EMPAQUETAR] ERROR: la salida debe quedar fuera del repositorio (o dentro de build/, ignorado)", file=sys.stderr)
        return 2
    salida.mkdir(parents=True, exist_ok=True)

    commit = git("rev-parse", "--short=12", "HEAD")
    etiqueta = a.etiqueta or f"{version()}-{commit}"
    log(f"versión {version()}, commit {commit}, etiqueta '{etiqueta}'")

    faltan = []
    filas = []
    for nombre, comprimir, desc in INVENTARIO:
        origen = DIST / nombre
        if not origen.exists():
            faltan.append(nombre)
            continue
        if comprimir:
            destino = salida / f"{nombre}.xz"
            log(f"xz {nombre} ({origen.stat().st_size // 1048576} MB) -> {destino.name}")
            comprimir_xz(origen, destino)
        else:
            destino = salida / nombre
            log(f"copia {nombre}")
            shutil.copy2(origen, destino)
        filas.append((destino.name, destino.stat().st_size, desc))

    if faltan and not a.permitir_faltantes:
        print(f"[EMPAQUETAR] ERROR: build.py no generó: {', '.join(faltan)}", file=sys.stderr)
        return 1

    prefijo = f"portix-os-{etiqueta}"
    for fmt, ext in (("tar.gz", "tar.gz"), ("zip", "zip")):
        destino = salida / f"{prefijo}-src.{ext}"
        subprocess.run(["git", "archive", f"--format={fmt}", f"--prefix={prefijo}/", "-o", str(destino), "HEAD"],
                       cwd=RAIZ, check=True)
        filas.append((destino.name, destino.stat().st_size, f"Código fuente del commit {commit} (`git archive`)"))
        log(f"fuente {destino.name}")

    sumas = [f"{sha256(salida / n)}  {n}" for n, _, _ in filas]
    (salida / "SHA256SUMS").write_text("\n".join(sumas) + "\n", encoding="utf-8")

    lineas = [
        f"# Portix OS {version()} — artefactos de construcción",
        "",
        f"Commit `{commit}`. Generados por `scripts/build.py --no-run` y `scripts/empaquetar_release.py`.",
        "Comprueba la integridad con `sha256sum -c SHA256SUMS`.",
        "",
        "| Fichero | Tamaño | Uso |",
        "|---|---|---|",
    ]
    for n, tam, desc in filas:
        lineas.append(f"| `{n}` | {tam / 1048576:.1f} MB | {desc} |")
    lineas += [
        "",
        "Los `.img.xz` se descomprimen con `xz -d` (o `unxz`); Rufus y balenaEtcher los aceptan tal cual.",
        "Arranque rápido en QEMU: `qemu-system-x86_64 -m 512M -smp 2 -drive format=raw,file=portix.img`.",
        "Con las imágenes de disco (.img/.vdi/.vmdk), el icono **Bash** del escritorio o `Ctrl+Alt+T` abren GNU bash; `ayuda` lista nano, pkg y cómo instalar un compilador de C.",
        "",
    ]
    (salida / "LEEME-ARTEFACTOS.md").write_text("\n".join(lineas), encoding="utf-8")
    if os.environ.get("GITHUB_STEP_SUMMARY"):
        with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as f:
            f.write("\n".join(lineas) + "\n")
    log(f"listo: {len(filas)} ficheros en {salida}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
