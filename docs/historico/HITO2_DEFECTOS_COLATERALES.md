# Defectos colaterales encontrados durante la Fase C

> **Archivado el 2026-11-28 (T-052). No vigente.** Plan vigente: [`plan/PLAN_MAESTRO.md`](../plan/PLAN_MAESTRO.md). Destino de lo vivo: registro histórico; no tiene nada abierto. El contenido se conserva tal cual; los enlaces se corrigieron para la nueva ruta. Ver [`README.md`](README.md).

> **Estado final (2026-11-28): Hito 2 CERRADO en v2.0.0.** Sonda
> `scripts/sonda_ecosistema_gui_linux.py` 8/8 y recertificación 3860/3860.
> Este documento conserva el registro de trabajo del hito; las menciones a
> pasos «en curso» o pendientes describen el estado de su fecha.

Registro de fallos que no son el cuelgue de CMake pero que estorban al
diagnóstico (y que en un ecosistema real también estorban al usuario). Se
anotan aquí para no perderlos; cada uno lleva el sitio del código y la línea.

## 1. `mkdir` ignora las opciones y toma el primer argumento como ruta

`userland/bin/mkdir/src/main.rs:7-24` sólo lee `argv[1]` y no interpreta
opciones. `mkdir -p /root/mini` crea un directorio llamado **`-p`** en el
directorio actual y no crea `/root/mini`; el comando sale con código 0, así que
el fallo pasa inadvertido.

Efecto en el diagnóstico: el proyecto de prueba quedó sin directorio y CMake
respondió `The source directory "/root/mini" does not exist`, que parece un
fallo de CMake y no del `mkdir`.

Arreglo propuesto: recorrer `argv` como cualquier implementación POSIX
(`-p`, `-m MODO`, `--`), llamar a `mkdir` por cada ruta y no considerar éxito
si alguna falla.

## 2. `curl -o` no crea el directorio destino y pierde el errno

`[CURL-FAIL] no se pudo escribir '/root/mini/CMakeLists.txt' (errno 2)` — es
ENOENT y es correcto en POSIX (el padre no existe), pero el mensaje dice "no se
pudo escribir" y no "no existe el directorio". Además el proceso sigue con
código 1 sin indicar el camino que sí funcionaría.

No es un fallo del núcleo; es un mensaje que induce a error al diagnosticar.

## 3. `/tmp` no admite `mkdir` en el invitado

`/tmp` existe en la imagen (devfs) pero `mkdir /tmp/mini` no crea nada utilizable
para CMake. Todos los proyectos de prueba deben vivir fuera de `/tmp`
(`/root/...`), y las herramientas de diagnóstico no deben asumir lo contrario.

## 4. `pkg deb-add` falla al despachar `g++-14` si falta space en el disco de trabajo

Durante la primera pasada, `[DEB-T] g++-14: 22 KB … (5 ficheros)` y a
continuación `[DEB] cache sin .deb`: el paquete se marcó como despachado sin
extraer. Con el disco de pruebas de 2 GiB y 64 MB de FAT de arranque la
instalación completa (cmake + ninja + g++) sí cabe; la diferencia es que el
primero corría con la imagen de 72 MB del build por defecto.

## 5. Matar QEMU corrompe la imagen de trabajo

Si se mata QEMU mientras el invitado escribe (paquetes, ext2), la copia privada
queda incoherente y ya no arranca (`boot PID1: False`). **Nunca matar QEMU**: el
runner debe cerrar con `close()` y la sonda debe hacer `sync` dentro del invitado
antes. Se comprobó dos veces.

## 6. `PortixHeadlessRunner` no libera el puerto 18443 al ser matado

Un proceso abandonado impide arrancar la siguiente pasada
(`Could not set up host forwarding rule`). Antes de lanzar una sonda hay que
comprobar que no queda ningún `qemu-system` ni `diag_cmake_autogen.py`.

## 7. La descarga de un .deb grande se atasca en TCP dentro del invitado

Con el SDK completo, `pkg deb-add qt6-base-dev ...` se queda sin avanzar tras
decenas de MB: el registro del invitado termina en

