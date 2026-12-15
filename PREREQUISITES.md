# Portix OS — Prerequisites

> **Estado:** vigente · **Depende de:** — · **Revisado:** `99a44b4`

> Dependencias necesarias para compilar y ejecutar Portix OS.
>
> **Sólo Debian/Ubuntu está verificado:** es lo que usa la CI (Ubuntu 26.04,
> `.github/actions/preparar/action.yml`). Las secciones de Windows, Fedora,
> Arch, openSUSE, Gentoo, Alpine y macOS **no se prueban**; se mantienen como
> orientación hasta que T-192 las pruebe o las retire.

---

## Tabla de contenidos

- [Dependencias requeridas](#dependencias-requeridas)
- [Windows](#windows)
- [Linux — Debian / Ubuntu](#linux--debian--ubuntu)
- [Linux — Fedora / RHEL / CentOS Stream](#linux--fedora--rhel--centosstream)
- [Linux — Arch Linux / Manjaro](#linux--arch-linux--manjaro)
- [Linux — openSUSE Tumbleweed / Leap](#linux--opensuse-tumbleweed--leap)
- [Linux — Gentoo](#linux--gentoo)
- [Linux — Alpine](#linux--alpine)
- [macOS](#macos)
- [Verificación rápida](#verificación-rápida)
- [Solución de problemas](#solución-de-problemas)

---

## Dependencias requeridas

| Herramienta | Versión mínima | Para qué se usa |
|-------------|----------------|-----------------|
| **Rust nightly** | el de `rust-toolchain.toml` (T-219) | compilar el kernel / bootloader |
| **Python** | 3.10+ | script de build y comprobaciones (`build.py`) |
| **NASM** | 2.15+ | ensamblador x86 |
| **QEMU** | 7.0+ | emulación / pruebas |
| **binutils** (`objcopy`) | 2.38+ | conversión de binarios ELF → raw |
| **OpenSSL** | **3.4+** | generar la PKI reproducible y los certificados de prueba (`-not_before`/`-not_after`); `build.py` se detiene con un aviso si es más antiguo |
| **xorriso** | 1.5+ | generar imágenes ISO El Torito |
| **Dependencias Python** | `requirements-dev.txt` | imágenes FAT/UEFI, pruebas y capturas |
| **OVMF** | — | *(sólo UEFI)* firmware EFI para QEMU |
| **e2fsprogs** (`mke2fs`, `debugfs`) | 1.46+ | crear la raíz ext2 de 2 GiB con `mke2fs -d` y fijar propietarios y permisos con `debugfs`; sin ellos la build falla |
| **zstd** | — | descomprimir los `.deb` del sistema base (`data.tar.zst`) |
| **qemu-utils** (`qemu-img`) | 7.0+ | convertir a VDI/VMDK |
| **gpgv** | — | verificar la firma de Debian al inyectar bash/nano (sin él sólo se avisa; la CI lo exige) |
| **Red** | — | la primera build descarga ~16 MB de `deb.debian.org` (25 paquetes: bash, nano, coreutils, grep, sed, findutils, diffutils, less y sus bibliotecas; ~61 MB instalados); `--sin-base` lo omite |

> Desde la raíz del clon, instala el conjunto completo con `python3 -m pip install -r requirements-dev.txt` (en Windows, `python -m pip install -r requirements-dev.txt`). Incluye `fs`, `pyfatfs`, el pin `setuptools<81` necesario para `pkg_resources` y Pillow. Se recomienda un entorno virtual en `.venv` en lugar de modificar el Python del sistema.

---

## Windows

> **Sin probar** (T-192). Requiere **PowerShell 5.1+** o Terminal de Windows.
> Falta además de dónde sacar `mke2fs` y `debugfs` (e2fsprogs) en Windows: sin
> ellos `build.py` no puede crear la raíz ext2.

### 1. Rust (nightly)

```powershell
# Instalar rustup (si no lo tienes)
winget install Rustlang.Rustup
# o descargar de https://rustup.rs

# Dentro del repo: instala el nightly fijado en rust-toolchain.toml (T-219), con sus componentes
cd Portix-OS
rustup toolchain install

# Verificar (dentro del repo)
rustup show active-toolchain   # debe mostrar el canal de rust-toolchain.toml
```

### 2. Python 3

```powershell
winget install Python.Python.3
# o descargar de https://python.org

# Verificar
python --version
```

### 3. NASM

```powershell
winget install NASM.NASM
# o descargar de https://nasm.us

# Verificar
nasm --version
```

### 4. QEMU

```powershell
winget install QEMU
# o descargar de https://qemu.org
```

> La instalación por defecto ubica QEMU en `C:\Program Files\qemu\`.

### 5. MSYS2 + binutils / xorriso

```powershell
winget install MSYS2.MSYS2
```

Luego abre una terminal **MSYS2 (UCRT64 o MINGW64)** y ejecuta:

```bash
pacman -Syu --noconfirm
pacman -S --noconfirm \
    mingw-w64-x86_64-binutils \
    mingw-w64-x86_64-libisoburn \
    mingw-w64-x86_64-openssl
```

Esto instala:
- `objcopy` — convierte ELF → binary
- `xorriso` — crea imágenes ISO El Torito

Añade `C:\msys64\mingw64\bin` a tu **PATH** de sistema. `build.py` también lo detecta automáticamente.

### 6. Dependencias Python

```powershell
python -m pip install -r requirements-dev.txt
```

### 7. OVMF (sólo UEFI)

OVMF suele incluirse con QEMU. `build.py` busca en:

```
C:\Program Files\qemu\share\edk2-x86_64-code.fd
C:\Program Files\qemu\share\ovmf-x86_64.bin
```

Si no está presente, puedes obtenerlo de dos formas:

**Opción A — desde MSYS2:**
```bash
pacman -S mingw-w64-x86_64-ovmf
```

**Opción B — descarga manual:**
```
https://github.com/retrage/edk2-nightly/releases
```
Copia `OVMF_CODE.fd` a:
```
C:\Program Files\qemu\share\edk2-x86_64-code.fd
```

---

## Linux — Debian / Ubuntu

> Incluye: Ubuntu, Debian, Linux Mint, Pop!_OS, elementary OS, Kali Linux.
>
> **OpenSSL ≥ 3.4:** lo traen Debian 13 «trixie» y Ubuntu 26.04. Ubuntu 24.04
> y Debian 12 traen OpenSSL 3.0 y la build se detiene en la comprobación de
> herramientas; usa una de las versiones anteriores, un contenedor
> `debian:trixie` o un OpenSSL ≥ 3.4 propio delante en el `PATH`.

```bash
# Rust nightly
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install nightly --component rust-src
rustup default nightly

# Dependencias del sistema
sudo apt update
sudo apt install -y \
    python3 \
    python3-pip \
    python3-venv \
    nasm \
    qemu-system-x86 \
    qemu-utils \
    binutils \
    xorriso \
    mtools \
    e2fsprogs \
    ovmf \
    openssl \
    gpgv \
    xz-utils \
    zstd

# Dependencias Python (desde la raíz del clon)
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version
```

---

## Linux — Fedora / RHEL / CentOS Stream

> **Sin probar** (T-192).

> Incluye: Fedora 38+, RHEL 9+, CentOS Stream 9+, AlmaLinux, Rocky Linux.

```bash
# Rust nightly
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install nightly --component rust-src
rustup default nightly

# Dependencias del sistema
sudo dnf install -y \
    python3 \
    python3-pip \
    nasm \
    qemu-system-x86 \
    binutils \
    xorriso \
    edk2-ovmf \
    openssl \
    e2fsprogs \
    zstd

# Dependencias Python (desde la raíz del clon)
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version
```

> **RHEL / CentOS Stream:** puede que necesites habilitar el repositorio **EPEL** para `xorriso`:
> ```bash
> sudo dnf install -y epel-release
> sudo dnf install -y xorriso
> ```

---

## Linux — Arch Linux / Manjaro

> **Sin probar** (T-192).

```bash
# Rust nightly
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install nightly --component rust-src
rustup default nightly

# Dependencias del sistema
sudo pacman -Syu --noconfirm
sudo pacman -S --noconfirm \
    python \
    python-pip \
    nasm \
    qemu-system-x86 \
    binutils \
    libisoburn \
    edk2-ovmf \
    openssl \
    e2fsprogs \
    zstd

# Dependencias Python (desde la raíz del clon)
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version
```

---

## Linux — openSUSE Tumbleweed / Leap

> **Sin probar** (T-192).

```bash
# Rust nightly
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install nightly --component rust-src
rustup default nightly

# Dependencias del sistema
sudo zypper refresh
sudo zypper install -y \
    python3 \
    python3-pip \
    nasm \
    qemu-x86 \
    binutils \
    xorriso \
    qemu-ovmf-x86_64 \
    openssl \
    e2fsprogs \
    zstd

# Dependencias Python (desde la raíz del clon)
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version
```

---

## Linux — Gentoo

> **Sin probar** (T-192).

```bash
# Rust nightly (via rustup — Portage no siempre tiene la última nightly)
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install nightly --component rust-src
rustup default nightly

# Dependencias del sistema
sudo emerge --ask \
    dev-lang/python \
    dev-lang/nasm \
    app-emulation/qemu \
    sys-devel/binutils \
    dev-libs/libisoburn \
    sys-firmware/edk2-ovmf \
    dev-libs/openssl \
    sys-fs/e2fsprogs \
    app-arch/zstd

# Dependencias Python (desde la raíz del clon)
python3 -m pip install -r requirements-dev.txt
```

> Para QEMU en Gentoo, asegúrate de añadir `qemu_softmmu_targets_x86_64` a tus `USE` flags antes de hacer emerge.

---

## Linux — Alpine

> **Sin probar** (T-192). En Alpine `debugfs` va en `e2fsprogs-extra`.

> Alpine usa **musl libc**. Rust nightly con musl es completamente compatible.

```bash
# Actualizar repositorios
sudo apk update

# Rust nightly
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install nightly --component rust-src
rustup default nightly

# Dependencias del sistema
sudo apk add \
    python3 \
    py3-pip \
    nasm \
    qemu-system-x86_64 \
    binutils \
    xorriso \
    ovmf \
    openssl \
    e2fsprogs \
    e2fsprogs-extra \
    zstd

# Dependencias Python (desde la raíz del clon)
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version
```

---

## macOS

> **Sin probar** (T-192). El `e2fsprogs` de Homebrew es *keg-only*: añade su `sbin` al `PATH`.

> Requiere **macOS 12 Monterey** o superior. Compatible con Intel y Apple Silicon (M1/M2/M3).

```bash
# Instalar Homebrew si no lo tienes
/bin/bash -c "$(curl -fsSL https://raw.githubusercontent.com/Homebrew/install/HEAD/install.sh)"

# Rust nightly
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source "$HOME/.cargo/env"
rustup toolchain install nightly --component rust-src
rustup default nightly

# Dependencias del sistema
brew update
brew install \
    python3 \
    nasm \
    qemu \
    binutils \
    xorriso \
    openssl@3 \
    e2fsprogs \
    zstd

# OpenSSL y e2fsprogs de Homebrew son keg-only:
export PATH="$(brew --prefix)/opt/openssl@3/bin:$(brew --prefix)/opt/e2fsprogs/sbin:$PATH"

# OVMF — incluido en qemu de Homebrew
# Localización típica: $(brew --prefix)/share/qemu/edk2-x86_64-code.fd

# Dependencias Python (desde la raíz del clon)
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version
```

> **Apple Silicon:** QEMU corre x86_64 via TCG (emulación software). El rendimiento es más lento que en hardware nativo, pero es completamente funcional para desarrollo y pruebas.

---

## Verificación rápida

Una vez instaladas todas las dependencias, puedes verificar y compilar con:

```bash
# Limpiar artefactos anteriores
python3 scripts/build.py --clean

# Compilar todo (portix.img, ISO, VDI y VMDK) y arrancar portix.img en BIOS
python3 scripts/build.py

# Lo mismo, arrancando portix.img en UEFI (requiere OVMF)
python3 scripts/build.py --mode=uefi

# Arrancar la ISO en BIOS
python3 scripts/build.py --mode=iso

# Sólo compilar, sin QEMU
python3 scripts/build.py --no-run
```

La salida serie del núcleo va a `serial.log`; con `--display=headless` sale en la terminal (`-serial stdio`).

---

## Solución de problemas

### `objcopy` no encontrado en Windows

Asegúrate de que `C:\msys64\mingw64\bin` está en tu **PATH** de sistema (no sólo de usuario). Abre una nueva terminal después de modificar el PATH.

### `xorriso` no encontrado en RHEL / CentOS

Activa el repositorio EPEL:
```bash
sudo dnf install -y epel-release && sudo dnf install -y xorriso
```

### OVMF no detectado por `build.py`

Localiza el archivo OVMF de tu sistema y crea un symlink o copia al path esperado:

```bash
# Linux — buscar OVMF
find /usr -name "OVMF*.fd" 2>/dev/null

# macOS
find $(brew --prefix) -name "edk2-x86_64-code.fd" 2>/dev/null
```

### `rustup` falla en Alpine / musl

Instala las dependencias de build necesarias antes de rustup:
```bash
sudo apk add musl-dev gcc
```

### Las dependencias Python fallan al instalar o importar

Usa Python 3, instala el archivo completo desde la raíz y comprueba los imports:
```bash
python3 -m pip install -r requirements-dev.txt
python3 -c "import fs, pyfatfs; from PIL import Image"
```

Si `fs` no encuentra `pkg_resources`, confirma que el entorno tenga `setuptools<81`; ese límite ya está declarado en `requirements-dev.txt`.
