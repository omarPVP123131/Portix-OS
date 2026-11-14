//! [T-021] Cálculo puro del espacio necesario para instalar un plan.
//! Se mantiene separado de las syscalls para poder probar la aritmética en el
//! anfitrión sin ejecutar Portix ni fabricar una disponibilidad ficticia.

use alloc::string::String;

/// Margen para metadatos, bases de datos y redondeo de bloques.
pub const RESERVA_BYTES: u64 = 1024 * 1024;
const MIB: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Necesidad {
    /// Tamaño comprimido del paquete que se descarga.
    pub descarga: u64,
    /// Tamaño instalado declarado por el índice, en bytes.
    pub instalado: u64,
}

impl Necesidad {
    pub const fn new(descarga: u64, instalado: u64) -> Self {
        Self { descarga, instalado }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Estimacion {
    pub descargas: u64,
    pub instalacion: u64,
    pub reserva: u64,
    pub necesario: u64,
    pub disponible: u64,
}

pub fn mb_redondeado(bytes: u64) -> u64 {
    bytes / MIB + u64::from(bytes % MIB != 0)
}

/// Compara el plan completo con los bytes realmente disponibles. La suma de
/// descargas es deliberadamente conservadora: evita agotar el disco a mitad del
/// plan aunque el instalador borre cada paquete después de desplegarlo.
pub fn validar(plan: &[Necesidad], disponible: u64) -> Result<Estimacion, String> {
    let mut descargas = 0u64;
    let mut instalacion = 0u64;
    for p in plan {
        descargas = descargas.checked_add(p.descarga)
            .ok_or_else(|| String::from("el tamano total de descargas desborda u64"))?;
        instalacion = instalacion.checked_add(p.instalado)
            .ok_or_else(|| String::from("el tamano total instalado desborda u64"))?;
    }
    let necesario = descargas.checked_add(instalacion)
        .and_then(|n| n.checked_add(RESERVA_BYTES))
        .ok_or_else(|| String::from("el espacio requerido por el plan desborda u64"))?;
    let estimacion = Estimacion {
        descargas,
        instalacion,
        reserva: RESERVA_BYTES,
        necesario,
        disponible,
    };
    if disponible < necesario {
        let faltan = necesario - disponible;
        return Err(alloc::format!(
            "faltan {} MB en /: requeridos {} MB (descargas {} + instalacion {} + reserva {}), disponibles {} MB",
            mb_redondeado(faltan),
            mb_redondeado(necesario),
            mb_redondeado(descargas),
            mb_redondeado(instalacion),
            mb_redondeado(RESERVA_BYTES),
            mb_redondeado(disponible),
        ));
    }
    Ok(estimacion)
}

#[cfg(test)]
mod pruebas {
    use super::*;

    #[test]
    fn suma_todo_el_plan_y_el_margen() {
        let plan = [Necesidad::new(100, 900), Necesidad::new(200, 1800)];
        let e = validar(&plan, RESERVA_BYTES + 3000).unwrap();
        assert_eq!(e.descargas, 300);
        assert_eq!(e.instalacion, 2700);
        assert_eq!(e.necesario, RESERVA_BYTES + 3000);
    }

    #[test]
    fn rechaza_un_byte_por_debajo_sin_imprimir_cero_mb() {
        let plan = [Necesidad::new(50, 100)];
        let necesario = RESERVA_BYTES + 150;
        let e = validar(&plan, necesario - 1).unwrap_err();
        assert!(e.starts_with("faltan 1 MB en /"), "{e}");
        assert!(validar(&plan, necesario).is_ok());
    }

    #[test]
    fn no_convierte_un_desbordamiento_en_plan_pequeno() {
        let plan = [Necesidad::new(u64::MAX, 1)];
        assert!(validar(&plan, u64::MAX).is_err());
        let plan = [Necesidad::new(u64::MAX, 0)];
        assert!(validar(&plan, u64::MAX).is_err());
    }
}
