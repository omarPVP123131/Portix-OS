#!/usr/bin/env python3
"""Inyecta el SDK (y los ficheros de prueba) en la raíz ext2 de una imagen Portix.

Motivación: cada pasada de diagnóstico costaba 25+ minutos porque el invitado
tenía que **descargar 400 MB de paquetes** y esa descarga se atasca a veces en
TCP (defecto 7 de `docs/historico/HITO2_DEFECTOS_COLATERALES.md`). Metiendo los paquetes ya
descomprimidos en la imagen, el invitado arranca con `cmake`, `ninja` y `g++`
dentro: cada iteración baja a ~2 minutos y deja de depender de la red.

Cómo funciona:
1. `dpkg-deb -x` de los `.deb` de `build/cache-pkgs` a un árbol de staging (se
   reaprovecha si ya está hecho).
2. Ese árbol se copia a un **árbol de trabajo** de la raíz ext2
   (`build/rootfs-ext2`), junto con los ficheros de `--incluir`.
3. Se regenera la partición ext2 con los mismos parámetros que `build.py`
   (`mke2fs -d`, ext2 rev 1, bloques de 4 KiB, sin dir_index/ext_attr, UUID y
   hash_seed fijos) y se escribe en la imagen en el LBA de la partición 3.

Uso:
    python3 scripts/diag/inyectar_sdk.py --img /var/tmp/portix_qt.img \
        --incluir build/packages/main.cpp --destino /root/mini

Requisitos: `dpkg-deb`, `mke2fs` (e2fsprogs), permisos de escritura en la imagen.
"""
import argparse
import os
import shutil
import struct
import subprocess
import sys
import tempfile

RAIZ = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
BUILD = os.path.join(RAIZ, "build")
CACHE = os.path.join(BUILD, "cache-pkgs")
STAGING = os.path.join(BUILD, "rootfs-ext2")

EXT2_MB = 2048
EXT2_UUID = "00000000-0000-4000-8000-000000000002"
HASH_SEED = "00000000-0000-4000-8000-000000000003"


def leer_particiones(img):
    with open(img, "rb") as f:
        mbr = f.read(512)
    if struct.unpack("<H", mbr[510:512])[0] != 0xAA55:
        raise SystemExit("la imagen no tiene firma de MBR")
    partes = []
    for i in range(4):
        e = mbr[446 + i * 16:446 + (i + 1) * 16]
        if any(e):
            partes.append((i + 1, e[4],
                           struct.unpack("<I", e[8:12])[0],
                           struct.unpack("<I", e[12:16])[0]))
    return partes


