#!/usr/bin/env python3
"""
scripts/portix_sdk.py — Generador de aplicaciones nativas para Portix OS 2.x

Herramienta para desarrolladores que permite:
  - Crear una aplicación nativa en Rust `no_std` sobre portix-rt (`new <nombre>`)
  - Empaquetar el proyecto en un `.pkg` con su suma SHA-256 (`package [dir]`).
    El paquete NO lleva firma criptográfica: la suma sólo detecta corrupción.
  - Listar los módulos reales de portix-rt (`list`)

La compilación de la aplicación se hace con el mismo target que el userland
(`userland/x86_64-userland.json`); ver docs/PORTIX_SDK_GUIDE.md.
"""

import os
import argparse
import hashlib
import json

CYAN = "\033[36m"
GREEN = "\033[32m"
YELLOW = "\033[33m"
BOLD = "\033[1m"
RESET = "\033[0m"

RAIZ = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))


def _version_portix():
    """Versión del producto: única fuente en kernel/src/version.rs."""
    ruta = os.path.join(RAIZ, "kernel", "src", "version.rs")
    try:
        with open(ruta, encoding="utf-8") as f:
            for linea in f:
                if linea.startswith("pub const PORTIX_VERSION:"):
                    return linea.split('"')[1]
    except OSError:
        pass
    return "2.x"


PORTIX_VERSION = _version_portix()

# Módulos públicos de userland/crates/portix-rt/src/lib.rs (2.2.0-alpha.13).
APIS = [
    ("portix_rt::io", "print!/println!/eprint!/eprintln! sobre fd 1 y 2"),
    ("portix_rt::fs", "open, read, write, stat, mkdir, unlink, chdir, getcwd, pipe, dup, fcntl"),
    ("portix_rt::process", "fork, waitpid, exit, getpid, uname, sleep, uptime"),
    ("portix_rt::env", "getenv, environ"),
    ("portix_rt::net", "sockets TCP/UDP, IPv4/IPv6, gethostbyname, ntp_query"),
    ("portix_rt::tls / tls13", "SHA-256, HMAC, HKDF, ChaCha20 y cliente TLS 1.3 (X25519, P-256, Ed25519, X.509)"),
    ("portix_rt::ipc", "mensajes del núcleo entre procesos: send_message, recv_message"),
    ("portix_rt::gfx", "acceso básico a framebuffer, ratón y teclado"),
    ("portix_rt::lkm", "init_module, delete_module, query_module"),
    ("portix_rt::syscall", "llamadas al sistema en crudo (sys_*)"),
]


def print_banner():
    print(f"{BOLD}{CYAN}╔══════════════════════════════════════════════════════════════════════╗{RESET}")
    print(f"{BOLD}{CYAN}║{f'PORTIX OS {PORTIX_VERSION} — SDK PARA DESARROLLADORES':^70}║{RESET}")
    print(f"{BOLD}{CYAN}║{'Plantillas Rust no_std • portix-rt • paquetes .pkg':^70}║{RESET}")
    print(f"{BOLD}{CYAN}╚══════════════════════════════════════════════════════════════════════╝{RESET}\n")


CARGO_TOML_TEMPLATE = """[package]
name = "{app_name}"
version = "0.1.0"
edition = "2021"

[dependencies]
portix-rt = {{ path = "{rt_path}" }}

[[bin]]
name = "{app_name}"
path = "src/main.rs"
"""

# Plantilla con llaves de Rust escapadas ({{ }}) para str.format.
MAIN_RS_TEMPLATE = """//! Aplicación nativa para Portix OS {portix_version}
//! Generada con scripts/portix_sdk.py

#![no_std]
#![no_main]

extern crate alloc;
use portix_rt::println;

#[no_mangle]
pub extern "C" fn main(_argc: isize, _argv: *const *const u8) -> isize {{
    println!("Hola desde {app_name} en Portix OS {{}}", portix_rt::PORTIX_VERSION);
    println!("Aplicacion nativa en Ring 3 enlazada con portix-rt.");
    // Codigo principal de la aplicacion aqui
    0
}}
"""


