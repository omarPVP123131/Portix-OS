"""Compilación del arranque, el núcleo, stage2 y el cargador UEFI.

Parte de scripts/build.py (T-271); el código de cada función es el de antes.
"""
import os, shutil, subprocess, sys, tempfile, shlex
from pathlib import Path
from .config import (BOOTBIN, BOOT_DIR, BUILD, EFIBIN, EFI_DIR, HELLO_KERNEL_ELF, ISROBJ, KERNELBIN,
                     KERNEL_DIR, KERNEL_ELF, KERNEL_LBA_START, KERNEL_PHYS_ADDR, ROOT, STAGE2BIN,
                     STAGE2_SECTORS, TARGET_JSON_CONTENT, TARGET_JSON_NAME, TARGET_JSON_PATH, TOOLCHAIN,
                     TRAMPOLINBIN)
from .common import human, log, run, sectors_of, step
from .preflight import check_kernel_stack_budgets
from . import state


# ─────────────────────────────────────────────────────────────────────────────
# Compilación
# ─────────────────────────────────────────────────────────────────────────────

def fecha_de_la_fuente(generado, *fuentes):
    """[2.2.0] El fichero generado toma la fecha de su fuente más reciente.

    cargo decide por fechas: `smp_trampoline.bin` (include_bytes! de smp.rs)
    reensamblado con fecha de ahora recompilaba el núcleo entero en cada build,
    y en la CI siempre (build/ empieza vacío). Con la fecha de la fuente, sólo
    un cambio real en el .asm lo invalida (ver scripts/ci_cache_fuentes.py)."""
    t = max(Path(f).stat().st_mtime for f in fuentes)
    os.utime(generado, (t, t))


def enlazar_si_cambia_lo_que_cargo_no_ve(elf):
    """[2.2.0] isr.o y linker.ld entran al enlace por `link-arg`/`-T`, que cargo
    no vigila: si alguno es más nuevo que el núcleo enlazado, se marca main.rs
    para que cargo lo vuelva a compilar y enlazar. (Antes lo tapaba que el
    núcleo se recompilaba siempre.)"""
    if not elf.exists():
        return
    hecho = elf.stat().st_mtime
    for f in (ISROBJ, KERNEL_DIR/"linker.ld", TARGET_JSON_PATH):
        if Path(f).exists() and Path(f).stat().st_mtime > hecho:
            log(f"  {Path(f).name} cambió: se vuelve a enlazar el núcleo")
            os.utime(KERNEL_DIR/"src"/"main.rs")
            return


def assemble_boot():
    step("ENSAMBLANDO BOOT + ISR")
    run(["nasm","-f","bin", BOOT_DIR/"boot.asm","-o",BOOTBIN])
    sz = BOOTBIN.stat().st_size
    if sz != 512: log(f"[ERROR] boot.bin={sz}B (esperado 512)"); sys.exit(1)
    log("[OK]    boot.bin — 512 bytes")
    run(["nasm","-f","elf64", f"-i{KERNEL_DIR}/src/arch/", KERNEL_DIR/"src"/"arch"/"isr.asm","-o",ISROBJ])
    fecha_de_la_fuente(ISROBJ, *(KERNEL_DIR/"src"/"arch"/f for f in ("isr.asm", "isr_macros.inc")))  # T-262
    log(f"[OK]    isr.o — {ISROBJ.stat().st_size} bytes")
    # T-025: trampolín de arranque de los AP (binario plano, lo embebe smp.rs)
    run(["nasm","-f","bin", KERNEL_DIR/"src"/"arch"/"smp_trampoline.asm","-o",TRAMPOLINBIN])
    fecha_de_la_fuente(TRAMPOLINBIN, KERNEL_DIR/"src"/"arch"/"smp_trampoline.asm")
    tsz = TRAMPOLINBIN.stat().st_size
    if tsz != 4096: log(f"[ERROR] smp_trampoline.bin={tsz}B (esperado 4096)"); sys.exit(1)
    log(f"[OK]    smp_trampoline.bin — {tsz} bytes")
    if not STAGE2BIN.exists():
        run(["nasm","-f","bin","-w-implicit-abs-deprecated", f"-i{BOOT_DIR}/",
             "-DKERNEL_SECTORS=2400",
             "-DKERNEL_LBA=68",
             BOOT_DIR/"stage2.asm","-o",STAGE2BIN])
        log(f"[OK]    pre-stage2.bin — {STAGE2BIN.stat().st_size} bytes")

