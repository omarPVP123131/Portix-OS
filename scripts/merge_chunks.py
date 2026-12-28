#!/usr/bin/env python3
"""Une los resultados de los trozos de la suite completa y decide si certifican.

La CI reparte la suite completa en trozos paralelos (``headless_runner.py
--chunk NOMBRE``); cada uno deja ``build/results.json``. Este script los junta:

* tienen que estar TODOS los trozos de ``CHUNKS``, cada uno una sola vez;
* una comprobación que aparezca en varios trozos (arranque, cierre) tiene que
  pasar en todos;
* el número de comprobaciones distintas tiene que ser exactamente el esperado
  (``--expected``, por defecto el de la completa).

``--coverage`` comprueba sin ejecutar nada que cada sección "[*] Validating" del
runner cae en algún trozo: una sección nueva sin trozo no se ejecutaría nunca.

Uso:
    python3 scripts/merge_chunks.py --coverage
    python3 scripts/merge_chunks.py chunk-*/results.json [--expected 3106]
Sale 0 sólo si certifica.
"""
import argparse
import json
import os
import re
import sys

if __package__:
    from .headless.source import suite_source
else:
    from headless.source import suite_source

HERE = os.path.dirname(os.path.abspath(__file__))
# [T-272] Las tablas de reparto están en scripts/headless/common.py; los títulos, en todo el paquete.
TABLES_FILE = os.path.join(HERE, "headless", "common.py")
EXPECTED = 3335  # [T-152/T-156/T-253] 3332 + TEST 5038 (setuid/setgid de Linux 105/106, T-152) + TEST 5040 (plazos abstime siguen los saltos de hora, T-156) + TEST 5041 (respuesta DNS falsa rechazada, T-253)  # comprobaciones de la suite completa (la release exige todas).
# 2.2.0: 3860 -> 3816 al borrar los programas de demostración (limpieza, etapa 1a);
# 3816 -> 3658 al quitar las órdenes inventadas de las consolas (etapa 1b).
# 3658 -> 3661 en la etapa 1c: uname -sr, strace con trazas del hijo y mount
# con /proc/mounts (comprobaciones nuevas sobre salidas que ahora son reales).
# 3661 -> 3557 en la etapa 2a: 104 'verified' de test_posix que solo comprobaban que
# un fichero existia, una constante o getpid pasan a PENDIENTE/RESUMEN-DE-EPOCA.
# 3557 -> 3146 en la etapa 2c: 45 syscalls nativas que fingian exito devuelven -ENOSYS;
# sus 412 pruebas pasan a NO-SUBSTRATE y TEST 4914 comprueba el -ENOSYS (+1).
# 3146 -> 3048: IPC System V (maqueta) -> -ENOSYS; 99 a NO-SUBSTRATE y TEST 4915 (+1).
# 3048 -> 3049: temporizadores POSIX reales, TEST 4916 (+1).
# 3049 -> 3050: cerrojos de ficheros reales, TEST 4917 (+1).
# 3050 -> 3051: personality, ioprio_*, sync_file_range y mlock* reales, TEST 4918 (+1).
# 3051 -> 3052: nanosleep con -EINTR, rem y reinicio, TEST 4919 (+1).
# 3052 -> 3053: setitimer/getitimer reales, TEST 4920 (+1).
# 3053 -> 3054: politica NUMA real por proceso (set/get_mempolicy, home_node, migrate_pages, move_pages), TEST 4921 (+1).
# 3054 -> 3055: lista robusta de futex al morir (FUTEX_OWNER_DIED), TEST 4922 (+1).
# 3055 -> 3056: fadvise64 y readahead con la semantica de Linux, TEST 4923 (+1).
# 3056 -> 3057: futex compartidos entre procesos (clave fisica), TEST 4924 (+1).
# 3057 -> 3058: MAP_SHARED de fichero como Linux, TEST 4925 (+1).
# 3058 -> 3059: posicion compartida por la descripcion abierta, TEST 4926 (+1).
# 3059 -> 3067: syslog real, TEST 4927 (+1) y 7 pruebas NO-SUBSTRATE de syslog que
#   pasan a contar (988, 989, 990, 1184, 1185, 1642, 1643).
# 3067 -> 3068: init/finit/delete_module con CAP_SYS_MODULE y finit_module real, TEST 4928 (+1).
# 3068 -> 3094: pkey_* como Linux sin PKU, TEST 4929 (+1) y 25 pruebas NO-SUBSTRATE de
#   pkey que pasan a contar (701-708, 745, 1116, 1609-1613, 1989-1992, 2493-2498).
# 3094 -> 3107: chroot real con raiz por proceso, TEST 4930 (+1) y 12 pruebas NO-SUBSTRATE
#   de chroot que pasan a contar (951-953, 1161-1163, 1548, 2015, 2016, 2451-2453).
# 3107 -> 3108: process_vm_readv/writev con copia real, TEST 4931 (+1); 17 pruebas que
#   solo pasaban contra el falso se reescriben (ya contaban).
# 3108 -> 3109: trazas del nucleo de varias escrituras en una sola linea de la serie
#   (`serial::bloque`), con la guarda del cierre que revisa el registro entero (+1).
# 3109 -> 3110: cerrojo del anillo de la terminal entre CPUs, con la guarda de la rafaga
#   de 2000 bytes leida desde la CPU 1 (`portix-bench keys`) (+1).
# 3110 -> 3111: el planificador desaloja los bucles de syscalls, dormir no cuenta como CPU
#   y sched_yield cede (TEST 4932) (+1).
# 3111 -> 3112: contabilidad real de CPU y memoria: getrusage, relojes CPUTIME, wait4 con
#   rusage, CPU de los hilos terminados y VmRSS/ru_maxrss (TEST 4933) (+1).
# 3112 -> 3113: /proc/stat, /proc/loadavg, /proc/uptime y sysinfo con contadores reales
#   (TEST 4934) (+1).
# 3113 -> 3114: getrusage cuenta cambios de contexto voluntarios/involuntarios y fallos de
#   pagina menores/mayores, tambien en /proc/<pid>/stat y status (TEST 4935) (+1).
# 3114 -> 3115: sched_setaffinity mueve a la tarea que ya corre en una CPU excluida, y el
#   proceso de primer plano no puede dejar la CPU 0 (TEST 4936) (+1).
# 3115 -> 3116: el write despierta al read bloqueado en una tuberia vacia, en la misma CPU
#   y entre CPUs, en vez del siguiente tick (TEST 4937) (+1).
# 3116 -> 3117: CLOCK_MONOTONIC/REALTIME con resolucion de nanosegundos (tick del PIT + TSC),
#   las esperas no vencen antes de lo pedido y clock_getres dice la verdad (TEST 4938) (+1).
# 3117 -> 3118: /proc/sys/portix/process_traces: las trazas de procesos siguen en dmesg pero
#   pueden dejar de salir por la serie (TEST 4939) (+1).
# 3118 -> 3119: la consola del nucleo sale por virtio-console (QEMU), una notificacion por
#   linea en vez de una salida de la VM por byte; /proc/virtio_console (TEST 4940) (+1).
# 3119 -> 3120: volcado diferido de ext2 (5 s o fsync/sync), Dirty: en /proc/meminfo,
#   /proc/diskstats y /proc/sys/vm/dirty_expire_centisecs (TEST 4941) (+1).
# 3120 -> 3121: los AP limpian CR0.CD/NW al arrancar (corrían sin caché) y /proc/smp
#   publica el CR0 de cada CPU; la comprobación de T-025 exige la caché activa (+1).
# 3121 -> 3123: vDSO (AT_SYSINFO_EHDR) con clock_gettime/gettimeofday/time sin syscall:
#   /bin/vdso-check (coherencia con el syscall, migración entre CPUs, respaldo) y página
#   de datos de sólo lectura (+2).
# 3123 -> 3121: T-098 retira losetup y los dispositivos loop. Salen las cinco que certificaban
#   el comportamiento falso (`run losetup --version` y TEST 3018-3021, ioctl LOOP_* que
#   devolvían 0) y entran tres que comprueban la retirada (TEST 3016, 3018 y 3022) (-2).
# 3121 -> 3125: T-099/T-100: fdisk, mkfs.fat, mkfs.ext2 y git propios avisan al ejecutarse
#   de lo que no hacen; una comprobación por herramienta (+4).
# 3125 -> 3123: T-107 retira la ventana «Cliente externo» de portix-wm y /bin/winclient. Salen
#   las tres que la daban por buena (winclient, su manifiesto y «ventana detectada») y entra
#   una que comprueba que el menú real ya no la lista (-2). La de argumentos de /bin/cat
#   lee ahora /etc/hostname en vez del manifiesto.
# 3123 -> 3124: T-097: /proc sin nodos inventados; los que quedaban leen datos reales y la
#   TEST 4942 comprueba que ebpf, portix_dfs y release dan ENOENT y que todo lo listado existe (+1).
# 3124 -> 3126: T-056/T-057 (RFC-0004): las llamadas nativas de hardware solo para root y
#   BLOCK_READ retirada; TEST 4943 (nativa) y `abi-linux privileged` (ABI Linux) (+2).
# 3126 -> 3103: T-103: stubs nativos reales o retirados con ENOSYS. Se borran 29 TEST de
#   test_posix que comprobaban el detalle de las simulaciones (-29); TEST 4944-4947 (+4);
#   `abi-linux clock` y `vdso-check adjust` (+2).
# 3103 -> 3106: T-159/T-160 (RFC-0025): ptrace, pidfd_getfd y kcmp con credenciales y POKE en
#   una copia privada; TEST 4948, 4949 y 4950 (+3). 2966 y 2973 se reescriben (sin cambio).
# 3106 -> 3108: T-161 (RFC-0025): mount y umount2 solo con root; tipo desconocido ENODEV.
#   TEST 4951 y 4952 (+2); 2977, 2980, 2982 y 2984 pasan a la zona de root (sin cambio).
# 3108 -> 3112: T-162 (RFC-0025): kill con la regla de Linux, el pid 1 protegido y
#   sethostname solo con root; TEST 4953, 4954, 4955 y 4956 (+4).
# 3305 -> 3306: T-139 (RFC-0004, opción c): GRANT_DEVICE/REVOKE_DEVICE, la concesión
#   explícita de un dispositivo por proceso (ni root sin ella). TEST 5032 (+1); TEST 4943
#   y la sonda `abi-portix privileged` pasan a exigir la concesión (sin cambio en número).
# 3112 -> 3116: T-163 (RFC-0025): planificar a otro uid, setgid, nodos de control
#   de /proc y puertos < 1024 con la regla de Linux; TEST 4957, 4958, 4959 y 4960 (+4).
# 3116 -> 3118: T-164 (RFC-0025): setuid, seteuid y setegid con la regla de Linux;
#   TEST 4961 y 4962 (+2).
# 3118 -> 3120: T-165 (RFC-0025): mprotect(PROT_WRITE) sobre codigo heredado por fork
#   copia al escribir; TEST 4963 y 4964 (+2).
# 3120 -> 3121: T-167 (RFC-0014): ptrace no da ESRCH con la tabla de procesos ocupada;
#   TEST 4965 (+1).
# 3121 -> 3123: T-171 (RFC-0004): GET_MOUSE y POLL_KEY solo para root, TEST 4966;
#   T-173 (RFC-0025): SYS_SEND con la regla de kill, TEST 4967 (+2).
# 3123 -> 3124: T-106 (RFC-0014): rótulos del runner revisados con banners.json;
#   T1b comprueba también su bucle, el único que su [T1B-PASS] prometía sin leer (+1).
# 3124 -> 3125: T-178 (RFC-0014): read de un extremo de socketpair sin tope de 128 bytes
#   (libuv perdía la salida de sus hijos); TEST 4968 (+1).
# 3125 -> 3126: T-179 (RFC-0014): el relleno perezoso de un mmap de fichero que falla
#   en un intento sin el cerrojo grande ya no mapea una página a cero; TEST 4969 (+1).
# 3126 -> 3133: T-172 (RFC-0014): utimensat, utimes, setrlimit, prlimit64, fchown,
#   process_madvise y mknod de bloques con la regla de Linux; TEST 4970 a 4976 (+7).
# (3133 -> 3145: T-187 … T-181, cada paso en el CHANGELOG.)
# 3145 -> 3152: T-185 (RFC-0014): /dev/dri/card0 con pruebas que cuentan; TEST 4052 a
#   4054 (antes PENDIENTE y NO-SUBSTRATE) y 4989 a 4992 (+7).
# 3152 -> 3159: T-190 (RFC-0025): las señales despiertan las esperas sin plazo de
#   SYS_RECV, waitpid, la consola y los futex, y los huérfanos se recogen solos;
#   TEST 4993 a 4999 (+7).
# 3159 -> 3162: T-207 (RFC-0014): un Zombie no retiene memoria (cola de pendientes
#   sin espera) y sys_exit_group de portix-rt sale con su codigo; TEST 5000 a 5002 (+3).
# 3162 -> 3163: T-210 (RFC-0025): SIGKILL llega a un proceso que vuelve siempre por
#   un cambio de contexto; TEST 5003 (+1).
# 3163 -> 3166: T-211 (RFC-0025): manejador, SIGTERM y SIGSTOP/SIGCONT llegan a un
#   proceso que vuelve siempre por un cambio de contexto; TEST 5004 a 5006 (+3).
# 3166 -> 3171: T-090 (RFC-0013): mount(2) monta de verdad el dispositivo pedido;
#   TEST 5007 a 5011 (+5).
# 3171 -> 3175: T-209 (RFC-0014): cada namespace NVMe es un disco; TEST 3367 (antes
#   PENDIENTE), 5012 y 5013 y el arranque con la raíz en NVMe del trozo base (+4).
# 3175 -> 3178: T-223 y T-188 (RFC-0014): bind de AF_UNIX como Linux, como root y
#   como uid 1001, y EADDRINUSE y SO_REUSEADDR en TCP y UDP; TEST 5014 a 5016 (+3).
#   TEST 1908 y 2186 cambian de EINVAL a 0 (vmsplice sin segmentos) sin sumar.
# 3178 -> 3179: T-180 (RFC-0014): chdir da ENOENT sin la ruta y ENOTDIR con un fichero
#   en el camino, y la ruta vacía da ENOENT; TEST 5017 (+1).
# 3179 -> 3183: T-237 (RFC-0013): iconv con los conversores base de glibc: compilar, descargar
#   y ejecutar t237_iconv con la raíz de la imagen, y otra vez tras `pkg deb-add hello` (+4).
# 3183 -> 3184: T-251 (RFC-0006): una arrancada aparte desborda a propósito la pila de núcleo
#   de un proceso y debe acabar en su página de guarda (`[STACK-OVERFLOW]`) (+1).
# 3184 -> 3185: T-166 (RFC-0014): /bin/init corre como pid 1, adopta a los huérfanos y los
#   recoge; TEST 5018 (+1).
# 3185 -> 3195: T-105 lote 3 convierte diez marcadores PENDIENTE en pruebas que pueden fallar
#   (2743 CR0.WP, 2823 SO_PEERCRED, 2839-2841 FS_BASE, 4018-4019 PTY, 4056-4058 DR0-DR7) (+10).
# 3195 -> 3224: T-105 lote 2 convierte 23 marcadores en pruebas de test_posix (ar, redirecciones,
#   && || $? y guiones del sh, pkg info/search, enlace borrado, fsck, filtros en tuberia) y
#   pasa 2898 y 2901-2903 a seis comprobaciones de make en el runner (+29).
# 3224 -> 3229: T-105 lote 4 convierte 3611 en prueba de test_posix (SHA-384 y ECDSA P-384) y
#   pasa 2749-2750 (DHCP) y 4043 (SNI) a cuatro comprobaciones del runner (+5).
# 3229 -> 3236: T-105 lote 5 convierte 3031 en prueba de test_posix (GPT real en el namespace
#   NVMe 3), pasa 2686-2688 a cinco comprobaciones de `run python --test` y 3249 a la del
#   apagado ACPI S5 en el arranque con la raíz en NVMe (+7).
# 3236 -> 3237: T-255 mide el coste medio de sched_yield en portix-bench (+1).
# 3237 -> 3239: T-247 teclea por el 8042 con portix-wm abierto y un lector de stdin bloqueado:
#   el WM recibe el texto entero y el lector no se lleva ninguna tecla (+2).
# 3239 -> 3243: TEST 5019 (T-170, xattr por inodo con la regla de Linux), 5020 (T-206, la
#   autocomprobación del VFS frente a mountinfo), 5021 (T-208, PR_SET_CHILD_SUBREAPER) y 5022
#   (T-177, pkg del falla si no puede escribir su base de datos) (+4).
# 3243 -> 3245: T-105 lote 6, TEST 5023 (cliente Wayland escrito a mano) y 5024 (ENOEXEC) (+2).
# 3245 -> 3247: T-257 (TEST 5025, stat sigue enlaces de ramfs) y T-258 (TEST 5026, /api/uptime) (+2).
# 3247 -> 3248: T-249, TEST 5027 (un cliente Wayland parado no congela portix-wm) (+1).
# 3248 -> 3263: T-111 L1 devuelve los 15 títulos de la lógica de ventanas de portix-wm que borró
#   T-105 L6 (3089, 3096-3098, 3101, 3102, 3104, 3218, 3221, 3867, 3869, 3875, 3940, 4181, 4582),
#   ahora respaldados por las pruebas en el anfitrión de ventanas.rs (+15).
# 3263 -> 3270: T-111 L2, la Terminal de portix-wm es bash en un pty: TEST 5028 (tamaño por pty y
#   SIGWINCH) y 5029 (OPOST|ONLCR), y las 3 comprobaciones de la terminal /bin/sh -c pasan a 8 (bash
#   en el pty, rc, stty size, la q, la flecha arriba, nano guarda, cierre y SIGHUP) (+7).
# 3270 -> 3278: T-111 L3, /dev/recovery y las filas del menú de portix-wm: TEST 5030 (órdenes y
#   salida) y 5031 (sólo root), 3 comprobaciones del WM (la consola abre y ejecuta una orden, el
#   asistente lista y se cancela) y 3 del arranque aparte con un disco vacío (instala, el escritorio
#   responde mientras copia, zona de arranque y e2fsck del disco instalado) (+8).
# 3278 -> 3286: T-112 L1, el escritorio del núcleo se va y la pantalla es la consola de texto: las 12
#   comprobaciones de `test_ui` pasan a 13 de `test_consola`, vuelven los 4 títulos que borró T-105 L6
#   (3181, 4021, 4023, 4024) respaldados por las pruebas en el anfitrión de vt.rs y vt_screen.rs, y
#   3 de la Ayuda, ahora de portix-wm (se abre sola, cerrarla crea la marca, no vuelve a abrirse) (+8).
# 3286 -> 3293: T-112 L2, init abre portix-wm al arrancar: 7 comprobaciones «Escritorio: …» (init lo
#   abre, Ctrl+Alt+F2 lo para y deja la consola, Ctrl+Alt+F1 lo reanuda, la serie sigue en la consola,
#   init lo reabre si muere, tras 3 fallos en un minuto se rinde y avisa, `escritorio` lo reabre) (+7).
# 3293 -> 3295: T-229 L1, teclado `es` con teclas reales (scripts/keyboard_layout_check.py):
#   /proc/sys/portix/keyboard cambia y rechaza un nombre malo, y portix-wm recibe del 8042 teclas
#   muertas, ñ, ¿ y ¡ (+2).
# 3295 -> 3297: T-229 L2, el botón de la barra de portix-wm cambia la distribución y la guarda, e
#   `init --keyboard` (lo que init hace al arrancar) aplica la guardada (+2).
# 3297 -> 3299: T-227, portix-wm pinta con DejaVu Sans Mono en celdas de 8 px y su Terminal
#   guarda y devuelve ñ, ú, ¿, € y la raya (scripts/font_check.py) (+2).
# 3299 -> 3302: T-059, CSPRNG del núcleo (scripts/random_check.py): getrandom, /dev/urandom y
#   /dev/random no se repiten, AT_RANDOM distinto en cada execve y la semilla sale de RDSEED/RDRAND
#   cuando la CPU los tiene (+3).
# 3302 -> 3305: T-058, personalidad por proceso y frontera de ABI (scripts/border_check.py): en
#   watch los dos cruces pasan y se cuentan, en strict dan ENOSYS, una nota más nueva da
#   ENOEXEC, cada cruce deja su aviso en dmesg y /proc/abi los cuenta (+3).


