//! [T-073, RFC-0008] TEST 5033: descriptor → fichero abierto → inodo.
//!
//! El descriptor dejó de ser una ruta que cada `read`/`write` vuelve a
//! resolver: la identidad (montaje, inodo) se resuelve UNA vez al abrir y
//! vive en la descripción. Se comprueba el comportamiento POSIX que de ahí
//! sale: (a) tras `rename`, el descriptor abierto sigue leyendo y escribiendo
//! el MISMO fichero (por inodo, no por ruta); (b) un fichero nuevo creado en
//! la ruta vieja no aparece por el descriptor abierto; (c) `dup` comparte la
//! posición (el `lseek` de uno lo mueve para los dos) y los flags de estado
//! (`fcntl(F_SETFL, O_APPEND)` en uno, el otro escribe al final); en ext2
//! (`/var/tmp`) y en ramfs (`/tmp`).

use crate::*;

pub(crate) fn run() {
    {
        use portix_rt::syscall as sc;
        const O_RDONLY: u32 = 0;
        const O_WRONLY: u32 = 1;
        const O_RDWR: u32 = 2;
        const O_CREAT: u32 = 0x40;
        const O_TRUNC: u32 = 0x200;
        const O_APPEND: u32 = 0x400;
        const SEEK_SET: i32 = 0;
        const F_SETFL: i32 = 4;
        let mut f = 0u32;
        let limpiar = |rutas: &[&[u8]]| {
            for r in rutas { let _ = sc::sys_unlink(r.as_ptr()); }
        };

        // ── ext2 (/var/tmp) ─────────────────────────────────────────────
        let a = b"/var/tmp/t073-a.dat\0";
        let b = b"/var/tmp/t073-b.dat\0";
        limpiar(&[a, b]);
        // (a) Crear el fichero original con contenido conocido.
        let fd = sc::sys_open(a.as_ptr(), O_CREAT | O_WRONLY | O_TRUNC) as i32;
        if fd < 0 { f |= 1; } else {
            let dato = b"T073ORIG";
            if sc::sys_write(fd, dato.as_ptr(), dato.len()) != dato.len() as i64 { f |= 2; }
            if sc::sys_close(fd) != 0 { f |= 4; }
        }
        // Abrirlo y RENOMBRARLO: el descriptor sigue al inodo, no a la ruta.
        let fd = sc::sys_open(a.as_ptr(), O_RDONLY) as i32;
        if fd < 0 { f |= 8; } else {
            if sc::sys_rename(a.as_ptr(), b.as_ptr()) != 0 { f |= 16; }
            let mut buf = [0u8; 8];
            let n = sc::sys_read(fd, buf.as_mut_ptr(), buf.len());
            if n != 8 || &buf != b"T073ORIG" { f |= 32; }
            // (b) Un fichero NUEVO en la ruta vieja no se ve por el descriptor:
            // el inodo abierto es otro.
            let nuevo = sc::sys_open(a.as_ptr(), O_CREAT | O_WRONLY | O_TRUNC) as i32;
            if nuevo >= 0 {
                let d2 = b"NUEVO\0";
                let _ = sc::sys_write(nuevo, d2.as_ptr(), 5);
                let _ = sc::sys_close(nuevo);
            } else { f |= 64; }
            if sc::sys_lseek(fd, 0, SEEK_SET) != 0 { f |= 128; }
            let mut buf2 = [0u8; 8];
            let n2 = sc::sys_read(fd, buf2.as_mut_ptr(), buf2.len());
            if n2 != 8 || &buf2 != b"T073ORIG" { f |= 256; }
            // (c) Escribir por el descriptor: al inodo original (que vive en b).
            if sc::sys_lseek(fd, 0, SEEK_SET) != 0 { f |= 512; }
            let xy = b"XY";
            if sc::sys_write(fd, xy.as_ptr(), xy.len()) != xy.len() as i64 { f |= 1024; }
            if sc::sys_close(fd) != 0 { f |= 2048; }
            // El contenido quedó donde toca: b = "XY73ORIG" (la escritura pisó
            // los dos primeros bytes del inodo original), a = "NUEVO".
            let rb = sc::sys_open(b.as_ptr(), O_RDONLY) as i32;
            if rb < 0 { f |= 4096; } else {
                let mut vb = [0u8; 8];
                let nb = sc::sys_read(rb, vb.as_mut_ptr(), vb.len());
                if nb != 8 || &vb != b"XY73ORIG" { f |= 8192; }
                // (d) dup: posición compartida y flags de estado compartidos.
                let d = sc::sys_dup(rb) as i32;
                if d < 0 { f |= 16384; } else {
                    if sc::sys_lseek(d, 2, SEEK_SET) != 2 { f |= 32768; }
                    let mut v3 = [0u8; 2];
                    if sc::sys_read(rb, v3.as_mut_ptr(), 2) != 2 || &v3 != b"73" { f |= 65536; }
                    // F_SETFL(O_APPEND) en el dup: la escritura por el ORIGINAL
                    // va al final (los flags de estado son de la descripción).
                    let viejos = sc::sys_fcntl(d, 3 /* F_GETFL */, 0) as u32;
                    if sc::sys_fcntl(d, F_SETFL, (viejos | O_APPEND) as usize) != 0 { f |= 131072; }
                    let bang = b"!";
                    if sc::sys_write(rb, bang.as_ptr(), 1) != 1 { f |= 262144; }
                    if sc::sys_lseek(rb, 0, SEEK_SET) != 0 { f |= 524288; }
                    let mut v4 = [0u8; 9];
                    let n4 = sc::sys_read(rb, v4.as_mut_ptr(), v4.len());
                    if n4 != 9 || &v4 != b"XY73ORIG!" { f |= 1048576; }
                    let _ = sc::sys_close(d);
                }
                let _ = sc::sys_close(rb);
            }
        }
        // (e) fstat por el descriptor tras el rename: el inodo que da sigue
        // siendo el del fichero original (que ahora vive en la ruta b).
        let rb = sc::sys_open(b.as_ptr(), O_RDONLY) as i32;
        if rb >= 0 {
            let mut stb = [0u8; 128];
            if sc::sys_fstat(rb, stb.as_mut_ptr()) == 0 {
                let ino_fd = u64::from_le_bytes(stb[8..16].try_into().unwrap_or([0; 8]));
                if ino_fd == 0 { f |= 4194304; }
            } else { f |= 8388608; }
            let _ = sc::sys_close(rb);
        } else { f |= 16777216; }
        limpiar(&[a, b]);

        // ── ramfs (/tmp): el mismo rename-sigue-al-inodo, condensado ────
        let ra = b"/tmp/t073-r.dat\0";
        let rb2 = b"/tmp/t073-s.dat\0";
        limpiar(&[ra, rb2]);
        let fd = sc::sys_open(ra.as_ptr(), O_CREAT | O_WRONLY | O_TRUNC) as i32;
        if fd < 0 { f |= 33554432; } else {
            let dato = b"RAMFS07";
            if sc::sys_write(fd, dato.as_ptr(), dato.len()) != dato.len() as i64 { f |= 67108864; }
            let _ = sc::sys_close(fd);
            let fd = sc::sys_open(ra.as_ptr(), O_RDONLY) as i32;
            if fd < 0 { f |= 134217728; } else {
                if sc::sys_rename(ra.as_ptr(), rb2.as_ptr()) != 0 { f |= 268435456; }
                let mut v = [0u8; 7];
                if sc::sys_read(fd, v.as_mut_ptr(), v.len()) != 7 || &v != b"RAMFS07" { f |= 536870912; }
                let _ = sc::sys_close(fd);
            }
        }
        limpiar(&[ra, rb2]);

        if f == 0 {
            println!("[TEST 5033] descriptor -> fichero abierto -> inodo: tras rename el descriptor sigue leyendo y escribiendo el mismo fichero (ext2 y ramfs), un fichero nuevo en la ruta vieja no se ve por el fd abierto, dup comparte la posicion y fcntl(F_SETFL, O_APPEND) en el dup hace apendar al original");
        } else {
            println!("[TEST 5033] FAIL: failures={:#x} (1/2/4 crear ext2, 8 abrir, 16 rename, 32 leer tras rename, 64 crear nuevo en ruta vieja, 128/256 el fd no ve el nuevo, 512/1024 escribir por el fd, 2048 cerrar, 4096/8192 contenido en b, 16384..262144 dup+lseek+F_SETFL+O_APPEND, 1048576 contenido con append, 4194304..16777216 fstat, 33554432..536870912 ramfs)", f);
        }
    }
}
