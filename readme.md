# Portix OS

![Versión](https://img.shields.io/badge/versión-v1.0.0-blue)
![Licencia](https://img.shields.io/badge/licencia-GPL--3.0-green)
![Estado](https://img.shields.io/badge/estado-experimental-orange)
![Arquitectura](https://img.shields.io/badge/arquitectura-x86__64-lightgrey)

> Sistema operativo x86-64 escrito desde cero en Rust, con arranque propio
> BIOS/UEFI y una capa de compatibilidad con la ABI de Linux que ejecuta
> binarios sin modificar: compiladores, shell GNU, máquinas virtuales Java.

**Autor:** Omar Palomares Velasco — **Versión actual:** v1.0.0 (experimental)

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
sistema traducidas al modelo del núcleo. Sobre esa capa corren hoy, de forma
verificada, herramientas reales del ecosistema Linux: gcc de Debian, GNU bash,
OpenJDK, TinyCC, BusyBox o DOOM.

Portix es software experimental. Todo lo que afirma este documento está
respaldado por una certificación automatizada reproducible: la suite completa
de extremo a extremo cierra **3860 de 3860 pruebas con 0 fallos**, ejecutada
dos veces seguidas sobre el mismo commit (`d32c4a1`). Lo que no está
certificado se dice con las mismas palabras en la documentación.

---

## Lo que ya ejecuta hoy

Capacidades reales del sistema en la versión v1.0.0, todas verificadas por la
suite de certificación y por la demostración en vivo (ver
[`docs/evidencias/demo/`](docs/evidencias/demo/)):

| Capacidad | Detalle | Evidencia |
|---|---|---|
| Compilación C/C++ | Toolchain nativa `portix-cc` (sintaxis gcc), TinyCC de Alpine, g++-14 de Debian (SDK) | demo en vivo, suite |
| GNU bash 5.2 sin modificar | Binario de Debian instalado vía `pkg deb-add` (21 .deb) | demo en vivo, suite |
| Java real | OpenJDK 21.0.3 con JIT propio (`java`, `javac`, `.class` nativos) | demo en vivo, suite |
| Gestor de paquetes | `pkg` con TLS 1.3 real, SHA-256 por paquete, índices firmados | demo en vivo, suite |
| Red completa | DHCP, DNS, IPv4, IPv6 (SLAAC), TCP/UDP, TLS 1.3, curl, ssh | demo en vivo, suite |
| Escritorio gráfico | Compositor `portix-wm` con apps GUI nativas y redimensionado en vivo | suite |
| Sistema de ficheros | ext2 de 2 GiB como raíz, FAT32 de arranque, ramfs, tmpfs | suite |
| SMP | Hasta 4 núcleos con planificación, migración y shootdown de TLB | suite |
| Capa Linux ABI | Binarios glibc de Debian (bash, coreutils, binutils) corren sin modificar | suite |

La demostración en vivo se reproduce con un solo comando y genera su propia
evidencia (transcripción literal de la consola y capturas de pantalla):

```bash
python3 scripts/demo_showcase.py
```

---

## Demostración en vivo

La transcripción completa está en
[`docs/evidencias/demo/DEMO_TRANSCRIPT.md`](docs/evidencias/demo/DEMO_TRANSCRIPT.md),
con capturas reales del framebuffer del sistema (screendump QMP durante la
propia demostración):

![Escritorio de Portix OS](docs/evidencias/demo/demo-escritorio.png)

Extracto representativo (salida literal de la consola del sistema, sin editar):

```text
$ run pkg install gcc-toolchain
  [OK] Paquete 'gcc-toolchain' (13.2.0-portix1) instalado exitosamente.

$ run pkg deb-add bash coreutils grep sed findutils diffutils
  [DEB-OK] instalados: debianutils_5.23.2 bash_5.2.37-2+b10 coreutils_9.7-3
           diffutils_1:3.10-4 findutils_4.10.0-3 grep_3.11-4

$ run bash --version
  GNU bash, version 5.2.37(1)-release (x86_64-pc-linux-gnu)

$ run /bin/bash /tmp/bash_demo.sh
  == GNU bash dentro de Portix OS ==
  bash: 5.2.37(1)-release
  suma 1..10 = 55
  aritmetica de shell: 6*7 = 42

$ run /bin/busybox sh /tmp/build_c.sh        # gcc nativo compila y ejecuta C
  C nativo compilado en Portix: 42

$ run /bin/busybox sh /tmp/build_tcc.sh      # TinyCC de Alpine, idem
  TinyCC compila y ejecuta aqui mismo

$ run java -version
  openjdk version "21.0.3" 2024-04-16 LTS
  OpenJDK 64-Bit Server VM (build 21.0.3+9-portix-linux-x86_64, mixed mode, sharing)

$ run java -cp /usr/local T010Java
  [Java App Ejecutada con Exito en Portix OS - Hello from Java 21 LTS!]

$ run pkg update
  [TLS] Secreto compartido X25519 calculado; claves de handshake derivadas (HKDF-SHA256)
  [CURL-TLS-OK] canal TLS 1.3 verificado: TLS_CHACHA20_POLY1305_SHA256 / raiz 'Portix Repo CA'
  [PKG-UPDATE-OK] indice con 9 paquetes (SHA-256 por paquete)
```

La misma demo se reproduce con `python3 scripts/demo_showcase.py`, que arranca
el sistema en QEMU sobre una copia privada de la imagen y regenera la
transcripción y las capturas.

---

## Arquitectura

```
+--------------------------------------------------------------+
|  Espacio de usuario                                          |
|  init | sh | bash | pkg | gcc/java/tcc | portix-wm | apps    |
+--------------------------------------------------------------+
|  Capa de compatibilidad ABI Linux (syscall -> modelo interno)|
+--------------------------------------------------------------+
|  Nucleo hibrido Portix (Rust no_std)                         |
|  VFS: ext2/FAT32/ramfs/tmpfs | MMU + COW | IPC: pipes/mbox  |
|  Scheduler SMP + IPI | Red: TCP/UDP/IP + IPv6 | Audio | USB  |
+--------------------------------------------------------------+
|  Arranque: chainloader BIOS (real mode) + multiboot          |
|  (UEFI experimental) | ACPI/MADT | e1000 | AHCI | NVMe       |
+--------------------------------------------------------------+
```

- [`kernel/`](kernel/): el núcleo (Rust y ensamblador).
- [`userland/`](userland/): espacio de usuario, compatibilidad Linux y GUI.
- [`sdk/`](sdk/) y [`tests/`](tests/): herramientas de desarrollo y pruebas.
- [`docs/`](docs/): documentación técnica, planes y evidencias.

---

## Estado por área

| Área | Estado | Detalle |
|---|---|---|
| Arranque, memoria, procesos, VFS | Implementado | ext2 como raíz, planificación SMP |
| Llamadas al sistema, red y gráficos | Implementado | Sin certificación completa de concurrencia |
| Compatibilidad con binarios Linux | Implementado | Binarios glibc de Debian verificados |
| Intérpretes, JVM y fuentes de Java | Parcial | python sin TLS; las fuentes de Java no compilan |
| Herramientas de desarrollo | Parcial | make sin builtin rules; g++ viene del paquete |
| Seguridad, sonido y módulos | Parcial o en revisión | Sin aislamiento Ring 3 real |
| Documentación de certificación | Parcial | Faltan evidencias de superficie mayor |

El detalle completo, con números y distancias al sistema completo, está en
[`docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md`](docs/ESTADO_Y_DISTANCIA_OS_COMPLETO.md).
Lo que queda fuera del alcance de la versión actual se describe sin rodeos en
[`docs/PORTIX_QUE_ES_Y_QUE_NO_ES.md`](docs/PORTIX_QUE_ES_Y_QUE_NO_ES.md).

---

## Certificación

La certificación se ejecuta con [`scripts/headless_runner.py`](scripts/headless_runner.py)
sobre QEMU (sin redirección de puertos desde el anfitrión, consola serie y
servicios de red autogestionados por el propio runner):

```bash
python3 scripts/build.py --no-run    # construye la imagen
python3 scripts/headless_runner.py --all
```

Resultados de referencia (commit `d32c4a1`):

| Ciclo | Pruebas | Fallos | Evidencia |
|---|---|---|---|
| 1 | 3860 / 3860 | 0 | [`docs/evidencias/cert_full_2.log`](docs/evidencias/cert_full_2.log) |
| 2 | 3860 / 3860 | 0 | [`docs/evidencias/cert_full_3.log`](docs/evidencias/cert_full_3.log) |

---

## Inicio rápido

Requisitos en el anfitrión: Rust con `nightly-2026-02-15` (mira
`rust-toolchain.toml`), QEMU, `mtools`, `mke2fs`, GNU Make y Python 3.

```bash
python3 scripts/build.py --all     # compila kernel e imagen y arranca QEMU
# o por fases:
make -C userland/linux-gui compilar
make boot
make run
```

Compilar un programa C dentro del propio sistema, sin toolchain del anfitrión:

```bash
run cp /usr/src/demo.c /tmp/demo.c
run gcc -Wall -Wextra -o /tmp/demo /tmp/demo.c
run /tmp/demo
```

Las opciones de compilación están en [`docs/COMPILACION_OP_CONSOLA.md`](docs/COMPILACION_OP_CONSOLA.md).

---

## Hoja de ruta

1. **Hito 2 (en curso): ecosistema GUI Linux.** Qt6 Studio, SDL2 y EGL sobre
   el compositor propio. Plan y verificación por pasos en
   [`docs/PLAN_ECOSISTEMA_GUI_LINUX.md`](docs/PLAN_ECOSISTEMA_GUI_LINUX.md).
2. **v2.0.0.** Cierre del Hito 2 con re-certificación completa y política de
   releases ([`docs/VERSIONADO.md`](docs/VERSIONADO.md)).
3. **Siguiente: Wayland híbrido.** Intercalado por trazas y puertas de
   verificación en [`docs/ROADMAP_WAYLAND_HYBRID_300.md`](docs/ROADMAP_WAYLAND_HYBRID_300.md).

El mapa completo de líneas de investigación está en
[`docs/PLAN_ESTRATEGICO.md`](docs/PLAN_ESTRATEGICO.md).

---

## Licencia

Distribuido bajo la licencia GPL-3.0. No afiliado a ninguna distribución de
Linux; todas las marcas pertenecen a sus propios titulares.
