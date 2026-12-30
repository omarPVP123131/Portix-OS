"""Secciones de la suite: red real y paquetes de Alpine (HTTP, BusyBox, T1, T1b, T1c, B.1, T-002 y
T-003) (T-272).
"""
import os
import time

from .common import GREEN, RED, RESET, VERSION, run_busybox, register_package_busybox


class PackageSuiteMixin:
    """Parte de PortixHeadlessRunner (runner.py): run_tests llama a cada sección en orden."""

    def _validate_http_toolchain_install(self):
        """Sección «Real HTTP Ingest & On-Demand Toolchain Installation» de la suite."""
        # Phase 3.2: On-Demand Package Download & Ingest via HTTP Server (Ring-3 Real Execution)
        print("\n[*] Validating Real HTTP Ingest & On-Demand Toolchain Installation:")
        # [FRENTE B] Repositorio real: indice por HTTP, descarga automatica por
        # TCP desde `pkg` (fork+execve de curl), SHA-256 verificado, prueba
        # negativa con un paquete corrupto y desinstalacion que borra de verdad.
        n_pkgs = self.idx_packages
        self.execute_and_verify("run pkg update", f"[PKG-UPDATE-OK] indice con {n_pkgs} paquetes (SHA-256 por paquete)", "PKG: indice del repositorio descargado por HTTPS (TLS 1.3 real)", timeout=20.0)
        # La imagen FAT conserva /var/pkg/installed.db entre ejecuciones de la
        # suite: se desinstala primero (tolerante) para que cada install sea una
        # descarga real por TCP y no un "ya esta instalado".
        self.execute_and_verify("run pkg remove gcc-toolchain", "root@portix", "PKG: estado limpio gcc-toolchain", timeout=15.0)
        # [CICLO 51 / L2b] el almacen de paquetes vive en el ext2 de /usr/local
        self.execute_and_verify("run curl -o /usr/local/pkg/cache/gcc-toolchain.pkg http://10.0.2.2:8000/index.txt", "guardado exitosamente", "PKG: preparar paquete corrupto (cuerpo equivocado) en el almacen ext2", timeout=15.0)
        self.execute_and_verify("run pkg install gcc-toolchain", "[PKG-SHA256-MISMATCH] 'gcc-toolchain' rechazado", "PKG: paquete corrupto RECHAZADO por SHA-256 real", timeout=20.0)
        self.execute_and_verify("run pkg remove gcc-toolchain", "eliminado /bin/gcc", "PKG: remove gcc-toolchain borra /bin/gcc", timeout=15.0)
        self.execute_and_verify("run pkg install gcc-toolchain", "[+] SHA-256 verificado: ", "PKG: gcc-toolchain descargado por HTTPS y SHA-256 verificado", timeout=40.0)
        self.check_pattern("[+] Paquete conservado en /usr/local/pkg/cache/gcc-toolchain.pkg (ext2, ", "L2b: paquete verificado conservado en el almacen ext2 /usr/local/pkg/cache", start_idx=self._spans[-1][0] if self._spans else 0, timeout=3.0)
        self.execute_and_verify("run pkg list", "gcc-toolchain", "PKG: gcc-toolchain figura instalado", timeout=10.0)
        # [CICLO 44] gcc ya no es un binario de identidad: es el controlador real de portix-cc
        self.execute_and_verify("run gcc -v", f"controlador {VERSION} -> compilador real: portix-cc", "ELF: /bin/gcc = controlador real de portix-cc")
        self.execute_and_verify("run gcc -O2 -Wall /usr/src/demo.c -o /tmp/demo_gcc", "Binario ELF64 generado: /tmp/demo_gcc", "gcc: traduce la linea de ordenes y compila con PCC", timeout=15.0)
        self.execute_and_verify("run /tmp/demo_gcc", "Portix OS: C compiling verified!", "gcc: el binario compilado se ejecuta", timeout=10.0)
        self.execute_and_verify("run gcc -c /usr/src/demo.c", "opciones no soportadas por portix-cc: -c", "gcc: lo no soportado devuelve error, no finge")
        self.execute_and_verify("run cc -v", "cc (Portix OS) controlador", "ELF: /bin/cc alias real de gcc")
        self.execute_and_verify("run portix-cc -v", "Portix Native Compiler PCC", "ELF: /bin/portix-cc Compiler Identity")
        # [CICLO 42] PCC: compilador real de C (subconjunto) -> ELF64 nativo, ejecutado dentro de Portix
        self.execute_and_verify("run portix-cc /usr/src/demo.c -o /tmp/demo_pcc", "Binario ELF64 generado: /tmp/demo_pcc", "PCC: compila /usr/src/demo.c", timeout=15.0)
        self.execute_and_verify("run /tmp/demo_pcc", "Portix OS: C compiling verified!", "PCC: ejecuta el binario generado (demo.c)", timeout=10.0)
        self.execute_and_verify("run portix-cc /usr/src/test_pcc.c -o /tmp/test_pcc", "Binario ELF64 generado: /tmp/test_pcc", "PCC: compila test_pcc.c (criba, Hanoi, malloc, argv)", timeout=20.0)
        idx_pcc = self.get_log_len()
        self.execute_and_verify("run /tmp/test_pcc uno dos", "[PCC-PASS] programa C compilado y ejecutado en Portix", "PCC: ejecuta test_pcc.c hasta el final", timeout=15.0)
        self.check_pattern("argv[2]=dos", "PCC: argc/argv reales en el programa C", start_idx=idx_pcc, timeout=2.0)
        self.check_pattern("primos<100: 25", "PCC: criba de Eratostenes correcta", start_idx=idx_pcc, timeout=2.0)
        self.check_pattern("hanoi(10): 1023 movimientos, suma6=21", "PCC: recursion y 6 parametros", start_idx=idx_pcc, timeout=2.0)
        self.check_pattern("20! = 2432902008176640000", "PCC: aritmetica de 64 bits", start_idx=idx_pcc, timeout=2.0)
        self.check_pattern("1,3,7,19,23,42,56,88", "PCC: arreglos y punteros (burbuja)", start_idx=idx_pcc, timeout=2.0)
        # [CICLO 43] PCC v1.1: struct, switch, #define, enum, inicializadores y .symtab
        self.execute_and_verify("run portix-cc /usr/src/test_pcc2.c -o /tmp/test_pcc2", "Binario ELF64 generado: /tmp/test_pcc2", "PCC: compila test_pcc2.c (struct/switch/#define/enum)", timeout=20.0)
        idx_pcc2 = self.get_log_len()
        self.idx_pcc2 = idx_pcc2  # [T-272] lo lee T-004
        self.execute_and_verify("run /tmp/test_pcc2", "[PCC11-PASS] struct/switch/define/enum verificados", "PCC: ejecuta test_pcc2.c hasta el final", timeout=15.0)
        self.check_pattern("p=(9,12,'D') dist2(p0,p3)=225 sizeof(struct Punto)=24", "PCC: struct, -> y sizeof(struct)", start_idx=idx_pcc2, timeout=2.0)
        self.check_pattern("lista enlazada: suma=6", "PCC: struct autorreferente (lista enlazada)", start_idx=idx_pcc2, timeout=2.0)
        self.check_pattern("tabla[]: total=150 sizeof=40 nombre=\"Portix\" (7 bytes)", "PCC: inicializadores {...} y char s[] = \"...\"", start_idx=idx_pcc2, timeout=2.0)
        self.check_pattern("colores: rojo verde azul desconocido (VERDE=5)", "PCC: switch/case/default y enum", start_idx=idx_pcc2, timeout=2.0)
        self.check_pattern("switch con caida: 121", "PCC: caida entre case (fallthrough) y break", start_idx=idx_pcc2, timeout=2.0)
        # [CICLO 49] PCC v1.2: union, static local y asignacion de struct por valor
        self.execute_and_verify("run portix-cc /usr/src/test_pcc3.c -o /tmp/test_pcc3", "Binario ELF64 generado: /tmp/test_pcc3", "PCC 1.2: compila test_pcc3.c (union/static/struct por valor)", timeout=20.0)
        idx_pcc3 = self.get_log_len()
        self.execute_and_verify("run /tmp/test_pcc3", "[PCC12-PASS] union/static/struct-por-valor verificados", "PCC 1.2: ejecuta test_pcc3.c hasta el final", timeout=15.0)
        self.check_pattern("union: sizeof=8 entero=41424344 letras[0]='D' letras[3]='A'", "PCC 1.2: union (miembros solapados en el desplazamiento 0)", start_idx=idx_pcc3, timeout=2.0)
        self.check_pattern("union solapada: entero=4142435a", "PCC 1.2: escribir un miembro de la union altera el otro", start_idx=idx_pcc3, timeout=2.0)
        self.check_pattern("static local: 101 102 103 ids=1,2,3", "PCC 1.2: static local conserva el valor entre llamadas", start_idx=idx_pcc3, timeout=2.0)
        self.check_pattern("struct por valor: origen=(1,2,3) v=(10,2,3) w=(10,2,30)", "PCC 1.2: asignacion e inicializacion de struct por valor (copias independientes)", start_idx=idx_pcc3, timeout=2.0)
        self.check_pattern("arreglo de structs copiados: suma=63", "PCC 1.2: asignacion de struct a elementos de arreglo", start_idx=idx_pcc3, timeout=2.0)
        # [CICLO 49] Nucleo en la mitad superior (0xFFFFFFFF80200000) — evidencia impresa por rust_main
        self.check_pattern("[HH] kernel in upper half: rip=0xFFFFFFFF80", "HH: el nucleo ejecuta enlazado en la mitad superior (rip >= 0xFFFFFFFF80000000)", start_idx=0, timeout=2.0)
        # [CICLO 50 / Fase B.4] asignador de marcos fisicos construido desde el mapa del firmware
        self.check_pattern("[FRAMES] asignador de marcos fisicos: ", "B.4: asignador de marcos fisicos inicializado desde el mapa de memoria del firmware", start_idx=0, timeout=2.0)
        # [CICLO 51 / L2] la particion ext2 creada por mke2fs del anfitrion se monta en /
        # `lba=` va separado del prefijo porque el serial intercala `\r` entre
        # `serial::write_str` y `write_usize` (antes se buscaba "lba=" en la
        # misma cadena y la comprobación fallaba por el CR, no por el montaje).
        if self.is_iso:
            # [T-245] La ISO trae su raíz ext2 en RAM y ninguna FAT de arranque (docs/STORAGE.md).
            self.check_pattern("[EXT2] montado en / (raiz): ramdisk de la ISO device=", "L3 (ISO): la RAIZ es el ext2 de la ISO en RAM (/dev/ram0) bajo el contrato SistemaDeFicheros", start_idx=0, timeout=2.0)
            self.check_absent("FAT de arranque montada en /boot", "L3c (ISO): sin FAT de arranque en /boot (la ISO no la trae)")
        else:
            self.check_pattern("[EXT2] montado en / (raiz): device=", "L3: la RAIZ es una particion ext2 real (2048 MiB, mke2fs -d) bajo el contrato SistemaDeFicheros", start_idx=0, timeout=2.0)
            self.check_pattern("FAT de arranque montada en /boot (solo lectura)", "L3c: la FAT32 (33 MiB: boot.bin, stage2.bin, kernel.bin) montada en /boot de solo lectura", start_idx=0, timeout=2.0)
        # [CICLO 50 / T1b.2] NX activado en EFER al arrancar (si no, ninguna PTE lleva el bit 63)
        self.check_pattern("[NX] EFER.NXE=1: paginas de usuario no ejecutables salvo PROT_EXEC/PF_X", "T1b.2: EFER.NXE activado al arrancar (CPUID 0x80000001.EDX[20])", start_idx=0, timeout=2.0)
        # [CICLO 50] el nucleo crece (rust_main ya no cae en 0x2xxxxx): se comprueba la relacion exacta
        # VMA - 0xFFFFFFFF80000000 == fisico y que el fisico este dentro de la imagen cargada en 0x200000 (< 0x600000).
        with self.log_lock:
            import re as _re_hh
            m_hh = _re_hh.search(r"\[HH\] kernel in upper half: rip=0x([0-9A-Fa-f]{16}) rsp=0x([0-9A-Fa-f]{16}) rust_main=0x([0-9A-Fa-f]{16}) phys=0x([0-9A-Fa-f]{16}) translated=0x([0-9A-Fa-f]{16})", self.log)
        hh_ok = False
        if m_hh:
            va_main, pa_main, pa_trad = (int(m_hh.group(i), 16) for i in (3, 4, 5))
            hh_ok = (va_main - 0xFFFFFFFF80000000 == pa_main) and (0x200000 <= pa_main < 0x600000) and (pa_trad == pa_main)
        lbl_hh = "HH: la imagen sigue cargada fisicamente en 0x200000 (rust_main VMA-0xFFFFFFFF80000000 == fisico == traducido, < 0x600000)"
        self._spans.append((0, lbl_hh))
        print(f"  {GREEN if hh_ok else RED}{'✓' if hh_ok else '✗'}{RESET} {lbl_hh:42} [{'PASS' if hh_ok else 'FAIL'}]")
        if not hh_ok:
            print(f"    [DEBUG FAIL LOG]: linea [HH] = {m_hh.group(0) if m_hh else 'ausente'}")
        self.results[lbl_hh] = hh_ok

    def _validate_t029_busybox(self):
        """Sección «T-029 (BusyBox de Alpine descargado y ejecutado sin modificar)» de la suite."""
        # T-029 reemplaza las dos pruebas C propias por ejecución y aritmética
        # de un ELF C REAL de Alpine, sin modificar. --only T-029 incluye su
        # descarga: omitir otra sección no puede fabricar un PASS.
        print("\n[*] Validating T-029 (BusyBox de Alpine descargado y ejecutado sin modificar):")
        idx_t029_package = self.get_log_len()
        self.execute_and_verify("run pkg install busybox-static", "[+] SHA-256 verificado: ", "T1: busybox-static de Alpine descargado por HTTPS y verificado por SHA-256", timeout=60.0)
        register_package_busybox(self, idx_t029_package, "T-029: descarga HTTPS, SHA-256 completo e instalación de BusyBox Alpine")
        run_busybox(self, self.send_command, "run /bin/busybox echo HELLO-WORLD-ALPINE", "HELLO-WORLD-ALPINE", "T-029: ELF C externo imprime saludo y sale 0")
        run_busybox(self, self.send_command, "run /bin/busybox expr 45 + 55", "100", "T-029: ELF C externo calcula 45 + 55 = 100 y sale 0")

    def _validate_t1_alpine_ext2(self):
        """Sección «T1 y T-001 (compatibilidad Alpine y ext2)» de la suite."""
        print("\n[*] Validating T1 y T-001 (compatibilidad Alpine y ext2):")
        self.execute_and_verify("run /bin/busybox uname -m", "x86_64", "T1: busybox (musl estatico, 0x400000) arranca y ejecuta uname", timeout=15.0)
        self.execute_and_verify("run /bin/busybox cat /etc/os-release", "PRETTY_NAME=\"Portix OS", "T1: open() con ruta en argv (cadena junto al tope de la pila)", timeout=15.0)
        self.execute_and_verify("run /bin/busybox ls /etc", "os-release", "T1: readdir() de musl termina (getdents64 con cursor real)", timeout=15.0)
        idx_t1 = self.get_log_len()
        self.execute_and_verify("run /bin/busybox sh /usr/src/test_t1.sh", "[T1-PASS] busybox musl estatico: pipes, subshells, bucles, redireccion", "T1: guion de ash (fork/execve/pipe/dup2/wait4 por la ABI Linux) completo", timeout=90.0)
        self.check_pattern("T1 pipeline: HOLA", "T1: tuberia entre dos procesos busybox", start_idx=idx_t1, timeout=2.0)
        # [T-001] ext2 completo: enlaces duros, chown, triple indirecto (disperso a 4,5 GiB), fsync.
        idx_t001 = self.get_log_len()
        self.execute_and_verify("run /bin/busybox sh /usr/src/test_t001.sh", "[T001-PASS] ext2: enlaces duros, chown, triple indirecto disperso, fsync, FIFO", "T-001: guion busybox sobre la raiz ext2 completo", timeout=90.0)
        self.check_pattern("T001 nlink: 2 2", "T-001: ln crea enlace duro con nlink=2 en ambos nombres", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 inodo igual: si", "T-001: ambos nombres comparten inodo", start_idx=idx_t001, timeout=2.0)
        # [b192 / T-013] /usr/bin y el resto del FHS mínimo existen en la raíz: open(O_CREAT) en /usr/bin
        # funciona, el fichero se ejecuta por PATH (/bin:/usr/bin) y se borra. Antes ENOENT porque /usr/bin no existía.
        self.execute_and_verify("run /bin/busybox sh /usr/src/test_t013.sh", "T013-PASS", "T-013: FHS minimo presente y open(O_CREAT)+exec+unlink en /usr/bin", timeout=20.0)
        # [T-025 E1] SMP real: la MADT se lee del firmware, cada AP arranca por INIT-SIPI-SIPI,
        # lee SU APIC ID de SU LAPIC y atiende una IPI 0xF0 cuyo contador avanza en cada lectura
        # de /proc/smp. Con PORTIX_SMP=1 QEMU solo expone una LAPIC y el nucleo debe declararlo.
        n_smp = int(os.environ.get("PORTIX_SMP", "2"))
        idx_smp = self.get_log_len()
        self.execute_and_verify("cat /proc/smp", f"cores_madt: {n_smp}", f"T-025: la MADT lista exactamente {n_smp} LAPIC (las de QEMU -smp {n_smp})", timeout=5.0)
        self.check_pattern(f"cores_online: {n_smp}", f"T-025: {n_smp} nucleos en linea (BSP + AP arrancados de verdad)", start_idx=idx_smp, timeout=2.0)
        # [2.2.0] Caché activa en todas las CPU: un AP sale de INIT-SIPI con CR0.CD y
        # CR0.NW puestos y, hasta que el trampolín los limpió, corría sin caché (con
        # KVM, la vida de px-bench --noop en un AP costaba ~760 µs). /proc/smp da el
        # CR0 de cada CPU y marca "(SIN CACHE)" si quedó alguno de los dos bits.
        # Cada CR0 entero (8 cifras) con PG=1 y CD=NW=0, es decir, empezando por 8 o 9,
        # sin "(SIN CACHE)" ni otra CPU detrás. No se ancla al fin de línea: la CI
        # trae otro final que "\r?\n" (run 47500178666).
        patron_cr0 = "cr0:" + "".join(rf" {i}=0x[89][0-9a-f]{{7}}" for i in range(n_smp)) + r"(?![0-9a-f(]| \d)"
        self.check_pattern(patron_cr0, f"2.2.0: las {n_smp} CPU con la cache activa (CR0.CD=0, CR0.NW=0)", start_idx=idx_smp, timeout=2.0, regex=True)
        if getattr(self, "smp_on_global", False):
            self.check_pattern(f"cores_planificables: {n_smp}", f"T-025 E3d: nproc={n_smp} con la planificacion SMP encendida", start_idx=idx_smp, timeout=2.0)
        else:
            self.check_pattern("cores_planificables: 1", "T-025 E1: con `smp off` nproc vuelve a 1, sin mentir", start_idx=idx_smp, timeout=2.0)
        if n_smp >= 2:
            self.check_pattern("core 1 apic 1 seen 1 online", "T-025: el AP 1 leyo su propio APIC ID (1) de su LAPIC", start_idx=idx_smp, timeout=2.0)
            self.check_pattern("ipi_test 1 -> 2 OK", "T-025: IPI 0xF0 atendida por el AP (contador 1 -> 2)", start_idx=idx_smp, timeout=2.0)
            idx_smp2 = self.get_log_len()
            self.execute_and_verify("cat /proc/smp", "ipi_test 2 -> 3 OK", "T-025: segunda IPI, el contador del AP avanza otra vez (2 -> 3)", timeout=5.0)
            if self._section_active():
                with self.log_lock:
                    chunk = self.log[idx_smp2:]
                # Solo cuenta si la salida de /proc/smp llego de verdad (si no, es FAIL, no PASS vacio).
                # [T-027] La prueba mide IPIs: el desvío del temporizador LAPIC
                # publica `reloj fuera` y NO debe hacerla fallar. Sigue fallando
                # si hay una IPI realmente sin respuesta (ipi_test ... FALLO),
                # un tr de AP incorrecto o si no llegó la salida.
                import re as _re
                bad_ipi = _re.search(r"ipi_test \d+ -> \d+ FAIL", chunk) is not None
                bad_frame = _re.search(r" tr 0x[0-9a-f]+ FAIL", chunk) is not None
                fail = bad_ipi or bad_frame or ("cores_online" not in chunk)
                label_f = "T-025: ninguna IPI sin respuesta (sin FALLO en /proc/smp)"
                self.results[label_f] = not fail
                print(f"  {GREEN}✓{RESET} {label_f:42} [PASS]" if not fail else f"  {RED}✗{RESET} {label_f:42} [FAIL]")
        else:
            self.check_pattern("single_core: the MADT lists only one processor", "T-025: con una sola LAPIC el nucleo lo declara (sin inventar nucleos)", start_idx=idx_smp, timeout=2.0)
        # [T-025 E2] Estrés concurrente real de los cerrojos del núcleo: todos los núcleos en línea
        # (AP + BSP a la vez) asignan/firman/liberan marcos y bloques del montículo y pelean por un
        # contador bajo Spinlock; después TLB shootdown con acuse. Sin cerrojo el contador sale corto
        # (comprobado: 8247 de 16000 -> FALLO).
        idx_e2 = self.get_log_len()
        self.execute_and_verify("cat /proc/smp_stress", "result: OK", f"T-025 E2: estres concurrente en {n_smp} nucleos sin invariante rota (marcos, monticulo, contador, TLB)", timeout=30.0)
        self.check_pattern(f"cores: {n_smp} rounds: 4000", f"T-025 E2: participaron los {n_smp} nucleos en linea", start_idx=idx_e2, timeout=2.0)
        self.check_pattern(f"counter: {4000*n_smp} expected: {4000*n_smp}", "T-025 E2: contador bajo cerrojo exacto (ningun incremento perdido entre nucleos)", start_idx=idx_e2, timeout=2.0)
        self.check_pattern("tlb_shootdown: acknowledged", "T-025 E2: TLB shootdown por IPI 0xF1 acusado por todos los AP", start_idx=idx_e2, timeout=2.0)
        # [T-025 E3a] GS por CPU: `percpu::actual()` cuenta cada lectura con un GS que no apunta a ningún
        # bloque PerCpu tras instalarlo (entrada desde Ring 3 sin swapgs, salida sin deshacerlo, IRQ en la
        # ventana swapgs..iretq). Debe ser 0 aquí y al final de la suite (comprobado: sin `cli` en
        # `enter_ring3` contaba 2 por el primer `run`).
        idx_e3b = self.get_log_len()
        self.execute_and_verify("cat /proc/smp", "gs_invalid: 0 ", "T-025 E3a: invariante swapgs/GS por CPU intacto (gs_invalid: 0)", timeout=5.0)
        # [T-025 E3b] TSS/GDT por CPU y temporizador LAPIC por AP, verificados EN cada AP:
        #  - `tr 0x28 OK`: el AP ejecuta `str` y devuelve el selector de su TSS (antes los AP no cargaban `tr`).
        #  - direcciones de TSS distintas por nucleo (una TSS por CPU, no la del BSP compartida).
        #  - `reloj OK`: ticks del LAPIC del AP a 100 Hz frente al PIT del BSP desde su arranque, en [0,85, 1,15]
        #    (si el temporizador no dispara, ticks_lapic=0 -> FALLO).
        if self._section_active():
            import re as _re
            with self.log_lock:
                chunk = self.log[idx_e3b:]
            lines = [l for l in chunk.splitlines() if l.startswith("core ") and " tss 0x" in l]
            aps = [l for l in lines if " online " in l]
            tss = [_re.search(r" tss (0x[0-9a-f]+)", l).group(1) for l in lines if _re.search(r" tss (0x[0-9a-f]+)", l)]
            ok_tr = len(aps) == n_smp - 1 and all(" tr 0x28 OK" in l for l in aps)
            ok_tss = len(tss) == n_smp and len(set(tss)) == n_smp
            ok_clock = len(aps) == n_smp - 1 and all(" clock OK" in l for l in aps) and not any(" clock drift" in l for l in aps)
            if n_smp < 2:
                ok_tr = ok_clock = ("core 0 apic" in chunk); ok_tss = len(tss) == 1
            for lab, ok in ((f"T-025 E3b: cada AP tiene su TSS cargada (`str` ejecutado en el AP = 0x28) [{len(aps)} AP]", ok_tr),
                            (f"T-025 E3b: {n_smp} TSS distintas, una por CPU (direcciones diferentes en /proc/smp)", ok_tss),
                            ("T-025 E3b: temporizador LAPIC de cada AP a 100 Hz frente al PIT del BSP (reloj OK, tolerancia 15 %)", ok_clock)):
                self.results[lab] = bool(ok)
                print(f"  {GREEN}✓{RESET} {lab:42} [PASS]" if ok else f"  {RED}✗{RESET} {lab:42} [FAIL]")
            # [85ª] Medida publicada (T-011): ticks del PIT que el BSP perdio frente al TSC desde que
            # arranco el AP. No es veredicto todavia: primero se mide en la suite completa.
            for l in aps:
                m = _re.search(r"ticks_lapic (\d+) pit (\d+) tsc (\d+) pit_lost (\d+)", l)
                if m: print(f"    [E3b] medido: lapic={m.group(1)} pit={m.group(2)} tsc={m.group(3)} pit_lost={m.group(4)}")
        # [T-025 E3c] Procesos en los AP, medidos: `parallel` lanza 2 hijos de CPU pura y compara con el
        # mismo trabajo en serie. Con `smp off` (por defecto en 3c) la aceleracion debe rondar 1,0 (control
        # negativo: la medida no se inventa); con `smp on` y 2 vCPU debe superar 1,25 y algun hijo debe
        # terminar en la CPU 1 (getcpu real). Luego se apaga y se comprueba que GS sigue intacto.
        if n_smp >= 2:
            import re as _re
            def _acel(chunk):
                m = _re.search(r"aceleracion=(\d+)\.(\d+) children_correct=(\d+)/(\d+) serial_correct=(\w+)", chunk)
                if not m: return None
                return (int(m.group(1)) + int(m.group(2)) / 100.0, m.group(3) == m.group(4) and m.group(5).lower() == "true")
            if getattr(self, "smp_on_global", False):
                self.execute_and_verify("smp off", "[SMP] scheduling_in_ap=off", "T-025 E3d: `smp off` para el control negativo (la suite corre con smp on)", timeout=5.0)
            self.execute_and_verify("smp", "[SMP] scheduling_in_ap=off cores_online=%d nproc=1" % n_smp, "T-025 E3c: planificacion en los AP apagada (por defecto en 3c) y nproc=1 (sin prometer paralelo que no se usa)", timeout=5.0)
            idx_p0 = self.get_log_len()
            self.execute_and_verify("run parallel 2 40", "[PARALLEL] serie=", "T-025 E3c: `parallel` (fork x2, 40M iteraciones por hijo) termina con smp off", timeout=120.0)
            with self.log_lock: t0 = self.log[idx_p0:]
            a0 = _acel(t0)
            lab = "T-025 E3c: control negativo: con smp off la aceleracion medida ronda 1,0 (<= 1,25) y los hijos devuelven el resultado correcto"
            ok0 = a0 is not None and a0[1] and a0[0] <= 1.25
            self.results[lab] = ok0; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] (aceleracion={a0[0] if a0 else '?'})" if ok0 else f"  {RED}✗{RESET} {lab:42} [FAIL] (aceleracion={a0[0] if a0 else '?'})")
            self.execute_and_verify("smp on", "[SMP] scheduling_in_ap=on cores_online=%d nproc=%d" % (n_smp, n_smp), f"T-025 E3c: `smp on` -> nproc={n_smp} (cpu_count real = nucleos en linea)", timeout=5.0)
            idx_p1 = self.get_log_len()
            self.execute_and_verify("run parallel 2 40", "[PARALLEL] serie=", "T-025 E3c: `parallel` termina con smp on (hijos repartidos entre BSP y AP)", timeout=120.0)
            with self.log_lock: t1 = self.log[idx_p1:]
            a1 = _acel(t1)
            lab = "T-025 E3c: PARALELISMO MEDIDO: 2 hijos en 2 nucleos -> aceleracion >= 1,25 frente al mismo trabajo en serie"
            ok1 = a1 is not None and a1[1] and a1[0] >= 1.25
            self.results[lab] = ok1; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] (aceleracion={a1[0] if a1 else '?'})" if ok1 else f"  {RED}✗{RESET} {lab:42} [FAIL] (aceleracion={a1[0] if a1 else '?'})")
            lab = "T-025 E3c: algun hijo corrio en la CPU 1 (getcpu muestreado 64 veces desde el bucle) y ninguno en una CPU inexistente"
            # [b198] Un hijo puede migrar al BSP justo antes de terminar: se usa la máscara de
            # CPUs observadas durante el bucle (`cpus_views`), no sólo la última.
            _masks = [int(x, 16) for x in _re.findall(r"\[PARALLEL-CHILD\] k=\d+ cpu=\d+ cpus_views=0x([0-9a-fA-F]+)", t1)]
            cpus = sorted({b for m in _masks for b in range(64) if m >> b & 1})
            okc = len(_masks) >= 2 and 1 in cpus and all(c < n_smp for c in cpus)
            self.results[lab] = okc; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] (cpus={cpus})" if okc else f"  {RED}✗{RESET} {lab:42} [FAIL] (cpus={cpus})")
            self.execute_and_verify("smp", "started=", "T-025 E3c: el AP contabiliza procesos arrancados desde su bucle ocioso", timeout=5.0)
            if self._section_active():
                # [T-275] Una sola foto engaña: al salir el hijo en el AP, su CPU
                # puede conmutar directo a otro proceso listo (el padre recién
                # despertado por process_exit) sin pasar por el bucle ocioso, y
                # la lectura llega justo tras el `serie=` del padre en el BSP.
                # laps_idle vale 0 en esa foto (en CI: started=1 laps_idle=0)
                # aunque el AP vuelve a ocioso enseguida al no quedar nada
                # listo. Se sondea el contador hasta que se mueva (20 s): una
                # residencia permanente del AP seguiría fallando al cumplirse.
                lab = "T-025 E3c: el AP 1 arranco >= 1 proceso y volvio a su bucle ocioso >= 1 vez (contadores reales, no 0)"
                oka = False; detail = "?"; n_lect = 0
                deadline = time.monotonic() + 20.0
                while time.monotonic() < deadline:
                    n_lect += 1
                    idx_lect = self.get_log_len()
                    self.send_command("smp")
                    ok_pat, _ = self.wait_for_pattern("core1: started=", start_idx=idx_lect, timeout=3.0)
                    if not ok_pat: continue
                    with self.log_lock: tro = self.log[idx_lect:]
                    m = _re.search(r"core1: started=(\d+) laps_idle=(\d+)", tro)
                    if m:
                        detail = m.group(0) + (f" (lectura {n_lect})" if n_lect > 1 else "")
                        if int(m.group(1)) >= 1 and int(m.group(2)) >= 1:
                            oka = True; break
                    time.sleep(0.5)
                self.results[lab] = oka; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] ({detail})" if oka else f"  {RED}✗{RESET} {lab:42} [FAIL] ({detail})")
            self.execute_and_verify("run forkargs", "[WAIT-STATUS-POSIX-OK]", "T-025 E3c: fork+execve+waitpid con smp on (hijos en cualquier nucleo, estado POSIX correcto)", timeout=30.0)
            self.execute_and_verify("smp off", "[SMP] scheduling_in_ap=off", "T-025 E3c: `smp off` vuelve a planificar solo en el BSP", timeout=5.0)
            if getattr(self, "smp_on_global", False):
                self.execute_and_verify("smp on", "[SMP] scheduling_in_ap=on", "T-025 E3d: se vuelve a encender para el resto de la suite", timeout=5.0)
            idx_gs = self.get_log_len()
            self.execute_and_verify("cat /proc/smp", "gs_invalid: 0 ", "T-025 E3c: GS por CPU intacto tras ejecutar procesos en los AP (gs_invalid: 0)", timeout=5.0)
            self.check_pattern("without_ack: 0 ", "T-025 85a: ningun TLB shootdown sin acuse en 500 ms (los tardios >10 ms se cuentan aparte)", start_idx=idx_gs, timeout=2.0)
            # [85ª, defecto 20] Medida publicada (T-011): ticks del PIT perdidos por el BSP con IF=0 y el peor
            # hueco (ya compensados en el reloj por el TSC). Veredicto en T-026 cuando el nucleo respire.
            with self.log_lock:
                _tr = self.log[idx_gs:]
            _m = _re.search(r"irq0_lost: (\d+) irq0_worst_gap_us: (\d+) irq0_spot: pid (\d+) syscall (\d+) rip (0x[0-9a-f]+)", _tr)
            if _m: print(f"    [defecto 20] medido: irq0_lost={_m.group(1)} worst_gap_us={_m.group(2)} sitio pid={_m.group(3)} syscall={_m.group(4)} rip={_m.group(5)}")
            # [86ª, T-026] Veredicto: el nucleo respira en sus caminos largos (ATA por sector, mmap de fichero,
            # carga de ELF, fork, consola ociosa con IF=1). Build 77 medía 914-922 ms (consola sorda entre dos
            # `run`) y 275-335 ticks perdidos; con T-026, 49-65 ms y 30-52. Umbrales con margen: 200 ms y 150.
            # [T-042] El hueco del PIT mide DOS cosas: si el núcleo retiene IF=0 y si el
            # anfitrión dejó de dar CPU al vCPU. `/proc/smp` publica ahora el veredicto
            # (`irq0_gap_inside`): 1 = el hueco entero cayó dentro de una syscall con
            # IF=0 (culpa del núcleo, y se nombra la syscall); 0 = el BSP estaba en modo
            # usuario o en `hlt` con IF=1, así que el retraso es del anfitrión (medido
            # con símbolos: el hueco de 499 ms de la pasada anterior ocurrió en el
            # `sti; hlt; cli` de `ipv6::ping6_rtt`, no en un tramo `cli`).
            _md = _re.search(r"irq0_gap_inside: (\S+) irq0_gap_window_us: (\d+)", _tr)
            _inside = _md.group(1) if _md else "without_measure"
            _vent = _re.search(r"windows_if0: open (\d+) worst_us (\d+) pid (\d+) abi (\w+) nr (\d+)", _tr)
            if _vent: print(f"    [T-026] ventanas IF=0: abiertas={_vent.group(1)} worst_us={_vent.group(2)} pid={_vent.group(3)} abi={_vent.group(4)} nr={_vent.group(5)}")
            print(f"    [T-026] atribucion del peor hueco: inside_if0={_inside}" + (" (externo: el BSP no retenia IF=0)" if _inside == "0" else ""))
            lab = "T-026: el BSP no retiene IF=0 mas de 200 ms (huecos con inside_if0=0 se informan como del anfitrion)"
            _gap = int(_m.group(2)) if _m else 0
            okh = _m is not None and (_gap < 200_000 or _inside == "0")
            self.results[lab] = okh
            _det = f"worst_gap_us={_m.group(2) if _m else '?'} inside_if0={_inside}"
            # Sitio del hueco y la peor ventana IF=0 en el motivo: en la CI sólo
            # llega a las anotaciones la línea del FAIL (los logs piden token).
            if _m: _det += f" sitio=pid {_m.group(3)} syscall {_m.group(4)} rip {_m.group(5)}"
            if _vent: _det += f" worst_window={_vent.group(2)}us pid {_vent.group(3)} {_vent.group(4)} nr {_vent.group(5)}"
            print(f"  {GREEN}✓{RESET} {lab:42} [PASS] ({_det})" if okh else f"  {RED}✗{RESET} {lab:42} [FAIL] ({_det})")
            # La instrumentacion tiene que estar publicada: sin ventanas medidas, el
            # veredicto de arriba no valdria nada (prueba que puede fallar).
            lab = "T-026: /proc/smp publica las ventanas con IF=0 y su atribucion (instrumentacion viva)"
            okv = _vent is not None and _md is not None
            self.results[lab] = okv; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] (abiertas={_vent.group(1) if _vent else '?'})" if okv else f"  {RED}✗{RESET} {lab:42} [FAIL] (faltan lineas windows_if0/irq0_gap_inside)")
            lab = "T-026: ticks del PIT perdidos por el BSP hasta aqui < 150 (build 77: 275-335)"
            okp = _m is not None and int(_m.group(1)) < 150
            self.results[lab] = okp; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] (irq0_lost={_m.group(1) if _m else '?'})" if okp else f"  {RED}✗{RESET} {lab:42} [FAIL] (irq0_lost={_m.group(1) if _m else '?'})")
            _m = _re.search(r"acks_late: (\d+) worst_ack_us: (\d+)", _tr)
            if _m: print(f"    [TLB] medido: acks_late={_m.group(1)} worst_ack_us={_m.group(2)}")
        self.check_pattern("T013-EXECUTED hola", "T-013: el fichero creado en /usr/bin se ejecuta via PATH", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 por b: contenido-t001", "T-001: el contenido se lee por el segundo nombre", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 ln dir: EPERM", "T-001: ln de un directorio -> EPERM", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 ln exdev: EXDEV", "T-001: ln entre ext2 y ramfs -> EXDEV", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 chown: 1234:5678", "T-001: chown persiste uid/gid en el inodo ext2", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 disperso tam: 4831838214 bloques512: 32", "T-001: fichero disperso de 4,5 GiB con solo 4 bloques (triple indirecto)", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 disperso lee: TRIPLE", "T-001: lectura a traves del indirecto triple", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 hueco: 8 bytes, no nulos: 0", "T-001: el hueco se lee como 8 bytes a cero", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 tras rm: nlink 1 contenido contenido-t001", "T-001: unlink de un nombre deja nlink=1 y el dato", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 truncado bloques512: 0", "T-001: truncar libera todo el arbol triple", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 fifo tipo: fifo tam 0", "T-001: mkfifo crea un inodo S_IFIFO en ext2 (stat lo ve como fifo)", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 fifo lee: por-la-fifo", "T-001: la FIFO de ext2 transporta datos entre dos procesos busybox", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T001 fifo repetida: EEXIST", "T-001: mkfifo sobre una FIFO existente -> EEXIST", start_idx=idx_t001, timeout=2.0)
        self.check_pattern("T1 ls|wc: 7", "T1: mkdir+touch+ls | wc -l cuenta los 7 ficheros creados", start_idx=idx_t1, timeout=2.0)
        self.check_pattern("T1 expr: 7", "T1: subshell $(...) con expr", start_idx=idx_t1, timeout=2.0)
        self.check_pattern("123 T1 bucle", "T1: bucle for + printf", start_idx=idx_t1, timeout=2.0)
        self.check_pattern("T1 fork+exec: anidado", "T1: sh -c anidado (execve con auxv real)", start_idx=idx_t1, timeout=2.0)
        self.check_pattern("T1 redireccion: 33 bytes", "T1: redireccion > a /tmp y lectura posterior", start_idx=idx_t1, timeout=2.0)

    def _validate_t1b_dynamic_musl(self):
        """Sección «T1b (musl dinamico: PT_INTERP + mmap(fd,offset) + MAP_FIXED)» de la suite."""
        # [CICLO 50 / T1b] Ejecutables DINAMICOS de distro: ld-musl real de Alpine (paquete musl)
        # + busybox PIE dinamico (PT_INTERP), ambos sin modificar y verificados por SHA-256.
        print("\n[*] Validating T1b (musl dinamico: PT_INTERP + mmap(fd,offset) + MAP_FIXED):")
        self.execute_and_verify("run pkg install musl", "[+] SHA-256 verificado: ", "T1b: paquete musl (ld-musl-x86_64.so.1 de Alpine) descargado y verificado por SHA-256", timeout=60.0)
        self.execute_and_verify("run pkg install musl-busybox", "[+] SHA-256 verificado: ", "T1b: busybox dinamico (PIE) de Alpine descargado y verificado por SHA-256", timeout=60.0)
        idx_ldso = self.get_log_len()
        self.execute_and_verify("run /bin/busybox-dyn uname -m", "x86_64", "T1b: busybox dinamico arranca via ld-musl (PT_INTERP) y ejecuta uname", timeout=15.0)
        self.check_pattern("[ELF] PT_INTERP requested: /lib/ld-musl-x86_64.so.1", "T1b: el nucleo honra PT_INTERP y carga el interprete de la distro", start_idx=idx_ldso, timeout=1.0)
        self.check_pattern("[ELF] Dynamic linker mapped @ 0x0000700000000000", "T1b: ld-musl mapeado en INTERP_LOAD_BASE (sesgo correcto)", start_idx=idx_ldso, timeout=1.0)
        # [T-023] Esta sección sí necesita la traza concreta de mmap.
        self.serial_trace(True)
        idx_t1b = self.get_log_len()
        self.execute_and_verify("run /bin/busybox-dyn sh /usr/src/test_t1b.sh", "[T1B-PASS] busybox musl DINAMICO (PIE + ld-musl de Alpine): pipes, subshells, bucles, redireccion", "T1b: guion de ash dinamico completo (cada execve pasa por el cargador dinamico)", timeout=90.0)
        self.check_pattern("T1b pipeline: HOLA", "T1b: tuberia entre dos procesos dinamicos (fork hereda el interprete con COW)", start_idx=idx_t1b, timeout=2.0)
        self.check_pattern("T1b ls|wc: 7", "T1b: mkdir+touch+ls | wc -l = 7", start_idx=idx_t1b, timeout=2.0)
        # [T-106] El rótulo [T1B-PASS] promete «bucles»: sin esta línea nadie lo comprobaba.
        self.check_pattern("123 T1b bucle", "T1b: bucle for + printf (ash dinamico)", start_idx=idx_t1b, timeout=2.0)
        self.check_pattern("T1b fork+exec: anidado", "T1b: sh -c anidado (execve dinamico con PT_INTERP)", start_idx=idx_t1b, timeout=2.0)
        self.check_pattern("T1b redireccion: 33 bytes", "T1b: redireccion > a /tmp y lectura posterior", start_idx=idx_t1b, timeout=2.0)
        self.check_pattern("T1b ldso: VIA-LDSO", "T1b: ld-musl como programa carga busybox desde usuario (mmap fd+offset+MAP_FIXED) y el hermano sobrevive (FS_BASE en exit)", start_idx=idx_t1b, timeout=2.0)
        self.check_pattern("[SYS] MMAP perezoso addr=0x0000300000006000 pages=154 prot=5 fd=3 off=0x0000000000006000", "T1b: mmap(fd, offset=0x6000, MAP_FIXED) del segmento de texto de busybox por ld-musl (perezoso desde b201, offset real)", start_idx=idx_t1b, timeout=2.0)
        self.serial_trace(False)

    def _validate_t1c_tcc(self):
        """Sección «T1c (tcc de Alpine compilando y ejecutando C dentro de Portix)» de la suite."""
        # [CICLO 50 / T1c] T1 hito 2: el tcc DINAMICO de Alpine (tcc + libtcc.so + libtcc1.a, v3.22) compila C
        # dentro de Portix contra musl-dev (cabeceras, crt*.o, libc.so) y el ejecutable corre via ld-musl.
        # Todos los binarios son de la distro, sin modificar, con SHA-256 fijado en fetch_distro.py.
        print("\n[*] Validating T1c (tcc de Alpine compilando y ejecutando C dentro de Portix):")
        self.execute_and_verify("run pkg install tcc", "[+] SHA-256 verificado: ", "T1c: paquete tcc (tcc, libtcc.so, libtcc1.a, cabeceras tcc) descargado y verificado", timeout=90.0)
        _t0_musl = time.monotonic()
        self.execute_and_verify("run pkg install musl-dev", "[OK] Paquete 'musl-dev' (1.2.5-r4 (Alpine v3.20)) instalado exitosamente.", "T1c: musl-dev (222 ficheros: /usr/include, crt1/crti/crtn.o, libc.so) instalado en ext2 con mkdir -p real", timeout=420.0)
        # [T-001] medida real (no umbral inventado): tiempo de pared de descargar + escribir 222 ficheros en ext2.
        print(f"    [T-001] medido: pkg install musl-dev = {time.monotonic() - _t0_musl:.1f} s de pared (descarga local + 222 ficheros en ext2)")
        # [T-023] Activación acotada para observar libtcc.so; se apaga al terminar.
        self.serial_trace(True)
        idx_tcc = self.get_log_len()
        self.execute_and_verify("run /usr/bin/tcc -v", "tcc version 0.9.28rc (x86_64 Linux)", "T1c: tcc arranca: ld-musl carga libtcc.so como biblioteca compartida (mmap fd+offset)", timeout=30.0)
        self.check_pattern("[SYS] MMAP perezoso addr=0x0000300000007000 pages=41 prot=5 fd=3 off=0x0000000000007000", "T1c: libtcc.so mapeada por segmentos con offset real (texto en off=0x7000; perezoso desde b201)", start_idx=idx_tcc, timeout=2.0)
        self.serial_trace(False)
        self.execute_and_verify("run /usr/bin/tcc -run /usr/src/test_tcc.c a b", "[TCC-RUN] fib(20)=6765 strlen=6 argc=3", "T1c: tcc -run compila y ejecuta C en memoria dentro de Portix (fib(20)=6765, argc=3)", timeout=60.0)
        self.execute_and_verify("run /usr/bin/tcc -Wl,-Ttext=0x800000 -o /tmp/test_tcc /usr/src/test_tcc.c", "name='/usr/bin/tcc' code=0", "T1c: tcc -o enlaza un ejecutable dinamico contra libc.so + crt1.o de musl-dev (rc=0 real)", timeout=60.0)
        self.execute_and_verify("run /tmp/test_tcc x", "[TCC-RUN] fib(20)=6765 strlen=6 argc=2", "T1c: el ejecutable compilado en Portix arranca via ld-musl (RELRO/mprotect real) e imprime", timeout=30.0)
        self.execute_and_verify("run /bin/busybox-dyn cat /tmp/tcc_out.txt", "13530", "T1c: el programa compilado escribio 13530 (fib(20)*2) en /tmp y busybox lo lee", timeout=30.0)

    def _validate_b1_user_zone(self):
        """Sección «Fase B.1 (zona 0x500000-0x800000 liberada para el usuario)» de la suite."""
        # [CICLO 50 / Fase B.1] Sin -Ttext: el enlace POR DEFECTO de tcc (texto 0x400000, datos/entry 0x600AF0) cae
        # en la antigua zona de identidad reservada 0x500000-0x800000 (PortixBootInfo, tablas UEFI). Ahora el nucleo
        # las lee por su alias alto y el proceso puede ocupar esas direcciones: el binario carga y ejecuta.
        print("\n[*] Validating Fase B.1 (zona 0x500000-0x800000 liberada para el usuario):")
        self.execute_and_verify("run /usr/bin/tcc -o /tmp/test_def /usr/src/test_tcc.c", "name='/usr/bin/tcc' code=0", "Fase B.1: tcc -o con el enlace por defecto (sin -Ttext) termina con rc=0", timeout=60.0)
        idx_def = self.get_log_len()
        self.execute_and_verify("run /tmp/test_def y", "[TCC-RUN] fib(20)=6765 strlen=6 argc=2", "Fase B.1: el ejecutable con datos/entrada en 0x600AF0 (antigua zona reservada) arranca y ejecuta", timeout=30.0)
        self.check_pattern("[ELF] loading /tmp/test_def: entry=0x0000000000600AF0 segments=4", "Fase B.1: el cargador acepto entry=0x600AF0 (ya no es 'ejecutable no encontrado')", start_idx=idx_def, timeout=2.0)
        self.execute_and_verify("run /bin/busybox-dyn cat /tmp/tcc_out.txt", "13530", "Fase B.1: el programa en 0x600000 escribio 13530 y el nucleo (PortixBootInfo leido por alias alto) sigue integro", timeout=30.0)

    def _validate_t002_apk_install(self):
        """Sección «T-002 (pkg add: .apk reales de Alpine, firma RSA + C:Q1 + datahash)» de la suite."""
        # [T-002] Paquetes .apk REALES de Alpine por HTTPS desde el espejo oficial, con la cadena de
        # verificacion de apk-tools (firma RSA del indice y de cada paquete, C:Q1, datahash) y resolucion
        # de dependencias (so:/cmd: via provides). Sin red o con una firma mala, cada paso FALLA.
        print("\n[*] Validating T-002 (pkg add: .apk reales de Alpine, firma RSA + C:Q1 + datahash):")
        idx_apk = self.get_log_len()
        _t0_apk = time.monotonic()
        # [b198] La revisión exacta de cada .apk cambia en el espejo real (musl-dev r13 -> r14 agotó
        # los 900 s de esta espera en la run 52701295058): basta el marcador de fin [APK-OK], que se
        # imprime con los cinco paquetes ya instalados; el plan se comprueba por su línea [APK] plan (5).
        self.execute_and_verify("run pkg add tcc tcc-libs-static musl-dev", "[APK-OK] instalados:", "T-002: pkg add tcc tcc-libs-static musl-dev resuelve 5 paquetes (musl por so:libc, tcc-libs por D:) y los instala", timeout=900.0)
        print(f"    [T-002] medido: pkg add tcc tcc-libs-static musl-dev = {time.monotonic() - _t0_apk:.1f} s de pared (2 APKINDEX + 5 .apk por HTTPS real)")
        self.check_pattern("[APK] indice v3.22-main: firma RSA de 'alpine-devel@lists.alpinelinux.org-6165ee59.rsa.pub' verificada sobre ", "T-002: APKINDEX de main verificado con la clave de Alpine (RSA-4096 PKCS#1 v1.5/SHA-1 sobre el gzip firmado)", start_idx=idx_apk, timeout=2.0)
        # [b198] El APKINDEX de community de v3.22 recibe actualizaciones (el tamaño y el número de
        # paquetes cambian en el espejo real): se exige la firma verificada por la clave de Alpine y
        # cifras plausibles (>= 1,5 MB comprimidos, >= 20 000 paquetes), no un valor congelado.
        _et_comm = "T-002: APKINDEX de community (9 MiB inflados en Ring 3) verificado y escrito en ext2"
        _ok_comm, _ = self.wait_for_pattern("[APK] indice v3.22-community: firma RSA de 'alpine-devel@lists.alpinelinux.org-6165ee59.rsa.pub' verificada sobre ", start_idx=idx_apk, timeout=2.0)
        import re as _re_apk
        _m_comm = _re_apk.search(r"indice v3\.22-community: firma RSA de 'alpine-devel@lists\.alpinelinux\.org-6165ee59\.rsa\.pub' verificada sobre (\d+) bytes comprimidos; (\d+) paquetes", self.log[idx_apk:]) if _ok_comm else None
        _ok_comm = bool(_m_comm) and int(_m_comm.group(1)) >= 1_500_000 and int(_m_comm.group(2)) >= 20_000
        self._spans.append((idx_apk, _et_comm))
        print(f"  {GREEN if _ok_comm else RED}{'✓' if _ok_comm else '✗'}{RESET} {_et_comm:42} [{'PASS' if _ok_comm else 'FAIL'}]" + (f"  ({_m_comm.group(1)} bytes, {_m_comm.group(2)} paquetes)" if _m_comm else ""))
        self.results[_et_comm] = _ok_comm
        self.check_pattern("[APK] plan (5): musl tcc-libs tcc tcc-libs-static musl-dev", "T-002: plan de dependencias en orden topologico", start_idx=idx_apk, timeout=2.0)
        self.check_pattern("[APK] cache sin .apk", "T-021: cache sin .apk despues de instalar el plan Alpine", start_idx=idx_apk, timeout=2.0)
        self.check_pattern("[APK] tcc-0.9.27_git20250106-r0.apk: firma RSA 'alpine-devel@lists.alpinelinux.org-6165ee59.rsa.pub' OK, C:Q1Np6TnXuctuWAcAVkGid5llXo2lY= OK, datahash OK (9317 bytes de datos)", "T-002: tcc.apk: firma, identidad C:Q1 del indice y datahash SHA-256 del segmento de datos coinciden", start_idx=idx_apk, timeout=2.0)
        # [b198] Como el índice community: la revisión de musl-dev en el espejo real cambia
        # (r13 -> r14 en la run 52701295058); se exige la línea de despliegue con un número
        # plausible de entradas, no la revisión congelada.
        _et_md = "T-002: musl-dev desplegado (233 entradas: cabeceras, crt*.o, libc.so, enlaces)"
        _ok_md, _ = self.wait_for_pattern("[APK] musl-dev-", start_idx=idx_apk, timeout=2.0)
        _m_md = _re_apk.search(r"\[APK\] musl-dev-[\d.]+-r\d+ instalado \((\d+) entradas\)", self.log[idx_apk:]) if _ok_md else None
        _ok_md = bool(_m_md) and int(_m_md.group(1)) >= 200
        self._spans.append((idx_apk, _et_md))
        print(f"  {GREEN if _ok_md else RED}{'✓' if _ok_md else '✗'}{RESET} {_et_md:42} [{'PASS' if _ok_md else 'FAIL'}]" + (f"  ({_m_md.group(1)} entradas)" if _m_md else ""))
        self.results[_et_md] = _ok_md
        idx_t002 = self.get_log_len()
        self.idx_t002 = idx_t002  # [T-272] lo lee T-004
        self.execute_and_verify("run /bin/busybox sh /usr/src/test_t002.sh", "[T002-PASS] enlaces simbolicos de Alpine seguidos y tcc enlaza contra libc.so", "T-002: guion busybox: enlaces simbolicos de musl-dev seguidos por ext2 y tcc enlaza (PASS condicional)", timeout=120.0)
        self.check_pattern("T002 libc.so readlink: ../../lib/ld-musl-x86_64.so.1", "T-002: /usr/lib/libc.so es el enlace simbolico relativo que trae musl-dev (readlink)", start_idx=idx_t002, timeout=2.0)
        self.check_pattern("T002 libc.so tipo lstat: symbolic link", "T-002: lstat ve el enlace (metadata_without_keep)", start_idx=idx_t002, timeout=2.0)
        self.check_pattern("T002 libc.so tipo stat: regular file", "T-002: stat sigue el enlace hasta ld-musl (fichero regular)", start_idx=idx_t002, timeout=2.0)
        self.check_pattern("T002 libc.so por el enlace: 4 bytes, ELF: 1", "T-002: open+read a traves del enlace devuelve la cabecera ELF de ld-musl (antes: bloques basura)", start_idx=idx_t002, timeout=2.0)
        self.check_pattern("T002 ld-musl por el enlace de lib: 662120 = 662120", "T-002: /lib/libc.musl-x86_64.so.1 -> ld-musl-x86_64.so.1 (662 120 bytes, musl de pkg add)", start_idx=idx_t002, timeout=2.0)

    def _validate_t003_gcc(self):
        """Sección «T-003 (gcc 14.2 de Alpine compila dentro de Portix)» de la suite."""
        # [T-003] El gcc REAL de Alpine (cpp -> cc1 de 37 MB -> as -> ld, binarios sin modificar) compila,
        # enlaza y el resultado corre dentro de Portix. cc1 se carga por trozos desde el ext2 (no cabe en el
        # monticulo) y su direccion de enlace (0x400000-0x2B06000) solapa el monticulo fisico: si el cargador
        # vuelve a reutilizar la identidad, esto FALLA. Sin red el pkg add falla y arrastra el bloque.
        print("\n[*] Validating T-003 (gcc 14.2 de Alpine compila dentro de Portix):")
        idx_gcc = self.get_log_len()
        _t0_gcc = time.monotonic()
        self.execute_and_verify("run pkg add gcc musl-dev", "[APK-OK] instalados: ", "T-003: pkg add gcc musl-dev (15 paquetes: binutils, gmp, mpfr, mpc, isl, gcc...) desde el espejo", timeout=900.0)
        print(f"    [T-003] medido: pkg add gcc musl-dev = {time.monotonic() - _t0_gcc:.1f} s de pared")
        self.check_pattern("[APK] gcc-14.2.0-r6 instalado (", "T-003: gcc-14.2.0-r6 desplegado en el ext2", start_idx=idx_gcc, timeout=2.0)
        idx_t003 = self.get_log_len()
        self.execute_and_verify("run /bin/busybox sh /usr/src/test_t003.sh", "[T003-PASS] gcc de Alpine compilo, enlazo y el ejecutable corrio dentro de Portix", "T-003: guion busybox: gcc -c, gcc -o, ejecucion y gcc -static (PASS condicional)", timeout=400.0)
        self.check_pattern("T003 gcc: 14.2.0 as: GNU assembler (GNU Binutils) 2.44 ld: GNU ld (GNU Binutils) 2.44", "T-003: gcc 14.2.0 + binutils 2.44 de Alpine arrancan (dinamicos, via ld-musl)", start_idx=idx_t003, timeout=2.0)
        self.check_pattern("[ELF] imagen cargada por trozos desde disco: 38981384 bytes", "T-003: cc1 (38 981 384 bytes) cargado por trozos desde el ext2 sin pasar por el monticulo", start_idx=idx_t003, timeout=2.0)
        self.check_pattern("T003 objeto: 3544 bytes", "T-003: cc1 + as producen el objeto ELF (3544 bytes)", start_idx=idx_t003, timeout=2.0)
        self.check_pattern("T003 enlazado: 18600 bytes", "T-003: collect2/ld enlazan el ejecutable dinamico (18600 bytes)", start_idx=idx_t003, timeout=2.0)
        self.check_pattern("[TCC-RUN] fib(20)=6765 strlen=6 argc=4", "T-003: el binario compilado por gcc corre via ld-musl e imprime", start_idx=idx_t003, timeout=2.0)
        self.check_pattern("T003 estatico OK", "T-003: gcc -static enlaza contra libc.a de musl-dev y el estatico corre", start_idx=idx_t003, timeout=2.0)
        _no_abi = "[ABI] syscall Linux untranslated" not in self.log[idx_t003:]
        _lbl_abi = "T-003: ninguna syscall Linux sin traducir durante la compilacion (readv/umask/getrusage incluidas)"
        print(f"  {GREEN}✓{RESET} {_lbl_abi:42} [PASS]" if _no_abi else f"  {RED}✗{RESET} {_lbl_abi:42} [FAIL]")
        self.results[_lbl_abi] = _no_abi
