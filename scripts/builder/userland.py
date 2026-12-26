"""Compilación de los programas de usuario y de los módulos del núcleo en Rust.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import os, struct, subprocess, sys, re
from .config import BUILD, HELLO_ELF, ROOT, TOOLCHAIN, portix_note
from .common import find_tool, log
from .preflight import detect_tautologies_test_posix


# [T-283, RFC-0005] Programas de prueba con personalidad `linux`: se escriben sobre
# `userland/crates/linux-rt` (todo por la puerta `syscall`) y se copian a la imagen sin la
# nota «Portix» (`portix_note.without_note`), así que el núcleo los trata como binarios de
# Linux y no cruzan la frontera. Los demás tienen que llevar la nota (`check_binaries`).
LINUX_BINS = ("abi-linux", "linux-bench", "vdso-check")


def _compile_userland_rust(fs):
    """Compila todo el espacio de usuario (Ring 3) en puro Rust y lo copia a /bin/ en FAT32."""
    userland_dir = ROOT / "userland"
    if not userland_dir.exists():
        return

    log("=== COMPILANDO USERLAND PROPIO RING-3 EN RUST ===")
    cargo = find_tool("cargo") or "cargo"
    env = os.environ.copy()

    # 1. Verificar linker.ld portable en userland/
    linker_script = userland_dir / "linker.ld"
    if not linker_script.exists():
        raise RuntimeError(f"No se encontro el linker script portable en {linker_script}")

    # 2. Autoreparar config.toml si detecta rutas absolutas heredadas (/home/user/portix)
    cfg_file = userland_dir / ".cargo" / "config.toml"
    if cfg_file.exists():
        cfg_content = cfg_file.read_text(encoding="utf-8", errors="ignore")
        if "/home/user" in cfg_content or "linker.ld" in cfg_content:
            log("  [AUTOREPAIR] Actualizando userland/.cargo/config.toml para portabilidad Windows/Linux...")
            cfg_file.write_text(
                '[build]\n'
                'target = "x86_64-userland.json"\n\n'
                '[unstable]\n'
                'build-std = ["core", "alloc"]\n'
                'json-target-spec = true\n',
                encoding="utf-8"
            )

    # 3. Limpiar RUSTFLAGS heredados con -T obsoletos
    if "RUSTFLAGS" in env and "-T" in env["RUSTFLAGS"]:
        env.pop("RUSTFLAGS", None)

    # 4. [CICLO 47] Guardia anti-tautologias de test_posix: un bloque que
    #    imprime "verified" sin ninguna llamada real (syscall, fork, fs, File,
    #    ioctl...) ni una etiqueta de categoria aborta la compilacion.
    _tautologias = detect_tautologies_test_posix(ROOT)
    if _tautologias:
        log(f"  [ERROR] test_posix contiene {len(_tautologias)} bloque(s) tautologico(s) con veredicto 'verified' sin llamada real: {_tautologias[:10]}")
        raise RuntimeError("test_posix: pruebas tautologicas detectadas (ciclo 47)")

    # 5. Compilacion explicita con target JSON absoluto portable
    target_json = (userland_dir / "x86_64-userland.json").resolve()
    cmd = [
        cargo, TOOLCHAIN, "build", "--release", "--workspace",
        "-j", os.environ.get("PORTIX_JOBS", "2"),
        "-Z", "build-std=core,alloc",
        "-Z", "json-target-spec",
        "--target", str(target_json)
    ]
    res = subprocess.run(cmd, cwd=str(userland_dir), capture_output=True, text=True, env=env)
    # [2.2.0] La salida se captura: sin esto no se ve si la caché de la CI sirve.
    compiled_ul = re.findall(r"^\s*Compiling (\S+) v[0-9]", re.sub(r"\x1b\[[0-9;]*m", "", res.stderr), re.M)
    log(f"  [CARGO] userland: {len(compiled_ul)} crates compilados")
    if res.returncode != 0:
        log(f"  [ERROR] Fallo al compilar userland en Rust:\n{res.stderr}")
        raise RuntimeError("Userland Rust build failed")

    target_dir = userland_dir / "target" / "x86_64-userland" / "release"
    bins = [
        "hello", "uptime", "curl", "mkdir", "lsmod", "insmod",
        "rmmod", "cat", "echo", "clear", "ls", "sh", "init",
        "test_posix", "portix-wm", "whoami", "id", "uname",
        "ps", "top", "free", "vmstat", "kill", "touch",
        "date", "head", "tail", "wc", "sleep",
        "true", "false", "basename", "dirname", "seq", "tee", "env",
        "cmp", "comm", "factor", "yes", "fold",
        "paste", "cut", "tr", "nl", "uniq",
        "expand", "unexpand", "rev", "tac", "strings",
        "base64", "cksum", "printenv", "realpath", "sync",
        "nproc", "hostid", "logname", "unlink", "truncate", "groups", "tty", "stty", "chown", "chmod", "cal",
        "du", "df", "who", "grep", "which", "calc_rust",
        "python", "ld-portix", "aplay", "httpd", "pvi", "less",
        "strace", "netstat", "lscpu", "ar", "pkg",
        "git", "dbg", "mount", "umount", "ln", "telnetd",
        "fdisk", "mkfs_fat", "mkfs_ext2", "fsck",
        "portix-wl", "machine-id", "portix-bus", "portix-fuzz", "portix-bench",
        "abi-linux", "abi-portix", "linux-bench", "vdso-check", "wp-demo", "forkargs", "parallel",
        "recovery",  # [T-111 L3] consola de recuperacion (/dev/recovery)
        "netdrv",  # [T-008] driver de red en Ring 3, relanzado por el supervisor del kernel
    ]
    native = [b for b in bins if b not in LINUX_BINS]
    portix_note.check_binaries([target_dir / b for b in native + ["gcc", "portix-cc", "rustc", "cargo-portix", "make"]])

    for b in bins:
        src = target_dir / b
        if src.exists():
            dst = f"/bin/{b}"
            data = src.read_bytes()
            if b in LINUX_BINS:
                data = portix_note.without_note(data)
            with fs.openbin(dst, "w") as f:
                f.write(data)
            sz = src.stat().st_size
            log(f"    FAT copy {b} ({sz}B) -> {dst}" + (" sin la nota Portix (personalidad linux)" if b in LINUX_BINS else ""))

    calc_src = target_dir / "calc_rust"
    if calc_src.exists():
        with fs.openbin("/bin/calc", "w") as f:
            f.write(calc_src.read_bytes())
        log("    FAT copy calc_rust -> /bin/calc (alias)")

    python_src = target_dir / "python"
    if python_src.exists():
        with fs.openbin("/bin/python3", "w") as f:
            f.write(python_src.read_bytes())
        log("    FAT copy python -> /bin/python3 (alias)")

    # ── GENERACION DE PAQUETES ON-DEMAND (DESACOPLADOS DE LA IMAGEN BASE) ──
    def make_portix_pkg(entries):
        buf = bytearray(b"PORTIXPKG\x01")
        buf += struct.pack("<I", len(entries))
        for target_path, data in entries:
            p_bytes = target_path.encode("utf-8")
            buf += struct.pack("<I", len(p_bytes))
            buf += p_bytes
            buf += struct.pack("<I", len(data))
            buf += data
        return bytes(buf)

    pkg_dir = BUILD / "packages"
    pkg_dir.mkdir(parents=True, exist_ok=True)
    # [2.2.0] El índice se genera con todos los *.pkg del directorio: se borran
    # los de builds anteriores para no anunciar paquetes retirados (doom.pkg).
    for _old in pkg_dir.glob("*.pkg"):
        _old.unlink()
    if not fs.exists("/var/pkg/repo"):
        fs.makedir("/var/pkg/repo")

    # 1. gcc-toolchain: gcc, portix-cc
    gcc_entries = []
    if (target_dir / "gcc").exists():
        gcc_entries.append(("/bin/gcc", (target_dir / "gcc").read_bytes()))
    if (target_dir / "portix-cc").exists():
        gcc_entries.append(("/bin/portix-cc", (target_dir / "portix-cc").read_bytes()))
    if gcc_entries:
        pkg_data = make_portix_pkg(gcc_entries)
        (pkg_dir / "gcc-toolchain.pkg").write_bytes(pkg_data)
        with fs.openbin("/var/pkg/repo/gcc-toolchain.pkg", "w") as f:
            f.write(pkg_data)
        log(f"    [PKG] Paquete generado: gcc-toolchain.pkg ({len(pkg_data)}B)")

    # 2. rust-core: rustc, cargo-portix
    rust_entries = []
    if (target_dir / "rustc").exists():
        rust_entries.append(("/bin/rustc", (target_dir / "rustc").read_bytes()))
    if (target_dir / "cargo-portix").exists():
        rust_entries.append(("/bin/cargo-portix", (target_dir / "cargo-portix").read_bytes()))
    if rust_entries:
        pkg_data = make_portix_pkg(rust_entries)
        (pkg_dir / "rust-core.pkg").write_bytes(pkg_data)
        with fs.openbin("/var/pkg/repo/rust-core.pkg", "w") as f:
            f.write(pkg_data)
        log(f"    [PKG] Paquete generado: rust-core.pkg ({len(pkg_data)}B)")

    # 3. make-utils: make
    make_entries = []
    if (target_dir / "make").exists():
        make_entries.append(("/bin/make", (target_dir / "make").read_bytes()))
    if make_entries:
        pkg_data = make_portix_pkg(make_entries)
        (pkg_dir / "make-utils.pkg").write_bytes(pkg_data)
        with fs.openbin("/var/pkg/repo/make-utils.pkg", "w") as f:
            f.write(pkg_data)
        log(f"    [PKG] Paquete generado: make-utils.pkg ({len(pkg_data)}B)")

    # [CICLO 49 / T1] busybox-static de Alpine Linux: binario musl ESTÁTICO y
    # no-PIE (enlazado en 0x400000), sin modificar, descargado del espejo de la
    # distro y verificado por SHA-256 (scripts/fetch_distro.py). Se publica como
    # paquete `busybox-static` (-> /bin/busybox). Si no hay red y no hay copia
    # verificada, el paquete no existe y la prueba T1 de la suite FALLA.
    try:
        sys.path.insert(0, str(ROOT / "scripts"))
        import fetch_distro
        bb = fetch_distro.get("busybox.static", pkg_dir, log=log)
    except Exception as e:
        log(f"    [DISTRO] error obteniendo busybox.static: {e}")
        bb = None
    if bb is not None:
        pkg_data = make_portix_pkg([("/bin/busybox", bb.read_bytes())])
        (pkg_dir / "busybox-static.pkg").write_bytes(pkg_data)
        log(f"    [PKG] busybox-static.pkg ({len(pkg_data)} B) — binario Alpine sin modificar")
    # [CICLO 50 / T1b] paquetes `musl` (-> /lib/ld-musl-x86_64.so.1) y `musl-busybox`
    # dinamico (-> /bin/busybox-dyn). Sin red ni copia verificada no existen y
    # la prueba T1b de la suite FALLA.
    for name, pkg_name, destination_portix in (("ld-musl-x86_64.so.1", "musl", "/lib/ld-musl-x86_64.so.1"),
                                              ("busybox.dyn", "musl-busybox", "/bin/busybox-dyn")):
        try:
            fich = fetch_distro.get(name, pkg_dir, log=log)
        except Exception as e:
            log(f"    [DISTRO] error obteniendo {name}: {e}")
            fich = None
        if fich is not None:
            pkg_data = make_portix_pkg([(destination_portix, fich.read_bytes())])
            (pkg_dir / f"{pkg_name}.pkg").write_bytes(pkg_data)
            log(f"    [PKG] {pkg_name}.pkg ({len(pkg_data)} B) — {destination_portix}, binario Alpine sin modificar")
            bb = bb or fich
    # [CICLO 50 / T1c] tcc (dinámico, libtcc.so) y musl-dev (cabeceras + crt + libc.so)
    for pkg_name in ("tcc", "musl-dev"):
        try:
            entries = fetch_distro.get_package(pkg_name, pkg_dir, log=log)
        except Exception as e:
            log(f"    [DISTRO] error obteniendo {pkg_name}: {e}")
            entries = None
        if entries:
            pkg_data = make_portix_pkg(entries)
            (pkg_dir / f"{pkg_name}.pkg").write_bytes(pkg_data)
            log(f"    [PKG] {pkg_name}.pkg ({len(pkg_data)} B, {len(entries)} ficheros) — binarios Alpine sin modificar")

    # El índice se escribe UNA sola vez, con todos los paquetes (reescribir el
    # fichero en pyfatfs dispara 'FREE_CLUSTER mark found').
    # [FRENTE B] Indice del repositorio con SHA-256 REAL de cada paquete.
    # Se sirve por HTTP (build/packages/index.txt) y se incluye una copia
    # inicial en la imagen (/var/pkg/repo/index.txt). `pkg` verifica cada
    # paquete contra este indice antes de instalarlo y rechaza los que no
    # coinciden.
    import hashlib
    index_lines = []
    for pkg_file in sorted(pkg_dir.glob("*.pkg")):
        data = pkg_file.read_bytes()
        index_lines.append(f"{pkg_file.stem} {len(data)} {hashlib.sha256(data).hexdigest()}")
    index_text = "\n".join(index_lines) + "\n"
    (pkg_dir / "index.txt").write_text(index_text)
    with fs.openbin("/var/pkg/repo/index.txt", "w") as f:
        f.write(index_text.encode("utf-8"))
    log(f"    [PKG] Indice generado: index.txt ({len(index_lines)} paquetes, SHA-256)")

    # [FRENTE B] Repositorio de crates para cargo-portix (servido en /crates/).
    # Contenido real en disco + indice SHA-256; cargo-portix lo descarga por
    # TCP y lo verifica; no hay copia incrustada en el binario.
    crates_dir = pkg_dir / "crates"
    crates_dir.mkdir(parents=True, exist_ok=True)
    crates = {
        "math": "PORTIX-RUST-CRATE-ARCHIVE-V1.0\n[CRATE_METADATA]\nname=math\nversion=1.2.0\nfeatures=arithmetic,powers,sqrt,factorial,eval\n",
        "serde": "PORTIX-RUST-CRATE-ARCHIVE-V1.0\n[CRATE_METADATA]\nname=serde\nversion=1.0.197\nfeatures=derive,alloc\n",
    }
    crate_index = []
    for cname, ctext in crates.items():
        cdata = ctext.encode("utf-8")
        (crates_dir / f"{cname}.crate").write_bytes(cdata)
        crate_index.append(f"{cname} {len(cdata)} {hashlib.sha256(cdata).hexdigest()}")
    (crates_dir / "index.txt").write_text("\n".join(crate_index) + "\n")
    log(f"    [PKG] Repositorio de crates generado: {len(crates)} crates (SHA-256)")

    java_src = target_dir / "java"
    if java_src.exists():
        java_bytes = java_src.read_bytes()
        with fs.openbin("/bin/javac", "w") as f:
            f.write(java_bytes)
        log("    FAT copy java -> /bin/javac (alias)")

    ld_src = target_dir / "ld-portix"
    if ld_src.exists():
        ld_bytes = ld_src.read_bytes()
        with fs.openbin("/bin/ldd", "w") as f:
            f.write(ld_bytes)
        log("    FAT copy ld-portix -> /bin/ldd (alias)")
        with fs.openbin("/lib/ld-portix.so", "w") as f:
            f.write(ld_bytes)
        log("    FAT copy ld-portix -> /lib/ld-portix.so")
        # [T-004] Los antiguos "stubs" de 512 bytes (/lib64/ld-linux-x86-64.so.2, libc.so.6,
        # libstdc++.so.6, libjvm.so...) se eliminaron: no eran bibliotecas y ocupaban las rutas
        # donde glibc real debe instalarse con `pkg` (libc6 de Debian).

    less_src = target_dir / "less"
    if less_src.exists():
        less_bytes = less_src.read_bytes()
        with fs.openbin("/bin/more", "w") as f:
            f.write(less_bytes)
        log("    FAT copy less -> /bin/more (alias)")

    mkfs_fat_src = target_dir / "mkfs_fat"
    if mkfs_fat_src.exists():
        fat_bytes = mkfs_fat_src.read_bytes()
        with fs.openbin("/bin/mkfs.fat", "w") as f:
            f.write(fat_bytes)
        with fs.openbin("/bin/mkfs.vfat", "w") as f:
            f.write(fat_bytes)
        log("    FAT copy mkfs_fat -> /bin/mkfs.fat, /bin/mkfs.vfat")

    mkfs_ext2_src = target_dir / "mkfs_ext2"
    if mkfs_ext2_src.exists():
        ext2_bytes = mkfs_ext2_src.read_bytes()
        with fs.openbin("/bin/mkfs.ext2", "w") as f:
            f.write(ext2_bytes)
        log("    FAT copy mkfs_ext2 -> /bin/mkfs.ext2")

    fsck_src = target_dir / "fsck"
    if fsck_src.exists():
        fsck_bytes = fsck_src.read_bytes()
        with fs.openbin("/bin/fsck.fat", "w") as f:
            f.write(fsck_bytes)
        with fs.openbin("/bin/fsck.ext2", "w") as f:
            f.write(fsck_bytes)
        log("    FAT copy fsck -> /bin/fsck.fat, /bin/fsck.ext2 (aliases)")

    # Actualizar hello.elf para bootloader y UEFI
    hello_src = target_dir / "hello"
    if hello_src.exists():
        HELLO_ELF.write_bytes(hello_src.read_bytes())

def _compile_rust_modules(fs):
    """Compila modulos de kernel (.ko) en puro Rust y los copia a /lib/modules/ en FAT32."""
    modules_dir = ROOT / "modules"
    if not modules_dir.exists():
        return

    if not fs.isdir("/lib"):
        fs.makedir("/lib", recreate=True)
    if not fs.isdir("/lib/modules"):
        fs.makedir("/lib/modules", recreate=True)

    cargo = find_tool("cargo") or "cargo"
    env = os.environ.copy()

    for m_toml in sorted(modules_dir.glob("*/Cargo.toml")):
        mod_name = m_toml.parent.name
        out_ko = BUILD / f"{mod_name}.ko"
        log(f"  Compiling Kernel Module (Rust): {mod_name}")
        cmd = [
            cargo, TOOLCHAIN, "rustc", "--release",
            "--target", str(ROOT / "kernel" / "x86_64-portix.json"),
            "-Z", "build-std=core", "-Z", "json-target-spec",
            "--manifest-path", str(m_toml),
            "--", "--emit", f"obj={out_ko}"
        ]
        # Si el .ko no existe (build limpio o cache de cargo que se salto el --emit),
        # forzar recompilacion limpiando el target del modulo antes de invocar cargo.
        if not out_ko.exists():
            try:
                subprocess.run([cargo, "clean", "--manifest-path", str(m_toml)],
                               cwd=str(m_toml.parent), capture_output=True, text=True, env=env)
            except Exception:
                pass

        res = subprocess.run(cmd, cwd=str(m_toml.parent), capture_output=True, text=True, env=env)
        if res.returncode != 0:
            log(f"  [ERROR] Fallo al compilar modulo {mod_name}:\n{res.stderr}")
            continue
        if not out_ko.exists():
            log(f"  [ERROR] cargo termino OK pero no genero {out_ko.name}")
            continue

        sz = out_ko.stat().st_size
        log(f"    -> {out_ko.name} ({sz} bytes)")
        dst = f"/lib/modules/{mod_name}.ko"
        with fs.openbin(dst, "w") as f:
            f.write(out_ko.read_bytes())
        log(f"    FAT copy {out_ko.name} -> {dst}")
