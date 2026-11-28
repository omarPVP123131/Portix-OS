// kernel/src/system/sysinfo.rs — Release metadata and verification status.
// Reproducibility and ABI stability must come from external checks, not flags.

#![allow(dead_code)]

use crate::arch::Spinlock;

pub struct SystemReleaseManager {
    pub release_name: &'static str,
    pub version_semver: &'static str,
    pub abi_frozen: bool,
    pub total_lts_syscalls: u32,
    pub deterministic_sha512: &'static str,
    pub reproducible_build_ok: bool,
}

impl SystemReleaseManager {
    pub const fn new() -> Self {
        SystemReleaseManager {
            release_name: "Genesis",
            version_semver: "2.0.0",
            abi_frozen: false,
            total_lts_syscalls: 0,
            deterministic_sha512: "",
            reproducible_build_ok: false,
        }
    }

    pub fn verify_reproducible_image(&self) -> bool {
        self.reproducible_build_ok && self.abi_frozen
    }
}

pub static GLOBAL_SYSINFO: Spinlock<SystemReleaseManager> = Spinlock::new(SystemReleaseManager::new());

pub fn system_release_init() {
    crate::drivers::serial::write_str("[SYSTEM-RELEASE] Portix v2.0.0 experimental; ABI LTS y build reproducible no certificados\n");
    let mut i18n = crate::compat::i18n::GLOBAL_I18N.lock();
    i18n.set_language(crate::compat::i18n::SystemLanguage::Spanish);
    crate::drivers::serial::write_str("[GENESIS] i18n configurado: '");
    crate::drivers::serial::write_str(i18n.translate("welcome"));
    crate::drivers::serial::write_str("'\n");

    let mut gov = crate::power::governor::GLOBAL_GOVERNOR.lock();
    gov.set_mode(crate::power::governor::GovernorMode::Balanced);
    crate::drivers::serial::write_str("[GENESIS] Perfil Balanced solicitado; frecuencia de CPU no medida\n");

    let sysinfo = GLOBAL_SYSINFO.lock();
    if sysinfo.verify_reproducible_image() {
        crate::drivers::serial::write_str("[GENESIS] Verificacion externa de imagen y ABI registrada\n");
    } else {
        crate::drivers::serial::write_str("[GENESIS] Sin certificacion de reproducibilidad ni congelacion ABI\n");
    }

    crate::graphics::raytracing::raytracing_init();
    crate::drivers::sandbox::ring3_driver_sandbox_init();
}
