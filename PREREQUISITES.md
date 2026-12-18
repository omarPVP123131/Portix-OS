# Portix OS — Prerequisites

> **Estado:** vigente · **Depende de:** — · **Revisado:** `3f5467e`

> Dependencias necesarias para compilar y ejecutar Portix OS.
>
> Cada sección de sistema dice si está **probada**: el job «Plataformas»
> ([`.github/workflows/plataformas.yml`](.github/workflows/plataformas.yml)) pega su
> bloque tal cual en un contenedor limpio de ese sistema (o en un runner de macOS) y
> construye Portix con `scripts/build.py --no-run`. Corre en cada cambio de esta guía
> y cada semana; `scripts/probar_prerequisitos.py --comprobar` (en `check_repo`) falla si
> una sección dice «probada» y el job no la prueba, o al revés. Windows y Gentoo se
> retiraron: ver [Sistemas retirados](#sistemas-retirados).

---

## Tabla de contenidos

- [Dependencias requeridas](#dependencias-requeridas)
- [Linux — Debian / Ubuntu](#linux--debian--ubuntu)
- [Linux — Fedora](#linux--fedora)
- [Linux — Arch Linux](#linux--arch-linux)
- [Linux — openSUSE Tumbleweed](#linux--opensuse-tumbleweed)
- [Linux — Alpine](#linux--alpine)
- [macOS](#macos)
- [Sistemas retirados](#sistemas-retirados)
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
| **binutils** (`objcopy`, `nm`) | 2.38+ | conversión de binarios ELF → raw |
| **Compilador de C** (`cc`) | — | enlazar los build scripts y macros de cargo en el anfitrión (`gcc`; en macOS, las Command Line Tools de Xcode) |
| **curl** y **git** | — | instalar rustup y clonar el repositorio |
| **OpenSSL** | **3.4+** | generar la PKI reproducible y los certificados de prueba (`-not_before`/`-not_after`); `build.py` se detiene con un aviso si es más antiguo |
| **xorriso** | 1.5+ | generar imágenes ISO El Torito |
| **Dependencias Python** | `requirements-dev.txt` | imágenes FAT/UEFI, pruebas y capturas |
| **OVMF** | — | *(sólo UEFI)* firmware EFI para QEMU |
| **e2fsprogs** (`mke2fs`, `debugfs`) | 1.46+ | crear la raíz ext2 de 2 GiB con `mke2fs -d` y fijar propietarios y permisos con `debugfs`; sin ellos la build falla |
| **zstd** | — | descomprimir los `.deb` del sistema base (`data.tar.zst`) |
| **qemu-utils** (`qemu-img`) | 7.0+ | convertir a VDI/VMDK |
| **gpgv** | — | verificar la firma de Debian al inyectar bash/nano (sin él sólo se avisa; la CI lo exige) |
| **Red** | — | la primera build descarga ~16 MB de `deb.debian.org` (25 paquetes: bash, nano, coreutils, grep, sed, findutils, diffutils, less y sus bibliotecas; ~61 MB instalados); `--sin-base` lo omite |

> Las dependencias de Python van en un entorno virtual `.venv` en la raíz del clon: los
> sistemas actuales no dejan instalar con `pip` en el Python del sistema (PEP 668). Incluye
> `fs`, `pyfatfs`, el pin `setuptools<81` necesario para `pkg_resources`, `zstandard` y Pillow.
> Antes de construir, en cada terminal nueva: `source .venv/bin/activate`.

---

## Linux — Debian / Ubuntu

> **Probada** (T-192) en `debian:trixie` y `ubuntu:26.04`. Vale para sus derivadas
> (Linux Mint, Pop!_OS…) si su base trae **OpenSSL ≥ 3.4**: Debian 12 y Ubuntu 24.04 traen
> 3.0 y la build se detiene en la comprobación de herramientas (ver
> [Sistemas retirados](#sistemas-retirados)).

Desde la raíz del clon (`cd Portix-OS`):

```bash
# Dependencias del sistema
sudo apt-get update
sudo apt-get install -y \
    ca-certificates curl git gcc libc6-dev \
    python3 python3-venv \
    nasm binutils xorriso mtools e2fsprogs zstd gpgv xz-utils openssl \
    qemu-system-x86 qemu-utils ovmf
# Rust: rustup y, dentro del repo, el nightly fijado en rust-toolchain.toml con sus componentes
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none
. "$HOME/.cargo/env"
rustup toolchain install

# Python: entorno virtual en la raíz del clon
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version && openssl version
```

---

## Linux — Fedora

> **Probada** (T-192) en `fedora:latest`. RHEL, CentOS Stream, AlmaLinux y Rocky Linux
> **no**: traen OpenSSL < 3.4 (ver [Sistemas retirados](#sistemas-retirados)).

Desde la raíz del clon (`cd Portix-OS`):

```bash
# Dependencias del sistema
sudo dnf install -y \
    git gcc \
    python3 \
    nasm binutils xorriso e2fsprogs zstd gnupg2 openssl \
    qemu-system-x86 qemu-img edk2-ovmf
# Rust: rustup y, dentro del repo, el nightly fijado en rust-toolchain.toml con sus componentes
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none
. "$HOME/.cargo/env"
rustup toolchain install

# Python: entorno virtual en la raíz del clon
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version && openssl version
```

---

## Linux — Arch Linux

> **Probada** (T-192) en `archlinux:latest`. Las derivadas que van por detrás de Arch
> (Manjaro…) no se prueban.

Desde la raíz del clon (`cd Portix-OS`):

```bash
# Dependencias del sistema
sudo pacman -Syu --noconfirm
sudo pacman -S --needed --noconfirm \
    curl git gcc \
    python \
    nasm binutils libisoburn e2fsprogs zstd gnupg openssl \
    qemu-system-x86 qemu-img edk2-ovmf
# Rust: rustup y, dentro del repo, el nightly fijado en rust-toolchain.toml con sus componentes
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none
. "$HOME/.cargo/env"
rustup toolchain install

# Python: entorno virtual en la raíz del clon
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version && openssl version
```

---

## Linux — openSUSE Tumbleweed

> **Probada** (T-192) en `opensuse/tumbleweed`. Leap **no**: trae OpenSSL < 3.4 (ver
> [Sistemas retirados](#sistemas-retirados)).

Desde la raíz del clon (`cd Portix-OS`):

```bash
# Dependencias del sistema
sudo zypper --non-interactive refresh
sudo zypper --non-interactive install \
    curl git gcc \
    python3 \
    nasm binutils xorriso e2fsprogs zstd gpg2 openssl \
    qemu-x86 qemu-tools qemu-ovmf-x86_64
# Rust: rustup y, dentro del repo, el nightly fijado en rust-toolchain.toml con sus componentes
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none
. "$HOME/.cargo/env"
rustup toolchain install

# Python: entorno virtual en la raíz del clon
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version && openssl version
```

---

## Linux — Alpine

> **Probada** (T-192) en `alpine:latest`. Alpine usa musl: rustup instala el nightly para
> `x86_64-unknown-linux-musl`, y `gcc` necesita `musl-dev` para enlazar. `debugfs` va en
> `e2fsprogs-extra`. Alpine no trae bash: el bloque también vale en su `sh`.

Desde la raíz del clon (`cd Portix-OS`):

```bash
# Dependencias del sistema
sudo apk update
sudo apk add \
    curl git gcc musl-dev \
    python3 \
    nasm binutils xorriso e2fsprogs e2fsprogs-extra zstd gpgv openssl \
    qemu-system-x86_64 qemu-img ovmf
# Rust: rustup y, dentro del repo, el nightly fijado en rust-toolchain.toml con sus componentes
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none
. "$HOME/.cargo/env"
rustup toolchain install

# Python: entorno virtual en la raíz del clon
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version && openssl version
```

---

## macOS

> **Probada** (T-192) en el runner `macos-latest` de GitHub (Apple Silicon). Hacen falta
> [Homebrew](https://brew.sh) y las Command Line Tools de Xcode (`xcode-select --install`).
> `binutils`, `openssl@3` y `e2fsprogs` de Homebrew son *keg-only*: el bloque los pone
> delante en el `PATH` (en una terminal nueva hay que repetir ese `export`). QEMU corre
> x86_64 por emulación (TCG), más lento que con KVM.

Desde la raíz del clon (`cd Portix-OS`):

```bash
# Dependencias del sistema
brew update
brew install \
    python3 \
    nasm binutils xorriso e2fsprogs zstd gnupg openssl@3 \
    qemu

# binutils, openssl@3 y e2fsprogs son keg-only
export PATH="$(brew --prefix)/opt/binutils/bin:$(brew --prefix)/opt/openssl@3/bin:$(brew --prefix)/opt/e2fsprogs/sbin:$(brew --prefix)/opt/e2fsprogs/bin:$PATH"

# Rust: rustup y, dentro del repo, el nightly fijado en rust-toolchain.toml con sus componentes
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain none
. "$HOME/.cargo/env"
rustup toolchain install

# Python: entorno virtual en la raíz del clon
python3 -m venv .venv
. .venv/bin/activate
python3 -m pip install -r requirements-dev.txt

# Verificar
rustc --version && nasm --version && qemu-system-x86_64 --version && openssl version
```

---

## Sistemas retirados

Estas secciones se quitaron porque nadie las probaba y no hay forma razonable de que el job
«Plataformas» lo haga (T-192):

- **Windows (nativo).** No hay de dónde sacar `mke2fs` y `debugfs`, y sin ellos
  `build.py` no puede crear la raíz ext2. En Windows, usa **WSL 2** con Ubuntu 26.04 o
  Debian 13 y sigue la sección [Debian / Ubuntu](#linux--debian--ubuntu) dentro de WSL.
  WSL no se prueba aparte: lo probado es esa sección en un contenedor.
- **Gentoo.** Compilar QEMU y el resto desde Portage en cada prueba costaría horas. Las
  herramientas son las mismas de la tabla de arriba; quien use Gentoo puede seguir la
  sección más parecida, sin garantía.
- **OpenSSL < 3.4.** Debian 12, Ubuntu 24.04, RHEL/CentOS Stream/AlmaLinux/Rocky 9 y 10
  y openSUSE Leap. `build.py` se detiene en la comprobación de herramientas: la PKI de
  prueba usa `-not_before`/`-not_after`. Usa un contenedor `debian:trixie` o un
  OpenSSL ≥ 3.4 propio delante en el `PATH`.

---

## Verificación rápida

Una vez instaladas todas las dependencias, con el entorno virtual activo (`source .venv/bin/activate`):

```text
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

### OVMF no detectado por `build.py`

Localiza el archivo OVMF de tu sistema y crea un symlink o copia al path esperado:

```text
# Linux — buscar OVMF
find /usr -name "OVMF*.fd" 2>/dev/null

# macOS
find $(brew --prefix) -name "edk2-x86_64-code.fd" 2>/dev/null
```

### `error: externally-managed-environment` al instalar con `pip`

El Python del sistema no admite `pip install` (PEP 668). Crea y activa el entorno virtual
de la sección de tu sistema (`python3 -m venv .venv` y `source .venv/bin/activate`) e
instala dentro.

### Las dependencias Python fallan al importar

Con el entorno virtual activo, comprueba los imports:

```text
python3 -c "import fs, pyfatfs, zstandard; from PIL import Image"
```

Si `fs` no encuentra `pkg_resources`, confirma que el entorno tenga `setuptools<81`; ese límite ya está declarado en `requirements-dev.txt`.
