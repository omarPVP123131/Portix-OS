//! process_vm_readv / process_vm_writev (310/311) con copia real.
//!
//! Antes sólo se validaban los argumentos y se devolvía 0 sin copiar nada.
//! Ahora se sigue `mm/process_vm_access.c` de Linux:
//!
//! 1. `flags != 0` → -EINVAL.
//! 2. Se importan los iovec LOCALES: `liovcnt > UIO_MAXIOV` → -EINVAL, vector
//!    ilegible → -EFAULT, un `iov_len` negativo como ssize_t → -EINVAL. Si la
//!    longitud local total es 0 se devuelve 0 (sin mirar el pid).
//! 3. Se importan los iovec REMOTOS con las mismas reglas. Si ningún segmento
//!    remoto tiene longitud, se devuelve 0.
//! 4. pid inexistente, zombi, hilo del núcleo, 0 o negativo → -ESRCH.
//!    Permiso PTRACE_MODE_ATTACH_REALCREDS: el mismo proceso, euid 0, o el uid y
//!    gid reales del llamador coinciden con el real, efectivo y guardado del
//!    objetivo; si no → -EPERM.
//! 5. Se copia emparejando los segmentos en orden, por trozos que no cruzan
//!    página en ningún lado. Si falla una página, la llamada devuelve los bytes
//!    ya copiados, o -EFAULT si no se copió nada. En el lado remoto la lectura
//!    materializa las reservas perezosas, y la escritura además rompe COW como
//!    haría `pin_user_pages_remote(FOLL_WRITE)`. Una página de sólo lectura no
//!    se escribe: no se usa FOLL_FORCE, a diferencia de ptrace.
//!
//! Vida del espacio ajeno: la syscall entera corre con el cerrojo grande del
//! núcleo (`arch::bkl`) y la copia no lo suelta. `process_exit` marca al
//! objetivo como Dead con `cr3 = 0` ANTES de liberar sus tablas (y suelta el
//! cerrojo sólo después), así que, si el objetivo se encuentra vivo, sus tablas
//! siguen siéndolo hasta el final de la copia. Un zombi aún conserva el CR3,
//! pero se rechaza igual que en Linux (sin `mm` → -ESRCH).

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
use crate::mem::paging;
use crate::process;

const EINVAL: i64 = -22;
const EFAULT: i64 = -14;
const ESRCH: i64 = -3;
const EPERM: i64 = -1;
const UIO_MAXIOV: usize = 1024;
const PAGINA: usize = 4096;
const TROZO: usize = 512;

fn leer_iovec(vec: usize, i: usize) -> Result<(usize, usize), i64> {
    let mut b = [0u8; 16];
    if paging::copy_from_user(&mut b, vec.wrapping_add(i * 16), 16).is_err() { return Err(EFAULT); }
    let base = u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]) as usize;
    let len = u64::from_le_bytes([b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]]);
    if (len as i64) < 0 { return Err(EINVAL); }
    Ok((base, len as usize))
}

/// `import_iovec`/`iovec_from_user`: valida el vector entero y devuelve la suma.
fn validar(vec: usize, n: usize) -> Result<usize, i64> {
    if n == 0 { return Ok(0); }
    if n > UIO_MAXIOV { return Err(EINVAL); }
    if vec == 0 { return Err(EFAULT); }
    let mut total = 0usize;
    for i in 0..n {
        let (_, len) = leer_iovec(vec, i)?;
        total = total.saturating_add(len);
    }
    Ok(total)
}

fn espacio_objetivo(pid: i32) -> Result<u64, i64> {
    if pid <= 0 { return Err(ESRCH); }
    let (yo, uid, gid, euid, mi_cr3) = match process::current_process() {
        Some(p) => (p.tgid, p.uid, p.gid, p.euid, p.cr3),
        None => return Err(ESRCH),
    };
    let t = match process::process_by_pid(pid as u64) {
        Some(t) if t.state != process::ProcessState::Dead && t.state != process::ProcessState::Zombie => t,
        _ => return Err(ESRCH),
    };
    if t.cr3 == 0 { return Err(ESRCH); } // hilo del núcleo: sin mm
    let mismo = t.tgid == yo || t.cr3 == mi_cr3;
    if !mismo && euid != 0 {
        let ok = uid == t.uid && uid == t.euid && uid == t.suid
            && gid == t.gid && gid == t.egid && gid == t.sgid;
        if !ok { return Err(EPERM); }
    }
    Ok(t.cr3)
}

fn leer_remoto(cr3: u64, va: usize, out: &mut [u8]) -> bool {
    // Una sola página por llamada (el llamador no cruza páginas).
    let presente = matches!(paging::translate(cr3, va), Some((_, f)) if f & paging::PRESENT != 0);
    if !presente && !paging::materializar_perezosa(cr3, va, false) { return false; }
    paging::read_remote(cr3, va, out)
}

pub fn process_vm_rw(pid: i32, lvec: usize, liovcnt: usize, rvec: usize, riovcnt: usize, flags: u64, escribir: bool) -> i64 {
    if flags != 0 { return EINVAL; }
    let total_l = match validar(lvec, liovcnt) { Ok(t) => t, Err(e) => return e };
    if total_l == 0 { return 0; }
    let total_r = match validar(rvec, riovcnt) { Ok(t) => t, Err(e) => return e };
    if total_r == 0 { return 0; }
    let cr3 = match espacio_objetivo(pid) { Ok(c) => c, Err(e) => return e };

    let (mut il, mut ir) = (0usize, 0usize);
    let (mut lb, mut ll) = (0usize, 0usize); // segmento local en curso
    let (mut rb, mut rl) = (0usize, 0usize); // segmento remoto en curso
    let mut copiado: usize = 0;
    let mut buf = [0u8; TROZO];
    loop {
        while ll == 0 && il < liovcnt {
            match leer_iovec(lvec, il) { Ok((b, l)) => { lb = b; ll = l; } Err(_) => return if copiado > 0 { copiado as i64 } else { EFAULT } }
            il += 1;
        }
        while rl == 0 && ir < riovcnt {
            match leer_iovec(rvec, ir) { Ok((b, l)) => { rb = b; rl = l; } Err(_) => return if copiado > 0 { copiado as i64 } else { EFAULT } }
            ir += 1;
        }
        if ll == 0 || rl == 0 { break; }
        let n = ll.min(rl).min(TROZO)
            .min(PAGINA - (lb & (PAGINA - 1)))
            .min(PAGINA - (rb & (PAGINA - 1)));
        let ok = if escribir {
            paging::copy_from_user(&mut buf[..n], lb, n).is_ok()
                && paging::write_remote_user(cr3, rb, &buf[..n])
        } else {
            leer_remoto(cr3, rb, &mut buf[..n]) && paging::copy_to_user(lb, &buf[..n]).is_ok()
        };
        if !ok { break; }
        copiado += n;
        lb += n; ll -= n; rb += n; rl -= n;
        if copiado as u64 >= i64::MAX as u64 { break; }
    }
    if copiado > 0 { copiado as i64 } else { EFAULT }
}