```
[TCP-OOO] hueco de 38880 bytes: segmento fuera de orden guardado ...
[TCP-SACK] hueco cerrado: 1440 bytes fusionados desde la cola fuera de orden
```

y no vuelve a pedir nada (la traza del buzón del socket,
`/home/user/diag_http_socket.log`, confirma que el anfitrión ya entregó el
fichero pedido y que no hay otra petición en curso). Es decir: no es el búfer del
socket, es la pila TCP del invitado la que deja de cerrar el hueco.

Lo que ya se descartó (medido, no supuesto):

- **No es el búfer del socket del anfitrión**: la traza
  (`docs/evidencias/hito2-fase-c/tcp_atasco_buzon_2026-11-19.log`) muestra que el
  fichero pedido se entregó completo y que no queda ninguna petición en vuelo.
- **No es un corte de la conexión**: el invitado no imprime
  `[TCP] conexion abortada` ni `[TCP] datos retransmitidos por RTO` durante los
  20+ minutos de silencio. Con datos sin confirmar, el temporizador de
  retransmisión (`tcp_timer`, invocado desde `net::poll()`) debería dispararse:
  si no lo hace, o no queda nada pendiente de confirmar —y el atasco está en el
  consumidor— o `net::poll()` ha dejado de ejecutarse en ese camino.
- **No es el disco**: el `pkg` anterior en la misma sesión terminó y sincronizó.

Experimento siguiente (barato y decisivo): tras un atasco, lanzar un segundo
`pkg deb-add` corto en la MISMA sesión. Si la descarga nueva funciona, el estado
roto es por conexión (cola de retransmisión o ranura de conexión sin liberar); si
tampoco arranca, el atasco es de la pila de red completa.

No bloquea el diagnóstico del cuelgue de CMake —la configuración ya se completó
una vez con Qt6 y llegó al paso que importa—, pero sí impide repetir la
instalación completa sin caché. Mitigación actual: `build/cache-pkgs` guarda los
`.deb` ya descargados, y las pruebas que no necesitan Qt6 se hacen con el
proyecto mínimo.

## 8. `moc`/AUTOMOC: `moc_predefs.h` se pide como `SRC:/build/...` (ruta incompleta)

Con Qt6 ya instalado y AUTOMOC disparado, el primer paso del autogen falla:

```
#d<built-in>: fatal error: when writing output to : Resource temporarily unavailable
The content generation command for "SRC:/build/miniqt_autogen/moc_predefs.h" failed.
```

La ruta que CMake pide es `/build/miniqt_autogen/moc_predefs.h`, no
`/root/miniqt/build/...`: se ha perdido el prefijo. `SRC:` es la marca de CMake
para rutas relativas a la fuente, así que alguna utilidad del SDK está
devolviendo una ruta relativa/incompleta (sospechosos: `getcwd`, `realpath` o el
`pwd` de `sh` cuando el camino es largo). Hay que reproducirlo aislado:

```
run /bin/sh -c 'pwd'          # ¿devuelve la ruta completa?
run /usr/bin/realpath .       # ¿idem?
```

## 9. Ficheros que `curl` escribe y CMake no ve

`curl` informa «Archivo descargado guardado exitosamente en
'/root/miniqt/ventana.cpp' (89 bytes)» y, en la misma sesión, `cmake` responde
`Cannot find source file: ventana.cpp` al configurar ese mismo directorio. Con
los ficheros inyectados desde el anfitrión en la ext2 el build funciona, así que
el sospechoso es la coherencia lectura-tras-escritura del VFS (caché de
directorio o `stat` posterior a `open(O_CREAT)`).

No se ha podido aislar todavía porque la sonda no imprime el resultado de `ls`
en ese directorio; siguiente paso: `run /bin/ls -l /root/miniqt` justo después
del `curl`, en la misma sesión.

## 10. AUTOMOC atascado — RESUELTO: `CLONE_CHILD_SETTID` escribía en el padre

