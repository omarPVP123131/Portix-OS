#!/usr/bin/env bash
# scripts/rust-setup.sh — Build PORTIX 100% Rust Ring-3 Workspace
#
# Requiere el nightly fijado en rust-toolchain.toml (T-219), con rust-src:
#   rustup toolchain install "$(python3 scripts/toolchain.py)"   (rustup lee los componentes del fichero)

set -e

export PATH="$HOME/.cargo/bin:$PATH"

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
ROOT="$SCRIPT_DIR/.."
USERLAND_DIR="$ROOT/userland"

echo "=== Building Portix Userland Workspace (100% Pure Rust) ==="
CANAL="$(python3 "$SCRIPT_DIR/toolchain.py")"
cd "$USERLAND_DIR"
cargo "+$CANAL" build --release -Z build-std=core,alloc

echo ""
echo "=== Portix Userland Binaries ==="
ls -lh "$USERLAND_DIR/target/x86_64-userland/release" | grep -v "\.d$" || true

echo ""
echo "Done! 100% Pure Rust Ring-3 userland successfully built."