def cmd_new(app_name, target_dir):
    """Crea un nuevo proyecto de aplicación nativa en Rust para Portix OS."""
    app_dir = os.path.join(target_dir, app_name)
    if os.path.exists(app_dir):
        print(f"{YELLOW}[AVISO] El directorio '{app_dir}' ya existe.{RESET}")
        return False

    os.makedirs(os.path.join(app_dir, "src"), exist_ok=True)
    rt_path = os.path.join(RAIZ, "userland", "crates", "portix-rt")

    with open(os.path.join(app_dir, "Cargo.toml"), "w", encoding="utf-8") as f:
        f.write(CARGO_TOML_TEMPLATE.format(app_name=app_name, rt_path=rt_path))
    with open(os.path.join(app_dir, "src", "main.rs"), "w", encoding="utf-8") as f:
        f.write(MAIN_RS_TEMPLATE.format(app_name=app_name, portix_version=PORTIX_VERSION))

    manifest = {
        "name": app_name,
        "version": "0.1.0",
        "description": f"Aplicacion nativa {app_name} para Portix OS",
        "category": "Desarrollo",
        "author": "",
        "license": "GPL-3.0",
        "portix_min_version": PORTIX_VERSION,
        "target_arch": ["x86_64"],
    }
    with open(os.path.join(app_dir, "portix-app.json"), "w", encoding="utf-8") as f:
        json.dump(manifest, f, indent=2, ensure_ascii=False)

    print(f"  {GREEN}✓{RESET} Proyecto '{BOLD}{app_name}{RESET}' creado en: {app_dir}")
    print("    • Cargo.toml (dependencia de portix-rt)")
    print("    • src/main.rs (código fuente Rust `no_std`)")
    print("    • portix-app.json (manifiesto del paquete)")
    print("\nCompilación: ver docs/PORTIX_SDK_GUIDE.md (target userland/x86_64-userland.json).")
    return True


def cmd_package(app_dir, dist_dir):
    """Empaqueta un proyecto en un .pkg con suma SHA-256 (sin firma)."""
    manifest_path = os.path.join(app_dir, "portix-app.json")
    if not os.path.exists(manifest_path):
        print(f"{YELLOW}[ERROR] No se encontró 'portix-app.json' en {app_dir}{RESET}")
        return False

    with open(manifest_path, "r", encoding="utf-8") as f:
        manifest = json.load(f)

    app_name = manifest.get("name", "app")
    pkg_path = os.path.join(dist_dir, f"{app_name}.pkg")
    print(f"[*] Empaquetando '{app_name}'...")

    pkg_data = bytearray()
    header = f"PORTIX-PACKAGE-V1.0\nNAME={app_name}\nVERSION={manifest.get('version', '1.0.0')}\n".encode("utf-8")
    pkg_data.extend(header)
    src_main = os.path.join(app_dir, "src", "main.rs")
    if os.path.exists(src_main):
        with open(src_main, "rb") as f:
            pkg_data.extend(f.read())

    h = hashlib.sha256(pkg_data).hexdigest()
    os.makedirs(dist_dir, exist_ok=True)
    with open(pkg_path, "wb") as f:
        f.write(pkg_data)

    print(f"  {GREEN}✓{RESET} Paquete generado en: {pkg_path} ({len(pkg_data)} bytes)")
    print(f"  {GREEN}✓{RESET} SHA-256: {h} (suma de integridad; el paquete no va firmado)")
    return True


def main():
    print_banner()
    parser = argparse.ArgumentParser(description=f"SDK de Portix OS {PORTIX_VERSION}")
    subparsers = parser.add_subparsers(dest="subcommand", help="Comandos disponibles")

    p_new = subparsers.add_parser("new", help="Crear un nuevo proyecto nativo")
    p_new.add_argument("name", help="Nombre de la nueva aplicación")
    p_new.add_argument("--path", default=".", help="Directorio destino (por defecto: actual)")

    p_pkg = subparsers.add_parser("package", help="Empaquetar un proyecto en build/dist/<nombre>.pkg")
    p_pkg.add_argument("path", default=".", nargs="?", help="Directorio del proyecto")

    subparsers.add_parser("list", help="Listar los módulos de portix-rt")

    args = parser.parse_args()
    dist_dir = os.path.join(RAIZ, "build", "dist")

    if args.subcommand == "new":
        cmd_new(args.name, args.path)
    elif args.subcommand == "package":
        cmd_package(args.path, dist_dir)
    elif args.subcommand == "list":
        print(f"{BOLD}[*] Módulos de portix-rt {PORTIX_VERSION}:{RESET}\n")
        for name, desc in APIS:
            print(f"  • {CYAN}{name:<24}{RESET} : {desc}")
    else:
        parser.print_help()


if __name__ == "__main__":
    main()