**Estado: cerrado (2026-11-20).** La causa raíz del atasco de AUTOMOC fue
`sys_clone` no-hilo: escribía el TID del hijo en la TCB del **padre** (en vez de
en el hijo, antes de publicarlo) y no registraba `CLONE_CHILD_CLEARTID`. La TID
TLS de glibc quedaba corrupta tras `fork`/`posix_spawn` y los rwlock de libuv
(que usa `cmake -E cmake_autogen`) se quedaban con contadores negativos y
bloqueados para siempre. Reproducción: `p_clone_tid` (falló 3/4 antes; 7/7
después) y `p_rwlock_fork` (`readers=0xfffffffb` antes; PASS después). Commits:
`95cdea8`, `0c5c1d6`. Cierre demostrado con ejecución real: `[MINIQT-AUTOMOC-OK]`
(moc dentro del build final, compilación, enlace y ejecución del binario con
señal emitida), evidencias `miniqt_automoc_ok_j1.log` y corrida `-j2` equivalente.

El diagnóstico original se conserva abajo como histórico.

--- Histórico (causa aún no identificada) ---

La última reproducción configuró el proyecto Qt, pero Ninja no terminó el
build AUTOMOC. El vigilante produjo, entre otras, esta instantánea:

```
proc: 1B nr=0,0 57R nr=271,3 58B nr=59,14 59R nr=202,202 60B nr=202,202
```

El campo `nr` es únicamente la **última syscall observada** y no prueba que el
proceso siga ejecutándola cuando aparece el volcado. `271` es `ppoll`; `202` es
`futex` (no `epoll_pwait`, que es `281`). En otra instantánea el 59 sí mostró
281. PID 58 nació de un `fork` de Ninja, ejecutó `/bin/sh` y creó el proceso
59, que ejecutó CMake; no está demostrado que 58 sea un hilo de CMake.

Los últimos marcadores `[EXEC-F]` pertenecen al PID 62, y más tarde el serial
muestra que ese proceso terminó con código 0. El marcador de liberación del mm
se imprime **antes** de `drop(exec_transaccion)` y no certifica la vuelta a
Ring 3 del PID sospechoso. La afirmación anterior de que `execve` estaba
comprobado como causa raíz se retira.

### Qué se observó realmente en las pruebas

| Prueba | Observación | Alcance |
|---|---|---|
| `p_tuberia2`, caso 1 | 36.717 B, EOF, hijo 0 | Una transmisión bloqueante salió bien. Los casos 2 y 3 dieron `read=-EAGAIN` y el hijo murió por SIGPIPE: el lector de la sonda cerró al recibir EAGAIN; no son una prueba válida de fallo ni de éxito. |
| `p_socketpair` | 34.319 B, EOF, hijo 0 | Un caso de `fork` + `dup2` salió bien; no cubre todos los estados. |
| `p_sp_stdio` | write/read directos, EOF y `dup2` correctos | Descarta números de fd incorrectos en ese caso aislado. |
| `p_epoll`, pasada anterior | ambos casos 0 B, estado de hijo 768 (salida 3) | **Inválida para descartar epoll/poll**. Fue ejecutada con un cambio de `socketpair` que se revirtió. El programa también salía 0 aunque fallaran sus hijos. |
| `p_epoll`, repetición corregida | 34.319 B, EOF y estado 0 tanto con epoll como con poll | PASS para ese caso concreto en Linux y en Portix; no descarta todos los usos de epoll de CMake. Evidencia: `epoll_poll_reanudacion.log`. |
| salida de `c++ -dM -E` | se observó EAGAIN al llenar el socketpair | Hay un parche experimental para escrituras bloqueantes; requiere regresiones y una nueva ejecución completa. |

Los dos conductos de `socketpair` nacen con los contadores que representan sus
extremos existentes; `fd_alloc` no hace otra retención. Descontar las cuatro
referencias inmediatamente tras `pipe_alloc` destruyó los conductos y fue
revertido. No repetir ese cambio sin un modelo de referencias demostrado.

### Siguiente diagnóstico

Repetir `p_epoll` con criterios de éxito efectivos, en el kernel que no tiene el
cambio revertido; comprobar por PID el estado real de espera y los fds abiertos,
y sólo entonces formular y probar la causa raíz. Mantener `[EXEC-F]`,
`[ATASCO]` y demás instrumentación identificada como temporal y retirarla antes
del cierre de la fase. Nunca declarar éxito por volver al prompt.

