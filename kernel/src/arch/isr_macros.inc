; isr.asm → isr_macros.inc — Macros de las entradas: captura del marco, registros, swapgs y stubs de excepción.
; Separado de `kernel/src/arch/isr.asm` sin cambios en el código (T-262); se ensambla con %include.

; =============================================================================
; CAPTURE_FRAME  arg: byte-offset al RIP dentro del IRET frame del CPU
; =============================================================================
%macro CAPTURE_FRAME 1
    ; [E3d] por CPU: PerCpu.crash_frame en gs:104 (OFF_CRASH_FRAME); GS ya es el del nucleo
    push    rax
    push    rcx
    push    rdx

    mov     rax, [rsp + 24 + %1]
    mov     [gs:104], rax

    mov     rax, [rsp + 24 + %1 + 24]
    mov     [gs:112], rax

    mov     rax, [rsp + 24 + %1 + 16]
    mov     [gs:120], rax

    mov     rax, cr3
    mov     [gs:128], rax

    mov     rax, [rsp + 16]
    mov     [gs:136], rax
    mov     rax, [rsp + 8]
    mov     [gs:152], rax
    mov     rax, [rsp + 0]
    mov     [gs:160], rax

    mov     [gs:144], rbx
    mov     [gs:168], rsi
    mov     [gs:176], rdi
    mov     [gs:184], r8
    mov     [gs:192], r9
    mov     [gs:200], r10
    mov     [gs:208], r11
    mov     [gs:216], r12
    mov     [gs:224], r13
    mov     [gs:232], r14
    mov     [gs:240], r15
    mov     [gs:248], rbp

    mov     byte [gs:256], 1

    pop     rdx
    pop     rcx
    pop     rax
%endmacro

; =============================================================================
; PUSH_REGS / POP_REGS
; =============================================================================
%macro PUSH_REGS 0
    push    r15
    push    r14
    push    r13
    push    r12
    push    rbp
    push    rbx
    push    r11
    push    r10
    push    r9
    push    r8
    push    rdi
    push    rsi
    push    rdx
    push    rcx
    push    rax
    ; Guardar registros XMM (SSE) — 16 bytes c/u, necesita alineación 16
    sub     rsp, 256        ; espacio para xmm0-xmm15 (16 regs × 16 bytes)
    movups  [rsp + 0],   xmm0
    movups  [rsp + 16],  xmm1
    movups  [rsp + 32],  xmm2
    movups  [rsp + 48],  xmm3
    movups  [rsp + 64],  xmm4
    movups  [rsp + 80],  xmm5
    movups  [rsp + 96],  xmm6
    movups  [rsp + 112], xmm7
    movups  [rsp + 128], xmm8
    movups  [rsp + 144], xmm9
    movups  [rsp + 160], xmm10
    movups  [rsp + 176], xmm11
    movups  [rsp + 192], xmm12
    movups  [rsp + 208], xmm13
    movups  [rsp + 224], xmm14
    movups  [rsp + 240], xmm15
%endmacro

%macro POP_REGS 0
    ; Restaurar registros XMM
    movups  xmm0,  [rsp + 0]
    movups  xmm1,  [rsp + 16]
    movups  xmm2,  [rsp + 32]
    movups  xmm3,  [rsp + 48]
    movups  xmm4,  [rsp + 64]
    movups  xmm5,  [rsp + 80]
    movups  xmm6,  [rsp + 96]
    movups  xmm7,  [rsp + 112]
    movups  xmm8,  [rsp + 128]
    movups  xmm9,  [rsp + 144]
    movups  xmm10, [rsp + 160]
    movups  xmm11, [rsp + 176]
    movups  xmm12, [rsp + 192]
    movups  xmm13, [rsp + 208]
    movups  xmm14, [rsp + 224]
    movups  xmm15, [rsp + 240]
    add     rsp, 256
    ; Restaurar GPRs
    pop     rax
    pop     rcx
    pop     rdx
    pop     rsi
    pop     rdi
    pop     r8
    pop     r9
    pop     r10
    pop     r11
    pop     rbx
    pop     rbp
    pop     r12
    pop     r13
    pop     r14
    pop     r15
%endmacro
; =============================================================================
; [T-025 E3a] GS por CPU. En el nucleo GS_BASE apunta al bloque PerCpu de la
; CPU actual (kernel/src/arch/percpu.rs: +0 puntero propio, +8 cima de la pila
; de nucleo del proceso en ejecucion, +16 RSP de usuario de la syscall en
; curso). En Ring 3 GS_BASE es el del usuario (0) y KERNEL_GS_BASE guarda el
; del nucleo: `swapgs` los intercambia. Invariante: toda entrada DESDE Ring 3
; hace swapgs y toda salida HACIA Ring 3 lo deshace; las entradas desde Ring 0
; (IRQ en el nucleo, frames expropiados) no tocan GS.
; =============================================================================
%macro SWAPGS_ENTRY 1             ; %1 = desplazamiento del CS del frame
    test    qword [rsp + %1], 3
    jz      %%from_kernel
    swapgs
%%from_kernel:
%endmacro

; [T-025 E3d] Tras `mov rsp, <pila del entrante>`: liberar el contexto saliente
; (ver percpu.saliente). rbx se repone con POP_REGS; la pila se alinea a 16.
%macro RELEASE_OUTGOING 0
%%incoming:
    mov     rbx, rsp
    and     rsp, -16
    call    release_outgoing_context
    mov     rdi, rbx                ; [2.2.0] frame del entrante: sueño cortado
    call    resume_in_user          ; por señal (-EINTR/rem) o reinicio (sleep.rs)
    test    rax, rax                ; [T-211] != 0: una señal detuvo al entrante;
    jz      %%proceed                 ; rax = kernel_rsp del proceso al que cede
    mov     rsp, rax                ; la CPU, que pasa a ser el entrante
    jmp     %%incoming
