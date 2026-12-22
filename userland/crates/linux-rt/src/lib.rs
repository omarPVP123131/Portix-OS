//! [T-283, RFC-0005] Runtime mínimo de los programas de prueba con personalidad `linux`.
//!
//! Un binario sin la nota ELF «Portix» es, para el núcleo, un binario de Linux: sólo puede
//! usar la puerta `syscall` con los números de Linux x86_64. `portix-rt` llama por `int 0x80`
//! (la puerta nativa), así que estos programas no lo usan: este crate les da la entrada
//! (`_start`), las llamadas por `syscall`, `print!`/`println!` sobre el fd 1 y el manejador de
//! pánico, sin montículo. La build les quita la nota al copiarlos a la imagen
//! (`scripts/builder/userland.py`, `LINUX_BINS`).
#![no_std]

pub mod io;
pub mod signal;
pub mod sys;
mod entry;
mod mem;
mod panic;

pub use io::{_print, arg, arg_number};
