# Portix OS

[![CI](https://github.com/omarPVP123131/Portix-OS/actions/workflows/ci.yml/badge.svg)](https://github.com/omarPVP123131/Portix-OS/actions/workflows/ci.yml)
![Versión](https://img.shields.io/badge/versión-1.0.0-8A2BE2)
![Estado](https://img.shields.io/badge/estado-experimental-orange)
![Licencia](https://img.shields.io/badge/licencia-GPL--3.0-green)

**Sistema operativo experimental x86_64 con núcleo en Rust `no_std`, cargadores BIOS/UEFI propios y espacio de usuario en Ring 3.**

**Autor:** Omar Palomares Velasco

> **Estado y alcance.** Portix está en desarrollo activo. La validación publicada se realiza principalmente en QEMU; no equivale a validación en hardware físico. No es una distribución Linux, no ofrece compatibilidad universal con binarios Linux o Windows y todavía no debe considerarse un sistema para producción.

![Escritorio de Portix OS](public/img/portix-current.png)

## Qué contiene

- Núcleo *freestanding* en Rust, sin crates externas en `kernel/Cargo.toml`.
- Ensamblador para el arranque BIOS, trampolín SMP y stubs de interrupciones; cargador UEFI en Rust.
- Kernel en mitad superior, paginación x86_64, asignación de memoria y procesos Ring 3.
- VFS, ext2, FAT32, ramfs y procfs.
- Señales, hilos, futex, IPC y soporte SMP documentado en los tickets.
- Pila de red y controladores para dispositivos emulados por QEMU.
- Userland propio en Rust y una capa de compatibilidad para ejecutar **binarios Linux concretos sin modificarlos**.
- Suites de pruebas de anfitrión, POSIX, arranque, memoria, red, UEFI y escritorio.

Portix usa una **arquitectura híbrida**: hay servicios y programas en Ring 3, pero también controladores y subsistemas en Ring 0. No se describe como un microkernel puro.

## Estado por área

| Área | Estado público | Límite importante |
|---|---|---|
| Arranque BIOS y UEFI | Implementado | Validar cada imagen en QEMU; no implica soporte de cualquier firmware físico |
| Memoria, procesos y Ring 3 | Implementado | La concurrencia y el aislamiento requieren pruebas continuas |
| ABI Linux x86_64 | Compatibilidad parcial y medible | El inventario actual contiene **156 traducciones explícitas**; lo no traducido devuelve `ENOSYS` |
| Binarios de Alpine/Debian | Casos concretos documentados | No significa compatibilidad con toda aplicación o distribución |
| ext2 / FAT32 / ramfs / procfs | Implementado | No es una implementación completa de ext4 |
| Red y controladores QEMU | Implementado en distinto grado | No equivale a una auditoría de seguridad ni a soporte de hardware real |
| SMP | Implementado y probado en escenarios QEMU | No demuestra ausencia general de carreras |
| AArch64 / RISC-V | Experimental | No es la plataforma principal validada |
| Vulkan, WASM, contenedores y módulos “épicos” | Experimental o incompleto | No deben anunciarse como soporte terminado sin una prueba específica |
| Hardware físico | Pendiente de validación sistemática | Las pruebas en QEMU no se denominan “silicio físico” |

La fuente de verdad para las syscalls es [`docs/ABI_SYSCALLS.md`](docs/ABI_SYSCALLS.md), generada desde el código. El número de constantes de la ABI nativa no debe confundirse con el número de llamadas Linux traducidas.

## Inicio rápido

Consulta [`QUICKSTART.md`](QUICKSTART.md) para la instalación detallada. En Debian/Ubuntu, el flujo básico es:

```bash
# Herramientas del sistema
sudo apt-get update
sudo apt-get install -y \
  nasm qemu-system-x86 qemu-utils binutils xorriso \
  mtools dosfstools ovmf e2fsprogs openssl python3 python3-venv python3-pip

# Rust nightly y rust-src
rustup toolchain install nightly --profile minimal --component rust-src,rustfmt
rustup default nightly

# Dependencias Python en un entorno local
python3 -m venv .venv
source .venv/bin/activate
python3 -m pip install -r requirements-dev.txt

# Comprobaciones rápidas, sin compilar el sistema
python3 scripts/check_repo.py

# Construcción completa sin lanzar QEMU
python3 scripts/build.py --no-run
```

Para una construcción más rápida sin ISO ni imágenes VDI/VMDK:

```bash
python3 scripts/build.py --no-run --no-vm --no-iso
```

La ayuda del constructor no ejecuta ninguna compilación:

```bash
python3 scripts/build.py --help
```

## Ejecución en QEMU

Con la imagen ya construida:

```bash
# BIOS
qemu-system-x86_64 \
  -drive format=raw,file=build/dist/portix.img,if=ide,index=0,media=disk \
  -m 512 -smp 2

# UEFI (ruta de OVMF en Debian/Ubuntu)
qemu-system-x86_64 \
  -bios /usr/share/ovmf/OVMF.fd \
  -drive format=raw,file=build/dist/portix-uefi.img,if=ide,index=0,media=disk \
  -m 512 -smp 2
```

También puedes compilar y arrancar mediante el constructor:

```bash
python3 scripts/build.py --mode=dual
python3 scripts/build.py --mode=uefi
```

## Pruebas

### Anfitrión: rápidas y reproducibles

```bash
python3 scripts/check_repo.py
```

Este comando ejecuta las pruebas unitarias, la auditoría estática de `test_posix`, la estructura del changelog y los enlaces de la documentación. Algunas pruebas de registros históricos se omiten con un motivo visible si la evidencia no fue publicada.

Para una auditoría estricta que **exija** esos registros:

```bash
PORTIX_REQUIRE_EVIDENCE=1 python3 -m unittest discover -s scripts -p 'test_*.py'
```

En ese modo, la ausencia de evidencia produce un fallo; nunca se convierte en un `PASS`.

### QEMU: integración del sistema

```bash
python3 scripts/headless_runner.py --img build/dist/portix.img
python3 scripts/interactive_runner.py
python3 scripts/recertify.py --no-build
```

Las suites completas pueden tardar bastante y algunas descargan paquetes de terceros. Una pasada parcial con `--solo` es una herramienta de desarrollo, **no una certificación**.

## Estructura

```text
boot/        Cargadores BIOS y UEFI
kernel/      Núcleo Rust no_std y targets personalizados
userland/    Runtime y utilidades Ring 3
modules/     Módulos cargables de ejemplo
scripts/     Build, pruebas, sondas y verificación
docs/        Arquitectura, ABI, tickets y evidencias
public/img/  Capturas del sistema
```

## Documentación y criterio de lectura

- [`QUICKSTART.md`](QUICKSTART.md): instalación y primer arranque.
- [`docs/TICKETS.md`](docs/TICKETS.md): estado técnico, defectos y criterios de cierre.
- [`docs/ABI_SYSCALLS.md`](docs/ABI_SYSCALLS.md): inventario ABI generado desde el código.
- [`CHANGELOG.md`](CHANGELOG.md): cambios actuales seguidos del historial congelado.
- [`docs/BITACORA_HISTORICA.md`](docs/BITACORA_HISTORICA.md): bitácora histórica.
- [`docs/AUDITORIA_EXTERNA.md`](docs/AUDITORIA_EXTERNA.md): fotografía histórica de una auditoría, no estado actual.
- [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md): arquitectura y decisiones de diseño.
- [`docs/VERIFICACION_2026-11-02.md`](docs/VERIFICACION_2026-11-02.md): resultados y límites del mantenimiento local verificado.

## Contribuir

Lee [`CONTRIBUTING.md`](CONTRIBUTING.md). Un cambio debe incluir una prueba que pueda fallar, actualizar la documentación correspondiente y pasar CI. No se aceptan resultados inventados, pruebas tautológicas ni afirmaciones de soporte sin evidencia.

## Licencia

[GPL v3](LICENSE).