## 11. `FIONBIO` finge activar el modo no bloqueante

**Reproducido; posible relación con AUTOMOC, aún sin demostrar causalidad.**
`sys_ioctl(FIONBIO)` valida el puntero y devuelve 0 sin modificar el descriptor.
En el SDK reconstruido, CMake 3.31.6 usa `libuv1t64` 1.50.0; en Linux,
`uv__nonblock` utiliza `ioctl(FIONBIO)` y `uv__process_open_stream` lo llama
para el extremo de lectura del socketpair del hijo. Por tanto, una biblioteca
puede creer que el descriptor es no bloqueante y quedarse bloqueada al vaciarlo.
Fuentes del código de esa versión: `libuv` [`internal.h`](https://github.com/libuv/libuv/blob/v1.50.0/src/unix/internal.h),
[`core.c`](https://github.com/libuv/libuv/blob/v1.50.0/src/unix/core.c) y
[`process.c`](https://github.com/libuv/libuv/blob/v1.50.0/src/unix/process.c).

Nueva sonda `scripts/diag/p_fionbio.c`: en Linux pasan sus cuatro casos. Con el
kernel previo, dentro de Portix, ioctl informa éxito pero la lectura vacía
bloquea; `F_SETFL` sí hace que la lectura devuelva EAGAIN, aunque `F_GETFL`
omite el bit; `SOCK_NONBLOCK` se ignora; y el caso `dup` también falla.
La sonda limita cada lectura en un hijo y termina con código 1 al fallar.
Evidencia: `docs/evidencias/hito2-fase-c/fionbio_antes.log`.

**Estado: cerrado (2026-11-20).** Aplicado modo no bloqueante a socketpair y
tuberías anónimas, preservación de los bits de `F_SETFD` y `O_NONBLOCK`
compartido por extremo de pipe (commits `95cdea8` y anteriores). Tras el
arreglo, `p_fionbio` PASS (F_GETFL=2050, lectura -11, SOCK_NONBLOCK y dup -11),
`p_epoll` A/B PASS, `p_socketpair` y `p_sp_stdio` código 0.

## 12. Agotamiento de memoria terminaba en SIGSEGV falso (cc1plus «internal compiler error»)

**Estado: cerrado en semántica (2026-11-20); capacidad `-j2` sigue en el límite.**

Al compilar el proyecto MiniQt con dos trabajos de Ninja en paralelo, los dos
`cc1plus` consumieron hasta el último marco (`marcos_libres=0/109782`) y
murieron con «internal compiler error: Segmentation fault». La traza lo
confirmaba:

```
[SIG#1] SIGSEGV entregado a manejador de usuario PID=143 (page_fault)
        RIP=0x1515CAE CR2=0x3000074AF000 EC=0x6 PTE=0x8030000000000406
PROC: exit PID=144 ... code=11 marcos_libres=0/109782 pico=109782
```

El PTE (`0x8030…0406`) era una reserva **perezosa RW legítima**
(`DEMAND_PAGING_FLAG`, prot RW): el acceso era válido y sólo falló la
asignación del marco. Un SIGSEGV sobre memoria válida es mentira: gcc lo
interpreta como bug interno y el diagnóstico apunta al compilador, no al
núcleo. Linux hace OOM-kill («Killed signal terminated program cc1plus»).

**Arreglo (commit `2ee2a54`)**: `ASIGNACION_DENEGADA_TOTAL` cuenta las
asignaciones denegadas; el manejador de #PF toma una instantánea bajo el
cerrojo grande y, si el contador avanza durante un fallo con todas las vías
legítimas agotadas, termina al proceso con **SIGKILL** y una traza `[OOM]`, no
con SIGSEGV. Validado con ejecución real (`p_oom`, commit `3897bd8`):
la sonda tocó 448 MiB hasta `libres=0` y recibió

```
[OOM] #PF CR2=0x000030001D199000 EC=0x6 PID=2 '/root/p_oom'
      acceso valido sin marcos: SIGKILL (OOM) libres=0
```

quedando muerta por SIGKILL (`PROC: exit code=137` = 128+SIGKILL). Evidencia:
`docs/evidencias/hito2-fase-c/oom_sigkill_validacion.log`.

Límites conocidos (abiertos): (a) no hay reclamación ni swap real (el
`SwapManager` sólo tiene 1024 slots en el heap y `swap_page_out` no tiene
llamadores; `zswap` es un stub de contadores), así que la capacidad máxima no
cambia — con `-j2` el build de MiniQt está en el límite y pasó en las dos
corridas posteriores, pero puede volver a agotarse; (b) la víctima del OOM es
el proceso que falla, no el mayor consumidor; (c) las denegaciones del montículo
del núcleo en `map_page` (tablas de páginas) no cuentan para la rama OOM.

## 13. `sendto` sobre socketpair no cumplía POSIX (longitud 0, SIGPIPE, no bloqueo, parciales)

**Estado: CERRADO** (sonda `p_sendto`, 6/6 PASS en Linux y Portix).

Descubierto con la sonda rigurosa `scripts/diag/p_sendto.c` (casos
`[T-SND-1..6]`, ejecución real en Portix). `sys_sendto` (syscall 44) tenía
cuatro desviaciones frente a Linux `send(2)`/`sendto(2)` y frente a su propia
`sys_write` sobre socketpair:

1. **`len == 0` devolvía -14 (-EFAULT)** aunque el puntero fuese NULL, cuando
   POSIX dice que una operación de longitud cero es válida y devuelve 0.
2. **Los flags se ignoraban** (`_flags`): sin lectores devolvía -32 (-EPIPE)
   **sin levantar SIGPIPE**, y `MSG_NOSIGNAL` (0x4000) no existía. `T-SND-4`
   observó `sendto=-1 errno=32 sigpipe=0` (esperado: señal entregada).
3. **`MSG_DONTWAIT`/`O_NONBLOCK` no se respetaban**: el llenado con envíos no
   bloqueantes se atascaba en la espera de espacio (plazo de 10 min) y la
   sonda entera colgaba (`[ATASCO]` mostraba el proceso en `nr=44`).
4. **La cuenta de escritos era por trozo de 128 B** (`escrito += trozo` sólo
   al completarse): los parciales se perdían y los bytes ya metidos en la
   tubería se reescribirían al reintentar (enviados=4024 por llamadas de
   3000 B). `T-SND-2` exige conteo exacto.

**Arreglo**: se replicó la semántica de `sys_write` (PipeWrite) en la rama
SocketPairEnd de `sys_sendto`: cuenta por byte real, `MSG_NOSIGNAL` suprime la
señal pero no el EPIPE, `MSG_DONTWAIT`/`O_NONBLOCK` → cuenta corta o -11, la
espera de espacio se interrumpe con señal pendiente, y `len == 0` → 0.

## 14. `read`/`recv` en el hijo de un `fork` devolvían -EFAULT (páginas COW)

**Estado: CERRADO** (caso `[T-SND-2]` de `p_sendto`: 262 144 B exactos).

`copy_to_user` exige `is_user_range_writable`, que rechazaba toda página
**COW** (sólo lectura + `COW_FLAG`): cualquier transferencia del núcleo hacia
la memoria de un hijo recién bifurcado (read, recv, marco de señal, getcwd…)
fallaba con -EFAULT aunque la página era perfectamente escribible. En
usuario el mismo acceso funciona: el #PF rompe la COW. Por eso las sondas
monoproceso (T-P3-2 con `read`) pasaban y el hijo de `p_sendto` (`recv`)
recibía `err=14` con `total=0` nada más nacer.

**Arreglo** (`kernel/src/mem/paging.rs`): `is_user_range_writable` resuelve la
COW con `handle_cow_fault` antes de validar — exactamente lo que hace el #PF
de usuario — en lugar de rechazar la página. Efecto colateral sano: la
entrega de señales a hijos de fork (marco sobre la pila COW) también se
arregló.

## 15. Auto-deadlock del cerrojo de `futex::TABLA` con el temporizador

**Estado: CERRADO** (`lock_irqsave` en las 8 adquisiciones de TABLA).

Síntoma en la regresión 503/87: el invitado se callaba de golpe (series de
`sin_bytes=1503 s`), con reintentos de «la orden llego corrupta» y fallos en
racimos de fork/exec/waitpid. Inspección en vivo por QMP sobre el sistema
congelado:

```
CPU0: RIP=ffffffff8030f112  lock cmpxchgb  →  futex::destrabar_sin_plazo
      cadenas: schedule_tick → wake_blocked → destrabar_sin_plazo
CPU1: ap_bucle_ocioso (HLT) — ociosa, sin ser la culpable
```

CPU0 giraba para tomar el cerrojo de `static TABLA: Spinlock<[Esperador;128]>`
(0xffffffff805d3f10) **que ya estaba tomado por el propio hilo interrumpido**:
una syscall futex en contexto de proceso adquiría `TABLA.lock()` (sin apagar
interrupciones), el tic del PIT interrumpía en mitad de la sección crítica y
`schedule_tick → wake_blocked → destrabar_sin_plazo` intentaba el mismo
cerrojo con IF=0 → nadie podía soltarlo jamás. Es el mismo veneno que
`poner_listo` ya evitaba para `PROCESS_TABLE` con `try_lock`, pero para TABLA
no había protección.

**Arreglo**: las 8 adquisiciones de `TABLA` en `kernel/src/syscall/futex.rs`
usan ahora `lock_irqsave()`. Posible explicación de atascos previos
intermitentes (incluido el AUTOMOC de CMake con dos CPUs en `hlt`).
## Ampliación 2026-11-21 (triaje de la pasada 1 de regresión: 90 fallos)

### 16. `run_interactive_verification` desincronizado del formato de `abslot` del WM (83 fallos en cascada)
- **Evidencia**: `regresion_p1b.log`, sección "Desktop Window Manager" — `test_ui` falla;
  instrumentación (`[TEST-UI] fallo en el paso N`) → **paso 80, determinista**.
- **Causa**: el paso 80 esperaba las etiquetas `[AB-SLOT]`/`[A/B HEALTH]` del `abslot` ANTIGUO;
  el commit `5f0387d` (T-009) reescribió el `abslot` del terminal del WM para leer el estado
  del disco (`texto_estado()`, etiquetas `[A/B] origen del estado`/`[A/B] slot activo`) sin
  actualizar la verificación. Los 83 fallos del bloque "Window Manager:" repetían `test_ui` por
  patrón de sus propias salidas → cascada.
- **Corrección**: paso 80 actualizado al formato real del terminal del WM. El `abslot` del
  terminal del NÚCLEO conserva las etiquetas antiguas y su test (`[AB-SLOT] Slot Activo`) pasa.
- **Lección**: un refactor de salida legible que no actualiza a sus consumidores (aquí la
  verificación interna) genera decenas de fallos aparentemente independientes.

### 17. `test_posix` TEST 44 esperaba semántica de libc en el syscall crudo `getcwd`
- **Evidencia**: `[TEST 44] chdir(/) failed: res=0 get_res=2 byte0=47` (retorno=2=longitud "/\0",
  búfer correcto).
- **Causa**: TEST 44 exigía que `sys_getcwd` devolviera el PUNTERO del búfer (semántica del
  wrapper de libc); el syscall crudo de Linux devuelve la LONGITUD con NUL, y Portix lo devuelve
  así a propósito ([HITO2]: glibc/cmake abortaban con el retorno-puntero).
- **Corrección**: TEST 44 verifica ahora el contrato del syscall crudo (`get_res == 2` para "/").
- **Lección**: al testear syscalls crudos, verificar contra la ABI del syscall, no contra la
  semántica del envoltorio de libc.

### 18. `calc_rust eval` sólo evaluaba `argv[2]` (falso FAIL del runner)
- **Evidencia**: `calc_rust eval "2 * 3" 7 - 4` = 6 (ignoraba el resto); Linux = 9.
- **Causa**: `main.rs` pasaba sólo `argv[2]` al evaluador; el runner invoca `eval` con la
  expresión partida en varias palabras. Corrección: `join(argv[2..])`. NO era defecto del kernel.

### 19. `pkg diff` no listaba las líneas canónicas "(ya existía)" que él mismo consumía
- **Evidencia**: salida sin las 3 líneas que el runner espera. El paquete las CONTIENE
  (`dpkg-deb -x` las extrae) pero `diff` no las imprimía (seguía de largo en el desplazamiento).
- **Corrección**: `deb.rs` imprimiendo las líneas canónicas del recorrido. NO era defecto del kernel.

### 20. L2 (e2fsck/debugfs) y T-001 fallaron por DISCO LLENO del anfitrión
- **Evidencia**: `excepcion [Errno 28] No space left on device` al copiar la imagen de prueba
  (`build/dist/pruebas/run/*.img` acumuladas, 4.1 GB).
- **Corrección operativa**: borrar las imágenes de prueba entre pasadas. NO es defecto del sistema.

## Triage 2026-11-21 (petición del usuario): estado de los defectos 1-9 y /bin/dbg

### 1. `mkdir` ignora las opciones — **RESUELTO**
`userland/bin/mkdir/src/main.rs` reescrito: interpreta `-p`, `-m MODO` (pegado o
como argumento, octal) y `--`, acepta varias rutas, `-p` crea padres tolerando
EEXIST y no da éxito si alguna ruta falla. Compatibilidad: sin operandos crea
`testdir` (la prueba ELF `run mkdir` espera "creado con exito"). Verificado en
invitado: `mkdir -p /root/miniqt`, `mkdir /tmp/mini`, `mkdir -p /tmp/a/b` → rc 0
y `ls` los ve.

### 2. `curl -o` pierde el diagnóstico de ENOENT — **RESUELTO**
Ahora distingue ENOENT ("el directorio destino no existe (ENOENT); creelo antes
con mkdir -p") del resto de errores de escritura.

### 3. `/tmp` no admite `mkdir` — **CERRADO (no reproducible)**
En el estado actual `/tmp` acepta `mkdir`, `mkdir -p` (con padres) y `ls` ve los
entradas de forma persistente (`mini/  a/`, `a/ → b/`). El trabajo VFS/ramfs del
Hito 2 lo cerró de facto; la regla "los proyectos viven fuera de /tmp" queda como
preferencia de diagnóstico, no como limitación.

### 4. `pkg` "despacha sin extraer" sin espacio — **CERRADO (reinterpretado)**
El síntoma leído era un falso: `g++-14` de Debian es un METAPAQUETE (22 KB,
5 ficheros es su contenido completo) y "[DEB] cache sin .deb" es el mensaje
normal de limpieza de caché al terminar, no un error. El fallo real de aquella
pasada era instalar sobre la imagen de 72 MB (disco equivocado). En el código
actual la marca de instalado sólo se escribe tras la extracción correcta, la
extracción captura ENOSPC en `desp.error` y `[T-021]` verifica el espacio del
plan completo ANTES de descargar nada.

### 5. Matar QEMU corrompe la imagen — **MITIGADO (límite documentado)**
El runner ya cerraba con `terminate`→`wait`→`kill` y sincroniza el ext2 tras
cada `run`. Se añadió además: SIGTERM/SIGHUP convierten en SystemExit para que
`ejecutar_con_limpieza` cierre QEMU ordenadamente, `atexit` como red, y el
arranque retira QEMU huérfanos del arnés (ver 6). **Límite**: SIGKILL al runner
durante una escritura del invitado puede dejar la copia privada incoherente
(ningún proceso puede interceptarlo); la copia privada por pasada ya protege la
imagen de trabajo.

### 6. El runner no libera el puerto 18443 — **RESUELTO**
Además de la limpieza por señales (5), `start_qemu` detecta el puerto 18443
ocupado y retira los QEMU que lleven la marca exacta del arnés
(`hostfwd=tcp:127.0.0.1:18443-10.0.2.15:8443`), imprimiendo qué retiró; si el
ocupante es ajeno al arnés, avisa sin tocarlo (política: jamás matar procesos
ajenos).

### 7. Atasco TCP con .deb grandes — **DIAGNÓSTICO EN CURSO**
Hipótesis refinada tras leer la pila: la actualización de ventana tras leer
(`tcp.rs`, recv) sólo se envía al cruzar `TCP_MSS` con bytes "sin escalar"
(`antes < TCP_MSS && despues >= TCP_MSS`) mientras `adv_bytes()` devuelve bytes
escalados (window scaling): en conexiones escaladas el umbral puede no
dispararse nunca y el emisor queda en ventana cero. Pistas para el experimento:
contadores `RX_WND_STATS` (st.0 = anuncios de ventana cero, st.1 = actualizaciones
enviadas). **Experimento decisivo lanzado**: `pkg deb-add qt6-base-dev` hasta el
atasco y, en la MISMA sesión, `pkg deb-add hello`: si el segundo funciona el
estado roto es por conexión (cola de retransmisión/ranura); si no, la pila entera
(`net::poll`/temporizador).

### 8. `moc_predefs` con ruta perdida (`SRC:/build/...`) — **RESUELTO (causa raíz)**
El terminal del núcleo mantiene su PROPIO cwd ("`/home/user`", estado de la
consola) y los procesos que lanza con `run` heredaban el `proc.cwd` por defecto
("/"): `getcwd`/`realpath` devolvían "/" y las rutas relativas de cmake/moc se
resolvían contra la raíz → `/build/miniqt_autogen/moc_predefs.h`. Fix:
`try_run_binary` transfiere `t.cwd`/`t.cwd_len` al proceso hijo
(`process::with_process_mut`, nuevo). Verificado: `sh -c pwd` y `realpath .`
devuelven `/home/user`. (TEST 44 no lo veía porque `chdir` sí sincronizaba.)

### 9. Ficheros de `curl` invisibles para CMake — **CERRADO (era el defecto 8)**
La coherencia lectura-tras-escritura del VFS es correcta: tras `curl -o
/root/miniqt/ventana.cpp`, `ls /root/miniqt` lista el fichero inmediatamente.
El "Cannot find source file" de CMake era el cwd roto (defecto 8) buscando en el
directorio equivocado. Se añade además que `/bin/ls` no interpretaba opciones
(`ls -l /tmp` listaba un directorio llamado "-l"): corregido, acepta opciones
(`-l`, `-a`, ...) y las ignora, y el error de listado ahora incluye el errno.

### `/bin/dbg` intermitente bajo carga — **NO REPRODUCIDO (en observación)**
T-048 (causa conocida: `sys_exit` en vez de `exit_group`) está cerrado. Las tres
pasadas certificadas de esta sesión (pre-reset + R1 + R2) tienen los tests de
dbg en verde (Debugger Identity, DR0-DR7, TEST 3007). Se mantiene como punto de
vigilancia sin causa raíz abierta.

**Resultado del experimento (2026-11-21): NO reproducido en esta pasada.**
`pkg deb-add qt6-base-dev` completo bajó e instaló en 960 s sin atasco, y el
segundo `pkg deb-add hello` en la MISMA sesión terminó en 12 s (`[DEB-OK]`). El
atasco sigue siendo **intermitente**: cuando ocurre, el discriminador (segundo
pkg tras el silencio) decidirá si es estado por conexión o pila entera. El
experimento queda como herramienta reutilizable en
`scripts/diag/experimento_tcp_defecto7.py` (y `scripts/diag/sonda_comandos_full.py`
imprime la salida completa de comandos `run` para diagnósticos). Pista vigente a
comprobar en la próxima reproducción: contadores `RX_WND_STATS` y el umbral de
actualización de ventana (`antes < TCP_MSS`) frente a ventanas escaladas.

**Certificación posterior al triaje (2026-11-21): 3857/3857/0 × 2 consecutivas**
(cwd heredado + mkdir/curl/ls + runner endurecido + pines de versiones Debian
relajados a regex `regex=True` validadas contra líneas reales). Nota de proceso:
el primer intento de certificación amaneció con 8 fallos de red falsos: un
servidor `python3 -m http.server 8000` de las sondas seguía vivo y robaba el
puerto 8000 al servidor de la suite; y T-004/T-004c fallaron por la deriva
upstream de Debian (libc6 u4→u5, base-files u7→u8, publicadas ese mismo día) —
las expectativas ya no pinnean versiones exactas salvo donde la versión ES la
afirmación (hello_2.10-5). Lección: matar los servidores de sonda al terminar y
no fijar versiones de Debian en las expectativas.
