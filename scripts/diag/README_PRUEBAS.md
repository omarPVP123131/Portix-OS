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
| `p_epoll.c` | `p_epoll` | `epoll_wait` frente a `poll` sobre la misma tubería |

Compilar (en el anfitrión, sin libc):

```sh
gcc -O2 -nostdlib -static -fno-builtin -fno-stack-protector -no-pie \
    -o scripts/diag/p_epoll scripts/diag/p_epoll.c
```

Inyectar en la imagen de trabajo (junto con el SDK y el proyecto Qt6):

```sh
sh scripts/diag/preparar_imagen.sh /var/tmp/portix_qt.img
```

`preparar_imagen.sh` existe porque `scripts/build.py` **borra**
`build/rootfs-ext2` en cada recompilación y con él todo lo inyectado.
