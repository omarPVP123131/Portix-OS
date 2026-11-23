#![no_std]
#![no_main]
//! stty — muestra y fija los ajustes de la terminal (termios real del núcleo).
//!
//! Uso:
//!   stty -a                    muestra todos los ajustes
//!   stty                       resumen (velocidad + banderas activas)
//!   stty icanon echo isig      activa banderas
//!   stty -icanon -echo         las desactiva
//!   stty raw | sane            ajustes predefinidos
//!   stty min N | time N        fija VMIN / VTIME

extern crate portix_rt;

use portix_rt::{println, print};
use portix_rt::syscall::{sys_ioctl, Termios, TCGETS, TCSETS};

const FLAG_NOMBRES: [(&str, usize, u32); 30] = [
    ("ignbrk", 0, 0o0000001), ("brkint", 0, 0o0000002), ("ignpar", 0, 0o0000004),
    ("parmrk", 0, 0o0000010), ("inpck", 0, 0o0000020), ("istrip", 0, 0o0000040),
    ("inlcr", 0, 0o0000100), ("igncr", 0, 0o0000200), ("icrnl", 0, 0o0000400),
    ("ixon", 0, 0o0002000), ("ixoff", 0, 0o0010000), ("iutf8", 0, 0o040000),
    ("opost", 4, 0o0000001), ("onlcr", 4, 0o0000004),
    ("cs8", 8, 0o0000060), ("cread", 8, 0o0000200), ("hupcl", 8, 0o0001000),
    ("isig", 12, 0o0000001), ("icanon", 12, 0o0000002), ("echo", 12, 0o0000010),
    ("echoe", 12, 0o0000020), ("echok", 12, 0o0000040), ("echonl", 12, 0o0000100),
    ("noflsh", 12, 0o0000200), ("tostop", 12, 0o0000400), ("echoctl", 12, 0o0001000),
    ("echoprt", 12, 0o0002000), ("echoke", 12, 0o0004000), ("flusho", 12, 0o0010000),
    ("iexten", 12, 0o100000),
];

fn flags(t: &Termios, off: usize) -> u32 {
    match off {
        0 => t.c_iflag,
        4 => t.c_oflag,
        8 => t.c_cflag,
        _ => t.c_lflag,
    }
}

fn set_flags(t: &mut Termios, off: usize, v: u32) {
    match off {
        0 => t.c_iflag = v,
        4 => t.c_oflag = v,
        8 => t.c_cflag = v,
        _ => t.c_lflag = v,
    }
}

fn caret(b: u8) -> &'static str {
    match b {
        3 => "^C", 28 => "^\\", 127 => "^?", 21 => "^U", 4 => "^D", 17 => "^Q",
        19 => "^S", 26 => "^Z", 18 => "^R", 15 => "^O", 23 => "^W", 22 => "^V",
        8 => "^H", 27 => "^[", 12 => "^L", _ => "",
    }
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let mut t = Termios::default();
    if sys_ioctl(0, TCGETS, &mut t as *mut _ as usize) != 0 {
        println!("stty: la terminal no soporta TCGETS");
        return 1;
    }

    // Recoger argumentos.
    let mut args: [&str; 16] = [""; 16];
    let mut nargs = 0usize;
    if argc >= 2 && !argv.is_null() {
        unsafe {
            for i in 1..argc as usize {
                let p = *argv.add(i);
                if p.is_null() { break; }
                let mut l = 0usize;
                while *p.add(l) != 0 { l += 1; }
                if let Ok(s) = core::str::from_utf8(core::slice::from_raw_parts(p, l)) {
                    if nargs < args.len() { args[nargs] = s; nargs += 1; }
                }
            }
        }
    }

    if nargs == 0 {
        // Resumen.
        let v = (t.c_cflag & 0o10017) & 0o17;
        let vel = match v { 11 => 2400, 12 => 4800, 13 => 9600, 14 => 19200, 15 => 38400, _ => 38400 };
        print!("speed {} baud;", vel);
        for (n, off, m) in FLAG_NOMBRES.iter() {
            if flags(&t, *off) & m != 0 {
                print!(" {}", n);
            }
        }
        println!();
        return 0;
    }

    if args[0] == "-a" {
        let v = (t.c_cflag & 0o17) as u32;
        let vel = match v { 11 => 2400, 12 => 4800, 13 => 9600, 14 => 19200, 15 => 38400, _ => 38400 };
        println!("speed {} baud; rows 0; columns 0", vel);
        println!("intr = {}; quit = {}; erase = {}; kill = {}; eof = {};",
            if t.c_cc[0] != 0 { caret(t.c_cc[0]) } else { "<undef>" },
            if t.c_cc[1] != 0 { caret(t.c_cc[1]) } else { "<undef>" },
            if t.c_cc[2] != 0 { caret(t.c_cc[2]) } else { "<undef>" },
            if t.c_cc[3] != 0 { caret(t.c_cc[3]) } else { "<undef>" },
            if t.c_cc[4] != 0 { caret(t.c_cc[4]) } else { "<undef>" });
        println!("vtime = {}; vmin = {}; susp = {};",
            t.c_cc[5], t.c_cc[6],
            if t.c_cc[10] != 0 { caret(t.c_cc[10]) } else { "<undef>" });
        for (n, off, m) in FLAG_NOMBRES.iter() {
            if flags(&t, *off) & m != 0 { print!(" {}", n); } else { print!(" -{}", n); }
        }
        println!();
        return 0;
    }

    // Modificadores.
    let mut cambio = false;
    let mut i = 0usize;
    while i < nargs {
        let a = args[i];
        i += 1;
        if a == "raw" {
            t.c_iflag = 0; t.c_oflag = 0; t.c_lflag = 0;
            t.c_cc[0] = 3; t.c_cc[5] = 0; t.c_cc[6] = 1;
            cambio = true;
            continue;
        }
        if a == "sane" {
            t.c_iflag = 0x4500; t.c_oflag = 0x5; t.c_lflag = 0x8a3b;
            t.c_cc = [3, 28, 127, 21, 4, 0, 1, 0, 17, 19, 26, 0, 18, 15, 23, 22, 0, 0, 0,
                      0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
            cambio = true;
            continue;
        }
        if (a == "min" || a == "time") && i < nargs {
            if let Ok(n) = args[i].parse::<u8>() {
                if a == "min" { t.c_cc[6] = n; } else { t.c_cc[5] = n; }
                cambio = true;
            }
            i += 1;
            continue;
        }
        let (nombre, activar) = if let Some(r) = a.strip_prefix('-') { (r, false) } else { (a, true) };
        let mut encontrado = false;
        for (n, off, m) in FLAG_NOMBRES.iter() {
            if *n == nombre {
                let v = flags(&t, *off);
                set_flags(&mut t, *off, if activar { v | m } else { v & !m });
                encontrado = true;
                cambio = true;
                break;
            }
        }
        if !encontrado {
            println!("stty: ajuste desconocido '{}'", a);
            return 1;
        }
    }

    if cambio && sys_ioctl(0, TCSETS, &mut t as *mut _ as usize) != 0 {
        println!("stty: TCSETS fallo");
        return 1;
    }
    0
}
