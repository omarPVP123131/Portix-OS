// recuperacion — consola de recuperación de Portix (T-111 L3, RFC-0015)
//
// Las órdenes de mantenimiento del núcleo (instalar en un disco, persistencia, registro del
// núcleo, trazas) desde una terminal, por /dev/recuperacion (sólo root): se escribe la orden y se
// lee la salida del mismo dispositivo.
//
//   recuperacion                 consola: una orden por línea («ayuda», «salir»)
//   recuperacion instalar        asistente: elige el disco, confirma e instala
//   recuperacion ORDEN [ARGS]    una sola orden (p. ej. `recuperacion dmesg -g ext2`)
//
// Las órdenes largas (`install N confirmar`, `persistencia crear N confirmar`) las escribe un
// proceso hijo, que se queda en su `write` mientras dura la copia; el padre va leyendo el
// progreso del dispositivo y lo pinta. El núcleo suelta su cerrojo grande cada MiB copiado: la
// terminal y el escritorio siguen respondiendo.

#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::String;
use alloc::vec::Vec;
use portix_rt::syscall as sc;
use portix_rt::{eprintln, print, println};

const DEVICE: &[u8] = b"/dev/recuperacion\0";
const O_RDWR: u32 = 2;
const WNOHANG: i32 = 1;

fn open_device() -> Result<i32, String> {
    let fd = sc::sys_open(DEVICE.as_ptr(), O_RDWR);
    match fd {
        f if f >= 0 => Ok(f as i32),
        -13 | -1 => Err(String::from("hace falta ser root (Administrador) para usar la recuperacion")),
        -2 => Err(String::from("este nucleo no tiene /dev/recuperacion")),
        e => Err(alloc::format!("no se pudo abrir /dev/recuperacion (error {})", e)),
    }
}

/// Lee lo pendiente del dispositivo y lo devuelve (sin pintarlo).
fn drain(fd: i32, out: &mut Vec<u8>) -> usize {
    let mut buf = [0u8; 4096];
    let mut total = 0;
    loop {
        let n = sc::sys_read(fd, buf.as_mut_ptr(), buf.len());
        if n <= 0 { return total; }
        out.extend_from_slice(&buf[..n as usize]);
        total += n as usize;
    }
}

fn print_bytes(bytes: &[u8]) {
    if !bytes.is_empty() { print!("{}", String::from_utf8_lossy(bytes)); }
}

fn error_message(e: i64) -> String {
    match e {
        -16 => String::from("hay otra orden de recuperacion en marcha; espera a que termine"),
        -1 => String::from("hace falta ser root (Administrador)"),
        -7 => String::from("orden demasiado larga"),
        e => alloc::format!("error {}", e),
    }
}

/// ¿La orden tarda (copia un disco)? Entonces la escribe un hijo.
fn is_long(command: &str) -> bool {
    let p: Vec<&str> = command.split_whitespace().collect();
    matches!(p.as_slice(), ["install" | "instalar", _, "confirmar"] | ["persistencia" | "persistence", "crear", _, "confirmar"])
}

/// Ejecuta `orden`. Devuelve su salida y si se ejecutó (`Err` = no llegó al núcleo). Con
/// `mostrar`, la salida se pinta según llega.
fn run_command(fd: i32, command: &str, show: bool) -> Result<String, String> {
    let mut out = Vec::new();
    if !is_long(command) {
        let r = sc::sys_write(fd, command.as_ptr(), command.len());
        if r < 0 { return Err(error_message(r)); }
        drain(fd, &mut out);
        if show { print_bytes(&out); }
        return Ok(String::from_utf8_lossy(&out).into_owned());
    }
    // Orden larga: el hijo se queda en el `write`; el padre pinta el progreso.
    let pid = sc::sys_fork();
    if pid == 0 {
        let r = sc::sys_write(fd, command.as_ptr(), command.len());
        if r < 0 {
            eprintln!("recuperacion: {}", error_message(r));
            sc::sys_exit(1);
        }
        sc::sys_exit(0);
    }
    if pid < 0 { return Err(alloc::format!("no se pudo crear el proceso de la orden (error {})", pid)); }
    let mut st = 0i32;
    loop {
        let before = out.len();
        drain(fd, &mut out);
        if show { print_bytes(&out[before..]); }
        if sc::sys_waitpid(pid as i32, &mut st as *mut i32, WNOHANG) == pid {
            // Lo último que dejó antes de salir.
            let before = out.len();
            drain(fd, &mut out);
            if show { print_bytes(&out[before..]); }
            break;
        }
        portix_rt::sleep(5); // 50 ms
    }
    if (st >> 8) & 0xff != 0 && out.is_empty() {
        return Err(String::from("la orden no se pudo ejecutar"));
    }
    Ok(String::from_utf8_lossy(&out).into_owned())
}

