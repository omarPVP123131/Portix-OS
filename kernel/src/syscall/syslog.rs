// kernel/src/syscall/syslog.rs
//
// [2.2.0] `syslog(2)` (lo que glibc llama `klogctl`, y lo que usan `dmesg` de
// util-linux y de busybox) sobre el registro del núcleo: el anillo de 128 KiB de
// `serial::kmsg_*` que ya alimentaba la orden `dmesg` de la consola. Antes la
// syscall fingía éxito sin leer nada; desde la limpieza 2c devolvía -ENOSYS.
//
// Semántica de `do_syslog` de Linux (kernel/printk/printk.c) con
// `kernel.dmesg_restrict = 0` (el valor por defecto del núcleo):
//
//   0 CLOSE, 1 OPEN          -> 0
//   2 READ                   lectura destructiva: bloquea hasta que haya algo sin
//                            leer y avanza el cursor; si el primer registro no
//                            cabe, se entrega a trozos (el `syslog_partial`).
//   3 READ_ALL               los registros más recientes que quepan enteros,
//                            desde el último CLEAR; no consume.
//   4 READ_CLEAR             READ_ALL y después CLEAR.
//   5 CLEAR                  READ_ALL deja de ver lo anterior (no borra el anillo).
//   6 CONSOLE_OFF            nivel de consola al mínimo (1), guardando el actual.
//   7 CONSOLE_ON             restaura el guardado.
//   8 CONSOLE_LEVEL          len en 1..=8, si no -EINVAL.
//   9 SIZE_UNREAD            bytes sin leer por READ.
//  10 SIZE_BUFFER            capacidad del anillo.
//   otra                     -EINVAL.
//
// Permisos: sin CAP_SYSLOG (en Portix, euid != 0) sólo se permiten READ_ALL y
// SIZE_BUFFER; todo lo demás, incluida una acción inválida, es -EPERM (Linux
// comprueba el permiso antes que la acción). READ/READ_ALL/READ_CLEAR con
// buf NULL o len < 0 -> -EINVAL; len 0 -> 0; búfer no escribible -> -EFAULT.
//
// Cada línea del anillo es un registro y sale como en Linux con su prioridad
// delante: `<N>texto\n` (sin marca de tiempo: Portix no la guarda por línea).
// La prioridad se deduce del texto (PANIC 2, ERROR 3, WARN/AVISO 4, resto 6).
// Las líneas a medio escribir no se entregan hasta que llega su `\n`.
//
// Límite conocido: el nivel de consola (6/7/8) se guarda pero no filtra nada;
// la serie lleva siempre todo porque de ella viven las pruebas y los logs.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]
extern crate alloc;

use alloc::vec::Vec;
use crate::arch::Spinlock;
use crate::drivers::serial;

const EPERM: i64 = -1;
const EINTR: i64 = -4;
const EFAULT: i64 = -14;
const EINVAL: i64 = -22;

const LOGLEVEL_DEFAULT: i32 = -1;
const CONSOLE_LOGLEVEL_DEFAULT: i32 = 7;
const CONSOLE_LOGLEVEL_MIN: i32 = 1;

struct State {
    /// Posición absoluta (en bytes escritos desde el arranque) del siguiente
    /// registro que entregará READ.
    read_count: usize,
    /// Bytes ya entregados del registro en `leido` (lectura a trozos).
    partial: usize,
    /// Desde dónde ve READ_ALL (lo fija CLEAR / READ_CLEAR).
    deleted: usize,
    level: i32,
    saved_value: i32,
}

static STATE: Spinlock<State> = Spinlock::new(State {
    read_count: 0,
    partial: 0,
    deleted: 0,
    level: CONSOLE_LOGLEVEL_DEFAULT,
    saved_value: LOGLEVEL_DEFAULT,
});

/// Registros completos desde la posición absoluta `desde`.
/// Devuelve (posición absoluta de `datos[0]`, datos, registros como rangos
/// `ini..fin` dentro de `datos`, ¿se perdió `desde` por el tamaño del anillo?).
fn records(since: usize) -> (usize, Vec<u8>, Vec<(usize, usize)>, bool) {
    let end = serial::kmsg_estado().0;
    let (base, data) = serial::kmsg_rango(since, end);
    let mut i = 0usize;
    let lost = base > since;
    if lost {
        // El anillo dio la vuelta: el primer trozo es un registro cortado.
        match data.iter().position(|&b| b == b'\n') {
            Some(k) => i = k + 1,
            None => return (base, data, Vec::new(), true),
        }
    }
    let mut recs = Vec::new();
    let mut ini = i;
    for k in i..data.len() {
        if data[k] == b'\n' {
            recs.push((ini, k + 1));
            ini = k + 1;
        }
    }
    (base, data, recs, lost)
}

fn contains(h: &[u8], needle: &[u8]) -> bool {
    h.windows(needle.len()).any(|w| w == needle)
}

fn priority(line: &[u8]) -> u8 {
    if contains(line, b"PANIC") || contains(line, b"panic") { b'2' }
    else if contains(line, b"ERROR") { b'3' }
    else if contains(line, b"WARN") || contains(line, b"AVISO") { b'4' }
    else { b'6' }
}

