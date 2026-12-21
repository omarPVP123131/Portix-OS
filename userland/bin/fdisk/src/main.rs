#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use portix_rt::{eprintln, println};

fn parse_args(argc: i32, argv: *const *const u8) -> Vec<String> {
    let mut args = Vec::new();
    for i in 0..argc {
        unsafe {
            let ptr = *argv.add(i as usize);
            if ptr.is_null() { break; }
            let mut len = 0;
            while *ptr.add(len) != 0 { len += 1; }
            let bytes = core::slice::from_raw_parts(ptr, len);
            if let Ok(s) = core::str::from_utf8(bytes) {
                args.push(s.to_string());
            }
        }
    }
    args
}

/// [T-100] Se queda hasta que `fdisk` de Debian esté probado dentro de Portix (T-149) y se
/// retira con T-144; mientras tanto avisa, cada vez que se ejecuta, de lo que no hace.
const NOTICE: &str = "fdisk de Portix solo lee: muestra la tabla MBR del sector 0; no lee la tabla GPT ni crea, borra o cambia particiones. Se sustituira por fdisk de Debian.";

// [2.2.0] Antes imprimía siempre la misma tabla (disco de 72 MiB con dos
// particiones inventadas). Ahora lee el sector 0 del dispositivo y muestra
// la tabla MBR que haya; si es GPT (tipo 0xEE) lo dice.
fn print_partition_table(dev: &str) -> i32 {
    let mut mbr = [0u8; 512];
    let n = match portix_rt::File::open(dev, portix_rt::O_RDONLY) {
        Ok(f) => f.read(&mut mbr).unwrap_or(0),
        Err(e) => { println!("fdisk: no se puede abrir {} (error {})", dev, e); return 1; }
    };
    if n < 512 { println!("fdisk: {}: no se pudo leer el sector 0", dev); return 1; }
    if mbr[510] != 0x55 || mbr[511] != 0xAA {
        println!("fdisk: {}: sin tabla de particiones (falta la firma 0x55AA)", dev);
        return 1;
    }
    let id = u32::from_le_bytes([mbr[440], mbr[441], mbr[442], mbr[443]]);
    println!("Disk {}: sectores de 512 bytes", dev);
    println!("Disklabel type: dos");
    println!("Disk identifier: 0x{:08x}\n", id);
    println!("Device       Boot      Start        End    Sectors   Size Id");
    let mut gpt = false;
    for k in 0..4 {
        let e = &mbr[446 + k * 16..446 + (k + 1) * 16];
        let kind = e[4];
        if kind == 0 { continue; }
        if kind == 0xEE { gpt = true; }
        let ini = u32::from_le_bytes([e[8], e[9], e[10], e[11]]) as u64;
        let sec = u32::from_le_bytes([e[12], e[13], e[14], e[15]]) as u64;
        let end = if sec > 0 { ini + sec - 1 } else { ini };
        let mib = sec * 512 / (1024 * 1024);
        println!("{:<12} {}   {:>10} {:>10} {:>10} {:>5}M {:02x}",
                 alloc::format!("{}{}", dev, k + 1), if e[0] == 0x80 { "*" } else { " " }, ini, end, sec, mib, kind);
    }
    if gpt { println!("\nEl disco usa GPT (MBR protector 0xEE); fdisk de Portix aun no lee la tabla GPT."); }
    0
}

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let args = parse_args(argc, argv);
    if args.len() >= 2 && (args[1] == "--version" || args[1] == "version") {
        println!("fdisk de Portix {}", portix_rt::PORTIX_VERSION);
        return 0;
    }
    eprintln!("{}", NOTICE);
    if args.len() < 2 {
        println!("usage: fdisk [-l] [device...]");
        return 0;
    }

    if args[1] == "-l" || args[1] == "--list" {
        let dev = if args.len() > 2 { args[2].as_str() } else { "/dev/sda" };
        return print_partition_table(dev);
    }

    let dev = &args[1];
    print_partition_table(dev)
}
