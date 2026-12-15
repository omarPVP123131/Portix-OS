#!/bin/bash
# Reinstala las herramientas del entorno de trabajo si el sandbox las perdió
# (rustup con el nightly fijado en rust-toolchain.toml + rust-src, nasm, QEMU, xorriso, mtools, dosfstools, pyfatfs).
set -e
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export PATH=$HOME/.cargo/bin:$PATH
CANAL="$(python3 "$ROOT/scripts/toolchain.py")"   # [T-219] nightly fijado
if ! command -v rustup >/dev/null 2>&1; then
  curl -sSf https://sh.rustup.rs -o /tmp/rustup.sh && sh /tmp/rustup.sh -y --default-toolchain "$CANAL" --profile minimal -c rust-src -c clippy -c rustfmt >/dev/null 2>&1
elif ! rustc "+$CANAL" -V >/dev/null 2>&1; then
  rustup toolchain install "$CANAL" --profile minimal -c rust-src -c clippy -c rustfmt >/dev/null 2>&1
fi
if ! command -v nasm >/dev/null 2>&1 || ! command -v qemu-system-x86_64 >/dev/null 2>&1 || ! command -v openssl >/dev/null 2>&1; then
  sudo apt-get update -qq >/dev/null 2>&1 || true
  sudo DEBIAN_FRONTEND=noninteractive apt-get install -y -qq nasm qemu-system-x86 qemu-utils xorriso mtools dosfstools binutils ovmf e2fsprogs openssl >/dev/null 2>&1
fi
# fs 2.x aún importa pkg_resources, eliminado por setuptools reciente.
# Verificar DESPUÉS de instalar; pip con salida 0 por sí solo no prueba que importe.
if ! python3 -c "import fs, pyfatfs; from PIL import Image" 2>/dev/null; then
  python3 -m pip install -q -r "$ROOT/requirements-dev.txt"
fi
python3 -c "import fs, pyfatfs; from PIL import Image; print('entorno: fs, pyfatfs y Pillow importan correctamente')"
echo "entorno: $(rustc "+$CANAL" --version | cut -d' ' -f2) nasm=$(nasm -v | cut -d' ' -f3) qemu=$(qemu-system-x86_64 --version | head -1 | cut -d' ' -f4)"
