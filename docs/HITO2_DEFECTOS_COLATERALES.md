# Defectos colaterales encontrados durante la Fase C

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

## 10. `execve` no vuelve a Ring 3 cuando lo llama un proceso multihilo (cmake)

**Estado: acotado, con marcadores en el núcleo, pendiente de causa raíz.**

El autogen de AUTOMOC se atasca así (instantánea del vigilante `[ATASCO]`):

```
proc: 1B 57R(nr=271 ppoll) 58B(nr=59 execve) 59R(nr=202 epoll_pwait) 60B(nr=202) | tub: 0/1/4 1/1/1
```

* `57` es ninja esperando en `ppoll` a que cmake termine.
* `59` es cmake girando en `epoll_pwait` esperando EOF de su hijo.
* `58` es un **hilo de cmake** que lleva minutos dentro de `execve` (nr=59).

Marcadores `[EXEC-F]` añadidos a `sys_execve` (temporales, retirar antes del
commit final). Con ellos, el último marcador que aparece es:

```
[EXEC-F] cr3 cambiado y mm viejo liberado
```

Es decir: `execve` **completa** todas sus fases (hilos, segmentos, pila,
argumentos, cambio de CR3, liberación del mm viejo y `drop` de la transacción)
y devuelve `SyscallResult(0, 0)`, pero el proceso no llega a ejecutar la primera
instrucción de la imagen nueva: no aparece `[R3] enter PID=…` para el PID
reencarnado ni ningún `PROC: create` posterior.

Qué se ha descartado por el camino (cada uno con su prueba en
`docs/evidencias/hito2-fase-c/`):

| Hipótesis | Prueba | Resultado |
|---|---|---|
| Tubería anónima llena devuelve EAGAIN al escritor | `p_tuberia2` | descartado: 36.717 B, hijo 0 |
| socketpair + fork no ve EOF | `p_socketpair` | descartado: 34.319 B, EOF, hijo 0 |
| `socketpair` entrega mal los números de fd | `p_sp_stdio` | descartado: write/read directos y EOF correctos |
| `epoll_wait` no marca una tubería con datos | `p_epoll` | descartado: casos epoll y poll idénticos |
| escritura bloqueante por socketpair devolvía EAGAIN sin mirar `O_NONBLOCK` | `miniqt4` (EAGAIN real de `c++ -dM -E`) | **corregido** (`sys_write` de `SocketPairEnd` ahora espera o devuelve EAGAIN sólo si el fd es no bloqueante) |

**Ojo con una trampa**: los contadores sintéticos de `pipe_alloc()` (readers=1,
writers=1 en el momento de crearla) hicieron pensar que sobraba una referencia
en `socketpair`. Quitarla rompió el caso (escritor y lector en la misma
tubería). Se revirtió y se documenta aquí para no repetirlo.

Siguiente paso para el defecto 10: comprobar si el problema está en la vuelta a
Ring 3 del proceso reencarnado (frame `iretq` de `sys_execve`) o en que la CPU
que lo reanuda se queda en `hlt`. Los marcadores ya están puestos justo antes
del `return`; falta un marcador en el retorno a usuario (en el despachador, tras
`syscall_has_no_user_return`) y en la conmutación de contexto.
