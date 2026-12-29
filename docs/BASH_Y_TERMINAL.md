# GNU bash, nano y las terminales de Portix

> **Estado:** vigente · **Depende de:** — · **Revisado:** `c60afd4`

Desde v2.0.0 la imagen de disco de Portix trae **GNU bash 5.2.37** y **GNU nano
8.4** de Debian 13 «trixie», sin modificar, y el sistema tiene una terminal
real a pantalla completa para usarlos. Este documento explica cómo se usa, qué
hay dentro de la imagen, cómo se construye y qué límites tiene.

Verificado en QEMU (`-m 512M -smp 2 -vga std`) sobre la imagen `portix.img`. La sesión que midió los paquetes (§3) fue la de `99a44b4`; la terminal y el teclado se revisaron después con T-112 y T-229.

---

## 1. Abrir la terminal

Desde T-112 el núcleo no tiene escritorio propio. Al arrancar, `init` abre el escritorio
`portix-wm`; detrás queda la consola de texto del núcleo. **Ctrl+Alt+F1** pone delante el
escritorio y **Ctrl+Alt+F2** la consola ([`UI.md`](UI.md)). Hay tres maneras de abrir GNU bash:

| Acción | Dónde |
|---|---|
| Botón **PORTIX OS** > **Terminal** | escritorio `portix-wm`: bash en una ventana, sobre un pty |
| `Ctrl+Alt+T` (teclado PS/2) | consola de texto del núcleo: bash a pantalla completa |
| Escribir `run bash` (o `run nano fichero`, `run <programa>`) | consola de texto del núcleo |

En la consola del núcleo, la barra superior recuerda `Portix OS | bash | escribe 'exit' para
volver a la consola`. Al salir (`exit` o `Ctrl+D` en una línea vacía) vuelve la consola con el
prompt.

El prompt es `root@portix:<directorio>#`. La sesión de `Ctrl+Alt+T` empieza en el directorio de la
consola; `cd` lleva a `/root` (`$HOME`).

> La **ISO** (`portix.iso`) lleva la raíz con bash, nano y coreutils y el
> cargador la deja en RAM (BIOS y UEFI). Lo que escribas se pierde al apagar
> salvo que tengas un disco de persistencia (`persistence create N confirm`
> en la consola del núcleo o en la Consola de recuperación del escritorio; ver
> `docs/BOOT.md`). Si la RAM no basta, el sistema arranca en MODO DEGRADADO y la
> consola lo explica. `portix.img`,
> `.vdi` y `.vmdk` guardan los cambios en su propia raíz ext2.

---

## 2. Qué se puede hacer

```text
root@portix:~# portix-help                 # chuleta de Portix
root@portix:~# nano hola.c                 # editor con resaltado de sintaxis
root@portix:~# pkg deb-update              # índice firmado de Debian 13
root@portix:~# pkg deb-add tcc libc6-dev   # compilador C + cabeceras de glibc
root@portix:~# tcc -o hola hola.c && ./hola
hola
```

Todo lo anterior se ejecutó tal cual en la sesión de verificación. Tiempos
medidos con red NAT de QEMU: `pkg deb-update` descarga y verifica unos 13 MB
(InRelease firmado + `Packages.gz`) en menos de 2,5 minutos; `pkg deb-add tcc`
(con `libc6` y `libgcc-s1`) en menos de 3 minutos; `libc6-dev` (6 paquetes)
en menos de 4 minutos. Estos tiempos son de esa sesión; la revisión de T-150 no los volvió a
medir.

### Atajos de nano

`Ctrl+O` y `Enter` guardan, `Ctrl+X` sale, `Ctrl+K`/`Ctrl+U` cortan y pegan
líneas, `Ctrl+W` busca. Las flechas, Inicio/Fin, RePág/AvPág y Supr funcionan.

### Otros lenguajes y herramientas

`pkg deb-add <paquete>` instala cualquier paquete `amd64` de Debian 13 con sus
dependencias (resolución recursiva, `Size` y SHA-256 comprobados contra el
índice firmado). Probados en la suite o en sondas: `coreutils`, `grep`, `sed`,
`findutils`, `diffutils`, `make`, `python3`, `gcc-14`, `g++-14`, `cmake`,
`meson`, `ninja-build`. Los scripts de mantenedor (`postinst`…) **no** se
ejecutan: Portix lo avisa en cada paquete.

---

## 3. Qué lleva la imagen

`scripts/base_packages.py` (llamado por `build.py`) inyecta en la raíz ext2:

| Paquete Debian 13 | Para qué |
|---|---|
| `bash` 5.2.37-2+b10 | shell (`/bin/bash`, `/bin/rbash`) |
| `nano` 8.4-1+deb13u1 | editor |
| `libc6` 2.41 | glibc y `ld-linux-x86-64.so.2` |
| `libtinfo6`, `libncursesw6`, `ncurses-base` | terminfo (`xterm-256color`) y ncurses |
| `libgcc-s1`, `gcc-14-base` | `libgcc_s.so.1` |
| `coreutils` 9.7, `grep` 3.11, `sed` 4.9, `findutils` 4.10, `diffutils` 3.10, `less` 668 | herramientas GNU de uso diario en `/usr/bin` (desde 2.1.0) |
| `libacl1`, `libattr1`, `libcap2`, `libgmp10`, `libselinux1`, `libpcre2-8-0`, `libssl3t64`, `openssl-provider-legacy`, `libsystemd0`, `libzstd1`, `zlib1g` | bibliotecas que piden esas herramientas |

