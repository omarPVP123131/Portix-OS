# Portix OS

![Versión](https://img.shields.io/badge/versión-v2.1.1-blue)
![Licencia](https://img.shields.io/badge/licencia-GPL--3.0-green)
![Estado](https://img.shields.io/badge/estado-experimental-orange)
![Arquitectura](https://img.shields.io/badge/arquitectura-x86__64-lightgrey)

> Sistema operativo x86-64 escrito desde cero en Rust, con arranque propio
> BIOS/UEFI y una capa de compatibilidad con la ABI de Linux que ejecuta
> binarios sin modificar: GNU bash, nano, compiladores, Qt6, GTK4, SDL2, Java.

**Autor:** Omar Palomares Velasco — **Versión actual:** v2.1.1 (experimental),
publicada el 2026-12-01.

---

## Qué es Portix

Portix es un sistema operativo independiente para x86-64 escrito desde cero en
Rust `#![no_std]`. No deriva de Linux ni de BSD: tiene su propio cargador
(chainloader BIOS en ensamblador real más protocolo multiboot, con UEFI
experimental), su propio núcleo híbrido (hilos y planificación SMP, memoria
virtual con Copy-on-Write, IPC con pipes y mailboxes, VFS con ext2, FAT32,
ramfs y tmpfs) y su propio espacio de usuario (init, servicios, gestor de
paquetes y un escritorio con compositor de ventanas).

Su pieza central es la **capa de compatibilidad con la ABI de Linux**: los
binarios de Linux x86-64 se cargan y ejecutan sin modificar, con llamadas al
sistema traducidas al modelo del núcleo (168 de las 375 de x86-64; el resto
devuelve `ENOSYS` y se contabiliza, ver [`docs/ABI_SYSCALLS.md`](docs/ABI_SYSCALLS.md)).

Portix es software experimental. Lo que afirma este documento está respaldado
por pruebas automatizadas reproducibles; lo que no está certificado se dice
con las mismas palabras.

---

## Novedades de v2.1.1

- **Escritorio simple y real.** Seis iconos con nombre claro (Terminal,
  Archivos, Editor, Calculadora, Monitor y Ayuda); todo lo que se ve sale del
  sistema en ese momento: el Monitor lee el planificador, los marcos de memoria
  y la tarjeta de red. Lo decorativo (navegador, tienda, «Vulkan 3D», la demo
  «DOOM»…) se retiró y está apuntado en [`docs/ESCRITORIO.md`](docs/ESCRITORIO.md).
  La terminal es GNU bash.
- **Red en VirtualBox y KVM:** drivers PCnet (la tarjeta por defecto de
  VirtualBox) y virtio-net, DNS del DHCP y mensajes claros cuando no hay red.
- **Seguridad:** el autotest de discos y el registro A/B ya no escriben en
  discos que no son de Portix; `setfsuid` ya no permite hacerse root.
- **Más rápido con KVM y VirtualBox:** disco IDE por DMA, ext2 leído por tramos
  y escrito por lotes, consola que duerme en reposo, AVX y estado FPU por
  proceso.
- **Certificación en la CI con KVM** (3860/3860 en cuatro trozos paralelos) y
  suite rápida en cada push. Repetir el tag de una versión actualiza sus
  imágenes sin subir el número ([`docs/VERSIONADO.md`](docs/VERSIONADO.md)).

## Novedades de v2.1.0

- **Cuatro imágenes, todas útiles.** `portix.img` arranca en BIOS y en UEFI
  (antes había una variante por firmware y copias repetidas); `portix.iso` es
  híbrida BIOS+UEFI; `portix.vdi` y `portix.vmdk` salen de `portix.img`.
- **ISO con persistencia e instalador.** La ISO carga la raíz completa en RAM;
  `persistencia crear N` guarda los cambios en un disco y `install N` instala
  Portix (BIOS+UEFI) en un disco ATA o SATA.
- **Arreglos de uso real:** `cat` ya no corrompe binarios; `grep` imprime en la
  terminal (la confundía con `/dev/null`); `head`, `tail`, `wc` y `cmp` leen de
  stdin; `cp` y `od` de coreutils; el icono Bash ya no se lanza dos veces;
  `df` y `mount` muestran los montajes reales; el mapa de memoria UEFI se
  traduce bien.
- **Depuración:** `dmesg` (también sin puerto serie), `/var/log/dmesg`,
  `depuracion on|off` y `kernel.elf` con símbolos en cada release.
- **Calidad y firma:** la CI arranca las imágenes en QEMU (img e ISO, BIOS y
  UEFI) antes de publicar, y cada fichero lleva atestación de procedencia
  verificable con `gh attestation verify`.

## Novedades de v2.0.0

- **Hito 2 cerrado: ecosistema gráfico Linux.** La sonda
  `scripts/sonda_ecosistema_gui_linux.py` pasa sus **8 de 8 fases**: SDKs de
  Debian instalados con `pkg deb-add`, compilación dentro del invitado con
  CMake+Ninja y Meson, Qt6 Studio en `portix-wm`, multiventana con
  portapapeles, SDL2 sobre Wayland, EGL a 120 fps y GTK4 con `GSK_RENDERER=gl`.
  Recertificación completa **3860/3860, 0 fallos**. Capturas en
  [`docs/evidencias/ecosistema-gui-linux/`](docs/evidencias/ecosistema-gui-linux/).
- **GNU bash y nano preinstalados.** La imagen de disco trae bash 5.2.37 y
  nano 8.4 de Debian 13 (firma del archivo y SHA-256 verificados al construir).
- **Terminal real desde el escritorio.** Icono **Bash**, `Ctrl+Alt+T` o
  escribir `bash` en la ventana Terminal abre una terminal a pantalla completa
  compatible con xterm (colores, nano, Ctrl+C); `exit` vuelve al escritorio.
- **Imágenes en CI.** Cada push construye todas las imágenes y el código
  fuente; cada tag `v*` los adjunta a la release de GitHub.
- **Versión unificada.** Núcleo, `uname`, `/etc/os-release`, `portix-rt` y
  las herramientas propias informan `2.0.0`.

---

## Lo que ya ejecuta hoy

| Capacidad | Detalle | Evidencia |
|---|---|---|
| Terminal y shell | GNU bash 5.2 + nano 8.4 de Debian preinstalados; terminal xterm a pantalla completa desde el escritorio | [`docs/BASH_Y_TERMINAL.md`](docs/BASH_Y_TERMINAL.md) |
| Compilación C/C++ | `tcc` + `libc6-dev` de Debian instalados desde bash; `portix-cc` nativo (sintaxis gcc); gcc-14/g++-14 de Debian (SDK) | [`docs/BASH_Y_TERMINAL.md`](docs/BASH_Y_TERMINAL.md), suite |
| Ecosistema gráfico Linux | Qt6 (CMake+Ninja+AUTOMOC), GTK4, SDL2 (Meson), EGL/GLES2 sobre el compositor Wayland propio | sonda Hito 2, 8/8 |
| Java real | OpenJDK 21.0.3 (`java`, `javac`, `.class` nativos) | suite |
| Gestor de paquetes | `pkg` con TLS 1.3 real, OpenPGP sobre `InRelease` de Debian, SHA-256 por paquete, `.deb` y `.apk` | suite |
| Red completa | DHCP, DNS, IPv4, IPv6 (SLAAC), TCP/UDP, TLS 1.3, curl, ssh | suite |
| Escritorio gráfico | Dos, por ahora: el del núcleo (el que aparece al arrancar; funciona aunque falle la raíz) y `portix-wm` (Ring 3, compositor Wayland: el único que muestra programas de Linux; `run portix-wm`). Unificarlos está en [`docs/PENDIENTES.md`](docs/PENDIENTES.md) | suite |
| Sistema de ficheros | ext2 de 2 GiB como raíz, FAT32 de arranque, ramfs, tmpfs | suite |
| SMP | Hasta 4 núcleos con planificación, migración y shootdown de TLB con acuse por CPU | suite |
| Imágenes reproducibles | Dos construcciones desde limpio dan el mismo SHA-256 (T-010) | [`CHANGELOG.md`](CHANGELOG.md) |

Capturas de la imagen actual en QEMU (2.2.0 en desarrollo, tras la limpieza de
lo falso):

| Escritorio del núcleo (al arrancar) | `portix-wm` (Ring 3, Wayland) |
|---|---|
| ![Escritorio del núcleo](docs/evidencias/escritorio/arranque.png) | ![portix-wm con el monitor y la terminal](docs/evidencias/escritorio/portix-wm.png) |

Las capturas de Qt6, GTK4 y SDL2 de
[`docs/evidencias/ecosistema-gui-linux/`](docs/evidencias/ecosistema-gui-linux/)
son de la v2.0.0: las ventanas de Linux son reales, pero el marco de `portix-wm`
de entonces aún tenía elementos inventados (asistente, Vulkan, bandeja con Wi-Fi
y volumen) que ya se retiraron.

---

## Usar bash y compilar C dentro de Portix

Arranca `portix.img` (o su `.vdi`/`.vmdk`) o `portix.iso` (raíz en RAM, con
persistencia opcional en otro disco), espera al escritorio y
pulsa el icono **Terminal** (o `Ctrl+Alt+T`). Salida real de la terminal del sistema:

```text
root@portix:~# echo $BASH_VERSION
5.2.37(1)-release
root@portix:~# nano hola.c                 # Ctrl+O guarda, Ctrl+X sale
root@portix:~# pkg deb-update              # índice firmado de Debian 13 (necesita red)
root@portix:~# pkg deb-add tcc libc6-dev   # compilador C + cabeceras de glibc
root@portix:~# tcc -o hola hola.c && ./hola
hola
root@portix:~# exit                        # vuelve al escritorio
```

`ayuda` dentro de bash muestra esta chuleta. Detalles, atajos y límites en
[`docs/BASH_Y_TERMINAL.md`](docs/BASH_Y_TERMINAL.md).

---

## Descargar o construir

**Imágenes ya construidas:** cada release de
[GitHub](https://github.com/omarPVP123131/Portix-OS/releases) adjunta
`portix.img.xz`, `portix.iso`, `portix.vdi`, `portix.vmdk`, `kernel.elf.xz`, el
código fuente (`portix-os-*-src.tar.gz`/`.zip`) y `SHA256SUMS`. Para comprobar
que un fichero lo construyó este repositorio:
`gh attestation verify portix.iso --repo omarPVP123131/Portix-OS`. Cada push a `master`
deja los mismos ficheros como artefactos del workflow
[`Imagenes y release`](.github/workflows/build.yml).

**Construir en local** (Debian/Ubuntu; resto de plataformas en
[`PREREQUISITES.md`](PREREQUISITES.md)):

```bash
python3 scripts/build.py --no-run     # kernel, userland, sistema base y las imágenes
python3 scripts/ci_arranque.py        # arranca img e ISO en BIOS y UEFI (como la CI)
qemu-system-x86_64 -m 512M -smp 2 \
  -drive format=raw,file=build/dist/portix.img,if=ide,index=0,media=disk
```

Requisitos: Rust **nightly** con `rust-src` (lo fija `kernel/rust-toolchain.toml`),
`nasm`, QEMU (`qemu-system-x86`, `qemu-utils`), `xorriso`, `mtools`,
`e2fsprogs`, `gpgv`, OVMF y Python 3 con `requirements-dev.txt`. Guía paso a
paso en [`QUICKSTART.md`](QUICKSTART.md); opciones del constructor en
[`docs/BUILD.md`](docs/BUILD.md).

---

## Arquitectura

```
+--------------------------------------------------------------+
|  Espacio de usuario                                          |
|  init | sh | bash | nano | pkg | gcc/tcc/java | portix-wm    |
+--------------------------------------------------------------+
|  Capa de compatibilidad ABI Linux (syscall -> modelo interno)|
+--------------------------------------------------------------+
|  Nucleo hibrido Portix (Rust no_std)                         |
|  VFS: ext2/FAT32/ramfs/tmpfs | MMU + COW | IPC: pipes/mbox  |
|  Scheduler SMP + IPI | Red: TCP/UDP/IP + IPv6 | Terminal VT  |
+--------------------------------------------------------------+
|  Arranque: chainloader BIOS (real mode) + multiboot          |
|  (UEFI experimental) | ACPI/MADT | e1000 | AHCI | NVMe       |
+--------------------------------------------------------------+
```

- [`kernel/`](kernel/): el núcleo (Rust y ensamblador).
- [`userland/`](userland/): espacio de usuario, compatibilidad Linux y GUI.
- [`boot/`](boot/): cargadores BIOS/UEFI.
- [`scripts/`](scripts/): construcción, inyección del sistema base, runners de pruebas.
- [`docs/`](docs/): documentación técnica, planes y evidencias.

Documento de arquitectura: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md).

---

## Estado por área

| Área | Estado | Detalle |
|---|---|---|
| Arranque, memoria, procesos, VFS | Implementado | ext2 como raíz, planificación SMP |
| Llamadas al sistema, red y gráficos | Implementado | Sin certificación completa de concurrencia |
| Compatibilidad con binarios Linux | Implementado | glibc de Debian 13 verificado (bash, nano, coreutils, gcc, Qt6, GTK4) |
| Terminal del escritorio | Implementado | Emulador xterm propio; teclado US fijo; sin pestañas ni scrollback |
| Intérpretes, JVM y fuentes de Java | Parcial | python sin TLS; las fuentes de Java no compilan |
| Herramientas de desarrollo | Parcial | make sin builtin rules; compiladores de terceros se instalan con `pkg` |
| Seguridad, sonido y módulos | Parcial o en revisión | Sin aislamiento completo de controladores |

El detalle, con números y distancias al sistema completo, está en
[`docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md`](docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md)
y los defectos abiertos en [`docs/TICKETS.md`](docs/TICKETS.md).

---

## Certificación

La certificación se ejecuta con [`scripts/headless_runner.py`](scripts/headless_runner.py)
sobre QEMU (consola serie y servicios de red autogestionados por el runner):

```bash
python3 scripts/build.py --no-run
python3 scripts/headless_runner.py --img build/dist/portix.img
python3 scripts/check_repo.py           # pruebas de anfitrión, auditoría y enlaces
```

| Referencia | Resultado |
|---|---|
| v1.0.0 (`d32c4a1`) | Suite completa 3860/3860, 0 fallos, dos ciclos seguidos |
| v2.0.0 (cierre del Hito 2) | Sonda del ecosistema GUI 8/8 + recertificación 3860/3860, 0 fallos |
| v2.1.0 | Suite completa 3860/3860, 0 fallos (2026-11-28) + arranque real en QEMU (img/ISO × BIOS/UEFI), persistencia e `install` probados a mano |
| v2.1.1 | Suite completa 3860/3860, 0 fallos, en la CI con KVM (2026-12-01) + arranque real en QEMU (img/ISO × BIOS/UEFI) y red con e1000, PCnet y virtio-net |

Los registros completos de las suites (cientos de MB) no se versionan; la
política está en [`docs/VERSIONADO.md`](docs/VERSIONADO.md).

---

## Hoja de ruta

1. **Siguiente (propuesta):** quitar lo falso que queda y estabilizar el núcleo (más rápido,
   menos consumo) con una línea base medida frente a Debian y Alpine; probar
   las imágenes en VirtualBox y hardware real. Detalle en [`ROADMAP.md`](ROADMAP.md).
2. **Wayland híbrido:** intercalado por trazas y puertas de verificación en
   [`docs/ROADMAP_WAYLAND_HYBRID_300.md`](docs/ROADMAP_WAYLAND_HYBRID_300.md)
   y [`docs/PLAN_WAYLAND_HIBRIDO_ARRANQUE.md`](docs/PLAN_WAYLAND_HIBRIDO_ARRANQUE.md).
3. **Mantenimiento y hardware físico:** [`ROADMAP.md`](ROADMAP.md).

---

## Documentación

- Índice navegable (Mintlify): `docs/docs.json`; vista previa con
  `npx mint dev` dentro de `docs/`.
- Inicio rápido: [`QUICKSTART.md`](QUICKSTART.md) · Requisitos: [`PREREQUISITES.md`](PREREQUISITES.md)
- Contribuir: [`CONTRIBUTING.md`](CONTRIBUTING.md) · Cambios: [`CHANGELOG.md`](CHANGELOG.md)

---

## Licencia

Distribuido bajo la licencia GPL-3.0. No afiliado a ninguna distribución de
Linux; todas las marcas pertenecen a sus propios titulares. Los paquetes de
Debian incluidos en la imagen (bash, nano, glibc, ncurses) conservan sus
licencias originales (GPL/LGPL); sus avisos viajan en
`/usr/share/doc/<paquete>/copyright` dentro de la imagen y el código fuente
correspondiente está en el archivo de Debian 13 «trixie».
