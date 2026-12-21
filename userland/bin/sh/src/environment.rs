//! El entorno del shell (`export`, `unset`, `$VAR`) y su expansión.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// [CICLO 47-b] Entorno REAL del shell: se hereda de `envp`, se modifica con
// `export`/`VAR=valor`/`unset`, se expande con `$VAR` y se pasa a `execve`.
static mut ENTORNO: Vec<String> = Vec::new();

pub(super) fn entorno() -> &'static mut Vec<String> {
    unsafe { &mut *core::ptr::addr_of_mut!(ENTORNO) }
}

pub(super) fn entorno_inicial(envp: *const *const u8) {
    portix_rt::set_environ(envp);
    let e = entorno();
    for kv in portix_rt::environ() { if kv.contains('=') { e.push(String::from(kv)); } }
    if e.is_empty() {
        // Shell lanzado directamente por el núcleo (sin entorno heredado):
        // valores de arranque mínimos, como hace `login` en un Unix.
        for kv in ["PATH=/bin:/usr/bin", "HOME=/root", "USER=root", "SHELL=/bin/sh", "TERM=xterm-256color", "OS=Portix"] {
            e.push(String::from(kv));
        }
    }
}

pub(super) fn entorno_get(nombre: &str) -> Option<String> {
    for kv in entorno().iter() {
        if let Some(v) = kv.strip_prefix(nombre) {
            if let Some(v) = v.strip_prefix('=') { return Some(String::from(v)); }
        }
    }
    None
}

pub(super) fn entorno_set(nombre: &str, valor: &str) {
    let e = entorno();
    e.retain(|kv| !(kv.starts_with(nombre) && kv.as_bytes().get(nombre.len()) == Some(&b'=')));
    let mut kv = String::from(nombre); kv.push('='); kv.push_str(valor);
    e.push(kv);
}

pub(super) fn entorno_unset(nombre: &str) {
    entorno().retain(|kv| !(kv.starts_with(nombre) && kv.as_bytes().get(nombre.len()) == Some(&b'=')));
}

pub(super) fn es_nombre_variable(s: &str) -> bool {
    !s.is_empty() && !s.as_bytes()[0].is_ascii_digit() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// Expande `$VAR` y `${VAR}` dentro de un token (sin comillas simples).
pub(super) fn expandir_variables(token: &str) -> String {
    if !token.contains('$') { return String::from(token); }
    let b = token.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'$' && i + 1 < b.len() {
            let (nombre, fin) = if b[i + 1] == b'{' {
                let mut j = i + 2; while j < b.len() && b[j] != b'}' { j += 1; }
                (&token[i + 2..j], (j + 1).min(b.len()))
            } else if b[i + 1] == b'?' {
                // `$?` (status del último comando) también en posición inline:
                // `ST=$?` debe expandirse, no quedarse literal.
                out.push_str(&LAST_STATUS.load(Ordering::Relaxed).to_string());
                i += 2;
                continue;
            } else {
                let mut j = i + 1; while j < b.len() && (b[j].is_ascii_alphanumeric() || b[j] == b'_') { j += 1; }
                (&token[i + 1..j], j)
            };
            if nombre.is_empty() { out.push('$'); i += 1; continue; }
            if nombre == "?" {
                out.push_str(&LAST_STATUS.load(Ordering::Relaxed).to_string());
            } else if let Some(v) = entorno_get(nombre) { out.push_str(&v); }
            i = fin;
        } else {
            out.push(b[i] as char); i += 1;
        }
    }
    out
}
