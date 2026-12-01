#![no_std]
#![no_main]

extern crate alloc;

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use portix_rt::{println, File, O_RDONLY};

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

#[no_mangle]
pub extern "C" fn main(argc: i32, argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let args = parse_args(argc, argv);
    if args.len() < 2 {
        println!("usage: fsck [-y] [-n] <device | file>");
        return 0;
    }

    if args[1] == "--version" || args[1] == "version" {
        println!("fsck de Portix {}", portix_rt::PORTIX_VERSION);
        return 0;
    }

    // [2.2.0] Antes imprimía las 5 pasadas de e2fsck y una verificación FAT
    // completa con cifras fijas («11/8192 files», «0 errors found») sin leer
    // casi nada. Ahora comprueba sólo lo que de verdad lee: el superbloque
    // ext2 o el sector de arranque FAT32. La comprobación profunda no existe:
    // para el ext2 de Portix la suite usa `e2fsck -fn` del anfitrión.
    let mut target = "/dev/sda2";
    for arg in &args[1..] {
        if !arg.starts_with('-') {
            target = arg;
            break;
        }
    }

    let mut h = [0u8; 2048];
    let n = match File::open(target, O_RDONLY) {
        Ok(f) => f.read(&mut h).unwrap_or(0),
        Err(e) => { println!("fsck: no se puede abrir {} (error {})", target, e); return 8; }
    };

    if n >= 2048 && u16::from_le_bytes([h[1080], h[1081]]) == 0xEF53 {
        let sb = &h[1024..2048];
        let u32le = |o: usize| u32::from_le_bytes([sb[o], sb[o + 1], sb[o + 2], sb[o + 3]]);
        let (inodos, bloques, libres_b, libres_i) = (u32le(0), u32le(4), u32le(12), u32le(16));
        let estado = u16::from_le_bytes([sb[58], sb[59]]);
        println!("{}: superbloque ext2: {}/{} inodos y {}/{} bloques en uso; estado {}",
                 target, inodos.saturating_sub(libres_i), inodos, bloques.saturating_sub(libres_b), bloques,
                 if estado == 1 { "limpio" } else { "con errores" });
        println!("(solo se ha leido el superbloque; no se recorren inodos ni directorios)");
        return if estado == 1 && libres_b <= bloques && libres_i <= inodos { 0 } else { 4 };
    }

    if n >= 512 && h[510] == 0x55 && h[511] == 0xAA && &h[82..87] == b"FAT32" {
        let bps = u16::from_le_bytes([h[11], h[12]]);
        let spc = h[13];
        let nfats = h[16];
        let ok = matches!(bps, 512 | 1024 | 2048 | 4096) && spc.is_power_of_two() && nfats >= 1;
        println!("{}: sector de arranque FAT32: {} bytes/sector, {} sectores/cluster, {} FAT -> {}",
                 target, bps, spc, nfats, if ok { "coherente" } else { "INCOHERENTE" });
        println!("(solo se ha leido el sector de arranque; no se comparan las FAT ni se recorren directorios)");
        return if ok { 0 } else { 4 };
    }

    println!("fsck: {}: no se reconoce ext2 ni FAT32", target);
    8
}
