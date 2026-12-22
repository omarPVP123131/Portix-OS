//! Entrada del proceso: la pila que deja `execve` (argc, argv, NULL, envp, NULL, auxv) se pasa
//! a `main` y su valor de vuelta va a `exit_group` (231) por la puerta `syscall`.

#[no_mangle]
#[unsafe(naked)]
pub unsafe extern "C" fn _start() -> ! {
    core::arch::naked_asm!(
        "mov rdi, [rsp]",             // argc
        "lea rsi, [rsp + 8]",         // argv
        "lea rdx, [rsi + rdi*8 + 8]", // envp: detrás del NULL de argv
        "and rsp, -16",
        "call {main}",
        "mov edi, eax",
        "mov eax, 231",               // exit_group de Linux
        "syscall",
        "2: hlt",
        "jmp 2b",
        main = sym main,
    );
}

extern "C" {
    fn main(argc: i32, argv: *const *const u8, envp: *const *const u8) -> i32;
}
