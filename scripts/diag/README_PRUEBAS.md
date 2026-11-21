# Pruebas de Ring 3 sin libc (Hito 2, Fase C)

Binarios mínimos enlazados con `-nostdlib`, escritos para reproducir **un solo
defecto del núcleo** cada uno. Todos se ejecutan dentro de Portix con
`run /root/<nombre>` y se controlan desde el anfitrión con
`scripts/diag/prueba_tuberia.py --binario /root/<nombre> [--comandos "run ..."]`.

| Fuente | Binario | Qué comprueba |
|---|---|---|
| `p_tuberia2.c` | `p_tuberia2` | `pipe()` + fork: lectura bloqueante, lectura en `O_NONBLOCK` y EOF |
| `p_socketpair.c` | `p_socketpair` | `socketpair(AF_UNIX)` + fork + 36 KB por el stdio + EOF + `waitpid` |
| `p_sp_stdio.c` | `p_sp_stdio` | números de fd devueltos por `socketpair`, write/read directos y EOF |
| `p_epoll.c` | `p_epoll` | `epoll_wait` frente a `poll` sobre un socketpair; exige 34.319 bytes, EOF, `waitpid` correcto y estado del hijo 0 en cada caso. Devuelve 1 si cualquiera falla. |
| `p_fionbio.c` | `p_fionbio` | `ioctl(FIONBIO)`, `F_SETFL`, `SOCK_NONBLOCK` y `dup`: `F_GETFL` y lectura vacía con plazo; devuelve 1 si alguno falla. |\n| `p_clone_tid.c` | `p_clone_tid` | `CLONE_CHILD_SETTID`, `CLONE_CHILD_CLEARTID` y `CLONE_PARENT_SETTID` en pila y BSS/COW (7 casos, sin libc); falla si el hijo no nace con su TID. |\n| `p_rwlock_fork.c` | `p_rwlock_fork` | rwlock de glibc y TID de la TCB antes/después de `fork`; reproduce la corrupción de `CLONE_CHILD_SETTID` (PASS tras el arreglo `0c5c1d6`). |\n| `p_oom.c` | `p_oom` | Toca 512 MiB anónimos hasta agotar la RAM; exige muerte por **SIGKILL** con traza `[OOM]` del núcleo (`PROC: exit code=137`), nunca SIGSEGV. Ejecutar con `prueba_tuberia.py --binario /root/p_oom --codigo-esperado 9`; el runner acepta 9 o 137 (=128+SIGKILL) según el camino de terminación. |\n| `p_tuberia3.c` | `p_tuberia3` | Tuberías ANONIMAS rigurosas (7 casos `[T-P3-1..7]`): capacidad + EAGAIN en escritura no bloqueante, integridad de 100 000 B con parciales de 7 B, SIGPIPE (manejador/bloqueada con pendiente/ignorada), `O_NONBLOCK` compartido entre `dup()`/`fork()`, y `FD_CLOEXEC` con exec real (auto-exec `hijo-cloexec`). Referencia Linux: 7/7 PASS. En Portix: 7/7 PASS. |\n| `p_sendto.c` | `p_sendto` | socketpair/sendto riguroso (6 casos `[T-SND-1..6]`): longitud cero con búfer válido y NULL → 0; 256 KiB con conteo exacto de parciales desde el hijo (fork); `MSG_NOSIGNAL` → EPIPE SIN SIGPIPE; sin `MSG_NOSIGNAL` → SIGPIPE+EPIPE; llenar-hasta-EAGAIN con `MSG_DONTWAIT`, drenar y reanudar; `recv(MSG_DONTWAIT)` sobre socket vacío → EAGAIN. Referencia Linux: 6/6 PASS. En Portix: 6/6 PASS (cerró los defectos 13 y 14). |

Compilar (en el anfitrión, sin libc):

```sh
gcc -O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie \
    -o scripts/diag/p_epoll scripts/diag/p_epoll.c
```

Tras una reconstrucción limpia, descargar el SDK al caché regenerable del
anfitrión (usa índices APT de Debian y no instala paquetes en el anfitrión):

```sh
sh scripts/diag/descargar_sdk_host.sh
sh scripts/diag/preparar_imagen.sh /var/tmp/portix_qt.img
```

La preparación genera las fuentes Qt desde `MIN_QT` y recompila las pruebas
a partir de sus fuentes. Esto importa porque `scripts/build.py` **borra**
`build/rootfs-ext2` en cada recompilación y con él todo lo inyectado.

`[T-EP] PASS` sólo certifica ese caso de socketpair; el retorno al prompt por sí
solo no certifica ninguna prueba. La versión inicial de `p_tuberia2` también
necesita corrección: los casos 2 y 3 dejan de leer ante cualquier retorno no
positivo. En la corrida anterior, el caso 2 imprimió `-EAGAIN`; el caso 3 no
imprimió el último retorno, por lo que no se sabe cuál fue. Además, aunque el
comentario llama lento al lector del caso 3, el código no introduce la pausa.