def preparar_hello_kernel():
    """Genera el ELF mínimo embebido sin depender del hello del userland.

    Sólo reemplaza el destino si los bytes cambiaron: así una build incremental
    no invalida Cargo por el mtime de un archivo idéntico. Si falla el generador,
    el fallback anterior permanece intacto y se limpia el temporal.
    """
    BUILD.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile(prefix=".hello-kernel-", suffix=".tmp",
                                     dir=BUILD, delete=False) as archivo:
        temporal = Path(archivo.name)
    try:
        run([sys.executable, ROOT / "scripts" / "mkhello.py", temporal])
        contenido = temporal.read_bytes()
        if len(contenido) < 64 or not contenido.startswith(b"\x7fELF"):
            raise RuntimeError("El generador del fallback del kernel no produjo una cabecera ELF mínima")
        if not HELLO_KERNEL_ELF.is_file() or HELLO_KERNEL_ELF.read_bytes() != contenido:
            os.replace(temporal, HELLO_KERNEL_ELF)
            # Sólo depende de mkhello.py: en la CI (build/ vacío) no invalida el núcleo.
            fecha_de_la_fuente(HELLO_KERNEL_ELF, ROOT / "scripts" / "mkhello.py")
            log(f"[OK]    fallback del kernel actualizado — {len(contenido)} bytes")
        else:
            log(f"[OK]    fallback del kernel sin cambios — {len(contenido)} bytes")
    finally:
        temporal.unlink(missing_ok=True)


def build_kernel():
    preparar_hello_kernel()
    step("COMPILANDO KERNEL RUST")
    if not TARGET_JSON_PATH.exists():
        TARGET_JSON_PATH.write_text(TARGET_JSON_CONTENT)
    env = os.environ.copy()
    # Keep caller-supplied Rust flags (e.g. test-only cfgs) while adding the
    # linker object required by the kernel build. Cargo prefers encoded flags.
    extra_flags = shlex.split(env.pop("RUSTFLAGS", ""))
    inherited_encoded = env.get("CARGO_ENCODED_RUSTFLAGS", "")
    encoded_flags = [flag for flag in inherited_encoded.split("\x1f") if flag]
    env["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(
        encoded_flags + extra_flags + ["-C", f"link-arg={ISROBJ}"]
    )
    enlazar_si_cambia_lo_que_cargo_no_ve(KERNEL_DIR/"target"/TARGET_JSON_NAME/"release"/"kernel")
    run(["cargo",TOOLCHAIN,"build","--release",
         "-Z","build-std=core,alloc","-Z","json-target-spec",
         "--target",str(TARGET_JSON_PATH)], cwd=str(KERNEL_DIR), env=env)
    elf = KERNEL_DIR/"target"/TARGET_JSON_NAME/"release"/"kernel"
    if not elf.exists():
        cands = [e for e in (KERNEL_DIR/"target").rglob("kernel") if not e.suffix and e.is_file()]
        if not cands: log("[ERROR] ELF no encontrado"); sys.exit(1)
        elf = cands[0]
    run([state.OBJCOPY,"-I","elf64-x86-64","-O","binary","--strip-all",str(elf),str(KERNELBIN)])
    # [2.1.0] Núcleo con símbolos y tablas de líneas (profile.release, debug =
    # "line-tables-only") para depurar: `addr2line -f -e kernel.elf <RIP>` traduce
    # el RIP de un #PF/#GP del log serie; `gdb kernel.elf` + `qemu -s -S`.
    KERNEL_ELF.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(elf, KERNEL_ELF)
    check_kernel_stack_budgets(elf)
    # [T-025 E3b] Guardia del protocolo de arranque: el cargador deja el
    # `bootinfo` en 0xE00000 físico (antes 0x600000) y el `.bss` del núcleo (cargado en 0x200000)
    # crece hacia él. Si `__bss_end` lo alcanza, el núcleo lo pisa al poner a
    # cero el .bss y el asignador de marcos arranca con 0 marcos (ocurrió al
    # añadir 16 pilas estáticas de #DF). Mejor fallar aquí que en QEMU.
    try:
        import re as _re
        nm_out = subprocess.run(["nm","-n",str(elf)],capture_output=True,text=True).stdout
        m = _re.search(r"^([0-9a-f]+) B __bss_end", nm_out, _re.M)
        # [2.2.0] El fin real de la imagen en memoria es la pila de arranque
        # (`.stack`, 512 KiB NOLOAD tras el .bss): también la toca el núcleo.
        m_pila = _re.search(r"^([0-9a-f]+) [A-Za-z] __stack_top", nm_out, _re.M)
        if m_pila:
            m = m_pila
        if m:
            bss_end_phys = int(m.group(1),16) - 0xFFFFFFFF80000000
            BOOTINFO_PHYS = 0xE00000
            log(f"        fin fisico del nucleo (.bss + pila) = 0x{bss_end_phys:X} (bootinfo en 0x{BOOTINFO_PHYS:X}, margen {(BOOTINFO_PHYS-bss_end_phys)//1024} KiB)")
            if bss_end_phys > BOOTINFO_PHYS - 64*1024:
                log(f"[ERROR] el .bss del nucleo invade (o se acerca a < 64 KiB de) el bootinfo en 0x{BOOTINFO_PHYS:X}: mover datos grandes al monticulo")
                sys.exit(1)
            # [2.2.0] Cola de 16 B para el cargador UEFI: "PXBSSEND" + fin físico
            # de la imagen en memoria (.bss + pila de arranque, u64 LE). El
            # cargador sólo reservaba el tamaño del fichero, y el firmware le daba
            # las tablas de páginas (0x7F6000) y el bootinfo (0x80F000) en la zona
            # de la pila de arranque (0x7F7000-0x877000). Funcionaba porque la pila
            # no llega tan hondo; al crecer el .bss 20 KiB (fin en 0x7F6410), el
            # núcleo puso a cero, al limpiar el .bss, las primeras 130 entradas del
            # PML4 del cargador mientras corría sobre él y no arrancó con UEFI. Por
            # BIOS la cola cae dentro del .bss y el núcleo la borra con él.
            with open(KERNELBIN, "ab") as _kb:
                _kb.write(b"PXBSSEND" + bss_end_phys.to_bytes(8, "little"))
    except FileNotFoundError:
        pass
    s = sectors_of(KERNELBIN)
    log(f"[OK]    kernel.bin — {KERNELBIN.stat().st_size}B -> {s} sectores")
    log(f"        linked @ 0x{KERNEL_PHYS_ADDR:08X}")
    return s

