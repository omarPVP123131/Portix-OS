//! [T-283, RFC-0005] Las pruebas de la ABI de Linux de test_posix corren en un binario de Linux.
//!
//! test_posix es nativo: hasta T-283 las pruebas de la ABI de Linux (TEST 2661-2665,
//! 2677-2680 y la llamada `stat` de la 4969) usaban la instrucción `syscall` desde aquí y
//! cruzaban la frontera de ABI. Ahora las llamadas las hace `/bin/abi-linux posix N` (sin la
//! nota «Portix», personalidad `linux`), que imprime sus resultados como líneas
//! `clave=valor`; la prueba los lee por una tubería y decide aquí, con las mismas condiciones
//! y los mismos mensajes que antes.

use crate::*;

/// Los valores que imprimió `abi-linux posix N` (si no llegó a imprimirlos, ninguno: cada
/// `get` da `i64::MIN` y la prueba falla con su mensaje de siempre).
pub(crate) struct LinuxProbe {
    values: Vec<(String, i64)>,
}

impl LinuxProbe {
    /// El valor de `key`, o `i64::MIN` si `abi-linux` no lo dio.
    pub(crate) fn get(&self, key: &str) -> i64 {
        self.values.iter().find(|(k, _)| k == key).map_or(i64::MIN, |(_, v)| *v)
    }
}

/// Lanza `/bin/abi-linux posix <test> <extra…>` con su salida en una tubería, la lee entera y
/// recoge el proceso.
pub(crate) fn linux_probe(test: &str, extra: &[&str]) -> LinuxProbe {
    use portix_rt::syscall as sc;
    let mut args: Vec<Vec<u8>> = Vec::new();
    for a in ["/bin/abi-linux", "posix", test].iter().chain(extra.iter()) {
        let mut v = Vec::from(a.as_bytes());
        v.push(0);
        args.push(v);
    }
    let mut argv: Vec<*const u8> = args.iter().map(|a| a.as_ptr()).collect();
    argv.push(core::ptr::null());
    let mut fds = [0i32; 2];
    if sc::sys_pipe(fds.as_mut_ptr()) != 0 {
        return LinuxProbe { values: Vec::new() };
    }
    let pid = fork();
    if pid == 0 {
        let _ = sc::sys_close(fds[0]);
        let _ = sc::sys_dup2(fds[1], 1);
        let _ = sc::sys_close(fds[1]);
        sc::sys_execve(argv[0], argv.as_ptr() as *const u8, core::ptr::null());
        exit(127);
    }
    let _ = sc::sys_close(fds[1]);
    let mut out: Vec<u8> = Vec::new();
    let mut buf = [0u8; 512];
    loop {
        let n = sc::sys_read(fds[0], buf.as_mut_ptr(), buf.len());
        if n <= 0 { break; }
        out.extend_from_slice(&buf[..n as usize]);
    }
    let _ = sc::sys_close(fds[0]);
    let mut st = 0i32;
    if pid > 0 { waitpid(pid as i32, &mut st, 0); }
    let mut values = Vec::new();
    for line in core::str::from_utf8(&out).unwrap_or("").lines() {
        if let Some((k, v)) = line.split_once('=') {
            if let Ok(v) = v.trim().parse::<i64>() {
                values.push((String::from(k.trim()), v));
            }
        }
    }
    LinuxProbe { values }
}
