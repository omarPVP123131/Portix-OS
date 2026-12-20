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

struct Estado {
    /// Posición absoluta (en bytes escritos desde el arranque) del siguiente
    /// registro que entregará READ.
    leido: usize,
    /// Bytes ya entregados del registro en `leido` (lectura a trozos).
    parcial: usize,
    /// Desde dónde ve READ_ALL (lo fija CLEAR / READ_CLEAR).
    borrado: usize,
    nivel: i32,
    guardado: i32,
}

static ESTADO: Spinlock<Estado> = Spinlock::new(Estado {
    leido: 0,
    parcial: 0,
    borrado: 0,
    nivel: CONSOLE_LOGLEVEL_DEFAULT,
    guardado: LOGLEVEL_DEFAULT,
});

/// Registros completos desde la posición absoluta `desde`.
/// Devuelve (posición absoluta de `datos[0]`, datos, registros como rangos
/// `ini..fin` dentro de `datos`, ¿se perdió `desde` por el tamaño del anillo?).
fn registros(desde: usize) -> (usize, Vec<u8>, Vec<(usize, usize)>, bool) {
    let fin = serial::kmsg_estado().0;
    let (base, datos) = serial::kmsg_rango(desde, fin);
    let mut i = 0usize;
    let perdido = base > desde;
    if perdido {
        // El anillo dio la vuelta: el primer trozo es un registro cortado.
        match datos.iter().position(|&b| b == b'\n') {
            Some(k) => i = k + 1,
            None => return (base, datos, Vec::new(), true),
        }
    }
    let mut recs = Vec::new();
    let mut ini = i;
    for k in i..datos.len() {
        if datos[k] == b'\n' {
            recs.push((ini, k + 1));
            ini = k + 1;
        }
    }
    (base, datos, recs, perdido)
}

fn contiene(h: &[u8], aguja: &[u8]) -> bool {
    h.windows(aguja.len()).any(|w| w == aguja)
}

fn prioridad(linea: &[u8]) -> u8 {
    if contiene(linea, b"PANIC") || contiene(linea, b"panic") { b'2' }
    else if contiene(linea, b"ERROR") { b'3' }
    else if contiene(linea, b"WARN") || contiene(linea, b"AVISO") { b'4' }
    else { b'6' }
}

/// Texto del registro tal como lo da syslog(2): `<N>línea\n`.
fn formatear(linea: &[u8], out: &mut Vec<u8>) {
    out.push(b'<');
    out.push(prioridad(linea));
    out.push(b'>');
    out.extend_from_slice(linea);
}

#[inline]
fn tam_formateado(r: (usize, usize)) -> usize { r.1 - r.0 + 3 }

fn copiar(buf: usize, datos: &[u8]) -> i64 {
    if datos.is_empty() { return 0; }
    match crate::mem::paging::copy_to_user(buf, datos) {
        Ok(n) => n as i64,
        Err(()) => EFAULT,
    }
}

/// Validación común de READ / READ_ALL / READ_CLEAR. `Some(r)` = responder ya.
fn validar_lectura(buf: usize, len: i32) -> Option<i64> {
    if buf == 0 || len < 0 { return Some(EINVAL); }
    if len == 0 { return Some(0); }
    if !crate::mem::paging::is_user_range_writable(buf, len as usize) { return Some(EFAULT); }
    None
}

fn leer_todo(buf: usize, len: usize, borrar: bool) -> i64 {
    let salida = {
        let mut e = ESTADO.lock();
        let (base, datos, recs, _) = registros(e.borrado);
        // Se descartan los más antiguos hasta que el resto quepa entero.
        let mut total: usize = recs.iter().map(|&r| tam_formateado(r)).sum();
        let mut primero = 0usize;
        while total > len && primero < recs.len() {
            total -= tam_formateado(recs[primero]);
            primero += 1;
        }
        let mut out = Vec::with_capacity(total);
        for &(i, f) in &recs[primero..] {
            formatear(&datos[i..f], &mut out);
        }
        if borrar {
            if let Some(&(_, f)) = recs.last() { e.borrado = base + f; }
        }
        out
    };
    copiar(buf, &salida)
}

fn leer_consumiendo(buf: usize, len: usize) -> i64 {
    // Bloquea hasta que haya un registro completo sin leer (como Linux, sólo
    // una señal que actúe corta la espera).
    loop {
        {
            let mut e = ESTADO.lock();
            let (base, datos, recs, perdido) = registros(e.leido);
            if perdido { e.parcial = 0; }
            if let Some(&(i0, _)) = recs.first() {
                if perdido { e.leido = base + i0; }
                let mut out: Vec<u8> = Vec::new();
                let mut formato: Vec<u8> = Vec::new();
                for &(i, f) in &recs {
                    formato.clear();
                    formatear(&datos[i..f], &mut formato);
                    let salto = e.parcial.min(formato.len());
                    let resto = formato.len() - salto;
                    if resto <= len - out.len() {
                        out.extend_from_slice(&formato[salto..]);
                        e.leido = base + f;
                        e.parcial = 0;
                    } else if out.is_empty() {
                        // El primer registro no cabe: se entrega a trozos.
                        out.extend_from_slice(&formato[salto..salto + len]);
                        e.parcial += len;
                        break;
                    } else {
                        break;
                    }
                    if out.len() == len { break; }
                }
                drop(e);
                return copiar(buf, &out);
            }
        }
        if crate::process::signals::signal_interrupts() { return EINTR; }
        crate::process::scheduler::wait_hlt_preemptible();
    }
}

fn sin_leer() -> i64 {
    let e = ESTADO.lock();
    let (_, _, recs, perdido) = registros(e.leido);
    let parcial = if perdido { 0 } else { e.parcial };
    let total: usize = recs.iter().map(|&r| tam_formateado(r)).sum();
    total.saturating_sub(parcial) as i64
}

pub fn sys_syslog(tipo: i32, buf: usize, len: i32) -> i64 {
    // Permisos antes que la acción, como `check_syslog_permissions`.
    let restringida = tipo != 3 && tipo != 10;
    if restringida && crate::process::current_euid() != 0 {
        return EPERM;
    }
    match tipo {
        0 | 1 => 0,
        2 => {
            if let Some(r) = validar_lectura(buf, len) { return r; }
            leer_consumiendo(buf, len as usize)
        }
        3 | 4 => {
            if let Some(r) = validar_lectura(buf, len) { return r; }
            leer_todo(buf, len as usize, tipo == 4)
        }
        5 => {
            let mut e = ESTADO.lock();
            let (base, _, recs, _) = registros(e.borrado);
            if let Some(&(_, f)) = recs.last() { e.borrado = base + f; }
            0
        }
        6 => {
            let mut e = ESTADO.lock();
            if e.guardado == LOGLEVEL_DEFAULT { e.guardado = e.nivel; }
            e.nivel = CONSOLE_LOGLEVEL_MIN;
            0
        }
        7 => {
            let mut e = ESTADO.lock();
            if e.guardado != LOGLEVEL_DEFAULT {
                e.nivel = e.guardado;
                e.guardado = LOGLEVEL_DEFAULT;
            }
            0
        }
        8 => {
            if !(1..=8).contains(&len) { return EINVAL; }
            let mut e = ESTADO.lock();
            e.nivel = len.max(CONSOLE_LOGLEVEL_MIN);
            e.guardado = LOGLEVEL_DEFAULT;
            0
        }
        9 => sin_leer(),
        10 => serial::KMSG_CAPACIDAD as i64,
        _ => EINVAL,
    }
}
