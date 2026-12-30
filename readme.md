# Portix OS

![Versión](https://img.shields.io/badge/versión-v2.1.1-blue)
![Licencia](https://img.shields.io/badge/licencia-GPL--3.0-green)
![Estado](https://img.shields.io/badge/estado-experimental-orange)
![Arquitectura](https://img.shields.io/badge/arquitectura-x86__64-lightgrey)

Sistema operativo para x86-64 escrito desde cero en Rust `no_std`. No deriva de Linux ni de BSD:
tiene cargador, núcleo y espacio de usuario propios. Ejecuta programas de Linux sin modificar
(GNU bash, nano, gcc, Qt6, GTK4, SDL2, Java) mediante una capa que traduce la ABI de Linux.

**Autor:** Omar Palomares Velasco · **Versión publicada:** v2.1.1 (experimental) · **En desarrollo:** 2.2.0 (preversión 2.2.0-alpha.19)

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
python3 scripts/ci_boot.py        # arranca img e ISO en BIOS y UEFI, como la CI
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
| Escritorio | `portix-wm` desde el arranque (T-112); la consola de texto del núcleo queda detrás (Ctrl+Alt+F2) |
| Aislamiento de programas, protecciones del procesador, núcleo sin pánicos | No todavía (etapas B–C; la A cerró los agujeros de privilegio) |
| Hardware físico | Sin probar de forma sistemática (etapa F) |

## Estado ahora

- **Etapa en curso:** 0, que deja la 2.2.0 sin nada falso, estable y medida ([plan maestro](docs/plan/PLAN_MAESTRO.md)).
- **Último total certificado:** **3335/3335/0** en la run
  [52707366716](https://github.com/omarPVP123131/Portix-OS/actions/runs/52707366716) (`b841402`).
  La fuente única es [`docs/estado.json`](docs/estado.json); `scripts/check_state.py` falla si
  este readme cita otro total u otra run.
- **Lo último:** la 2.2.0-alpha.19 (certificada en verde en su día): el teclado en español y latinoamericano con teclas muertas, elegido en la barra de `portix-wm` y recordado al reiniciar (T-229), y la etapa R, que dejó el código sin nombres en español y sin ficheros gigantes (T-264…T-268, T-271…T-273, T-280…T-289). Después, sin subir la preversión, el cierre de la etapa A certificó 3335/3335/0 (T-152, T-156, T-253 y T-091) y el pulido visual del escritorio con su galería real a 1920×1080 dejó la web con capturas de hoy (T-297), y la instalación a disco permanente ya conserva el /home del usuario al reinstalar (T-294). El detalle versión a versión está en [`CHANGELOG.md`](CHANGELOG.md).
- **En curso:** la etapa 0 ya no tiene intermitentes en «Listo» (T-277 y T-298 cerrados); la limpieza documental y de código está cerrada y la etapa A también. Siguen la etapa B (núcleo sin paradas, RFC-0006) y el producto (escritorio único y kit de apps, RFC-0015 y RFC-0027), según el [plan maestro](docs/plan/PLAN_MAESTRO.md).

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