/// Texto del registro tal como lo da syslog(2): `<N>línea\n`.
fn format_record(line: &[u8], out: &mut Vec<u8>) {
    out.push(b'<');
    out.push(priority(line));
    out.push(b'>');
    out.extend_from_slice(line);
}

#[inline]
fn formatted_size(r: (usize, usize)) -> usize { r.1 - r.0 + 3 }

fn copy_out(buf: usize, data: &[u8]) -> i64 {
    if data.is_empty() { return 0; }
    match crate::mem::paging::copy_to_user(buf, data) {
        Ok(n) => n as i64,
        Err(()) => EFAULT,
    }
}

/// Validación común de READ / READ_ALL / READ_CLEAR. `Some(r)` = responder ya.
fn validate_read(buf: usize, len: i32) -> Option<i64> {
    if buf == 0 || len < 0 { return Some(EINVAL); }
    if len == 0 { return Some(0); }
    if !crate::mem::paging::is_user_range_writable(buf, len as usize) { return Some(EFAULT); }
    None
}

fn read_all(buf: usize, len: usize, delete: bool) -> i64 {
    let output = {
        let mut e = STATE.lock();
        let (base, data, recs, _) = records(e.deleted);
        // Se descartan los más antiguos hasta que el resto quepa entero.
        let mut total: usize = recs.iter().map(|&r| formatted_size(r)).sum();
        let mut first = 0usize;
        while total > len && first < recs.len() {
            total -= formatted_size(recs[first]);
            first += 1;
        }
        let mut out = Vec::with_capacity(total);
        for &(i, f) in &recs[first..] {
            format_record(&data[i..f], &mut out);
        }
        if delete {
            if let Some(&(_, f)) = recs.last() { e.deleted = base + f; }
        }
        out
    };
    copy_out(buf, &output)
}

fn read_consuming(buf: usize, len: usize) -> i64 {
    // Bloquea hasta que haya un registro completo sin leer (como Linux, sólo
    // una señal que actúe corta la espera).
    loop {
        {
            let mut e = STATE.lock();
            let (base, data, recs, lost) = records(e.read_count);
            if lost { e.partial = 0; }
            if let Some(&(i0, _)) = recs.first() {
                if lost { e.read_count = base + i0; }
                let mut out: Vec<u8> = Vec::new();
                let mut format: Vec<u8> = Vec::new();
                for &(i, f) in &recs {
                    format.clear();
                    format_record(&data[i..f], &mut format);
                    let skip = e.partial.min(format.len());
                    let rest = format.len() - skip;
                    if rest <= len - out.len() {
                        out.extend_from_slice(&format[skip..]);
                        e.read_count = base + f;
                        e.partial = 0;
                    } else if out.is_empty() {
                        // El primer registro no cabe: se entrega a trozos.
                        out.extend_from_slice(&format[skip..skip + len]);
                        e.partial += len;
                        break;
                    } else {
                        break;
                    }
                    if out.len() == len { break; }
                }
                drop(e);
                return copy_out(buf, &out);
            }
        }
        if crate::process::signals::signal_interrupts() { return EINTR; }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

fn unread() -> i64 {
    let e = STATE.lock();
    let (_, _, recs, lost) = records(e.read_count);
    let partial = if lost { 0 } else { e.partial };
    let total: usize = recs.iter().map(|&r| formatted_size(r)).sum();
    total.saturating_sub(partial) as i64
}

pub fn sys_syslog(kind: i32, buf: usize, len: i32) -> i64 {
    // Permisos antes que la acción, como `check_syslog_permissions`.
    let restricted = kind != 3 && kind != 10;
    if restricted && crate::process::current_euid() != 0 {
        return EPERM;
    }
    match kind {
        0 | 1 => 0,
        2 => {
            if let Some(r) = validate_read(buf, len) { return r; }
            read_consuming(buf, len as usize)
        }
        3 | 4 => {
            if let Some(r) = validate_read(buf, len) { return r; }
            read_all(buf, len as usize, kind == 4)
        }
        5 => {
            let mut e = STATE.lock();
            let (base, _, recs, _) = records(e.deleted);
            if let Some(&(_, f)) = recs.last() { e.deleted = base + f; }
            0
        }
        6 => {
            let mut e = STATE.lock();
            if e.saved_value == LOGLEVEL_DEFAULT { e.saved_value = e.level; }
            e.level = CONSOLE_LOGLEVEL_MIN;
            0
        }
        7 => {
            let mut e = STATE.lock();
            if e.saved_value != LOGLEVEL_DEFAULT {
                e.level = e.saved_value;
                e.saved_value = LOGLEVEL_DEFAULT;
            }
            0
        }
        8 => {
            if !(1..=8).contains(&len) { return EINVAL; }
            let mut e = STATE.lock();
            e.level = len.max(CONSOLE_LOGLEVEL_MIN);
            e.saved_value = LOGLEVEL_DEFAULT;
            0
        }
        9 => unread(),
        10 => serial::KMSG_CAPACIDAD as i64,
        _ => EINVAL,
    }
}