def load_tables():
    """Tablas de reparto del runner sin importarlo (no arrastra QEMU)."""
    with open(TABLES_FILE, encoding="utf-8") as f:
        source = f.read()
    ns = {}
    for name in ("QUICK_SECTIONS", "RING3_SECTIONS", "CHUNKS", "QUICK_CHUNKS"):
        m = re.search(rf"^{name} = ([\[{{].*?^[\]}}])", source, re.S | re.M)
        if not m:
            raise SystemExit(f"no encuentro {name} en {TABLES_FILE}")
        exec(f"{name} = {m.group(1)}", ns)
    return ns


def load_chunks():
    """CHUNKS del runner sin importarlo (no arrastra QEMU ni sus dependencias)."""
    return load_tables()["CHUNKS"]


def check_quick():
    """[2.2.0] Los trozos de la rápida, unidos, son QUICK_SECTIONS sin repetir."""
    t = load_tables()
    union = [p for secc in t["QUICK_CHUNKS"].values() for p in secc]
    missing = sorted(set(t["QUICK_SECTIONS"]) - set(union))
    extra = sorted(set(union) - set(t["QUICK_SECTIONS"]))
    repeated = sorted({p for p in union if union.count(p) > 1})
    for p in missing:
        print(f"[MISSING] la rápida no ejecuta {p!r} en ningún trozo")
    for p in extra:
        print(f"[MISSING] {p!r} está en un trozo de la rápida pero no en QUICK_SECTIONS")
    for p in repeated:
        print(f"[MISSING] {p!r} está en varios trozos de la rápida")
    ok = not (missing or extra or repeated)
    print(f"[{'PASS' if ok else 'FAIL'}] rápida: {len(union)} secciones en {len(t['QUICK_CHUNKS'])} trozos")
    return ok


