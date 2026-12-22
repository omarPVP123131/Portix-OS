//! Lectura de los argumentos de la línea de órdenes (`--wayland-*`, `--session`).
//!
//! Separado de `main.rs` sin cambios en el código (T-268).

use super::*;

pub(super) fn argument_present(argc: i32, argv: *const *const u8, expected: &[u8]) -> bool {
    if argc <= 1 || argv.is_null() { return false; }
    for i in 1..argc as usize {
        let arg = unsafe { *argv.add(i) };
        if arg.is_null() { continue; }
        let mut len = 0usize;
        while len < 256 && unsafe { *arg.add(len) } != 0 { len += 1; }
        if len == expected.len() {
            let bytes = unsafe { core::slice::from_raw_parts(arg, len) };
            if bytes == expected { return true; }
        }
    }
    false
}

pub(super) fn argument_exec_slice<'a>(argc: i32, argv: *const *const u8) -> alloc::vec::Vec<&'a [u8]> {
    argument_exec_multi(argc, argv).into_iter().next().unwrap_or_default()
}

// [MILESTONE2] Todos los comandos tras cada --wayland-exec (multiventana).
pub(super) fn argument_exec_multi<'a>(argc: i32, argv: *const *const u8) -> alloc::vec::Vec<alloc::vec::Vec<&'a [u8]>> {
    let mut groups: alloc::vec::Vec<alloc::vec::Vec<&'a [u8]>> = alloc::vec::Vec::new();
    if argc <= 1 || argv.is_null() { return groups; }
    let mut i = 1usize;
    while i < argc as usize {
        let arg = unsafe { *argv.add(i) };
        if arg.is_null() { i += 1; continue; }
        let mut len = 0usize;
        while len < 512 && unsafe { *arg.add(len) } != 0 { len += 1; }
        let bytes = unsafe { core::slice::from_raw_parts(arg, len) };
        if bytes == b"--wayland-exec" {
            let mut group: alloc::vec::Vec<&'a [u8]> = alloc::vec::Vec::new();
            i += 1;
            while i < argc as usize {
                let sub = unsafe { *argv.add(i) };
                if sub.is_null() { i += 1; continue; }
                let mut slen = 0usize;
                while slen < 512 && unsafe { *sub.add(slen) } != 0 { slen += 1; }
                let sb = unsafe { core::slice::from_raw_parts(sub, slen) };
                if sb == b"--wayland-exec" { break; }
                group.push(sb);
                i += 1;
            }
            if !group.is_empty() { groups.push(group); }
            continue;
        }
        i += 1;
    }
    groups
}


// ── Main Entry Point ────────────────────────────────────────────────────────