/// Una línea de la entrada estándar, sin el fin de línea. `None` al acabarse.
fn read_line() -> Option<String> {
    let mut line = Vec::new();
    let mut c = [0u8; 1];
    loop {
        let n = sc::sys_read(0, c.as_mut_ptr(), 1);
        if n <= 0 {
            return if line.is_empty() { None } else { Some(String::from_utf8_lossy(&line).into_owned()) };
        }
        match c[0] {
            b'\n' => return Some(String::from_utf8_lossy(&line).into_owned()),
            b'\r' => {}
            b => line.push(b),
        }
    }
}

fn ask(text: &str) -> Option<String> {
    print!("{}", text);
    read_line().map(|l| String::from(l.trim()))
}

/// La consola: una orden por línea.
fn console(fd: i32) -> i32 {
    println!("Consola de recuperacion de Portix");
    println!("Escribe una orden (\"ayuda\" para verlas, \"salir\" para terminar).");
    loop {
        let Some(line) = ask("recuperacion> ") else { println!(); return 0; };
        match line.as_str() {
            "" => continue,
            "salir" | "exit" | "quit" => return 0,
            "instalar" => { install_wizard(fd); }
            command => if let Err(e) = run_command(fd, command, true) { println!("recuperacion: {}", e); },
        }
    }
}

/// El asistente de instalación: discos, elección, aviso, confirmación y copia.
fn install_wizard(fd: i32) -> i32 {
    println!("Instalar Portix en un disco");
    println!("Copia el sistema que usas (arranque BIOS y UEFI) a un disco de este equipo.");
    println!();
    let list = match run_command(fd, "install", false) {
        Ok(s) => s,
        Err(e) => { println!("recuperacion: {}", e); return 1; }
    };
    for l in list.lines() {
        if l.starts_with("Uso:") || l.starts_with("Instala Portix") { continue; }
        println!("{}", l);
    }
    if list.contains("No disponible:") { return 1; }
    println!();
    let Some(disk) = ask("Numero del disco (Intro para cancelar): ") else { return 1; };
    if disk.is_empty() {
        println!("Cancelado: no se ha tocado ningun disco.");
        return 0;
    }
    if disk.parse::<usize>().is_err() {
        println!("\"{}\" no es un numero de disco. Cancelado.", disk);
        return 1;
    }
    let notice = match run_command(fd, &alloc::format!("install {}", disk), false) {
        Ok(s) => s,
        Err(e) => { println!("recuperacion: {}", e); return 1; }
    };
    if !notice.contains("Para continuar") {
        print!("{}", notice);
        return 1;
    }
    for l in notice.lines().filter(|l| !l.starts_with("Para continuar")) { println!("{}", l); }
    let Some(si) = ask(&alloc::format!("Escribe confirmar para borrar el disco {} e instalar (Intro para cancelar): ", disk)) else { return 1; };
    if si != "confirmar" {
        println!("Cancelado: no se ha tocado ningun disco.");
        return 0;
    }
    println!("Instalando. No apagues el equipo ni guardes ficheros hasta que termine.");
    match run_command(fd, &alloc::format!("install {} confirmar", disk), true) {
        Ok(s) if s.contains("Instalacion completada") => 0,
        Ok(_) => 1,
        Err(e) => { println!("recuperacion: {}", e); 1 }
    }
}

unsafe fn argument(argv: *const *const u8, i: usize) -> String {
    let p = *argv.add(i);
    let mut n = 0;
    while *p.add(n) != 0 { n += 1; }
    String::from_utf8_lossy(core::slice::from_raw_parts(p, n)).into_owned()
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let args: Vec<String> = (1..argc.max(1) as usize).map(|i| unsafe { argument(argv, i) }).collect();
    let fd = match open_device() {
        Ok(fd) => fd,
        Err(e) => { eprintln!("recuperacion: {}", e); return 1; }
    };
    let code = match args.first().map(|s| s.as_str()) {
        None => console(fd),
        Some("instalar") if args.len() == 1 => install_wizard(fd),
        Some("-h") | Some("--help") => {
            println!("Uso: recuperacion [instalar | ORDEN [ARGUMENTOS]]");
            let _ = run_command(fd, "ayuda", true);
            0
        }
        Some(_) => {
            let command = args.join(" ");
            match run_command(fd, &command, true) {
                Ok(s) if s.starts_with("Orden desconocida") || s.contains("install: ") => 1,
                Ok(_) => 0,
                Err(e) => { eprintln!("recuperacion: {}", e); 1 }
            }
        }
    };
    let _ = sc::sys_close(fd);
    code
}
