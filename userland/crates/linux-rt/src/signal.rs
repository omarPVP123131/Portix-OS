//! `rt_sigaction` de Linux (13) con `SA_RESTORER`: el manejador vuelve por un trampolín que
//! llama a `rt_sigreturn` (15), como hace musl.

const SA_RESTORER: u64 = 0x0400_0000;

#[repr(C)]
struct KernelSigaction {
    handler: u64,
    flags: u64,
    restorer: u64,
    mask: u64,
}

#[unsafe(naked)]
unsafe extern "C" fn restorer() -> ! {
    core::arch::naked_asm!("mov eax, 15", "syscall", "ud2");
}

/// Instala `handler` para la señal `sig`; devuelve 0 o `-errno`.
pub fn install(sig: u64, handler: extern "C" fn(i32)) -> i64 {
    let act = KernelSigaction {
        handler: handler as *const () as u64,
        flags: SA_RESTORER,
        restorer: restorer as *const () as u64,
        mask: 0,
    };
    // SAFETY: `act` es un `struct sigaction` del núcleo de Linux válido durante la llamada;
    // sin acción anterior (NULL); el conjunto de señales es de 8 bytes.
    unsafe { crate::sys::call6(crate::sys::RT_SIGACTION, sig, &act as *const KernelSigaction as u64, 0, 8, 0, 0) }
}
