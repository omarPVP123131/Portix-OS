#![no_std]
#![no_main]

extern crate alloc;

mod line_termios;

// Submódulos separados de este fichero (T-269); se reexportan enteros.
mod environment;
mod jobs;
mod execute;
use environment::*;
use jobs::*;
use execute::*;

use alloc::vec::Vec;
use alloc::string::{String, ToString};
use core::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use portix_rt::{
    println, print, yield_now, getuid, getgid, uptime, fork, waitpid, exit,
    dup2, pipe, File, O_RDONLY, O_WRONLY, O_CREAT, O_TRUNC, O_APPEND, chdir, getcwd
};

static LAST_STATUS: AtomicI32 = AtomicI32::new(0);

// [T-022] Entrada interactiva dinámica con un límite explícito de 4 KiB.
// Los argumentos no tienen un búfer individual de 128 bytes: execve aplica
// sus propios límites POSIX y devuelve E2BIG cuando corresponde.
const LINEA_MAX: usize = 4096;

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, envp: *const *const u8) -> i32 {
    entorno_inicial(envp);
    // [CONTROL DE TRABAJOS] el shell es líder de su propio grupo y dueño de la terminal.
    let me = portix_rt::syscall::sys_getpid() as u64;
    // Como en bash, sólo el shell interactivo (sin `-c`/guion) dirige el
    // control de trabajos: crea grupos para sus hijos y les cede la terminal.
    // Un `sh -c` (lanzado por tubería, por otro shell o por el servidor de
    // ventanas) trabaja en el grupo heredado y nunca toca la terminal; si la
    // tocara desde segundo plano recibiría SIGTTOU del núcleo.
    CONTROL_TRABAJOS.store(argc < 2, Ordering::Relaxed);
    if control_trabajos() { let _ = portix_rt::syscall::sys_setpgid(0, me); }
    SHELL_PGID.store(me as i32, Ordering::Relaxed);
    // El shell interactivo reclama la terminal al arrancar; si está en segundo
    // plano (`sh &`), el núcleo lo detiene con SIGTTOU hasta que lo traigan con `fg`.
    if argc < 2 { tcsetpgrp(me as i32); }
    // If run with -c "command string" or "script.sh", execute and exit
    if argc >= 2 && !argv.is_null() {
        unsafe {
            let arg1_ptr = *argv.add(1);
            if !arg1_ptr.is_null() {
                let mut alen = 0;
                while *arg1_ptr.add(alen) != 0 { alen += 1; }
                if let Ok(arg1) = core::str::from_utf8(core::slice::from_raw_parts(arg1_ptr, alen)) {
                    if arg1 == "-c" && argc >= 3 {
                        // `sh -c cmd arg...`: la consola del núcleo no procesa comillas,
                        // así que se reúnen todos los argumentos y se retira un par de
                        // comillas envolventes si las hay.
                        let mut cmd_str = String::new();
                        for i in 2..argc as usize {
                            let cmd_ptr = *argv.add(i);
                            if cmd_ptr.is_null() { break; }
                            let mut clen = 0;
                            while *cmd_ptr.add(clen) != 0 { clen += 1; }
                            if let Ok(t) = core::str::from_utf8(core::slice::from_raw_parts(cmd_ptr, clen)) {
                                if !cmd_str.is_empty() { cmd_str.push(' '); }
                                cmd_str.push_str(t);
                            }
                        }
                        let t = cmd_str.trim();
                        let t = if t.len() >= 2 && ((t.starts_with('\'') && t.ends_with('\'')) || (t.starts_with('"') && t.ends_with('"'))) { &t[1..t.len() - 1] } else { t };
                        return execute_command_line(t);
                    } else if !arg1.starts_with('-') {
                        // Execute script file
                        if let Ok(f) = File::open(arg1, O_RDONLY) {
                            let mut buf = [0u8; 8192];
                            if let Ok(n) = f.read(&mut buf) {
                                let script_content = core::str::from_utf8(&buf[..n]).unwrap_or("");
                                let mut last = 0;
                                for line in script_content.lines() {
                                    last = execute_command_line(line);
                                }
                                return last;
                            }
                        } else {
                            println!("sh: no se pudo abrir el script '{}'", arg1);
                            return 127;
                        }
                    }
                }
            }
        }
    }

    // Interactive Mode
    // Shell interactivo: dueño de la terminal, inmune a ^C/^Z (POSIX 2.11).
    disposicion_tty(true);
    println!("Portix OS - Ring-3 Shell {}", portix_rt::PORTIX_VERSION);
    println!("Escribe 'help' para comandos disponibles o 'exit' para salir.");

    let mut line_buf: Vec<u8> = Vec::new();
    let mut line_rechazados: usize;
    // Leer por lotes evita una syscall/traza por carácter. Los índices se
    // conservan entre órdenes: si CR y LF (o más type-ahead) llegan en el mismo
    // lote, los bytes posteriores se consumen después de ejecutar la primera.
    let mut read_buf = [0u8; 256];
    let mut read_pos = 0usize;
    let mut read_len = 0usize;

    loop {
        let saved_termios = line_termios::begin_line();  // [T-248]
        let mut cwd_buf = [0u8; 128];
        let cwd_str = if let Ok(len) = getcwd(&mut cwd_buf) {
            core::str::from_utf8(&cwd_buf[..len]).unwrap_or("/")
        } else {
            "/"
        };

        let is_root = getuid() == 0;
        let prompt_char = if is_root { "#" } else { "$" };
        print!("portix:{}{}> ", cwd_str, prompt_char);

        line_buf.clear();
        line_rechazados = 0;
        loop {
            let b = loop {
                if read_pos < read_len {
                    let b = read_buf[read_pos];
                    read_pos += 1;
                    break b;
                }
                let ret = portix_rt::syscall::sys_read(0, read_buf.as_mut_ptr(), read_buf.len());
                if ret > 0 {
                    read_len = ret as usize;
                    read_pos = 0;
                } else {
                    yield_now();
                }
            };

            if b == b'\n' || b == b'\r' {
                println!();
                break;
            } else if b == 0x08 || b == 0x7F {
                if line_rechazados > 0 {
                    line_rechazados -= 1;
                    print!("\x08 \x08");
                } else if line_buf.pop().is_some() {
                    print!("\x08 \x08");
                }
            } else if b >= 0x20 {
                // Se muestra también el exceso para que retroceso corresponda a
                // lo visible. Sólo los primeros LINEA_MAX bytes se almacenan.
                print!("{}", b as char);
                if line_rechazados == 0 && line_buf.len() < LINEA_MAX && line_buf.try_reserve(1).is_ok() {
                    line_buf.push(b);
                } else {
                    line_rechazados = line_rechazados.saturating_add(1);
                }
            }
        }

        line_termios::end_line(saved_termios);
        if line_rechazados > 0 {
            println!("portix-sh: Linea demasiado larga o sin memoria (maximo 4096 bytes); orden descartada");
            continue;
        }
        if line_buf.is_empty() {
            continue;
        }

        match core::str::from_utf8(&line_buf) {
            Ok(cmd_line) => { execute_command_line(cmd_line); }
            Err(_) => println!("portix-sh: entrada no UTF-8; orden descartada"),
        }
    }
}