def runner_sections():
    source = suite_source()
    return sorted(set(re.findall(r'print\(f?"\\n\[\*\] Validating ([^"]+)"', source)))


def check_split(chunks):
    orphan = [t for t in runner_sections()
                 if not any(p in t.lower() for tr in chunks.values() for p in tr["secciones"])]
    for t in orphan:
        print(f"[MISSING] sección sin trozo: {t}")
    # Un patrón que no casa con ninguna sección es una errata en CHUNKS.
    titles = [t.lower() for t in runner_sections()]
    loose = [(n, p) for n, tr in chunks.items() for p in tr["secciones"] if not any(p in t for t in titles)]
    for n, p in loose:
        print(f"[MISSING] el patrón {p!r} del trozo {n} no casa con ninguna sección")
    dep = [n for n, tr in chunks.items() if tr["dependientes"]]
    if len(dep) != 1:
        print(f"[MISSING] debe haber exactamente un trozo con dependientes (hay {dep})")
    ok = not orphan and not loose and len(dep) == 1
    print(f"[{'PASS' if ok else 'FAIL'}] reparto: {len(titles)} secciones en {len(chunks)} trozos")
    return ok


def aggregate(paths, expected, chunks):
    seen = {}
    result = {}  # nombre -> (ok en todos, trozos donde aparece)
    errors = []
    for path in paths:
        try:
            d = json.load(open(path, encoding="utf-8"))
        except (OSError, ValueError) as exc:
            errors.append(f"{path}: ilegible ({exc})")
            continue
        if d.get("mode") != "chunk" or d.get("chunk") not in chunks:
            errors.append(f"{path}: no es un trozo válido (mode={d.get('mode')!r}, chunk={d.get('chunk')!r})")
            continue
        if d["chunk"] in seen:
            errors.append(f"{path}: el trozo {d['chunk']} ya venía en {seen[d['chunk']]}")
            continue
        seen[d["chunk"]] = path
        for c in d.get("checks", []):
            ok_prev, where = result.get(c["name"], (True, []))
            result[c["name"]] = (ok_prev and bool(c["ok"]), where + [d["chunk"]])
        print(f"  trozo {d['chunk']:<11} {d.get('passing')}/{d.get('total')} ({d.get('skipped')} skipped)")
    missing = sorted(set(chunks) - set(seen))
    if missing:
        errors.append(f"faltan trozos: {', '.join(missing)}")
    failures = sorted(n for n, (ok, _) in result.items() if not ok)
    total = len(result)
    passing = total - len(failures)
    for n in failures[:40]:
        print(f"  ✗ {n}  [{', '.join(result[n][1])}]")
    for e in errors:
        print(f"[ERROR] {e}")
    print(f"  TOTAL: {total} | PASSED: {passing} | FAILED: {len(failures)}  (esperadas: {expected})")
    ok = not errors and not failures and total == expected
    if total != expected and not errors:
        print(f"[ERROR] {total} comprobaciones distintas; la completa tiene {expected}"
              " (¿una sección sin trozo o un trozo que no llegó al final?)")
    print("CERTIFICA: la unión de los trozos equivale a la suite completa" if ok else "NO CERTIFICA")
    return ok


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("results", nargs="*", help="build/results.json de cada trozo")
    ap.add_argument("--expected", type=int, default=EXPECTED)
    ap.add_argument("--coverage", action="store_true", help="sólo comprobar que cada sección tiene trozo")
    a = ap.parse_args()
    chunks = load_chunks()
    ok = check_split(chunks) and check_quick()
    if not a.coverage:
        ok = aggregate(a.results, a.expected, chunks) and ok
    sys.exit(0 if ok else 1)


if __name__ == "__main__":
    main()
