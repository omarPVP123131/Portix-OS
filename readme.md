# Portix OS

![Versión](https://img.shields.io/badge/versión-v2.1.1-blue)
![Licencia](https://img.shields.io/badge/licencia-GPL--3.0-green)
![Estado](https://img.shields.io/badge/estado-experimental-orange)
![Arquitectura](https://img.shields.io/badge/arquitectura-x86__64-lightgrey)

Sistema operativo para x86-64 escrito desde cero en Rust `no_std`. No deriva de Linux ni de BSD:
tiene cargador, núcleo y espacio de usuario propios. Ejecuta programas de Linux sin modificar
(GNU bash, nano, gcc, Qt6, GTK4, SDL2, Java) mediante una capa que traduce la ABI de Linux.

**Autor:** Omar Palomares Velasco · **Versión publicada:** v2.1.1 (experimental) · **En desarrollo:** 2.2.0 (preversión 2.2.0-alpha.2)

## Hacia dónde va

> **Ningún programa, con o sin privilegios, puede detener el núcleo ni tocar memoria que no sea
> suya. Un error es un código de error o la muerte de ese proceso, nunca una pantalla roja.**

Esa es la promesa. **Hoy todavía no se cumple.** Cumplirla es el trabajo de las etapas A–C del
[plan maestro](docs/plan/PLAN_MAESTRO.md). Portix será compatible con Linux sin ser una copia de él.
Por dentro tiene su propio diseño y su propia ABI; la de Linux se garantiza en la frontera. El
primer público son los desarrolladores y después vendrán los servidores mínimos.

**Seguridad:** el sistema es experimental. No lo uses con datos que te importen. Los agujeros
conocidos, como las llamadas nativas privilegiadas sin control, están descritos en
[RFC-0004](docs/plan/rfc/RFC-0004-llamadas-privilegiadas.md) y se cierran en la etapa A.

## Probarlo

Cada [release](https://github.com/omarPVP123131/Portix-OS/releases) adjunta `portix.img.xz`,
`portix.iso`, `portix.vdi`, `portix.vmdk`, `kernel.elf.xz`, el código fuente y `SHA256SUMS`. Para
comprobar que un fichero salió de este repositorio:
`gh attestation verify portix.iso --repo omarPVP123131/Portix-OS`.

Construir en local (Debian/Ubuntu; Fedora, Arch, openSUSE, Alpine y macOS están en [`PREREQUISITES.md`](PREREQUISITES.md), cada una probada en la CI):

```bash
python3 scripts/build.py --no-run     # núcleo, userland, sistema base e imágenes
python3 scripts/ci_arranque.py        # arranca img e ISO en BIOS y UEFI, como la CI
qemu-system-x86_64 -m 512M -smp 2 \
  -drive format=raw,file=build/dist/portix.img,if=ide,index=0,media=disk
```

Portix arranca en su escritorio (`portix-wm`, lo abre `init`), cuya **Terminal** es GNU bash.
`Ctrl+Alt+F2` pasa a la consola de texto del núcleo, donde `Ctrl+Alt+T` abre bash a pantalla completa,
y `Ctrl+Alt+F1` vuelve al escritorio. Desde ahí, por ejemplo,
`pkg deb-update && pkg deb-add tcc libc6-dev` instala un compilador de Debian. Hay una guía paso a
paso en [`QUICKSTART.md`](QUICKSTART.md); la terminal está descrita en
[`docs/BASH_Y_TERMINAL.md`](docs/BASH_Y_TERMINAL.md).

### DOOM

Portix no trae DOOM: se instala dentro, desde Debian, y necesita red (la de QEMU por defecto sirve).
En la consola de texto (`Ctrl+Alt+F2`):

```
run pkg deb-add chocolate-doom freedoom
run pkg deb-add libegl1 libgles2 libopengl0
run portix-wm
```

La segunda orden trae el EGL y el GLES2 de Mesa (llvmpipe). SDL2 por Wayland siempre pinta con una
textura de GL y `chocolate-doom` no depende de ellos.

En el escritorio de `portix-wm`, el icono **DOOM** (el sexto) abre `chocolate-doom` con Freedoom en
una ventana de 640x480. No tiene sonido todavía (T-184). Si DOOM no está instalado, el icono abre
la terminal con las órdenes de arriba. Para salir, usa el menú del juego (Esc, «Quit Game», `y`) y
después `q` en el escritorio. La CI lo mide con `portix.img`, 512 MB y KVM (T-226). La ISO deja la
raíz en RAM, así que con ella conviene dar más memoria a la VM. Lo instalado se pierde al apagar
si no hay disco de persistencia.

## Qué funciona y qué no

| Área | Estado |
|---|---|
| Arranque BIOS y UEFI, memoria con COW, procesos e hilos SMP, VFS (ext2, FAT32, ramfs, tmpfs) | Funciona |
| Programas de Linux (glibc de Debian 13): bash, coreutils, gcc, Qt6, GTK4, SDL2, OpenJDK | Funciona; llamadas al sistema cubiertas en [`docs/ABI_SYSCALLS.md`](docs/ABI_SYSCALLS.md) |
| Red: DHCP, DNS, IPv4/IPv6, TCP/UDP, TLS 1.3; `pkg` con firmas de Debian | Funciona |
| Escritorio | Hay dos (el del núcleo y `portix-wm`); se unifican en uno (RFC-0015) |
| Aislamiento de programas, protecciones del procesador, núcleo sin pánicos | No todavía (etapas A–C) |
| Hardware físico | Sin probar de forma sistemática (etapa F) |

## Estado ahora

- **Etapa en curso:** 0, que deja la 2.2.0 sin nada falso, estable y medida ([plan maestro](docs/plan/PLAN_MAESTRO.md)).
- **Último total certificado:** **3305/3305/0** en la run
  [50756044107](https://github.com/omarPVP123131/Portix-OS/actions/runs/50756044107) (`075c93f`).
  La fuente única es [`docs/estado.json`](docs/estado.json); `scripts/verificar_estado.py` falla si
  este readme cita otro total u otra run.
- **Lo último:** la 2.2.0-alpha.19 (certificada con 3297), la primera que la CI publica sola: el
  teclado español y latinoamericano, con teclas muertas, elegido en la barra de `portix-wm` y recordado
  al reiniciar (T-229), y la etapa R en `fs/`, `net/`, `portix-rt` y `portix-wm` (T-264, T-265, T-267
  y T-268). Antes, la 2.2.0-alpha.18 (certificada con 3293). Empieza la etapa R (RFC-0026): `process/`,
  `syscall/`, `mem/`, `arch/`, `boot/` y `drivers/` tienen los nombres en inglés y ningún fichero de más
  de 800 líneas, sin cambiar lo que hacen (T-261, T-076, T-262 y T-263), y un comprobador impide que
  vuelvan los nombres en español o crezcan los ficheros gigantes (T-259 y T-260). El escritorio se abre
  al arrancar y Ctrl+Alt+F1/F2 cambian entre el escritorio y la consola (T-112); la Terminal es un
  terminal de verdad y el menú tiene «Consola de recuperación» e «Instalar en un disco» (T-111).
  Antes, la 2.2.0-alpha.17 (certificada con 3185). La ISO vuelve a ejecutar programas: desde la
  alpha.14 la primera orden externa desbordaba la pila de núcleo del proceso al descomprimir la raíz
  (T-244); la CI pasa ahora la suite rápida arrancando desde la ISO y sin ella no hay release (T-245),
  el runner corta la pasada si el núcleo se para (T-246) y las pilas de núcleo tienen página de
  guarda (T-251). `/bin/init` corre como pid 1 y recoge a los huérfanos (T-166). Antes,
  `// SAFETY:` en cada `unsafe` de `syscall/` y `mem/` (T-224, 2.2.0-alpha.16, certificado
  con 3183): clippy lo exige ya en los dos, la deuda del núcleo baja de 988 a 673 bloques, las
  estructuras que se copian al usuario no pueden llevar relleno sin inicializar (`mem::plain`) y
  justificar cada `unsafe` destapó diez errores, entre ellos que `mremap` con un hueco en el origen
  paraba el núcleo (T-243). Antes, el fuzzer de syscalls (T-225, 2.2.0-alpha.15, certificado con 3183): hilos que llaman al núcleo con
  argumentos al azar mientras otro desmapea, 5 minutos en cada suite completa y 60 cada noche, y cada
  parada con la semilla que la reproduce. Sus primeros hallazgos, arreglados: `mincore` (T-240) y
  los sockets y `fallocate` (T-241) reservaban en el núcleo la longitud que pidiera el programa;
  y la prueba de este último destapó que `realloc` llevaba mal las cuentas del montón (T-242).
  Antes, la raíz de la ISO comprimida con zstd (T-239, 2.2.0-alpha.14, certificado con 3183):
  el núcleo la descomprime por trozos con su propio decodificador, la ISO baja de 50 a 21 MB y arranca
  hasta PID 1 en la mitad de tiempo en BIOS (de 3,9 a 2,0 s en QEMU). Antes, `install` por piezas y probado en la CI (T-238, 2.2.0-alpha.13, certificado con 3183):
  la zona de arranque se compone con piezas de la raíz (el núcleo una vez, −4,8 MB), la ISO baja de 56 a
  50 MB y la CI instala desde la ISO y arranca el disco en BIOS y en UEFI. Antes, una sola copia de la raíz en la ISO (T-236, 2.2.0-alpha.12, certificado con 3183):
  stage2 lee la raíz de dentro de la FAT de UEFI y la ISO baja de 100 a 56 MB. Antes, los conversores de glibc al mínimo (T-237, 2.2.0-alpha.11, certificado con 3183):
  la raíz lleva 8 de los 253 conversores `gconv` (−7,9 MB) y la ISO baja de 117 a 100 MB; `iconv` a
  UTF-16 y a ISO-8859-1 sigue funcionando y el resto vuelve con `pkg deb-add libc6`. Antes, `chdir` y la ruta vacía con el errno de Linux (T-180, 2.2.0-alpha.10, certificado
  con 3179): `chdir` distingue `ENOENT` de `ENOTDIR`, la ruta vacía da `ENOENT` en todas las
  llamadas y el directorio actual admite 256 bytes. Antes, las reglas de C medidas y la ISO 14 MiB más pequeña (T-217 y T-235, 2.2.0-alpha.9,
  certificado con 3178): `scripts/reglas_c.py` da cada fallo de C con `fichero:línea` (los 8 que
  encontró, arreglados), y la FAT de UEFI de la ISO ya no lleva 16 MB de ceros. Antes, lo que no corre en la CI, fuera (T-222, 2.2.0-alpha.8, certificado con 3178): un
  comprobador en `check_repo.py` falla con un `.rs` que ningún `mod` declara o un guion que nada
  ejecuta; se borraron 162 ficheros (sondas de tickets cerrados, la libc y las apps C viejas, las
  cadenas de Windows) y las pruebas de `exit_status.rs` pasaron a la CI. Antes, `bind` como Linux (T-223 y T-188, 2.2.0-alpha.7, certificado con 3178): el de AF_UNIX
  resuelve la ruta contra el directorio actual, da `EADDRINUSE` si la ruta ya existe, `EACCES` sin
  permiso en el directorio, aplica la umask y falla si el nodo no se crea; TCP y UDP dan `EADDRINUSE`
  con el puerto ocupado y SO_REUSEADDR se guarda de verdad. Antes, las pruebas que fallaban a veces por tiempo (T-221, 2.2.0-alpha.6, certificado con 3175):
  la 4934 esperaba que la carga media se moviera una centésima con una sola muestra, y el bench de
  T-011 comparaba un único número; las sondas de 4965 y 4979, que se vieron colgadas, dicen ahora
  dónde se paran. Antes, la suite rápida ring3 fallaba en cada push por la TEST 2772, que chocaba con el fichero
  que `pvi --test` deja en `/tmp` como root; ahora usa el suyo (T-233, 2.2.0-alpha.5, certificado con 3175).
  Antes, la línea base con KVM, que ya termina en la CI (T-220, 2.2.0-alpha.4):
  se colgaba una hora porque `px-banco` se descargaba sin permiso de ejecución; ahora publica Portix,
  Alpine y Debian en cada suite completa, y un fallo sale como error, no como verde. Antes, el nightly
  de Rust fijado en `rust-toolchain.toml` (T-219, 2.2.0-alpha.3). Antes, DOOM de Debian dentro de `portix-wm` (T-226, 2.2.0-alpha.2): se
  instala dentro con `pkg deb-add` y se juega desde el sexto icono ([cómo](#doom)). Antes, las preversiones (T-232). Cada ticket que cierra con la suite completa en verde sube
  `2.2.0-alpha.N` (`uname -r`, banner, `/etc/os-release`), y su tag publica una pre-release de
  GitHub con la ISO y las demás imágenes para probarla (T-232, certificado con 3175). La 2.2.0 final sigue esperando a que se
  cierren las etapas 0 y A ([`docs/VERSIONADO.md`](docs/VERSIONADO.md)).
  Antes, todo el C que compila el repo con `-Wall -Wextra -Werror` (T-216, certificado con 3175).
- **En curso:** cerrar lo que preocupa antes del escritorio:
  `// SAFETY:` en `syscall/` y `mem/` (T-224) y `/bin/init` de verdad (T-166). Después, `portix-wm` pulido (fuente, tema, teclado en español).

Lo que cambió en cada versión, con sus pruebas, está en [`CHANGELOG.md`](CHANGELOG.md).

## Cómo se decide y se trabaja

- [`docs/plan/PLAN_MAESTRO.md`](docs/plan/PLAN_MAESTRO.md): dirección, etapas A–F y decisiones tomadas.
- [`docs/plan/rfc/`](docs/plan/rfc/README.md): cada diseño en una RFC con su registro de
  decisiones. Solo una RFC aprobada genera trabajo.
- [`docs/plan/TICKETS.md`](docs/plan/TICKETS.md): el trabajo, cada ticket con su criterio de hecho y su prueba.
- [`ROADMAP.md`](ROADMAP.md): resumen de las etapas y las versiones.
- [`CONTRIBUTING.md`](CONTRIBUTING.md): cómo contribuir.

## Documentación

[`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) (arquitectura), [`docs/BUILD.md`](docs/BUILD.md) (construcción),
[`docs/VERSIONADO.md`](docs/VERSIONADO.md) (versiones), [`docs/LINEA_BASE.md`](docs/LINEA_BASE.md)
(rendimiento medido frente a Alpine y Debian). El sitio navegable se previsualiza con `npx mint dev`
dentro de `docs/`. Los documentos que ya no están vigentes se guardan en [`docs/historico/`](docs/historico/README.md).

## Licencia

GPL-3.0. Portix no está afiliado a ninguna distribución de Linux, y todas las marcas pertenecen a
sus titulares. Los paquetes de Debian incluidos en la imagen (bash, nano, glibc, ncurses) conservan
sus licencias originales (GPL/LGPL). Sus avisos van en `/usr/share/doc/<paquete>/copyright` dentro
de la imagen, y el código fuente correspondiente está en el archivo de Debian 13 «trixie».
