"""Secciones de la suite: glibc y .deb de Debian (T-004) y rustc de Debian (T-005b) (T-272)."""
import os
import subprocess
import time

from .common import AVISOS_C, GREEN, RED, RESET, SCRIPTS_DIR, VERSION


class GlibcSuiteMixin:
    """Parte de PortixHeadlessRunner (runner.py): run_tests llama a cada sección en orden."""

    def _validate_t004_glibc_deb(self):
        """Sección «T-004 (glibc 2.41 de Debian y un .deb de la distro corren dentro de Portix)» de la suite."""
        idx_pcc2, idx_t002 = self.idx_pcc2, self.idx_t002  # [T-272] de Real HTTP y de T-002
        # [T-004] glibc REAL de Debian trixie: `pkg deb-add hello` descarga por HTTPS el indice Packages.gz
        # (13 MB, recorrido en flujo), resuelve dependencias (gcc-14-base -> libgcc-s1 -> libc6 -> hello),
        # verifica Size+SHA256 de cada .deb, desempaqueta ar/xz/tar sin modificar nada y crea /lib64 -> usr/lib64.
        # Despues GNU Hello (ELF dinamico contra glibc) arranca con el ld-linux de Debian. Sin red FALLA todo.
        print("\n[*] Validating T-004 (glibc 2.41 de Debian y un .deb de la distro corren dentro de Portix):")
        # [T-237] iconv con los conversores que deja base_packages.py: un programa dinamico (glibc de la
        # raiz, no la del anfitrion) convierte a UTF-16 y a ISO-8859-1 con los bytes exactos, da EILSEQ
        # con el euro en ISO-8859-1, y no encuentra IBM037 (quitado). Tras `pkg deb-add hello`, que
        # reinstala libc6 entero, IBM037 vuelve: es la forma de recuperar el resto, y se prueba abajo.
        print("  [T-237] iconv con los conversores base de glibc (va dentro de T-004: el resto vuelve con pkg deb-add libc6)")
        repo_root = os.path.dirname(SCRIPTS_DIR)
        iconv_probe_src = os.path.join(repo_root, "scripts", "guest_probes", "t237_iconv.c")
        iconv_probe_bin = os.path.join(repo_root, "build", "packages", "t237_iconv")
        try:
            compile_run = subprocess.run(["gcc", "-O1", *AVISOS_C, "-o", iconv_probe_bin, iconv_probe_src], capture_output=True, text=True, timeout=120)
            probe_compiled = compile_run.returncode == 0 and os.path.isfile(iconv_probe_bin)
        except Exception:
            probe_compiled = False
        self.results["T-237: t237_iconv.c compilado por el gcc del anfitrion (dinamico: usa la glibc de Portix)"] = probe_compiled
        print(f"  {GREEN}✓{RESET} T-237: t237_iconv.c compilado en el anfitrion (dinamico) [PASS]" if probe_compiled else f"  {RED}✗{RESET} T-237: no se pudo compilar t237_iconv.c en el anfitrion [FAIL]")
        self.execute_and_verify("run curl -o /usr/local/t237 http://10.0.2.2:8000/t237_iconv", "guardado exitosamente en '/usr/local/t237'", "T-237: binario de iconv descargado al ext2", timeout=60.0)
        self.execute_and_verify("run /usr/local/t237 base", "[T237-PASS] iconv base: UTF-16, ISO-8859-1 e IBM037 como se espera", "T-237: con la raiz de la imagen, UTF-16 e ISO-8859-1 convierten con los bytes exactos e IBM037 no esta (EINVAL)", timeout=60.0)
        idx_deb = self.get_log_len()
        _t0_deb = time.monotonic()
        if getattr(self, "cache_pkgs", False):
            self.send_command("rm /etc/pkg/cache-local")  # T-004 hello: red REAL de extremo a extremo, sin cache
            time.sleep(0.3)

        # [T-021] El rechazo con raíz casi llena y su control A/B viven en
        # scripts/probe_t021_namespace.py: materializar casi 2 GiB dentro de cada
        # CI sería lento y frágil. Esta suite comprueba la integración normal y
        # la limpieza de caché; la sonda comprueba el ENOSPC previo a la red.
        self.execute_and_verify("run pkg deb-add hello", r"\[DEB-OK\] instalados: gcc-14-base_[^ ]+ libgcc-s1_[^ ]+ libc6_[^ ]+ hello_2.10-5", "T-004: pkg deb-add hello (4 .deb de deb.debian.org, orden topologico)", timeout=400.0, regex=True)
        self.check_pattern("[DEB] cache sin .deb", "T-021: cache sin .deb despues de instalar todo el plan", start_idx=idx_deb, timeout=2.0)
        if getattr(self, "cache_pkgs", False):
            _sin_cache = "servido por la cache local" not in self.log[idx_deb:]
            self.results["T-004: deb-add hello bajo de la red real (sin cache local)"] = _sin_cache
            print(f"  {GREEN}✓{RESET} T-004: los 4 .deb de hello bajaron de deb.debian.org (ninguna linea 'servido por la cache') [PASS]" if _sin_cache else f"  {RED}✗{RESET} T-004: deb-add hello debia bajar de la red real y uso la cache [FAIL]")
            self.send_command("write /etc/pkg/cache-local http://10.0.2.2:8000/cache?u=")
            time.sleep(0.3)
        print(f"    [T-004] medido: pkg deb-add hello = {time.monotonic() - _t0_deb:.1f} s de pared")
        self.check_pattern("[DEB] InRelease de trixie verificado: firma OpenPGP RSA-4096 SHA-256 de la clave B8E5F13176D2A7A75220028078DBA3BC47EF2265", "T-004: InRelease verificado con la clave OpenPGP del archivo de Debian (13/trixie, subclave de firma)", start_idx=idx_deb, timeout=2.0)
        self.check_pattern("coincide con el InRelease firmado; guardado en", "T-004: Packages.gz anclado por SHA-256 al InRelease firmado", start_idx=idx_deb, timeout=2.0)
        self.check_pattern("[DEB] plan (4): gcc-14-base libgcc-s1 libc6 hello", "T-004: resolucion de dependencias sobre Packages.gz (68825 paquetes)", start_idx=idx_deb, timeout=2.0)
        self.check_pattern(r"\[DEB\] libc6_[^:]+: Size OK, SHA256 [0-9a-f]+ OK", "T-004: libc6 verificado (Size + SHA-256 del indice)", start_idx=idx_deb, timeout=2.0, regex=True)
        self.check_pattern("[DEB] /lib64 -> usr/lib64 (merged /usr)", "T-004: enlace /lib64 -> usr/lib64 creado para el interprete", start_idx=idx_deb, timeout=2.0)
        self.check_pattern("[DEB] /lib/x86_64-linux-gnu -> /usr/lib/x86_64-linux-gnu (merged /usr, multiarch)", "T-004: enlace multiarch /lib/x86_64-linux-gnu (los guiones de enlazado de libc6-dev nombran /lib/...)", start_idx=idx_deb, timeout=2.0)
        idx_t004 = self.get_log_len()
        self.execute_and_verify("run /bin/busybox sh /usr/src/test_t004.sh", "[T004-PASS] glibc de Debian (ld-linux + libc.so.6) ejecuta un .deb de la distro dentro de Portix", "T-004: guion busybox: ld-linux, libc.so.6, GNU Hello x3 y pila extendida (PASS condicional)", timeout=120.0)
        self.check_pattern("T004 ld-linux: 225672 bytes libc.so.6: 1995216 bytes", "T-004: ld-linux-x86-64.so.2 (225672 B) y libc.so.6 (1995216 B) de Debian en el ext2", start_idx=idx_t004, timeout=2.0)
        self.check_pattern(r"T004 libc: GNU C Library \(Debian GLIBC [^)]+\) stable release version 2\.41.", "T-004: libc.so.6 ejecutada directamente imprime su version", start_idx=idx_t004, timeout=2.0, regex=True)
        self.check_pattern("T004 saludo desde glibc en Portix", "T-004: /usr/bin/hello --greeting (getopt_long + gettext + stdio de glibc)", start_idx=idx_t004, timeout=2.0)
        self.check_pattern("T004 lineas de --version: 2", "T-004: hello --version imprime el mismo texto que en un Linux anfitrion", start_idx=idx_t004, timeout=2.0)
        self.check_pattern("T004 pila: 100001 bytes (argumento de 100000 bytes via pila extendida)", "T-004: argumento de 100 KB (> 64 KiB iniciales) sobre la pila de usuario extensible", start_idx=idx_t004, timeout=2.0)
        idx_t004b = self.get_log_len()
        self.execute_and_verify("run /bin/busybox sh /usr/src/test_t004b.sh", "[T004B-PASS] InRelease real aceptado y InRelease manipulado rechazado (firma OpenPGP verificada de verdad)", "T-004: guion busybox: InRelease real aceptado, InRelease con un byte cambiado rechazado", timeout=60.0)
        self.check_pattern("[DEB-VERIFY-RECHAZADO] /tmp/InRelease.mal: la firma RSA del emisor B8E5F13176D2A7A75220028078DBA3BC47EF2265 NO verifica: contenido alterado o firma falsa", "T-004: el rechazo nombra la causa exacta (firma de clave confiada que no cuadra con el contenido)", start_idx=idx_t004b, timeout=2.0)
        # [T-237] `pkg deb-add hello` acaba de reinstalar libc6 entero: los conversores quitados vuelven.
        self.execute_and_verify("run /usr/local/t237 full", "[T237-PASS] iconv full: UTF-16, ISO-8859-1 e IBM037 como se espera", "T-237: tras reinstalar libc6 con pkg deb-add, IBM037 vuelve a convertir (el resto de gconv se recupera asi)", timeout=60.0)
        # [T-004c] glibc en ancho: 21 .deb mas (bash, coreutils, grep, sed, findutils, diffutils y sus
        # dependencias: libtinfo6, libacl1, libpcre2, libssl3t64, libsystemd0...) y un guion que exige
        # valores exactos de sort, sha256sum (libcrypto 3), grep, sed, cp+cmp, find (openat/newfstatat con
        # dirfd real, statfs de 120 B), stat relativo, ls -la, bash {1..5} | tr y date.
        idx_t004c = self.get_log_len()
        _t0_t004c = time.monotonic()
        self.execute_and_verify("run pkg deb-add bash coreutils grep sed findutils diffutils", r"\[DEB-OK\] instalados: mawk_[^ ]+ base-files_[^ ]+ debianutils_[^ ]+ libtinfo6_[^ ]+ bash_[^ ]+", "T-004c: pkg deb-add bash coreutils grep sed findutils diffutils (21 .deb, awk virtual -> mawk)", timeout=500.0, regex=True)
        print(f"    [T-004c] medido: pkg deb-add de 6 paquetes + dependencias = {time.monotonic() - _t0_t004c:.1f} s de pared")
        self.check_pattern("[DEB] 'awk' es virtual: lo provee mawk 1.3.4.20250131-1", "T-004c: dependencia virtual (Provides) resuelta por prioridad", start_idx=idx_t004c, timeout=2.0)
        self.check_pattern("[APK] /bin -> usr/bin omitido: /bin es un directorio real (como hace dpkg)", "T-004c: base-files no sustituye /bin por un enlace (merged-/usr respetado)", start_idx=idx_t004c, timeout=2.0)
        self.check_pattern("[PKG] /etc/os-release conservado: configuracion local de Portix (el paquete no la sustituye)", "T-004c: base-files de Debian NO sustituye /etc/os-release: Portix conserva su identidad (conffile local, como dpkg)", start_idx=idx_t004c, timeout=2.0)
        self.execute_and_verify("cat /etc/os-release", "Portix OS", "T-004c: /etc/os-release sigue siendo el de Portix tras instalar base-files de Debian", timeout=10.0)
        idx_t004c2 = self.get_log_len()
        self.execute_and_verify("run /bin/busybox sh /usr/src/test_t004c.sh", "[T004C-PASS] bash, coreutils, grep, sed, findutils y diffutils de Debian corren sin modificar sobre Portix", "T-004c: guion busybox con 11 utilidades de Debian (valores exactos)", timeout=180.0)
        self.check_pattern("T004C sha256sum: bfda3fef06341453", "T-004c: sha256sum de coreutils via libcrypto.so.3 (mmap de 6,5 MiB por trozos)", start_idx=idx_t004c2, timeout=2.0)
        self.check_pattern("T004C find: /tmp/a/b/c/f", "T-004c: find desciende con openat/newfstatat(dirfd) y fstatfs reales", start_idx=idx_t004c2, timeout=2.0)
        self.check_pattern("T004C stat relativo: b/c/f", "T-004c: stat de coreutils con ruta relativa al cwd", start_idx=idx_t004c2, timeout=2.0)
        self.check_pattern("T004C ls: -rwxr-xr-x 1 root root 35544", "T-004c: ls -la de coreutils (statx, getxattr tolerado) muestra modo y tamano reales", start_idx=idx_t004c2, timeout=2.0)
        self.check_pattern("T004C bash: 1,2,3,4,5", "T-004c: bash 5.2 de Debian expande {1..5} y encadena tr por tuberia", start_idx=idx_t004c2, timeout=2.0)
        self.check_pattern("T004C cp+cmp: identicos", "T-004c: cp (copy_file_range ENOSYS -> read/write) y cmp de diffutils", start_idx=idx_t004c2, timeout=2.0)
        self.execute_and_verify("run pkg deb-list", r"libc6 [0-9]", "T-004: base de datos /var/pkg/deb/installed registra los paquetes", timeout=15.0, regex=True)
        self.execute_and_verify("run pkg deb-add paquete-que-no-existe-xyz", "[DEB-FAIL] 'paquete-que-no-existe-xyz' no existe en trixie/main amd64", "T-004: paquete inexistente -> fallo explicito", timeout=120.0)
        self.check_pattern("[TCC-RUN] fib(20)=6765 strlen=6 argc=2", "T-002: el ejecutable compilado por el tcc de pkg add corre via el ld-musl 1.2.5-r13 de pkg add", start_idx=idx_t002, timeout=2.0)
        self.execute_and_verify("run pkg apk-list", "tcc-libs 0.9.27_git20250106-r0", "T-002: base de datos /var/pkg/apk/installed registra los paquetes", timeout=15.0)
        self.execute_and_verify("run pkg add paquete-que-no-existe-xyz", "[APK-FAIL] 'paquete-que-no-existe-xyz' no existe en los indices", "T-002: paquete inexistente -> fallo explicito (la prueba puede fallar)", timeout=60.0)
        self.execute_and_verify("run pkg del tcc-libs", "[APK-OK] tcc-libs eliminado (1 ficheros)", "T-002: pkg del borra los ficheros registrados", timeout=15.0)
        self.execute_and_verify("run /usr/bin/tcc -v", "Error loading shared library libtcc.so", "T-002: sin tcc-libs, ld-musl ya no encuentra libtcc.so (el borrado fue real)", timeout=30.0)
        self.execute_and_verify("run pkg add tcc-libs", "[APK-OK] instalados: tcc-libs-0.9.27_git20250106-r0", "T-002: reinstalacion desde el espejo (indices ya verificados en disco)", timeout=300.0)
        self.execute_and_verify("run /usr/bin/tcc -v", "tcc version 0.9.28rc (x86_64 Linux)", "T-002: tcc vuelve a arrancar tras reinstalar tcc-libs", timeout=30.0)
        self.check_pattern("simbolos=23/23", "PCC: .symtab registrada por el nucleo ([SYMS] 23 funciones)", start_idx=idx_pcc2, timeout=2.0)
        self.execute_and_verify("run portix-cc /usr/src/error_pcc.c -o /tmp/err_pcc", "error: linea 2: variable 'y' no declarada", "PCC: diagnostico real de error semantico", timeout=10.0)

        self.execute_and_verify("run pkg remove rust-core", "root@portix", "PKG: estado limpio rust-core", timeout=15.0)
        self.execute_and_verify("run pkg install rust-core", "instalado exitosamente", "PKG: rust-core descargado por TCP, verificado e instalado", timeout=40.0)
        # [CICLO 44] rustc/cargo ya no fingen compilar: informan que no hay compilador Rust nativo
        self.execute_and_verify("run rustc --version", "compilador de Rust nativo NO DISPONIBLE", "ELF: /bin/rustc informa honestamente (sin compilador nativo)")
        self.execute_and_verify("run rustc /tmp/x.rs", "no se ha generado ningun binario", "rustc: no fabrica binarios falsos")
        self.execute_and_verify("run cargo --version", f"cargo-portix {VERSION} (Portix OS)", "ELF: /bin/cargo alias de cargo-portix")
        self.execute_and_verify("run cargo-portix --version", "Sin compilador de Rust nativo", "ELF: /bin/cargo-portix Identity honesta")
        self.execute_and_verify("run cargo-portix fetch serde", "[+] SHA-256 verificado: ", "ELF: /bin/cargo-portix Network Package Fetch")
        self.execute_and_verify("run cargo-portix install math", "Crate instalado exitosamente en '/usr/lib/libmath.a'", "ELF: /bin/cargo-portix Download Math Crate")
        self.execute_and_verify("run cargo run", "Portix OS no tiene compilador de Rust nativo", "cargo run: ya no simula una compilacion")
        self.execute_and_verify("run cargo-portix list", "/usr/lib/libmath.a", "cargo-portix list: solo lo que existe en disco")

        self.execute_and_verify("run pkg remove make-utils", "root@portix", "PKG: estado limpio make-utils", timeout=15.0)
        self.execute_and_verify("run pkg install make-utils", "instalado exitosamente", "PKG: make-utils descargado por HTTPS, verificado e instalado", timeout=40.0)
        self.execute_and_verify("run make --version", f"Portix make {VERSION} (100% Rust)", "ELF: /bin/make identidad propia (no finge ser GNU)")
        # [CICLO 44] make real: Makefile -> gcc (controlador) -> portix-cc -> ejecutar
        self.execute_and_verify("run make -C /usr/src clean", "root@portix", "make: clean", timeout=10.0)
        self.execute_and_verify("run make -C /usr/src", "make-enlazo-/tmp/demo_make", "make: regla con $(CC) $(CFLAGS) $< -o $@ ejecutada via /bin/sh", timeout=20.0)
        self.execute_and_verify("run make -C /usr/src run", "Portix OS: C compiling verified!", "make run: binario compilado por make+gcc+PCC se ejecuta", timeout=15.0)
        self.execute_and_verify("run make -C /usr/src", "Nothing to be done for 'all'", "make: objetivo al dia por mtime (no recompila)", timeout=10.0)
        # [T-105, lote 2] Opciones de make (antes marcadores PENDIENTE 2898 y 2901-2903 de
        # test_posix: make solo existe tras instalar make-utils, que hace esta seccion).
        self.execute_and_verify("run make -n -C /usr/src clean", "unlink /tmp/demo_make", "make -n: imprime la receta de clean sin ejecutarla (T-105)", timeout=10.0)
        self.execute_and_verify("run make -C /usr/src", "Nothing to be done for 'all'", "make -n no borro nada: el objetivo sigue al dia (T-105)", timeout=10.0)
        idx_make_n = self.get_log_len()
        self.execute_and_verify("run make -n -B -C /usr/src", "gcc -O2 -Wall /usr/src/demo.c -o /tmp/demo_make", "make -n -B: receta con $(CC) $(CFLAGS) $< -o $@ expandidos (T-105)", timeout=10.0)
        self.check_pattern("echo make-enlazo-/tmp/demo_make desde /usr/src/demo.c", "make: $@ y $^ expandidos en la receta (T-105)", start_idx=idx_make_n, timeout=2.0)
        self.execute_and_verify("run make -B -C /usr/src", "Binario ELF64 generado: /tmp/demo_make", "make -B: reconstruye un objetivo al dia (T-105)", timeout=20.0)
        self.execute_and_verify("run make -f /usr/src/Makefile run", "Portix OS: C compiling verified!", "make -f: Makefile indicado desde / (sin Makefile en el directorio actual) (T-105)", timeout=15.0)
        self.execute_and_verify("run pkg remove make-utils", "eliminado /bin/make", "PKG: remove borra de verdad los archivos instalados", timeout=15.0)
        self.execute_and_verify("run make --version", "ejecutable no encontrado", "PKG: /bin/make ya no existe tras remove", timeout=10.0)
        self.execute_and_verify("run pkg install make-utils", "instalado exitosamente", "PKG: make-utils reinstalado (descarga + SHA-256)", timeout=40.0)

    def _validate_t005b_rustc(self):
        """Sección «T-005b (rustc 1.85 de Debian instalado por pkg compila y ejecuta un programa dentro de Portix)» de la suite."""
        # [T-005b] rustc de Debian (trixie, 1.85.1) instalado con `pkg deb-add` (42 .deb, 155 MB) y
        # un programa Rust compilado DENTRO de Portix, enlazado con el gcc-14 de Debian (no con el
        # controlador portix-cc) y ejecutado. Cada paso puede fallar: el plan de dependencias, el
        # despliegue de 639 MB, el arranque de rustc (librustc_driver + libLLVM dinamicas) y el
        # binario resultante. Tiempos acotados: no es una suite de horas. El ejecutable (4,5 MB con
        # la informacion de depuracion de la std) va al ext2 (/usr/local): /tmp es un ramfs en el
        # monticulo del nucleo con tope de 4 MiB por fichero (defecto 31).
        print("\n[*] Validating T-005b (rustc 1.85 de Debian instalado por pkg compila y ejecuta un programa dentro de Portix):")
        _t005b_src = os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "t005_hola.rs")
        with open(_t005b_src, "w") as _f:
            _f.write('fn fib(n: u64) -> u64 { if n < 2 { n } else { fib(n - 1) + fib(n - 2) } }\n'
                     'fn main() {\n'
                     '    let v: Vec<u64> = (0..10).map(fib).collect();\n'
                     '    let s = std::env::args().count();\n'
                     '    println!("T005B fib={:?} argc={} hilo={:?}", v, s, std::thread::spawn(|| 7u32).join().unwrap());\n'
                     '}\n')
        idx_t005b = self.get_log_len()
        _t0_t005b = time.monotonic()
        self.execute_and_verify("run pkg deb-add rustc", "[DEB-OK] instalados:", "T-005b: pkg deb-add rustc despliega rustc 1.85.1 y sus dependencias (libstd-rust, libllvm19, gcc-14) en el ext2", timeout=2100.0)
        print(f"    [T-005b] medido: pkg deb-add rustc = {time.monotonic() - _t0_t005b:.1f} s de pared")
        self.check_pattern("[DEB] plan (", "T-005b: plan de dependencias de rustc resuelto sobre Packages.gz", start_idx=idx_t005b, timeout=2.0)
        self.execute_and_verify("run curl -o /usr/local/hola.rs http://10.0.2.2:8000/t005_hola.rs", "guardado exitosamente en '/usr/local/hola.rs'", "T-005b: fuente Rust descargado al ext2", timeout=60.0)
        idx_t005b_version = self.get_log_len()
        self.execute_and_verify("run /usr/bin/rustc --version", "rustc 1.85.1", "T-005b: /usr/bin/rustc de Debian arranca (librustc_driver + libLLVM dinamicas) e imprime su version", timeout=300.0)
        idx_t005b2 = self.get_log_len()
        _t1_t005b = time.monotonic()
        self.execute_and_verify("run /usr/bin/rustc -C linker=/usr/bin/x86_64-linux-gnu-gcc-14 -o /usr/local/hola /usr/local/hola.rs", "name='/usr/bin/rustc' code=0", "T-005b: rustc compila y enlaza hola.rs dentro de Portix (gcc-14 de Debian como enlazador)", timeout=600.0)
        print(f"    [T-005b] medido: rustc hola.rs = {time.monotonic() - _t1_t005b:.1f} s de pared")
        self.execute_and_verify("run /usr/local/hola a b", "T005B fib=[0, 1, 1, 2, 3, 5, 8, 13, 21, 34] argc=3 hilo=7", "T-005b: el binario compilado por rustc corre: Vec, iteradores, args y un hilo con join", timeout=60.0)
        _lbl_t005b_abi = "T-005b: ninguna syscall Linux sin traducir durante rustc"
        _sin_abi_t005b = "[ABI] syscall Linux sin traduccion" not in self.log[idx_t005b2:]
        self.results[_lbl_t005b_abi] = _sin_abi_t005b
        print(f"  {GREEN}✓{RESET} {_lbl_t005b_abi} [PASS]" if _sin_abi_t005b else f"  {RED}✗{RESET} {_lbl_t005b_abi} [FAIL]")
        _lbl_t005b_heap = "T-005b: salida de hilos sin double-free del allocator"
        _sin_double_free = "double-free detected" not in self.log[idx_t005b_version:]
        self.results[_lbl_t005b_heap] = _sin_double_free
        print(f"  {GREEN}✓{RESET} {_lbl_t005b_heap} [PASS]" if _sin_double_free else f"  {RED}✗{RESET} {_lbl_t005b_heap} [FAIL]")