25 paquetes: unos 16 MB de descarga y unos 61 MB instalados (medido en
`99a44b4`). Además genera:

- `/etc/bash.bashrc` (prompt con colores, `PATH`, alias `portix-help`) y `/etc/profile`.
- `/etc/shells` y la shell de `root` y `user` en `/etc/passwd` a `/bin/bash`.
- Raíz *merged-/usr* (`/lib64`, `/lib/x86_64-linux-gnu` → `/usr/...`).
- Los avisos de licencia `usr/share/doc/<paquete>/copyright` (el resto de
  `doc`, `man`, `info` y `locale` se poda).

Estos paquetes **no** se registran en la base de datos de `pkg`; por eso
`pkg deb-add` puede volver a descargar `libc6` al resolver dependencias (la
reinstala idéntica).

---

## 4. Construcción e integridad

1. `InRelease` de `deb.debian.org` se verifica con `gpgv` contra las claves de
   `userland/etc/deb-keys/` (las mismas que confía `pkg` dentro del sistema).
2. `Packages.xz` se compara con el SHA-256 publicado en el `InRelease`.
3. Cada `.deb` se compara con el SHA-256 del índice antes de extraerse.

La extracción es Python puro (`ar` + `tar`), sin `dpkg`.

| Variable / opción | Efecto |
|---|---|
| `--no-base` | `build.py` no inyecta bash/nano (imagen como la de v1.0.0) |
| `PORTIX_REQUIRE_BASE=1` | si la inyección falla, la construcción falla (si no, sólo avisa) |
| `PORTIX_REQUIRE_SIGNATURE=1` | sin `gpgv` o con firma inválida, error en vez de aviso |
| `PORTIX_CACHE_BASE=<dir>` | caché de `.deb` (por defecto `build/cache-base/`, ignorado por git) |

La CI (`.github/workflows/build.yml`) activa `PORTIX_REQUIRE_BASE=1` y
`PORTIX_REQUIRE_SIGNATURE=1`: ninguna imagen publicada sale sin bash ni con un
índice sin firma válida.

---

## 5. Cómo funciona por dentro

- **Lanzamiento** — `Ctrl+Alt+T` en el bucle principal (`kernel/src/main.rs`)
  llama a `ui::terminal_r3::session`, que busca el programa en `/bin`,
  `/usr/bin` y `/usr/local/bin`, crea el proceso Ring 3 y bloquea la consola
  hasta que termina. La Terminal de `portix-wm` lanza bash en un pty
  (`userland/bin/portix-wm/src/pty_session.rs`).
- **Emulador** — `kernel/src/ui/vt.rs` interpreta la salida de fd 1/2 como
  xterm: CSI de cursor y borrado, regiones de desplazamiento, SGR de
  16/256/24 bits, pantalla alternativa `?1049`, modos `?1`, `?7`, `?25`, y
  responde a DSR/DA. La consola del núcleo (`ui/terminal_r3.rs`) lo pinta en
  una rejilla de celdas 8×16 sobre todo el framebuffer, solo las celdas que
  cambian (`ui/vt_screen.rs`); la Terminal de `portix-wm` usa el mismo
  fichero. `TIOCGWINSZ` devuelve el tamaño real de la rejilla. La salida sigue
  copiándose al puerto serie (la suite la lee).
- **Teclado** — las teclas especiales se traducen a secuencias xterm. La
  disciplina de línea de `kernel/src/syscall/console_input.rs` respeta `termios`: en modo
  canónico hace eco y edición de línea, `ICRNL` sólo se aplica si está activo
  (nano lo desactiva y recibe `CR` para Enter), e `ISIG` convierte `Ctrl+C`,
  `Ctrl+Z` y `Ctrl+\` en señales al grupo de primer plano. El eco de `^C` se
  pinta en el acto aunque el programa no esté leyendo (por ejemplo, `sleep`).
- **Entorno** — `TERM=xterm-256color`, `HOME=/root`, `PATH` con
  `/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin`.

---

## 6. Límites conocidos

- Teclado: distribuciones `us`, `es` y `latam` con teclas muertas, elegidas desde la barra de `portix-wm` y recordadas al reiniciar (T-229).
- La fuente es ASCII de 8×8 escalada a 8×16: los caracteres fuera de ASCII se
  ven como `?`.
- En la consola del núcleo: sin scrollback, pestañas ni ratón; una sola sesión
  a la vez y la consola queda en pausa mientras dura.
- En bash, `ls` y el resto de coreutils son los de GNU (`/usr/bin` va antes
  en el `PATH`). La shell propia (`/bin/sh`) usa el `ls` nativo de `/bin`, que
  no acepta ficheros como argumento, sólo directorios.
- `pkg install`/`pkg update` usan el repositorio de paquetes de Portix que
  sirve el runner de pruebas (`10.0.2.2:8443`); fuera de la suite, usa
  `pkg deb-update` + `pkg deb-add`.
- Mientras bash hace crecer su pila, el núcleo registra en serie una línea
  `[STACK] #PF ... pagina de pila extendida mapeada` por página: es informativo.
