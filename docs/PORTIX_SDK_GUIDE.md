# Guía del SDK para desarrolladores

> **Estado:** vigente · **Depende de:** [RFC-0009](plan/rfc/RFC-0009-abi-nativa.md) · **Revisado:** `2cc25e3`

> **Versión:** la publicada es 2.1.1; en desarrollo, 2.2.0-alpha.19 (`portix-rt` sigue la misma versión). La fuente de esas cifras es [`estado.json`](estado.json).
> **Lenguaje:** Rust nightly, `#![no_std]`
> **Entorno de ejecución:** Ring 3 (espacio de usuario)
>
> Revisada contra el código de `userland/crates/portix-rt`; la API no ha cambiado con las preversiones. La
> versión anterior de esta guía («v4.0 Cosmos») describía APIs que no existen
> (`portix_rt::audio`, `portix_rt::ai`, canales Fast-IPC); se han retirado.

Hay dos formas de hacer software para Portix:

1. **Binarios Linux sin modificar.** Lo más sencillo: compila para Linux
   x86-64 (glibc de Debian 13 o estático) y ejecútalo en Portix a través de la
   capa ABI. Dentro del propio sistema, desde bash, `pkg deb-add tcc libc6-dev`
   o el SDK de Debian (gcc-14, cmake, meson) compilan C/C++ en el invitado; ver
   [`BASH_Y_TERMINAL.md`](BASH_Y_TERMINAL.md) y
   [`COMPILACION_GUI_LINUX.md`](COMPILACION_GUI_LINUX.md).
2. **Aplicaciones nativas en Rust** sobre `portix-rt`, como las de
   `userland/bin/`. Es lo que describe esta guía.

---

## 1. Crear un proyecto

```bash
python3 scripts/portix_sdk.py new mi_aplicacion
python3 scripts/portix_sdk.py list        # módulos disponibles de portix-rt
```

Genera:

```text
mi_aplicacion/
├── Cargo.toml        # dependencia de userland/crates/portix-rt
├── portix-app.json   # manifiesto (nombre, versión, licencia, versión mínima de Portix)
└── src/main.rs       # punto de entrada no_std
```

`src/main.rs` generado:

```rust
#![no_std]
#![no_main]

extern crate alloc;
use portix_rt::println;

#[no_mangle]
pub extern "C" fn main(_argc: isize, _argv: *const *const u8) -> isize {
    println!("Hola desde mi_aplicacion en Portix OS {}", portix_rt::PORTIX_VERSION);
    0
}
```

---

## 2. Compilar e incluir en la imagen

Las aplicaciones nativas se compilan con el mismo target que el userland
(`userland/x86_64-userland.json`, enlazado con `rust-lld` y
`userland/linker.ld`). El camino soportado es añadirlas al workspace:

1. Mueve el proyecto a `userland/bin/mi_aplicacion/` y añade
   `"bin/mi_aplicacion"` a `members` en `userland/Cargo.toml`; cambia la ruta
   de `portix-rt` a `../../crates/portix-rt`.
2. Añade `"mi_aplicacion"` a la lista `bins` de `build_userland` en
   `scripts/build.py` para que se copie a `/bin` de la imagen.
3. `python3 scripts/build.py --no-run` y arranca la imagen: el programa queda
   en el `PATH` y se ejecuta desde bash o con `run mi_aplicacion` en la consola.

Compilación aislada del userland (sin construir imágenes):

```bash
cd userland
cargo build --release -p mi_aplicacion   # nightly de rust-toolchain.toml; .cargo/config.toml (build-std + target JSON)
```

---

## 3. Módulos de `portix-rt`

| Módulo | Qué ofrece |
|---|---|
| `portix_rt::io` | macros `print!`, `println!`, `eprint!`, `eprintln!` (fd 1 y 2) |
| `portix_rt::allocator` | asignador global de Ring 3 (`PortixAllocator`): arena que crece con `brk` en trozos de 64 KiB, clases de tamaño de 16 B a 32 KiB con listas libres y reutilización al liberar |
| `portix_rt::fs` | `open`, `read`, `write`, `stat`, `fstat`, `mkdir`, `rmdir`, `unlink`, `chdir`, `getcwd`, `pipe`, `dup`, `fcntl`, `truncate` |
| `portix_rt::process` | `fork`, `waitpid` (+ `wifexited`/`wexitstatus`…), `exit`, `getpid`, `getppid`, `uname`, `sleep`, `uptime` |
| `portix_rt::env` | `getenv`, `environ` |
| `portix_rt::net` | sockets TCP/UDP, `parse_ipv4`/`parse_ipv6`, `gethostbyname`, `ntp_query`/`ntp_query_port` (`None` si no hay respuesta NTP válida), `setsockopt` |
| `portix_rt::tls`, `portix_rt::tls13` | SHA-256, HMAC, HKDF, ChaCha20; cliente TLS 1.3 con X25519, P-256, Ed25519 y validación X.509 (lo usa `curl`) |
| `portix_rt::ipc` | mensajes del núcleo entre procesos: `send_message`, `recv_message`, `try_recv_message` (`KernelMessage`: pid de origen y destino, tipo y 40 bytes de datos) |
| `portix_rt::gfx` | utilidades de framebuffer, `get_mouse`, `poll_key` |
| `portix_rt::lkm` | `init_module`, `delete_module`, `query_module` |
| `portix_rt::mem` | `memcpy`, `memset`, `memmove`, `memcmp` y `strlen` (símbolos C del runtime que enlaza el código de usuario) |
| `portix_rt::syscall` | llamadas al sistema en crudo (`sys_*`), p. ej. `sys_sysinfo(&mut SysInfo)` |
| `portix_rt::PORTIX_VERSION` | `"2.2.0-alpha.19"` |

Ejemplo de lectura y escritura de ficheros:

```rust
use portix_rt::fs;

let _ = fs::write("/tmp/mi_app.conf", b"modo=1\n");
if let Ok(contenido) = fs::read("/tmp/mi_app.conf") {
    // procesar contenido...
}
```

Ejemplo con `sysinfo`:

```rust
use portix_rt::{println, syscall};

let mut info = syscall::SysInfo::default();
if syscall::sys_sysinfo(&mut info) == 0 {
    println!("RAM total: {} MB", info.totalram / (1024 * 1024));
    println!("RAM libre: {} MB", info.freeram / (1024 * 1024));
}
```

---

## 4. Empaquetar

```bash
python3 scripts/portix_sdk.py package mi_aplicacion
```

Escribe `build/dist/mi_aplicacion.pkg` (cabecera `PORTIX-PACKAGE-V1.0` +
fuente) e imprime su SHA-256. **No hay firma criptográfica**: la suma sólo
detecta corrupción. Los paquetes del repositorio de `pkg` y los `.deb`/`.apk`
de terceros sí se verifican (SHA-256 del índice y firmas OpenPGP/RSA).
