//! [T-021] Cálculo puro del espacio necesario para instalar un plan.
//! Se mantiene separado de las syscalls para poder probar la aritmética en el
//! anfitrión sin ejecutar Portix ni fabricar una disponibilidad ficticia.

use alloc::string::String;

/// Margen para metadatos, bases de datos y redondeo de bloques.
pub const RESERVE_BYTES: u64 = 1024 * 1024;
const MIB: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Need {
    /// Tamaño comprimido del paquete que se descarga.
    pub download: u64,
    /// Tamaño instalado declarado por el índice, en bytes.
    pub installed: u64,
}

impl Need {
    pub const fn new(download: u64, installed: u64) -> Self {
        Self { download, installed }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Estimate {
    pub downloads: u64,
    pub install_size: u64,
    pub reserve: u64,
    pub needed: u64,
    pub available: u64,
}

pub fn mb_rounded(bytes: u64) -> u64 {
    bytes / MIB + u64::from(bytes % MIB != 0)
}

/// Compara el plan completo con los bytes realmente disponibles. La suma de
/// descargas es deliberadamente conservadora: evita agotar el disco a mitad del
/// plan aunque el instalador borre cada paquete después de desplegarlo.
pub fn validate(plan: &[Need], available: u64) -> Result<Estimate, String> {
    let mut downloads = 0u64;
    let mut install_size = 0u64;
    for p in plan {
        downloads = downloads.checked_add(p.download)
            .ok_or_else(|| String::from("el tamano total de descargas desborda u64"))?;
        install_size = install_size.checked_add(p.installed)
            .ok_or_else(|| String::from("el tamano total instalado desborda u64"))?;
    }
    let needed = downloads.checked_add(install_size)
        .and_then(|n| n.checked_add(RESERVE_BYTES))
        .ok_or_else(|| String::from("el espacio requerido por el plan desborda u64"))?;
    let estimate = Estimate {
        downloads,
        install_size,
        reserve: RESERVE_BYTES,
        needed,
        available,
    };
    if available < needed {
        let shortfall = needed - available;
        return Err(alloc::format!(
            "faltan {} MB en /: requeridos {} MB (descargas {} + instalacion {} + reserva {}), disponibles {} MB",
            mb_rounded(shortfall),
            mb_rounded(needed),
            mb_rounded(downloads),
            mb_rounded(install_size),
            mb_rounded(RESERVE_BYTES),
            mb_rounded(available),
        ));
    }
    Ok(estimate)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn adds_whole_plan_and_margin() {
        let plan = [Need::new(100, 900), Need::new(200, 1800)];
        let e = validate(&plan, RESERVE_BYTES + 3000).unwrap();
        assert_eq!(e.downloads, 300);
        assert_eq!(e.install_size, 2700);
        assert_eq!(e.needed, RESERVE_BYTES + 3000);
    }

    #[test]
    fn rejects_one_byte_short_without_printing_zero_mb() {
        let plan = [Need::new(50, 100)];
        let needed = RESERVE_BYTES + 150;
        let e = validate(&plan, needed - 1).unwrap_err();
        assert!(e.starts_with("faltan 1 MB en /"), "{e}");
        assert!(validate(&plan, needed).is_ok());
    }

    #[test]
    fn overflow_does_not_become_small_plan() {
        let plan = [Need::new(u64::MAX, 1)];
        assert!(validate(&plan, u64::MAX).is_err());
        let plan = [Need::new(u64::MAX, 0)];
        assert!(validate(&plan, u64::MAX).is_err());
    }
}
