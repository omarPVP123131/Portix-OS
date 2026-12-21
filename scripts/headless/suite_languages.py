"""Secciones de la suite: C++, Rust, nasm, Python y Java con hilos (T-272)."""
import os
import subprocess
import time

from .common import (
    GREEN, RED, RESET, SCRIPTS_DIR, paginas_desde_fichero, verificar_delta, verificar_mapeos_java)


class LanguageSuiteMixin:
    """Parte de PortixHeadlessRunner (runner.py): run_tests llama a cada sección en orden."""

    def _validate_cpp_threads(self):
        """Sección «C++ con hilos (g++ -static -pthread: std::thread, excepciones, async, thread_local)» de la suite."""
        # [b190] C++ con hilos: un programa C++17 compilado por el g++ del anfitrion con
        # -static -pthread (libstdc++ + glibc sin modificar). Ademas de los hilos, ejercita
        # el unwinder (excepciones entre hilos), __cxa_guard (static local), thread_local con
        # destructor, std::async/future y malloc compartido entre hilos (STL/iostreams).
        print("\n[*] Validating C++ con hilos (g++ -static -pthread: std::thread, excepciones, async, thread_local):")
        _t006_src = os.path.join(os.path.dirname(SCRIPTS_DIR), "scripts", "guest_probes", "t006_cpp.cpp")
        _t006_bin = os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "t006_cpp")
        try:
            _cxx = subprocess.run(["g++", "-std=c++17", "-O1", "-static", "-pthread", "-o", _t006_bin, _t006_src], capture_output=True, text=True, timeout=180)
            _ok_cxx = _cxx.returncode == 0 and os.path.isfile(_t006_bin)
        except Exception:
            _ok_cxx = False
        self.results["C++: t006_cpp.cpp compilado por el g++ del anfitrion (-std=c++17 -static -pthread)"] = _ok_cxx
        print(f"  {GREEN}✓{RESET} C++: t006_cpp.cpp compilado en el anfitrion (g++ -static -pthread) [PASS]" if _ok_cxx else f"  {RED}✗{RESET} C++: no se pudo compilar t006_cpp.cpp en el anfitrion [FAIL]")
        idx_t006 = self.get_log_len()
        self.execute_and_verify("run curl -o /usr/local/t006 http://10.0.2.2:8000/t006_cpp", "guardado exitosamente en '/usr/local/t006'", "C++: binario C++ estatico descargado por red real al ext2 del invitado", timeout=60.0)
        _t0_t006 = time.monotonic()
        self.execute_and_verify("run /usr/local/t006", "[T006-PASS] C++17 con hilos: std::thread, mutex, condition_variable, excepciones, async, static local, STL, thread_local", "C++: programa C++17 con hilos termina con [T006-PASS]", timeout=90.0)
        print(f"    [C++] medido: t006 completo = {time.monotonic() - _t0_t006:.1f} s de pared")
        self.check_pattern("T006-1: ok", "C++: 4 std::thread x 20000 bajo std::mutex = 80000", start_idx=idx_t006, timeout=2.0)
        self.check_pattern("T006-2: ok", "C++: 200 vueltas de ping-pong con std::condition_variable", start_idx=idx_t006, timeout=2.0)
        self.check_pattern("T006-3: ok", "C++: excepciones lanzadas y capturadas dentro de 3 hilos (unwinder + TLS de __cxa_get_globals)", start_idx=idx_t006, timeout=2.0)
        self.check_pattern("T006-4: ok", "C++: std::async y std::promise/future entre hilos", start_idx=idx_t006, timeout=2.0)
        self.check_pattern("T006-5: ok", "C++: static local inicializado una sola vez desde 4 hilos (__cxa_guard_acquire con futex)", start_idx=idx_t006, timeout=2.0)
        self.check_pattern("T006-6: ok", "C++: std::map/vector/ostringstream con malloc compartido por 4 hilos", start_idx=idx_t006, timeout=2.0)
        self.check_pattern("T006-7: ok", "C++: sleep_for(300 ms) en un hilo medido con steady_clock", start_idx=idx_t006, timeout=2.0)
        self.check_pattern("T006-8: ok", "C++: thread_local con constructor/destructor: tid distinto por hilo", start_idx=idx_t006, timeout=2.0)
        self.check_pattern("[t006] destructor thread_local en tid=", "C++: los destructores thread_local corren al terminar cada hilo", start_idx=idx_t006, timeout=2.0)
        _lbl_t006_abi = "C++: ninguna syscall Linux sin traducir durante el programa C++"
        _sin_abi_t006 = "[ABI] syscall Linux sin traduccion" not in self.log[idx_t006:]
        self.results[_lbl_t006_abi] = _sin_abi_t006
        print(f"  {GREEN}✓{RESET} {_lbl_t006_abi} [PASS]" if _sin_abi_t006 else f"  {RED}✗{RESET} {_lbl_t006_abi} [FAIL]")
        self.execute_and_verify("run /bin/true", "name='/bin/true' code=0", "C++: la consola vuelve y lanza otro proceso tras el programa C++ con hilos")

    def _validate_rust_threads(self):
        """Sección «Rust con hilos (rustc +crt-static: std::thread, Condvar, mpsc, scope, panic en hilo)» de la suite."""
        # [b190] Rust con hilos: programa Rust corriente compilado por el rustc del anfitrion
        # (x86_64-unknown-linux-gnu, +crt-static: std + glibc estatica, sin modificar nada).
        print("\n[*] Validating Rust con hilos (rustc +crt-static: std::thread, Condvar, mpsc, scope, panic en hilo):")
        _t007_src = os.path.join(os.path.dirname(SCRIPTS_DIR), "scripts", "guest_probes", "t007_rust.rs")
        _t007_bin = os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "t007_rust")
        try:
            _rc = self._rustc_sonda("t007_rust")  # [2.1.1] precompilada en segundo plano
            _ok_rc = _rc.returncode == 0 and os.path.isfile(_t007_bin)
        except Exception:
            _ok_rc = False
        self.results["Rust: t007_rust.rs compilado por el rustc del anfitrion (x86_64-unknown-linux-gnu, +crt-static)"] = _ok_rc
        print(f"  {GREEN}✓{RESET} Rust: t007_rust.rs compilado en el anfitrion (rustc +crt-static) [PASS]" if _ok_rc else f"  {RED}✗{RESET} Rust: no se pudo compilar t007_rust.rs en el anfitrion [FAIL]")
        idx_t007 = self.get_log_len()
        self.execute_and_verify("run curl -o /usr/local/t007 http://10.0.2.2:8000/t007_rust", "guardado exitosamente en '/usr/local/t007'", "Rust: binario Rust estatico (5,8 MB) descargado por red real al ext2 del invitado", timeout=90.0)
        _t0_t007 = time.monotonic()
        self.execute_and_verify("run /usr/local/t007", "[T007-PASS] Rust std con hilos: spawn, Mutex, Condvar, mpsc, scope, panic+join, Barrier/RwLock, park, thread_local", "Rust: programa std con hilos termina con [T007-PASS]", timeout=90.0)
        print(f"    [Rust] medido: t007 completo = {time.monotonic() - _t0_t007:.1f} s de pared")
        self.check_pattern("T007-1: ok", "Rust: 4 thread::spawn x 20000 bajo Arc<Mutex> = 80000", start_idx=idx_t007, timeout=2.0)
        self.check_pattern("T007-2: ok", "Rust: 200 vueltas de ping-pong con Condvar", start_idx=idx_t007, timeout=2.0)
        self.check_pattern("T007-3: ok", "Rust: mpsc::channel con 3 productores x 1000 mensajes (suma exacta)", start_idx=idx_t007, timeout=2.0)
        self.check_pattern("T007-4: ok", "Rust: thread::scope prestando datos de la pila de main", start_idx=idx_t007, timeout=2.0)
        self.check_pattern("T007-5: ok", "Rust: panic! en un hilo -> join() devuelve Err y main sigue (unwinder por hilo)", start_idx=idx_t007, timeout=2.0)
        self.check_pattern("T007-6: ok", "Rust: Barrier de 4 hilos con un unico lider + RwLock", start_idx=idx_t007, timeout=2.0)
        self.check_pattern("T007-7: ok", "Rust: park/unpark y sleep(300 ms) medidos con Instant", start_idx=idx_t007, timeout=2.0)
        self.check_pattern("T007-8: ok", "Rust: thread_local! con Drop por hilo y nombres de hilo (PR_SET_NAME)", start_idx=idx_t007, timeout=2.0)
        self.check_pattern("panicked at", "Rust: el mensaje de panic del hilo sale por stderr del invitado", start_idx=idx_t007, timeout=2.0)
        _lbl_t007_abi = "Rust: ninguna syscall Linux sin traducir durante el programa Rust"
        _sin_abi_t007 = "[ABI] syscall Linux sin traduccion" not in self.log[idx_t007:]
        self.results[_lbl_t007_abi] = _sin_abi_t007
        print(f"  {GREEN}✓{RESET} {_lbl_t007_abi} [PASS]" if _sin_abi_t007 else f"  {RED}✗{RESET} {_lbl_t007_abi} [FAIL]")
        self.execute_and_verify("run /bin/true", "name='/bin/true' code=0", "Rust: la consola vuelve y lanza otro proceso tras el programa Rust con hilos")

    def _validate_nasm(self):
        """Sección «nasm (ensamblador x86-64 sin libc: ABI de syscalls desnuda, clone+futex a mano)» de la suite."""
        # [b190] nasm: ensamblador x86-64 puro sin libc (nasm + ld del anfitrion). Habla con el
        # nucleo solo por la ABI de syscalls: comprueba la ABI desnuda, sin glibc por medio.
        print("\n[*] Validating nasm (ensamblador x86-64 sin libc: ABI de syscalls desnuda, clone+futex a mano):")
        _t008_src = os.path.join(os.path.dirname(SCRIPTS_DIR), "scripts", "guest_probes", "t008_nasm.asm")
        _t008_bin = os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "t008_nasm")
        try:
            _as = subprocess.run(["nasm", "-f", "elf64", _t008_src, "-o", _t008_bin + ".o"], capture_output=True, text=True, timeout=60)
            _ld = subprocess.run(["ld", "-static", "-o", _t008_bin, _t008_bin + ".o"], capture_output=True, text=True, timeout=60) if _as.returncode == 0 else None
            _ok_as = _ld is not None and _ld.returncode == 0 and os.path.isfile(_t008_bin)
        except Exception:
            _ok_as = False
        self.results["nasm: t008_nasm.asm ensamblado (nasm -f elf64) y enlazado (ld -static) en el anfitrion"] = _ok_as
        print(f"  {GREEN}✓{RESET} nasm: t008_nasm.asm ensamblado y enlazado en el anfitrion (nasm + ld -static) [PASS]" if _ok_as else f"  {RED}✗{RESET} nasm: no se pudo ensamblar t008_nasm.asm en el anfitrion [FAIL]")
        idx_t008 = self.get_log_len()
        self.execute_and_verify("run curl -o /usr/local/t008 http://10.0.2.2:8000/t008_nasm", "guardado exitosamente en '/usr/local/t008'", "nasm: ELF de 11 KB sin libc descargado por red real al ext2 del invitado", timeout=60.0)
        # [T-106] Los valores T008-n se leen desde justo antes de ejecutar el programa.
        idx_t008_run = self.get_log_len()
        self.execute_and_verify("run /usr/local/t008", "[T008-PASS] ensamblador puro: write, open/read, mmap, clone+futex, gettid, nanosleep por la ABI de Linux", "nasm: programa en ensamblador puro termina con [T008-PASS]", timeout=30.0)
        self.check_pattern("T008-1: ok", "nasm: write(1) devuelve la longitud exacta", start_idx=idx_t008_run, timeout=2.0)
        self.check_pattern("T008-2: ok", "nasm: open(O_CREAT|O_TRUNC)/write/close y open/read/close en ext2: contenido identico", start_idx=idx_t008_run, timeout=2.0)
        self.check_pattern("T008-3: ok", "nasm: mmap anonimo de 64 KiB escrito y verificado byte a byte; munmap = 0", start_idx=idx_t008_run, timeout=2.0)
        self.check_pattern("T008-4: ok", "nasm: clone(CLONE_THREAD|CHILD_CLEARTID) a mano con pila propia; 1000 lock xadd; futex sobre el tid limpiado por el nucleo", start_idx=idx_t008_run, timeout=2.0)
        self.check_pattern("T008-5: ok", "nasm: getpid == gettid en main y el hilo vio otro tid", start_idx=idx_t008_run, timeout=2.0)
        self.check_pattern("T008-6: ok", "nasm: nanosleep(100 ms) medido con clock_gettime(CLOCK_MONOTONIC)", start_idx=idx_t008_run, timeout=2.0)
        self.execute_and_verify("run cat /usr/local/t008.txt", "Portix ABI desnuda desde nasm: 0123456789", "nasm: el fichero escrito por syscalls crudas persiste en ext2 y lo lee otro proceso")
        _lbl_t008_abi = "nasm: ninguna syscall Linux sin traducir durante el programa en ensamblador"
        _sin_abi_t008 = "[ABI] syscall Linux sin traduccion" not in self.log[idx_t008:]
        self.results[_lbl_t008_abi] = _sin_abi_t008
        print(f"  {GREEN}✓{RESET} {_lbl_t008_abi} [PASS]" if _sin_abi_t008 else f"  {RED}✗{RESET} {_lbl_t008_abi} [FAIL]")

    def _validate_python(self):
        """Sección «Python (CPython 3.13 de Debian via pkg deb-add: threading, subprocess, SIGALRM)» de la suite."""
        # [b190] Python: el CPython 3.13 REAL de Debian trixie (35 .deb: libpython3.13-stdlib,
        # libssl3, libsqlite3, libffi8, tzdata...) instalado con `pkg deb-add python3` sin
        # modificar, ejecutando un script con hilos, subprocess (posix_spawn+close_range),
        # setitimer/SIGALRM, ficheros en ext2 y json. Costo al nucleo: FIOCLEX, mremap,
        # nanosleep, close_range, setitimer/getitimer/alarm en el traductor Linux.
        print("\n[*] Validating Python (CPython 3.13 de Debian via pkg deb-add: threading, subprocess, SIGALRM):")
        _t009_src = os.path.join(os.path.dirname(SCRIPTS_DIR), "scripts", "guest_probes", "t009_python.py")
        _t009_dst = os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "t009_python.py")
        try:
            import shutil as _sh; _sh.copyfile(_t009_src, _t009_dst); _ok_py = True
        except Exception:
            _ok_py = False
        self.results["Python: t009_python.py publicado en el servidor HTTP del anfitrion"] = _ok_py
        print(f"  {GREEN}✓{RESET} Python: t009_python.py publicado para el invitado [PASS]" if _ok_py else f"  {RED}✗{RESET} Python: no se pudo publicar t009_python.py [FAIL]")
        idx_t009 = self.get_log_len()
        _t0_deb_py = time.monotonic()
        self.execute_and_verify("run pkg deb-add python3", r"python3\.13_[^ ]+ python3-minimal_[^ ]+ python3_[^ ]+", "Python: pkg deb-add python3 instala CPython 3.13 de Debian trixie (35 .deb, orden topologico, SHA-256)", timeout=900.0, regex=True)
        print(f"    [Python] medido: deb-add python3 = {time.monotonic() - _t0_deb_py:.0f} s de pared")
        self.check_pattern(r"libpython3\.13-stdlib_[^ ]+", "Python: la biblioteca estandar completa (libpython3.13-stdlib) quedo instalada", start_idx=idx_t009, timeout=2.0, regex=True)
        self.execute_and_verify("run curl -o /usr/local/t009.py http://10.0.2.2:8000/t009_python.py", "guardado exitosamente en '/usr/local/t009.py'", "Python: script de la sonda descargado al ext2 del invitado", timeout=60.0)
        idx_t009b = self.get_log_len()
        _t0_t009 = time.monotonic()
        self.execute_and_verify("run /usr/bin/python3 /usr/local/t009.py", "[T009-PASS] CPython 3.13 de Debian sin modificar: threading, Lock, Condition, queue, ficheros, subprocess, sleep, SIGALRM, json", "Python: el script termina con [T009-PASS]", timeout=120.0)
        print(f"    [Python] medido: t009 completo = {time.monotonic() - _t0_t009:.1f} s de pared")
        self.check_pattern("[t009] CPython 3.13.5 de Debian sobre Portix", "Python: sys.version es el 3.13.5 de Debian y sys.executable /usr/bin/python3", start_idx=idx_t009b, timeout=2.0)
        self.check_pattern("T009-1: ok", "Python: 4 threading.Thread x 20000 bajo Lock = 80000", start_idx=idx_t009b, timeout=2.0)
        self.check_pattern("T009-2: ok", "Python: 200 vueltas de ping-pong con threading.Condition", start_idx=idx_t009b, timeout=2.0)
        self.check_pattern("T009-3: ok", "Python: queue.Queue con 3 productores; get_native_id distinto por hilo", start_idx=idx_t009b, timeout=2.0)
        self.check_pattern("T009-4: ok", "Python: fichero escrito y releido en ext2 con sha256 (hashlib/libssl de Debian)", start_idx=idx_t009b, timeout=2.0)
        self.check_pattern("T009-5: ok", "Python: subprocess.run de otro python (posix_spawn + close_range + pipes + waitpid) rc=7", start_idx=idx_t009b, timeout=2.0)
        self.check_pattern("T009-6: ok", "Python: time.sleep(0.3) en un hilo medido con time.monotonic", start_idx=idx_t009b, timeout=2.0)
        self.check_pattern("T009-7: ok", "Python: signal.setitimer -> SIGALRM entregada al hilo principal con otro hilo ocupado", start_idx=idx_t009b, timeout=2.0)
        self.check_pattern("T009-8: ok", "Python: json y excepcion capturada dentro de un hilo", start_idx=idx_t009b, timeout=2.0)
        _lbl_t009_abi = "Python: ninguna syscall Linux sin traducir durante el script"
        _sin_abi_t009 = "[ABI] syscall Linux sin traduccion" not in self.log[idx_t009b:]
        self.results[_lbl_t009_abi] = _sin_abi_t009
        print(f"  {GREEN}✓{RESET} {_lbl_t009_abi} [PASS]" if _sin_abi_t009 else f"  {RED}✗{RESET} {_lbl_t009_abi} [FAIL]")
        self.execute_and_verify("run /usr/bin/python3 -c print(sum(range(1,1001)))", "500500", "Python: python3 -c de una linea (otro proceso tras la sonda)", timeout=30.0)

    def _validate_java(self):
        """Sección «Java (OpenJDK 21 de Debian via pkg deb-add: hilos, JIT con NPE implicitas, GC)» de la suite."""
        import re as _re  # [T-272] antes lo dejaba importado la sección de Portix-Store
        # [b191] Java: el OpenJDK 21 REAL de Debian trixie (openjdk-21-jre-headless + 40 .deb:
        # libstdc++6, libnss3, util-linux, ca-certificates-java...) instalado con `pkg deb-add`
        # sin modificar. La clase se compila en el anfitrion (javac --release 11) y se sirve por
        # HTTP. Costo al nucleo: /proc/self/exe real, ucontext/siginfo de fallo en las señales
        # (el JIT reanuda tras SIGSEGV), mmap perezoso (T-014), getcpu, clock_getres, flock,
        # cifras reales en meminfo/sysinfo/rlimit y 64 ranuras de proceso.
        print("\n[*] Validating Java (OpenJDK 21 de Debian via pkg deb-add: hilos, JIT con NPE implicitas, GC):")
        _t010_src = os.path.join(os.path.dirname(SCRIPTS_DIR), "scripts", "guest_probes", "T010Java.class")
        _t010_dst = os.path.join(os.path.dirname(SCRIPTS_DIR), "build", "packages", "T010Java.class")
        try:
            import shutil as _sh; _sh.copyfile(_t010_src, _t010_dst); _ok_jv = True
        except Exception:
            _ok_jv = False
        self.results["Java: T010Java.class publicada en el servidor HTTP del anfitrion"] = _ok_jv
        print(f"  {GREEN}✓{RESET} Java: T010Java.class publicada para el invitado [PASS]" if _ok_jv else f"  {RED}✗{RESET} Java: no se pudo publicar T010Java.class [FAIL]")
        idx_t010 = self.get_log_len()
        # [b203] Lectura de /proc/smp ANTES de la JVM: `paginas_desde_fichero` es acumulado de toda la
        # pasada (rustc, que ahora va antes, materializa > 34389 páginas de .rlib/.so); T-014b mide el delta.
        _ok_contador_antes = self.execute_and_verify("cat /proc/smp", "mmap_fichero_perezoso:", "T-014b: /proc/smp publica el contador de paginas desde fichero antes de la JVM", timeout=5.0)
        with self.log_lock: _trj_antes = self.log[idx_t010:]
        # Si la línea está ausente, incompleta o duplicada, None obliga a FALLAR el delta.
        _pag_antes = paginas_desde_fichero(_trj_antes)
        _t0_deb_jv = time.monotonic()
        self.execute_and_verify("run pkg deb-add openjdk-21-jre-headless", "openjdk-21-jre-headless_21.", "Java: pkg deb-add openjdk-21-jre-headless instala OpenJDK 21 de Debian trixie (41 .deb, 42 MB, SHA-256)", timeout=1200.0)
        print(f"    [Java] medido: deb-add openjdk-21-jre-headless = {time.monotonic() - _t0_deb_jv:.0f} s de pared")
        # [b203] La dependencia puede haberse instalado con rustc o con la JVM. Una URL no basta:
        # se exigen en orden la verificación informada por pkg, la instalación y el plan completado.
        self.verificar_libstdcpp_java()
        # [T-023] T-014b comprueba los mmap perezosos de `modules` en este tramo.
        # Se activa antes de java -version y se apaga antes de la medida final.
        self.traza_serie(True)
        idx_t010v = self.get_log_len()
        _t0_jv = time.monotonic()
        self.execute_and_verify("run /usr/lib/jvm/java-21-openjdk-amd64/bin/java -version", "OpenJDK 64-Bit Server VM (build 21.", "Java: java -version arranca la JVM HotSpot (libjli via $ORIGIN, libjvm.so de 22 MB, 11 hilos)", timeout=120.0)
        print(f"    [Java] medido: java -version = {time.monotonic() - _t0_jv:.1f} s de pared")
        self.check_pattern("openjdk version \"21.", "Java: la version impresa es la de OpenJDK 21 de Debian", start_idx=idx_t010v, timeout=2.0)
        # La sonda T010Java es CPU-pura (hilos, JIT, GC): con la traza de serie
        # activa cada cambio de contexto escribe por el UART emulado y la sonda
        # pasa de ~20 s a ~300 s, agotando su plazo. T-014b ya midio lo suyo.
        self.traza_serie(False)
        self.execute_and_verify("run curl -o /usr/local/T010Java.class http://10.0.2.2:8000/T010Java.class", "guardado exitosamente en '/usr/local/T010Java.class'", "Java: clase de la sonda descargada al ext2 del invitado", timeout=60.0)
        idx_t010b = self.get_log_len()
        _t0_t010 = time.monotonic()
        _ok_t010 = self.execute_and_verify("run /usr/lib/jvm/java-21-openjdk-amd64/bin/java -cp /usr/local T010Java", "[T010-PASS] OpenJDK 21 de Debian sin modificar: hilos, pool, BlockingQueue, ficheros ext2, sleep, NPE con JIT, GC, excepciones", "Java: la sonda termina con [T010-PASS]", timeout=300.0)
        if not _ok_t010:
            # [b201] Diagnóstico: si HotSpot abortó, su hs_err (en /, ramfs) dice siginfo, frame y registros.
            with self.log_lock: _thm = self.log[idx_t010b:]
            _mh = _re.search(r"hs_err_pid(\d+)\.log", _thm)
            if _mh:
                self.execute_and_verify(f"cat /hs_err_pid{_mh.group(1)}.log", "# ", "Java: hs_err de HotSpot volcado al serie (diagnostico, no certifica nada)", timeout=20.0)
        print(f"    [Java] medido: T010Java completo = {time.monotonic() - _t0_t010:.1f} s de pared")
        self.check_pattern("[t010] OpenJDK 64-Bit Server VM 21.", "Java: java.vm.name/runtime.version son los de HotSpot 21 y os.name es Portix", start_idx=idx_t010b, timeout=2.0)
        self.check_pattern("T010-1: ok", "Java: 4 Thread x 20000 synchronized = 80000", start_idx=idx_t010b, timeout=2.0)
        self.check_pattern("T010-2: ok", "Java: ExecutorService de 3 hilos con 6 Callable/Future", start_idx=idx_t010b, timeout=2.0)
        self.check_pattern("T010-3: ok", "Java: productor/consumidor con ArrayBlockingQueue (300 elementos)", start_idx=idx_t010b, timeout=2.0)
        # [T-027] El invitado escribio "T010-4:109 ok ...": el progreso de la JVM metio
        # SECUENCIAS ANSI (ESC [ ... m) entre "T010-4:" y "ok". El literal "T010-4: ok"
        # no casaba y la prueba fallaba con el invitado correcto (la linea completa
        # estaba ahi). Se tolera lo que haya entre los dos puntos y "ok".
        self.check_pattern(r"T010-4:(?:\x1b\[[0-9;]*[A-Za-z]|[0-9])* ok", "Java: Files.write/readAllLines/delete de 2000 lineas en ext2", start_idx=idx_t010b, timeout=2.0, regex=True)
        self.check_pattern("T010-5: ok", "Java: Thread.sleep(300) medido con System.nanoTime", start_idx=idx_t010b, timeout=2.0)
        self.check_pattern("T010-6: ok", "Java: 100000 NullPointerException implicitas en bucle caliente (SIGSEGV con ucontext reanudado por el JIT)", start_idx=idx_t010b, timeout=2.0)
        self.check_pattern("T010-7: ok", "Java: sort de 100000 enteros, 128 MB de basura recogida por el GC, String.format", start_idx=idx_t010b, timeout=2.0)
        self.check_pattern("T010-8: ok", "Java: ClassCastException con traza de pila, getenv, user.dir", start_idx=idx_t010b, timeout=2.0)
        _lbl_t010_abi = "Java: ninguna syscall Linux sin traducir durante la sonda"
        _abi_t010 = sorted(set(l.strip() for l in self.log[idx_t010b:].splitlines() if "[ABI] syscall Linux sin traduccion" in l))
        _sin_abi_t010 = not _abi_t010
        self.results[_lbl_t010_abi] = _sin_abi_t010
        print(f"  {GREEN}✓{RESET} {_lbl_t010_abi} [PASS]" if _sin_abi_t010 else f"  {RED}✗{RESET} {_lbl_t010_abi} [FAIL]")
        if _abi_t010:
            print(f"    [DEBUG FAIL LOG]: {_abi_t010[:8]!r}")  # [b191] que syscall falta, sin esperar al log serie
        # [86ª, T-026] Medida publicada tras la JVM (el peor caso conocido: `mmap` ansioso de `modules`, 134 MB).
        self.traza_serie(False)
        idx_t026j = self.get_log_len()
        _ok_contador_despues = self.execute_and_verify("cat /proc/smp", "respiros: abiertos", "T-026: /proc/smp publica los respiros del nucleo tras la JVM", timeout=5.0)
        with self.log_lock: _trj = self.log[idx_t026j:]
        _mj = _re.search(r"irq0_perdidos: (\d+) irq0_peor_hueco_us: (\d+) irq0_sitio: pid (\d+) syscall (\d+) rip (0x[0-9a-f]+)", _trj)
        _rj = _re.search(r"respiros: abiertos (\d+) saltados_irqsave (\d+) peor_tramo_us (\d+) en (\S+) peor_intervalo_us (\d+)", _trj)
        if _mj: print(f"    [T-026] medido tras Java: irq0_perdidos={_mj.group(1)} peor_hueco_us={_mj.group(2)} sitio pid={_mj.group(3)} syscall={_mj.group(4)} rip={_mj.group(5)}")
        if _rj: print(f"    [T-026] respiros: abiertos={_rj.group(1)} saltados_irqsave={_rj.group(2)} peor_tramo_us={_rj.group(3)} en {_rj.group(4)} intervalo_desde_respiro_anterior_us={_rj.group(5)}")
        # Veredicto tras la JVM. Build 77: peor hueco 21,7 s (mmap de `modules`) y ~3 400 ticks perdidos sólo en
        # esta seccion; con T-026 (respiros, lote de TLB, memset/memcpy con rep stos/movs): 77 ms y 48.
        # [T-042] Misma atribucion que en el chequeo previo: un hueco que no cayo dentro
        # de una syscall con IF=0 (dentro_if0=0) es del anfitrion, no del nucleo.
        _mjd = _re.search(r"irq0_hueco_dentro: (\S+)", _trj)
        _dentroj = _mjd.group(1) if _mjd else "sin_medir"
        _ventj = _re.search(r"ventanas_if0: abiertas (\d+) peor_us (\d+) pid (\d+) abi (\w+) nr (\d+)", _trj)
        if _ventj: print(f"    [T-026] tras la JVM, ventanas IF=0: abiertas={_ventj.group(1)} peor_us={_ventj.group(2)} pid={_ventj.group(3)} abi={_ventj.group(4)} nr={_ventj.group(5)}")
        print(f"    [T-026] tras la JVM, atribucion del peor hueco: dentro_if0={_dentroj}")
        lab = "T-026: tras la JVM, el BSP no retiene IF=0 mas de 300 ms (dentro_if0=0 se informa como del anfitrion)"
        _huecoj = int(_mj.group(2)) if _mj else 0
        okh = _mj is not None and (_huecoj < 300_000 or _dentroj == "0")
        _detj = f"peor_hueco_us={_mj.group(2) if _mj else '?'} dentro_if0={_dentroj}"
        if _mj: _detj += f" sitio=pid {_mj.group(3)} syscall {_mj.group(4)} rip {_mj.group(5)}"
        if _ventj: _detj += f" peor_ventana={_ventj.group(2)}us pid {_ventj.group(3)} {_ventj.group(4)} nr {_ventj.group(5)}"
        self.results[lab] = okh; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] ({_detj})" if okh else f"  {RED}✗{RESET} {lab:42} [FAIL] ({_detj})")
        # [86ª, T-014b] `modules` de la JVM (34 389 páginas, MAP_SHARED de sólo lectura) se mapea perezoso y sólo se
        # leen del fichero las páginas tocadas. Build 91: `[SYS] MMAP addr=… pages=34389 fd=` ansioso y sin la línea de /proc/smp.
        # Desde java -version hasta el final de la sonda: un mmap anterior de rustc
        # no puede hacer pasar por equivocación la prueba de la JVM.
        with self.log_lock: _ser = self.log[idx_t010v:idx_t026j]
        lab = "T-014b: el mapeo de fichero mas grande de la JVM (`modules`, >= 30000 paginas) es PEREZOSO y ningun mapeo de fichero >= 30000 paginas se copia ansioso"
        okm, _max_per, _max_ans = verificar_mapeos_java(_ser)
        self.results[lab] = okm; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] (perezoso max={_max_per}, ansioso max={_max_ans})" if okm else f"  {RED}✗{RESET} {lab:42} [FAIL] (perezoso max={_max_per}, ansioso max={_max_ans})")
        _mf = _re.search(r"mmap_fichero_perezoso: tramos_vivos (\d+) registrados (\d+) paginas_desde_fichero (\d+) bytes (\d+)", _trj)
        _pag_despues = paginas_desde_fichero(_trj)
        lab = "T-014b: /proc/smp cuenta paginas materializadas desde fichero (>= 1000 tras la JVM) y menos de las 34389 de `modules`"
        okf, _delta = verificar_delta(_pag_antes, _pag_despues)
        okf = _ok_contador_antes and _ok_contador_despues and okf
        _detalle = f"antes={_pag_antes if _pag_antes is not None else '?'}, despues={_pag_despues if _pag_despues is not None else '?'}, delta={_delta if _delta is not None else '?'}"
        self.results[lab] = okf; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] ({_detalle})" if okf else f"  {RED}✗{RESET} {lab:42} [FAIL] ({_detalle})")
        if _mf: print(f"    [T-014b] medido: {_mf.group(0)}")
        # [86ª, T-020] Las excepciones entregadas a un manejador de usuario ya no dejan una línea `[EXCEPTION] #PF`
        # cada una (7 691 por sonda): 3 líneas `[SIG]` por proceso y el total al salir. Build 91 falla las dos.
        with self.log_lock: _tj = self.log[idx_t010b:]
        _nexc = _tj.count("[EXCEPTION] #PF")
        _nsig = [int(x) for x in _re.findall(r"senales_por_excepcion=(\d+)", _tj)]
        lab = "T-020: la sonda Java (100000 NPE implicitas) no deja ninguna linea `[EXCEPTION] #PF` (senales con manejador)"
        oke = _nexc == 0
        self.results[lab] = oke; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] (lineas={_nexc})" if oke else f"  {RED}✗{RESET} {lab:42} [FAIL] (lineas={_nexc})")
        lab = "T-020: al salir, la JVM declara >= 1000 senales por excepcion entregadas a su manejador (SIGSEGV del JIT)"
        oks = any(n >= 1000 for n in _nsig)
        self.results[lab] = oks; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] (max={max(_nsig) if _nsig else 0})" if oks else f"  {RED}✗{RESET} {lab:42} [FAIL] (max={max(_nsig) if _nsig else 0})")
        lab = "T-026: tras la JVM, ticks del PIT perdidos por el BSP en toda la pasada < 600 (build 77: miles)"
        okp = _mj is not None and int(_mj.group(1)) < 600
        self.results[lab] = okp; print(f"  {GREEN}✓{RESET} {lab:42} [PASS] (irq0_perdidos={_mj.group(1) if _mj else '?'})" if okp else f"  {RED}✗{RESET} {lab:42} [FAIL] (irq0_perdidos={_mj.group(1) if _mj else '?'})")