def descomprimir_debs(staging):
    """`dpkg-deb -x` de todos los .deb de la caché. Idempotente: si el staging ya
    tiene `usr/bin/cmake` no se repite (tarda ~10 s pero se nota)."""
    if os.path.exists(os.path.join(staging, "usr", "bin", "cmake")):
        print(f"[SDK] staging ya descomprimido en {staging}")
        return staging
    debs = sorted(os.path.join(CACHE, f) for f in os.listdir(CACHE) if f.endswith(".deb"))
    if not debs:
        raise SystemExit(f"no hay .deb en {CACHE}")
    os.makedirs(staging, exist_ok=True)
    print(f"[SDK] descomprimiendo {len(debs)} paquetes en {staging}")
    for d in debs:
        subprocess.run(["dpkg-deb", "-x", d, staging], check=False,
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    return staging


def copiar_arbol(origen, destino):
    """Fusiona `origen` en `destino` respetando los puentes de merged-/usr.

    `shutil.copytree(dirs_exist_ok=True)` falla si el destino es un enlace
    simbólico (los puentes `lib/x86_64-linux-gnu -> ../usr/lib/...` que crea
    `marcar_usr_merged`), así que el recorrido se hace a mano y cualquier ruta
    que ya sea un enlace se deja como está.
    """
    os.makedirs(destino, exist_ok=True)
    for nombre in os.listdir(origen):
        src = os.path.join(origen, nombre)
        dst = os.path.join(destino, nombre)
        if os.path.islink(dst):
            continue  # puente ya tendido: no se pisa
        if os.path.isdir(src) and not os.path.islink(src):
            copiar_arbol(src, dst)
        elif os.path.isdir(src) and os.path.islink(src):
            if not os.path.lexists(dst):
                os.symlink(os.readlink(src), dst)
        else:
            if os.path.lexists(dst) and os.path.isdir(dst):
                continue
            try:
                shutil.copy2(src, dst, follow_symlinks=False)
            except OSError as e:
                print(f"[SDK] aviso: no se pudo copiar {src}: {e}")


def marcar_usr_merged(staging):
    """Debian es merged-/usr: los binarios usan /lib/x86_64-linux-gnu/... y el
    intérprete es /lib64/ld-linux-x86-64.so.2, pero los paquetes lo dejan todo
    bajo usr/. En Portix hay que tender los puentes y NO copiar nada:

      /lib64 -> usr/lib64                  (el loader)
      /lib/x86_64-linux-gnu -> ../usr/lib/x86_64-linux-gnu

    La raíz /lib de la imagen ya existe (`ld-portix.so`, `modules/`), así que no
    se puede convertir en enlace: sólo se añade el puente de la arquitectura.
    Sin esto, `ld` falla con `cannot find /lib/x86_64-linux-gnu/libc.so.6`.
    """
    enlaces = [("lib64", "usr/lib64"),
               ("lib/x86_64-linux-gnu", "../usr/lib/x86_64-linux-gnu")]
    for ruta, destino in enlaces:
        completo = os.path.join(staging, ruta)
        os.makedirs(os.path.dirname(completo), exist_ok=True)
        if os.path.islink(completo) or os.path.exists(completo):
            # Si ya hay un directorio real (de una pasada anterior sin puentes),
            # se retira sólo si está vacío; si tiene contenido, se respeta.
            if os.path.isdir(completo) and not os.path.islink(completo):
                if os.listdir(completo):
                    print(f"[SDK] aviso: {ruta} existe con contenido, no se toca")
                    continue
                os.rmdir(completo)
            else:
                os.unlink(completo)
        os.symlink(destino, completo)
        print(f"[SDK] puente {ruta} -> {destino}")


def tender_alternativas(staging):
    """Nombres genéricos que en Debian crea `update-alternatives` y que los
    paquetes NO traen: `gcc`, `g++`, `cc`, `c++`. Sin ellos, CMake no encuentra
    compilador cuando no se le pasa un toolchain con rutas absolutas (el
    proyecto del ecosistema sí lo pasa, por eso funcionaba)."""
    binarios = os.path.join(staging, "usr", "bin")
    pares = [("gcc", "x86_64-linux-gnu-gcc-14"), ("g++", "x86_64-linux-gnu-g++-14"),
             ("cc", "gcc"), ("c++", "g++")]
    for nombre, destino in pares:
        ruta = os.path.join(binarios, nombre)
        if os.path.lexists(ruta):
            continue
        if os.path.exists(os.path.join(binarios, destino)):
            os.symlink(destino, ruta)
            print(f"[SDK] alternativa {nombre} -> {destino}")


def regenerar_ext2(staging, destino_img):
    mke2fs = shutil.which("mke2fs") or "/usr/sbin/mke2fs"
    fd, tmp = tempfile.mkstemp(prefix="portix-ext2-", suffix=".img", dir="/var/tmp")
    os.close(fd)
    with open(tmp, "wb") as f:
        f.truncate(EXT2_MB * 1048576)
    cmd = [mke2fs, "-q", "-F", "-t", "ext2", "-b", "4096", "-I", "128",
           "-L", "portix-root", "-U", EXT2_UUID,
           "-O", "^resize_inode,^dir_index,^ext_attr",
           "-E", f"root_owner=0:0,hash_seed={HASH_SEED}",
           "-d", staging, tmp]
    print(f"[SDK] mke2fs -d {staging} -> {tmp}")
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        os.unlink(tmp)
        raise SystemExit(f"mke2fs fallo: {r.stdout[-800:]} {r.stderr[-800:]}")
    return tmp


def escribir_en_imagen(img, ext2_lba, ext2_sectores, ext2_tmp):
    tam = os.path.getsize(ext2_tmp)
    with open(img, "r+b") as f, open(ext2_tmp, "rb") as g:
        f.seek(ext2_lba * 512)
        shutil.copyfileobj(g, f, 8 * 1048576)
    print(f"[SDK] ext2 ({tam // 1048576} MB) escrito en LBA {ext2_lba} "
          f"({ext2_sectores} sectores) de {img}")


def require_base_rootfs(work_tree):
    """Abort if the work tree lost the base system exported by build.py.

    `build/rootfs-ext2` is the base rootfs (with /bin/init and /bin/sh) that
    scripts/build.py exports and the SDK merges into. Deleting it and letting
    the SDK rebuild it from .deb files alone yields a rootfs with no init: the
    kernel drops to degraded mode and the probe fails with "no arrancó init".
    """
    if not (os.path.exists(os.path.join(work_tree, "bin", "init"))
            or os.path.exists(os.path.join(work_tree, "bin", "sh"))):
        raise SystemExit(
            f"[SDK] {work_tree} has no /bin/init or /bin/sh: the base rootfs is "
            "missing. Run `python3 scripts/build.py --no-run --no-vm --no-iso` "
            "first (it exports the base system into build/rootfs-ext2), then "
            "re-run this script without deleting that directory.")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--img", required=True)
    ap.add_argument("--incluir", nargs="*", default=[],
                    help="ficheros sueltos que se copian tal cual")
    ap.add_argument("--destino", default="/root/mini",
                    help="directorio del invitado para los ficheros de --incluir")
    ap.add_argument("--solo-ficheros", action="store_true",
                    help="no toca el SDK: sólo regenera la ext2 con --incluir")
    a = ap.parse_args()

    partes = leer_particiones(a.img)
    ext2 = [p for p in partes if p[3] > 100_000]
    if not ext2:
        raise SystemExit(f"no encuentro la partición ext2 en {a.img}: {partes}")
    idx, tipo, lba, sectores = ext2[0]
    print(f"[SDK] partición {idx} (tipo {tipo:#x}) en LBA {lba}, {sectores} sectores")

    staging = os.path.join(BUILD, "rootfs-ext2")
    require_base_rootfs(staging)
    if not a.solo_ficheros:
        sdk = descomprimir_debs(os.path.join(BUILD, ".sdk-staging"))
        marcar_usr_merged(sdk)
        tender_alternativas(sdk)
        for nombre in os.listdir(sdk):
            copiar_arbol(os.path.join(sdk, nombre), os.path.join(staging, nombre))
        print(f"[SDK] copiado a {staging} "
              f"({subprocess.run(['du', '-sh', staging], capture_output=True, text=True).stdout.split()[0]})")

    if a.incluir:
        destino = os.path.join(staging, a.destino.lstrip("/"))
        os.makedirs(destino, exist_ok=True)
        for f in a.incluir:
            if os.path.isdir(f):
                copiar_arbol(f, destino)
            else:
                shutil.copy2(f, destino)
            print(f"[SDK] {f} -> {a.destino}")
        # El invitado no trae `mkdir -p`: los directorios ya existen aquí.

    tmp = regenerar_ext2(staging, a.img)
    try:
        escribir_en_imagen(a.img, lba, sectores, tmp)
    finally:
        os.unlink(tmp)
    print("[SDK] listo")


if __name__ == "__main__":
    main()
