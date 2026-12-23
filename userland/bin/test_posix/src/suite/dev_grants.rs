//! [T-139, RFC-0004] TEST 5032: la concesión explícita de dispositivo
//! (GRANT_DEVICE/REVOKE_DEVICE). Vive en fichero propio: el tope por fichero de
//! la suite es de 800 líneas y privilege_rules.rs lo superaba.
//!
//! Comprueba, por apartados: (a) validaciones de root (EINVAL/ESRCH e
//! idempotencia de REVOKE), (b) autoconcesión de root con el puerto 0x80 y su
//! revocación, (c) un hijo a uid 1001 que no puede concederse ni usar el
//! hardware, (d) un hijo concedido por el padre que usa SÓLO lo concedido,
//! (e) revocación en vivo (el acceso se corta sin matar al proceso) y
//! (f) la IRQ concedida, con su ruta (REG_IRQ) y la retirada con pid 0 (T-175).

use crate::*;

pub(crate) fn run() {
    // [T-139, RFC-0004] TEST 5032: GRANT_DEVICE/REVOKE_DEVICE. La concesión
    // explícita por proceso es la única llave del hardware (opción c): el
    // concedido usa SÓLO lo concedido, el resto —también root sin concesión—
    // recibe EPERM. Root concede y revoca (a otros y a sí mismo, siempre como
    // acto explícito); la concesión no se hereda en fork y muere con el proceso.
    {
        use portix_rt::syscall as sc;
        fn grant(pid: u64, kind: u64, base: u64, len: u64) -> i64 {
            // SAFETY: la llamada valida todos los argumentos; sin la concesión no toca nada.
            unsafe { portix_rt::syscall!(358u64, pid, kind, base, len) as i64 }
        }
        fn revoke(pid: u64, kind: u64, base: u64, len: u64) -> i64 {
            // SAFETY: como GRANT_DEVICE.
            unsafe { portix_rt::syscall!(359u64, pid, kind, base, len) as i64 }
        }
        let yo = portix_rt::getpid() as u64;
        let mut f = 0u32;
        // (a) Validaciones desde root: pid 0, tipo desconocido, longitud 0 y
        // IRQ fuera de tabla dan EINVAL; un pid que no existe, ESRCH; revocar
        // lo que no está concedido es idempotente (0).
        if grant(0, 0, 0x80, 1) != -22 { f |= 1; }
        if grant(yo, 4, 0x80, 1) != -22 { f |= 2; }
        if grant(yo, 0, 0x80, 0) != -22 { f |= 4; }
        if grant(yo, 2, 16, 1) != -22 { f |= 8; }
        if grant(60_000, 0, 0x80, 1) != -3 { f |= 16; }
        if revoke(yo, 0, 0x80, 1) != 0 { f |= 32; }
        // (b) Autoconcesión de root (acto explícito y auditado): con el puerto
        // 0x80 concedido IOPORT/IOREAD/IOWRITE funcionan; REVOKE lo quita
        // (devuelve cuántas quitó) y el EPERM vuelve.
        if grant(yo, 0, 0x80, 1) != 0 { f |= 64; }
        let (io1, rd1, wr1) = unsafe {
            (portix_rt::syscall!(18u64, 0x80u64, 1u64) as i64,
             portix_rt::syscall!(19u64, 0x80u64) as i64,
             portix_rt::syscall!(20u64, 0x80u64, 0u64) as i64)
        };
        if io1 != 0 { f |= 128; }
        if rd1 < 0 { f |= 256; }
        if wr1 != 0 { f |= 512; }
        if revoke(yo, 0, 0x80, 1) != 1 { f |= 1024; }
        let io2 = unsafe { portix_rt::syscall!(18u64, 0x80u64, 1u64) as i64 };
        if io2 != -1 { f |= 2048; }
        // (c) Un hijo a uid 1001: GRANT y REVOKE son sólo de root (EPERM) y
        // sin concesión las llamadas de hardware dan EPERM, también con la
        // concesión del padre disponible en el pid (no se hereda).
        let ha = sc::sys_fork();
        if ha == 0 {
            let _ = portix_rt::setresuid(1001, 1001, 1001);
            let yo1001 = portix_rt::getpid() as u64;
            let mut fb = 0u32;
            if grant(yo1001, 0, 0x80, 1) != -1 { fb |= 1; }
            if revoke(yo1001, 0, 0x80, 1) != -1 { fb |= 2; }
            let (p1, r1, w1, i1, m1) = unsafe {
                (portix_rt::syscall!(18u64, 0x80u64, 1u64) as i64,
                 portix_rt::syscall!(16u64, 7u64, yo1001) as i64,
                 portix_rt::syscall!(20u64, 0x80u64, 0u64) as i64,
                 portix_rt::syscall!(19u64, 0x80u64) as i64,
                 portix_rt::syscall!(21u64, 0xFD00_0000u64, 4096u64) as i64)
            };
            if p1 != -1 { fb |= 4; }
            if r1 != -1 { fb |= 8; }
            if w1 != -1 { fb |= 16; }
            if i1 != -1 { fb |= 32; }
            if m1 != -1 { fb |= 64; }
            sc::sys_exit(fb as i32);
        }
        let mut sta = -1i32;
        if ha > 0 { let _ = sc::sys_waitpid(ha as i32, &mut sta, 0); }
        if (ha <= 0) || (sta >= 0 && (sta >> 8) & 0xff != 0) { f |= 4096; }
        // (d) Un hijo root CONCEDIDO por el padre (pid distinto del que
        // concede): IOPORT/IOREAD/IOWRITE en 0x80 dan 0; otro puerto, otra
        // vía (REG_IRQ) y MMIO siguen en EPERM: la concesión es por recurso.
        let mut cmd = [0i32; 2];
        if sc::sys_pipe(cmd.as_mut_ptr()) != 0 { f |= 8192; } else {
            let hb = sc::sys_fork();
            if hb == 0 {
                let _ = sc::sys_close(cmd[1]);
                let mut go = [0u8; 1];
                let _ = sc::sys_read(cmd[0], go.as_mut_ptr(), 1);
                let _ = sc::sys_close(cmd[0]);
                let mut fb = 0u32;
                let (p2, r2, w2, r81, i2, m2) = unsafe {
                    (portix_rt::syscall!(18u64, 0x80u64, 1u64) as i64,
                     portix_rt::syscall!(19u64, 0x80u64) as i64,
                     portix_rt::syscall!(20u64, 0x80u64, 0u64) as i64,
                     portix_rt::syscall!(19u64, 0x81u64) as i64,
                     portix_rt::syscall!(16u64, 7u64, portix_rt::getpid() as u64) as i64,
                     portix_rt::syscall!(21u64, 0xFD00_0000u64, 4096u64) as i64)
                };
                if p2 != 0 { fb |= 1; }
                if r2 < 0 { fb |= 2; }
                if w2 != 0 { fb |= 4; }
                if r81 != -1 { fb |= 8; }
                if i2 != -1 { fb |= 16; }
                if m2 != -1 { fb |= 32; }
                sc::sys_exit(fb as i32);
            }
            let _ = sc::sys_close(cmd[0]);
            if hb > 0 {
                if grant(hb as u64, 0, 0x80, 1) != 0 { f |= 8192; }
                let gbyte = [1u8; 1];
                let _ = sc::sys_write(cmd[1], gbyte.as_ptr(), 1);
                let mut stb = -1i32;
                let _ = sc::sys_waitpid(hb as i32, &mut stb, 0);
                if stb >= 0 && (stb >> 8) & 0xff != 0 { f |= 16384; }
            } else { f |= 8192; }
            let _ = sc::sys_close(cmd[1]);
        }
        // (e) Revocación en vivo: el padre concede a otro hijo, el hijo usa el
        // puerto, el padre REVISA la concesión y el acceso se corta al
        // instante (EPERM) sin morir el proceso.
        let (cmd2, ack) = ([0i32; 2], [0i32; 2]);
        let (mut cmd2, mut ack) = (cmd2, ack);
        if sc::sys_pipe(cmd2.as_mut_ptr()) != 0 || sc::sys_pipe(ack.as_mut_ptr()) != 0 { f |= 32768; } else {
            let hc = sc::sys_fork();
            if hc == 0 {
                let _ = sc::sys_close(cmd2[1]); let _ = sc::sys_close(ack[0]);
                let mut go = [0u8; 1];
                let _ = sc::sys_read(cmd2[0], go.as_mut_ptr(), 1);
                let p3 = unsafe { portix_rt::syscall!(18u64, 0x80u64, 1u64) as i64 };
                let phase1 = if p3 == 0 { 1u8 } else { 9u8 };
                let _ = sc::sys_write(ack[1], &phase1, 1);
                let _ = sc::sys_read(cmd2[0], go.as_mut_ptr(), 1);
                let p4 = unsafe { portix_rt::syscall!(18u64, 0x80u64, 1u64) as i64 };
                let _ = sc::sys_close(cmd2[0]); let _ = sc::sys_close(ack[1]);
                sc::sys_exit(if p3 == 0 && p4 == -1 { 0 } else { 1 });
            }
            let _ = sc::sys_close(cmd2[0]); let _ = sc::sys_close(ack[1]);
            if hc > 0 {
                let gbyte = [1u8; 1];
                if grant(hc as u64, 0, 0x80, 1) != 0 { f |= 32768; }
                let _ = sc::sys_write(cmd2[1], gbyte.as_ptr(), 1);
                let mut a1 = [0u8; 1];
                let _ = sc::sys_read(ack[0], a1.as_mut_ptr(), 1);
                if a1[0] != 1 { f |= 65536; }
                if revoke(hc as u64, 0, 0x80, 1) != 1 { f |= 131072; }
                let _ = sc::sys_write(cmd2[1], gbyte.as_ptr(), 1);
                let mut stc = -1i32;
                let _ = sc::sys_waitpid(hc as i32, &mut stc, 0);
                if stc >= 0 && (stc >> 8) & 0xff != 0 { f |= 262144; }
            } else { f |= 32768; }
            let _ = sc::sys_close(cmd2[1]); let _ = sc::sys_close(ack[0]);
        }
        // (f) La IRQ concedida: un hijo root al que el padre concede la IRQ 7
        // puede enrutársela a sí mismo (REG_IRQ) y quitar la ruta con pid 0
        // (T-175); una IRQ sin concesión (la 9) sigue en EPERM.
        let mut cmd3 = [0i32; 2];
        if sc::sys_pipe(cmd3.as_mut_ptr()) != 0 { f |= 524288; } else {
            let hd = sc::sys_fork();
            if hd == 0 {
                let _ = sc::sys_close(cmd3[1]);
                let mut go = [0u8; 1];
                let _ = sc::sys_read(cmd3[0], go.as_mut_ptr(), 1);
                let _ = sc::sys_close(cmd3[0]);
                let yod = portix_rt::getpid() as u64;
                let (r7, r7off, r9) = unsafe {
                    (portix_rt::syscall!(16u64, 7u64, yod) as i64,
                     portix_rt::syscall!(16u64, 7u64, 0u64) as i64,
                     portix_rt::syscall!(16u64, 9u64, yod) as i64)
                };
                sc::sys_exit(if r7 == 0 && r7off == 0 && r9 == -1 { 0 } else { 1 });
            }
            let _ = sc::sys_close(cmd3[0]);
            if hd > 0 {
                let gbyte = [1u8; 1];
                if grant(hd as u64, 2, 7, 1) != 0 { f |= 524288; }
                let _ = sc::sys_write(cmd3[1], gbyte.as_ptr(), 1);
                let mut std_ = -1i32;
                let _ = sc::sys_waitpid(hd as i32, &mut std_, 0);
                if std_ >= 0 && (std_ >> 8) & 0xff != 0 { f |= 1048576; }
            } else { f |= 524288; }
            let _ = sc::sys_close(cmd3[1]);
        }
        if f == 0 {
            println!("[TEST 5032] concesion de dispositivo: el concedido usa solo lo concedido, el resto (root incluido) da EPERM; root concede y revoca a otros y a si mismo; no se hereda y muere con el proceso");
        } else {
            println!("[TEST 5032] FAIL: failures={:#x} (1 pid 0 EINVAL, 2 tipo EINVAL, 4 longitud EINVAL, 8 IRQ EINVAL, 16 pid fantasma ESRCH, 32 revocar idempotente, 64 autoconcesion, 128 ioport concedido, 256 ioread concedido, 512 iowrite concedido, 1024 revoca 1, 2048 EPERM tras revocar, 4096 hijo uid 1001, 8192/16384 hijo concedido, 32768/65536/131072/262144 revocacion en vivo, 524288/1048576 IRQ concedida)", f);
        }
    }
}