%%proceed:
    mov     rsp, rbx
%endmacro

%macro SWAPGS_EXIT 0              ; antes de POP_REGS: CS en [rsp+384]
    cli                             ; ventana swapgs..iretq sin IRQ: una IRQ
                                    ; aqui veria CS=0x08 y no repondria el GS
                                    ; del nucleo (iretq restaura el IF del frame)
    test    qword [rsp + 384], 3
    jz      %%from_kernel
    swapgs
%%from_kernel:
%endmacro

; =============================================================================
; ISR_NOERR -- excepcion SIN error code, recuperable
; =============================================================================
%macro ISR_NOERR 2
isr_%1:
    SWAPGS_ENTRY 8
    CAPTURE_FRAME 0
    PUSH_REGS
    mov     rax, [rsp + 384]
    mov     [gs:48], rax            ; [E3b] PerCpu.exception_cs (GS ya intercambiado)
    mov     rsi, rsp                ; [2.1.1] 2º argumento: el marco (RIP en +376), útil sin GS
    mov     rbx, rsp
    and     rsp, -16                ; Alineación ABI: desde ring 0 rsp puede venir ≡ 8 (mod 16)
    call    %2
    mov     rsp, rbx
    test    rax, rax
    jnz     .ctx_%1
    SWAPGS_EXIT
    POP_REGS
    iretq
.ctx_%1:
    mov     rsp, rax
    SWAPGS_EXIT
    POP_REGS
    iretq
%endmacro

; =============================================================================
; ISR_NOERR_FATAL -- excepcion SIN error code que NO puede reanudar en ring-0
;
; Si handler devuelve 0 desde ring-0: cli + hlt permanente.
; Si devuelve 0 desde ring-3: reintento (iretq al mismo RIP, ya validado).
; Si handler devuelve != 0: context-switch normal -> iretq.
;
; Uso obligatorio para #UD (vector 6): hacer iretq al mismo RIP faulting
; volveria a disparar #UD infinitamente hasta agotar el stack -> #DF.
; =============================================================================
%macro ISR_NOERR_FATAL 2
isr_%1:
    SWAPGS_ENTRY 8
    CAPTURE_FRAME 0
    PUSH_REGS
    mov     rax, [rsp + 384]
    mov     [gs:48], rax            ; [E3b] PerCpu.exception_cs (GS ya intercambiado)
    mov     rsi, rsp                ; [2.1.1] 2º argumento: el marco (RIP en +376), útil sin GS
    mov     rbx, rsp
    and     rsp, -16                ; Alineación ABI: desde ring 0 rsp puede venir ≡ 8 (mod 16)
    call    %2
    mov     rsp, rbx
    test    rax, rax
    jnz     .ctx_%1
    ; [2.1.1] 0 desde ring 3 = reintento pedido por el manejador (#UD espurio
    ; de T-027: codigo reescrito por un JIT en otra CPU). Antes caia en el
    ; cli+hlt de abajo y la CPU quedaba congelada (CI con KVM, run #34:
    ; CPU1 en .hlt_6 con IF=0 y 106 FAIL detras). Solo ring 0 se detiene.
    test    qword [rsp + 384], 3
    jz      .fatal_%1
    SWAPGS_EXIT
    POP_REGS
    iretq
.fatal_%1:
    cli
.hlt_%1:
    hlt
    jmp     .hlt_%1
.ctx_%1:
    mov     rsp, rax
    SWAPGS_EXIT
    POP_REGS
    iretq
%endmacro

; =============================================================================
; ISR_ERR -- excepcion CON error code
; =============================================================================
%macro ISR_ERR 2
isr_%1:
    SWAPGS_ENTRY 16
    mov     [gs:72], rdi            ; [E3c] RDI original -> PerCpu.exception_rdi (por CPU, sin carrera)
    CAPTURE_FRAME 8
    pop     rdi
    PUSH_REGS
    ; [CICLO 47] Correccion: `pop rdi` carga el codigo de error ANTES de
    ; PUSH_REGS, asi que la ranura RDI del frame (+288) contenia el codigo de
    ; error y POP_REGS devolvia al usuario un RDI corrupto tras cualquier #PF
    ; resuelto (COW, paginacion por demanda). CAPTURE_FRAME ya guardo el RDI
    ; original en crash_frame+72: se restaura en la ranura del frame. El
    ; manejador en Rust sigue recibiendo el codigo de error en RDI.
    mov     rax, [gs:72]            ; [E3c] antes crash_frame+72 (global: dos CPUs con #PF a la vez se pisaban)
    mov     [rsp + 288], rax
    mov     rax, [rsp + 384]
    mov     [gs:48], rax            ; [E3b] PerCpu.exception_cs (GS ya intercambiado)
    mov     rsi, rsp                ; [2.1.1] 2º argumento: el marco (RIP en +376), útil sin GS
    mov     rbx, rsp
    and     rsp, -16                ; Alineación ABI: desde ring 0 rsp puede venir ≡ 8 (mod 16)
    call    %2
    mov     rsp, rbx
    test    rax, rax
    jnz     .ctx_%1
    SWAPGS_EXIT
    POP_REGS
    iretq
.ctx_%1:
    mov     rsp, rax
    SWAPGS_EXIT
    POP_REGS
    iretq
%endmacro

