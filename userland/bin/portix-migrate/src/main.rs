// userland/bin/portix-migrate/src/main.rs — Migración de perfiles desde Windows/Linux
//
// [Auditoría 12-11-2026] La versión anterior IMPRIMÍA resultados que no había
// medido: "Windows 11 23H2 detectado", "4,218 archivos analizados, integridad
// SHA-256 verificada", y devolvía `true` sin ejecutar ninguna comprobación.
// No existe driver NTFS ni lector de perfiles en esta build, así que el
// programa lo dice en vez de inventar cifras.
#![no_std]
#![no_main]

extern crate alloc;

use portix_rt::println;

pub struct MigrateManager;

impl MigrateManager {
    /// Lo único honesto que se puede afirmar: no hay migración implementada.
    pub fn run_self_test() -> bool {
        println!("[PORTIX-MIGRATE-NO-IMPL] No implementado: migracion de perfiles.");
        println!("  Motivo: no hay driver NTFS ni lector de perfiles de Windows/Linux");
        println!("  en esta build. La version anterior imprimia '4,218 archivos");
        println!("  analizados' y un SHA-256 verificado sin haber leido un solo byte.");
        false
    }
}

#[no_mangle]
pub extern "C" fn main(_argc: i32, _argv: *const *const u8, _envp: *const *const u8) -> i32 {
    let ok = MigrateManager::run_self_test();
    if ok { 0 } else { 1 }
}
