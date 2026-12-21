// userland/bin/portix-wl/src/main.rs — Compositor Wayland de Portix.
//
// `portix-wl --serve [--gl] [--once] [--client] [--exec <ruta> [args...]]`
// atiende clientes Wayland de verdad (protocolo en `real.rs`): es lo que usa
// la sonda gráfica T-006 con programas GTK/Cairo de Debian.
//
// [2.2.0] Fuera el «autotest» de maqueta (`WaylandHybridCompositor`): sin
// argumentos imprimía «XWayland», «GTK4/Qt6», «Vulkan 1.3», «HDR10», «Portix
// OS v3.1 'Aether' con 1,800 fases» y `[EPIC-3x-PASS]` con superficies de
// Firefox y VS Code inventadas, y acababa en «self-test passed».
#![no_std]
#![no_main]

extern crate alloc;

mod real;

use alloc::vec::Vec;
use portix_rt::println;

fn usage() {
    println!("Uso: portix-wl --serve [--gl] [--once] [--client] [--exec <ruta> [args...]]");
    println!("  --serve   atiende clientes Wayland en /tmp/wayland-0");
    println!("  --gl      superficies con el camino GL");
    println!("  --once    termina cuando se cierra el primer cliente");
    println!("  --client  lanza el cliente de prueba interno");
    println!("  --exec    lanza <ruta> como cliente");
    println!("  --simulate-wm  bucle del WM sin pantalla (prueba T-249)");
}

#[no_mangle]
pub extern "C" fn main(argc: isize, argv: *const *const u8) -> isize {
    let mut show_version = false;
    let mut serve = false;
    let mut gl = false;
    let mut once = false;
    let mut client = false;
    let mut simulate_wm = false;
    let mut exec_args: Vec<&[u8]> = Vec::new();
    let mut index = 1isize;
    while index < argc {
        if argv.is_null() { break; }
        let arg = unsafe { *argv.offset(index) };
        if arg.is_null() { index += 1; continue; }
        let mut len = 0isize;
        while unsafe { *arg.offset(len) } != 0 { len += 1; }
        let bytes = unsafe { core::slice::from_raw_parts(arg, len as usize) };
        match bytes {
            b"--version" | b"-v" | b"version" => show_version = true,
            b"--serve" => serve = true,
            b"--gl" => gl = true,
            b"--once" => once = true,
            b"--client" => client = true,
            b"--simulate-wm" => simulate_wm = true,
            b"--exec" => {
                index += 1;
                while index < argc {
                    let sub = unsafe { *argv.offset(index) };
                    if !sub.is_null() {
                        let mut slen = 0isize;
                        while unsafe { *sub.offset(slen) } != 0 { slen += 1; }
                        exec_args.push(unsafe { core::slice::from_raw_parts(sub, slen as usize) });
                    }
                    index += 1;
                }
                break;
            }
            b"--help" | b"-h" => { usage(); return 0; }
            _ => {
                println!("portix-wl: argumento desconocido; use --serve [--once] [--exec <ruta> [args...]]");
                return 2;
            }
        }
        index += 1;
    }
    if serve && simulate_wm {
        return real::run_wm_sim() as isize;
    }
    if serve {
        if !exec_args.is_empty() {
            if gl { return real::run_exec_gl(once, Some((exec_args[0], &exec_args[..])), false) as isize; }
            return real::run_exec(once, Some((exec_args[0], &exec_args[..])), false) as isize;
        }
        if gl { return real::run_gl(once, client) as isize; }
        return real::run(once, client) as isize;
    }
    if once || client || !exec_args.is_empty() {
        println!("portix-wl: --once/--client/--exec requieren --serve");
        return 2;
    }
    if show_version {
        println!("portix-wl {} (compositor Wayland de Portix)", portix_rt::PORTIX_VERSION);
        return 0;
    }
    usage();
    2
}