def build_efi_loader():
    step("COMPILANDO UEFI LOADER")
    if not (EFI_DIR / "Cargo.toml").exists():
        log("[ERROR] boot/efi/Cargo.toml no existe"); sys.exit(1)
    run(["cargo",TOOLCHAIN,"build","--release",
         "-Z","build-std=core","--target","x86_64-unknown-uefi"], cwd=str(EFI_DIR))
    src = EFI_DIR/"target"/"x86_64-unknown-uefi"/"release"/"portix-efi-loader.efi"
    if not src.exists():
        cands = list((EFI_DIR/"target"/"x86_64-unknown-uefi"/"release").glob("*.efi"))
        if not cands: log("[ERROR] BOOTX64.EFI no generado"); sys.exit(1)
        src = cands[0]
    shutil.copy2(src, EFIBIN)
    log(f"[OK]    BOOTX64.EFI — {human(EFIBIN)}")

def assemble_stage2(ks):
    step(f"ENSAMBLANDO STAGE2 (KERNEL_SECTORS={ks} KERNEL_LBA={KERNEL_LBA_START})")
    # No invalidar include_bytes! por un mtime nuevo con bytes idénticos, y no
    # destruir el stage2 anterior si falla NASM o produce un tamaño incorrecto.
    with tempfile.NamedTemporaryFile(prefix=".stage2-", suffix=".tmp",
                                     dir=BUILD, delete=False) as archivo:
        temporal = Path(archivo.name)
    try:
        run(["nasm","-f","bin","-w-implicit-abs-deprecated", f"-i{BOOT_DIR}/",  # T-262: boot/stage2/*.inc
             f"-DKERNEL_SECTORS={ks}", f"-DKERNEL_LBA={KERNEL_LBA_START}",
             BOOT_DIR/"stage2.asm","-o",temporal])
        contenido = temporal.read_bytes()
        sz = len(contenido)
        exp = STAGE2_SECTORS*512
        if sz != exp:
            raise RuntimeError(f"stage2={sz}B (esperado {exp})")
        if not STAGE2BIN.is_file() or STAGE2BIN.read_bytes() != contenido:
            os.replace(temporal, STAGE2BIN)
            cambio = "actualizado"
        else:
            cambio = "sin cambios"
        log(f"[OK]    stage2.bin {cambio} — {sz}B ({STAGE2_SECTORS} sectores)")
    finally:
        temporal.unlink(missing_ok=True)


def build_kernel_y_stage2():
    """Compila el núcleo y ensambla stage2 con su tamaño en sectores.

    Hasta 2.0.0 el núcleo incrustaba stage2 (para la orden `install`) y había
    que iterar hasta que ambos convergieran. Desde 2.1.0 `install` copia el área
    de arranque desde la raíz (/usr/lib/portix, T-238): una pasada basta.
    """
    if not STAGE2BIN.is_file():
        raise RuntimeError("Falta stage2 inicial; ejecutar assemble_boot primero")
    sectores = build_kernel()
    assemble_stage2(sectores)
    log(f"[OK]    kernel {sectores} sectores; stage2 ensamblado para ese tamano")
    return sectores
