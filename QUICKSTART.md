# Guía de inicio rápido — Portix OS

> **Estado:** vigente · **Depende de:** — · **Revisado:** `c60afd4`

Esta guía parte de un clon limpio en Debian o Ubuntu. Para otras plataformas consulta [`PREREQUISITES.md`](PREREQUISITES.md).

> Portix es experimental. Las imágenes y pruebas se validan principalmente en QEMU. Graba imágenes en dispositivos físicos únicamente si entiendes los riesgos y has comprobado antes el arranque en una máquina virtual.

## 1. Clonar

```bash
git clone https://github.com/omarPVP123131/Portix-OS.git
cd Portix-OS
```

## 2. Instalar herramientas

### Sistema

```bash
sudo apt-get update
sudo apt-get install -y \
  git curl build-essential \
  nasm qemu-system-x86 qemu-utils binutils xorriso \
  mtools dosfstools ovmf e2fsprogs openssl gpgv xz-utils zstd \
  python3 python3-venv python3-pip
```

### Rust

Portix usa targets JSON y `build-std`; necesita el nightly fijado en `rust-toolchain.toml` (T-219) y
el código fuente de Rust. Dentro del repo, rustup lee ese fichero e instala el nightly y sus
componentes:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
cd Portix-OS
rustup toolchain install
```

No es necesario añadir `x86_64-unknown-none` para el flujo normal.

### Python

```bash
python3 -m venv .venv
source .venv/bin/activate
python3 -m pip install --upgrade pip
python3 -m pip install -r requirements-dev.txt
```

El pin de `setuptools` mantiene compatibilidad con versiones de `fs` que todavía importan `pkg_resources`.

## 3. Validar el clon antes de compilar

```bash
python3 scripts/build.py --help
python3 scripts/check_repo.py
```

El primer comando solo muestra ayuda. El segundo ejecuta comprobaciones de anfitrión y no necesita Rust, QEMU ni imágenes generadas.

## 4. Construir

### Build de desarrollo

Omite ISO, VDI y VMDK; genera `portix.img`, que arranca en BIOS y en UEFI:

```bash
python3 scripts/build.py --no-run --no-vm --no-iso
```

### Build completo

```bash
python3 scripts/build.py --no-run
```

La construcción descarga de `deb.debian.org` el sistema base (GNU bash, nano,
coreutils, grep, sed, findutils, diffutils, less y sus bibliotecas; la lista y las medidas están en [`docs/BASH_Y_TERMINAL.md`](docs/BASH_Y_TERMINAL.md); firma y SHA-256 verificados) y los instala en la raíz ext2; la caché
queda en `build/cache-base/`. Sin red, o con `--no-base`, la imagen sale sin
bash (`docs/BASH_Y_TERMINAL.md`).

Los artefactos se escriben en `build/dist/`. El directorio `build/` es generado y no debe versionarse. Según el modo elegido encontrarás:

- `portix.img`: el disco de Portix. Arranca en BIOS y en UEFI (MBR con una ESP
  FAT32 y la raíz ext2 con bash, nano y coreutils). Es la imagen para grabar en
  un USB.
- `portix.iso`: ISO híbrida BIOS+UEFI, si no usaste `--no-iso`. Carga la raíz en
  RAM (la VM necesita 256 MB o más). Puede guardar los cambios en un disco de
  persistencia (`persistence create N`) e instalar Portix en un disco
  (`install N`).
- `portix.vdi` y `portix.vmdk`: `portix.img` convertida para VirtualBox y
  VMware, si no usaste `--no-vm`.
- `kernel.elf`: el núcleo con símbolos, para depurar (`docs/METODOLOGIA_DEPURACION.md`).

¿Prefieres no compilar? Cada [release de GitHub](https://github.com/omarPVP123131/Portix-OS/releases)
trae estos mismos ficheros (los `.img` comprimidos con xz) y `SHA256SUMS`.

La primera compilación puede tardar varios minutos y descargar paquetes de terceros. La imagen de disco ocupa ~2,1 GB y la ISO ~21 MB; reserva varios GB para la build completa (targets, raíz ext2 e imágenes).

## 5. Arrancar en QEMU

### Mediante el constructor

El constructor vuelve a compilar antes de ejecutar:

```bash
# BIOS
python3 scripts/build.py

# UEFI
python3 scripts/build.py --mode=uefi

# Salida serie sin ventana gráfica
python3 scripts/build.py --display=headless

# La ISO, con un disco de persistencia
python3 scripts/build.py --mode=iso --persistence
```

### Directamente con QEMU

Útil cuando no quieres reconstruir:

```bash
# BIOS
qemu-system-x86_64 \
  -drive format=raw,file=build/dist/portix.img,if=ide,index=0,media=disk \
  -m 512 -smp 2

# UEFI
qemu-system-x86_64 \
  -bios /usr/share/ovmf/OVMF.fd \
  -drive format=raw,file=build/dist/portix.img,if=ide,index=0,media=disk \
  -m 512 -smp 2

# ISO (BIOS; para UEFI añade -bios /usr/share/ovmf/OVMF.fd)
qemu-system-x86_64 -cdrom build/dist/portix.iso -boot d -m 512 -smp 2
```

Si OVMF está en otra ruta, localízala con `dpkg -L ovmf` en Debian/Ubuntu.

A los 40 s, más o menos, en QEMU aparece el escritorio, con su **Terminal**
(GNU bash) en el menú **PORTIX OS**. `Ctrl+Alt+F2` pasa a la consola de texto
del núcleo, donde `Ctrl+Alt+T` abre GNU bash a pantalla completa, y
`Ctrl+Alt+F1` vuelve al escritorio. Con red, `pkg deb-update` y
`pkg deb-add tcc libc6-dev` instalan TinyCC desde Debian. `exit` vuelve a la
consola.

## 6. Ejecutar pruebas del sistema

```bash
# Arranque de las imágenes (BIOS y UEFI, img e ISO)
python3 scripts/ci_boot.py

# Suite headless completa
python3 scripts/headless_runner.py --img build/dist/portix.img
```

Estas suites son más lentas que `check_repo.py` y algunas necesitan red. Para desarrollo puedes seleccionar secciones:

```bash
python3 scripts/headless_runner.py --img build/dist/portix.img --only T-005
```

Una ejecución con `--only` no certifica el sistema completo.

## 7. Limpiar

```bash
python3 scripts/build.py --clean
```

Este comando elimina `build/`. Tu entorno `.venv` y el código fuente permanecen intactos.

## Siguiente paso

- Bash, nano y la terminal: [`docs/BASH_Y_TERMINAL.md`](docs/BASH_Y_TERMINAL.md)
- Qué falta y en qué orden: [`docs/plan/PLAN_MAESTRO.md`](docs/plan/PLAN_MAESTRO.md) y [`docs/plan/TICKETS.md`](docs/plan/TICKETS.md)
- ABI real generada desde el código: [`docs/ABI_SYSCALLS.md`](docs/ABI_SYSCALLS.md)
- Arquitectura: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
- Instalación física y advertencias: [`docs/GUIA_INSTALACION_BAREMETAL.md`](docs/GUIA_INSTALACION_BAREMETAL.md)
