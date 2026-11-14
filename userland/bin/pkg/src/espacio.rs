//! [T-021] Disponibilidad real de la raíz y limpieza de la caché de paquetes.

use alloc::string::String;
use crate::presupuesto::{validar, Estimacion, Necesidad};

fn disponible_raiz() -> Result<u64, String> {
    let mut st = portix_rt::syscall::Statvfs::default();
    portix_rt::fs::statvfs("/", &mut st)
        .map_err(|e| alloc::format!("statvfs(/) fallo: errno {}", e))?;
    let bloque = if st.f_frsize != 0 { st.f_frsize } else { st.f_bsize };
    if bloque == 0 {
        return Err(String::from("statvfs(/) devolvio un tamano de bloque cero"));
    }
    st.f_bavail.checked_mul(bloque)
        .ok_or_else(|| String::from("statvfs(/) devolvio una disponibilidad que desborda u64"))
}

/// Debe llamarse después de resolver el plan y antes de crear la caché o
/// invocar `curl` para cualquiera de sus paquetes.
pub fn verificar_plan(plan: &[Necesidad]) -> Result<Estimacion, String> {
    validar(plan, disponible_raiz()?)
}

/// Comprueba que no quedan paquetes con `extension` en la caché. Un directorio
/// ausente también está limpio; cualquier otro error de lectura se informa.
pub fn cache_sin_paquetes(directorio: &str, extension: &str) -> Result<(), String> {
    let mut ruta = directorio.as_bytes().to_vec();
    ruta.push(0);
    let mut buf = alloc::vec![0u8; 16 * 1024];
    let n = portix_rt::syscall::sys_getdents(ruta.as_ptr(), buf.as_mut_ptr(), buf.len());
    if n == -2 { return Ok(()); }
    if n < 0 {
        return Err(alloc::format!("no se pudo revisar {}: errno {}", directorio, n));
    }
    let n = n as usize;
    let mut pos = 0usize;
    while pos < n {
        if pos + 19 > n {
            return Err(alloc::format!("entrada truncada al revisar {}", directorio));
        }
        let reclen = u16::from_le_bytes([buf[pos + 16], buf[pos + 17]]) as usize;
        if reclen < 20 || pos + reclen > n {
            return Err(alloc::format!("entrada invalida al revisar {}", directorio));
        }
        let nombre = &buf[pos + 19..pos + reclen];
        let fin = nombre.iter().position(|&b| b == 0).unwrap_or(nombre.len());
        let nombre = core::str::from_utf8(&nombre[..fin])
            .map_err(|_| alloc::format!("nombre no UTF-8 en {}", directorio))?;
        if nombre.ends_with(extension) {
            return Err(alloc::format!("queda {}/{} en la cache", directorio, nombre));
        }
        pos += reclen;
    }
    Ok(())
}
