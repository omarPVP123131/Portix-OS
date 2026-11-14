# Guía de inicio rápido — Portix OS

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
  mtools dosfstools ovmf e2fsprogs openssl \
  python3 python3-venv python3-pip
```

### Rust

Portix usa targets JSON y `build-std`; necesita nightly y el código fuente de Rust:

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install nightly --profile minimal --component rust-src,rustfmt
rustup default nightly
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

Omite ISO, VDI y VMDK, pero genera las imágenes raw BIOS y UEFI:

```bash
python3 scripts/build.py --no-run --no-vm --no-iso
```

### Build completo

```bash
python3 scripts/build.py --no-run
```

Los artefactos se escriben en `build/dist/`. El directorio `build/` es generado y no debe versionarse. Según el modo elegido encontrarás:

- `portix.img`: imagen raw BIOS con particiones de arranque y raíz.
- `portix-uefi.img`: disco GPT con ESP para UEFI.
- `portix-dual.img`: imagen BIOS usada por el modo `dual`.
- `portix.iso`: ISO, si no usaste `--no-iso`.
- Variantes VDI/VMDK, si no usaste `--no-vm`.

La primera compilación puede tardar varios minutos y descargar paquetes de terceros. Las imágenes actuales ocupan varios gigabytes; reserva espacio suficiente.

## 5. Arrancar en QEMU

### Mediante el constructor

El constructor vuelve a compilar antes de ejecutar:

```bash
# BIOS
python3 scripts/build.py --mode=dual

# UEFI
python3 scripts/build.py --mode=uefi

# Salida serie sin ventana gráfica
python3 scripts/build.py --mode=dual --display=headless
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
  -drive format=raw,file=build/dist/portix-uefi.img,if=ide,index=0,media=disk \
  -m 512 -smp 2
```

Si OVMF está en otra ruta, localízala con `dpkg -L ovmf` en Debian/Ubuntu.

## 6. Ejecutar pruebas del sistema

```bash
# Suite headless completa
python3 scripts/headless_runner.py --img build/dist/portix.img

# Suite interactiva
python3 scripts/interactive_runner.py

# Recertificación sobre la build existente
python3 scripts/recertify.py --no-build
```

Estas suites son más lentas que `check_repo.py` y algunas necesitan red. Para desarrollo puedes seleccionar secciones:

```bash
python3 scripts/headless_runner.py --img build/dist/portix.img --solo T-005
```

Una ejecución con `--solo` no certifica el sistema completo.

## 7. Limpiar

```bash
python3 scripts/build.py --clean
```

Este comando elimina `build/`. Tu entorno `.venv` y el código fuente permanecen intactos.

## Siguiente paso

- Estado técnico: [`docs/TICKETS.md`](docs/TICKETS.md)
- ABI real generada desde el código: [`docs/ABI_SYSCALLS.md`](docs/ABI_SYSCALLS.md)
- Arquitectura: [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md)
- Instalación física y advertencias: [`docs/GUIA_INSTALACION_BAREMETAL.md`](docs/GUIA_INSTALACION_BAREMETAL.md)
