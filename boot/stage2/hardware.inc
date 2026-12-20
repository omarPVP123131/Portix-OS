; stage2.asm → stage2/hardware.inc — Modo protegido de 32 bits, lector ATA PIO y comprobaciones de CPU, A20, VESA y PCI.
; Separado de `boot/stage2.asm` sin cambios en el código (T-262); se ensambla con %include.

; ══════════════════════════════════════════════════════════════════════════════
; PROTECTED MODE 32-BIT ENTRY
; ══════════════════════════════════════════════════════════════════════════════
BITS 32
pm32_entry:
    mov  ax, 0x10
    mov  ds, ax
    mov  es, ax
    mov  ss, ax
    mov  esp, 0x7C00

    ; Si es CD-ROM, todo se cargó vía DAP en modo real
    cmp  byte [is_cdrom], 1
    je   .setup_lm

    ; Si el kernel cupo en fase 1 (<= 1152 sectores), saltear ATA PIO
    movzx eax, word [part1_sectors]
    cmp   eax, KERNEL_SECTORS
    jae   .setup_lm

    ; Cargar parte 2 restante mediante ATA PIO directamente a KERNEL_PHYS_ADDR + part1_bytes
    mov   ecx, KERNEL_SECTORS
    sub   ecx, eax               ; ecx = sectores restantes
    mov   edx, eax
    shl   edx, 9                 ; edx = part1_sectors * 512
    add   edx, KERNEL_PHYS_ADDR  ; edx = destino físico final de parte 2 (evita colisión en 0x100000)
    add   eax, [base_lba]
    add   eax, KERNEL_LBA        ; eax = LBA inicial de parte 2
    call  ata_pio_read_32

.setup_lm:
    ; Configurar paginación y pasar a Long Mode (64 bits)
    lidt [idt_null_desc]

    mov  eax, cr4
    or   eax, (1 << 5)          ; PAE
    mov  cr4, eax

    mov  eax, PML4_ADDR
    mov  cr3, eax

    mov  ecx, 0xC0000080        ; EFER MSR
    rdmsr
    or   eax, (1 << 8)          ; LME (Long Mode Enable)
    xor  edx, edx
    wrmsr

    mov  eax, cr0
    or   eax, (1 << 31)         ; PG (Paging Enable)
    mov  cr0, eax

    ; Salto directo a 64-bit Long Mode (segmento 0x08)
    jmp  0x08:long_mode_entry

; ── ATA PIO 32-bit reader ───────────────────────────────────────────────────
ata_pio_read_32:
    pushad
    mov  esi, eax                ; esi = LBA actual
    mov  ebp, ecx                ; ebp = contador de sectores restantes
    mov  edi, edx                ; edi = destino fisico (incrementado por rep insw)

.sector_loop:
    test ebp, ebp
    jz   .done

    ; Esperar que el controlador este listo (BSY=0, DRDY=1)
    mov  dx, 0x1F7
.wait_bsy:
    in   al, dx
    test al, 0x80
    jnz  .wait_bsy
.wait_drdy:
    in   al, dx
    test al, 0x40
    jz   .wait_drdy

    ; Seleccionar drive Master (0xE0) + bits 24-27 de LBA
    mov  dx, 0x1F6
    mov  eax, esi
    shr  eax, 24
    and  al, 0x0F
    or   al, 0xE0
    out  dx, al

    ; Sector count = 1
    mov  dx, 0x1F2
    mov  al, 1
    out  dx, al

    ; LBA bits 0-7
    mov  dx, 0x1F3
    mov  eax, esi
    out  dx, al

    ; LBA bits 8-15
    mov  dx, 0x1F4
    shr  eax, 8
    out  dx, al

    ; LBA bits 16-23
    mov  dx, 0x1F5
    shr  eax, 8
    out  dx, al

    ; Comando 0x20: READ SECTORS
    mov  dx, 0x1F7
    mov  al, 0x20
    out  dx, al

    ; Esperar DRQ (Data Request)
.wait_drq:
    in   al, dx
    test al, 0x80
    jnz  .wait_drq
    test al, 0x01
    jnz  .err
    test al, 0x08
    jz   .wait_drq

    ; Leer 256 words (512 bytes)
    mov  dx, 0x1F0
    mov  ecx, 256
    rep  insw                    ; rep insw lee a [es:edi] e incrementa edi en 512

    inc  esi                     ; LBA++
    dec  ebp                     ; sectores restantes--
    jmp  .sector_loop

.done:
    popad
    ret

.err:
    cli
    hlt
    jmp  .err

BITS 16

; ══════════════════════════════════════════════════════════════════════════════
; try_lba_on_drive
; ══════════════════════════════════════════════════════════════════════════════
try_lba_on_drive:
    push ax
    push bx
    push dx
    mov  ah, 0x41
    mov  bx, 0x55AA
    int  0x13
    pop  dx
    push dx
    mov  [lba_drive], dl
    pop  dx
    pop  bx
    pop  ax
    call do_lba_load
    ret

; ══════════════════════════════════════════════════════════════════════════════
; check_long_mode
; ══════════════════════════════════════════════════════════════════════════════
check_long_mode:
    pushfd
    pop  eax
    mov  ecx, eax
    xor  eax, (1 << 21)
    push eax
    popfd
    pushfd
    pop  eax
    push ecx
    popfd
    xor  eax, ecx
    jnz  .has_cpuid
    mov  si, msg_no_cpuid
    call print
    cli
    hlt
.has_cpuid:
    mov  eax, 0x80000000
    cpuid
    cmp  eax, 0x80000001
    jae  .has_ext
    mov  si, msg_no_lm
    call print
    cli
    hlt
.has_ext:
    mov  eax, 0x80000001
    cpuid
    test edx, (1 << 29)
    jnz  .ok
    mov  si, msg_no_lm
    call print
    cli
    hlt
.ok:
    ret

; ══════════════════════════════════════════════════════════════════════════════
; check_a20
; ══════════════════════════════════════════════════════════════════════════════
check_a20:
    push ds
    push es
    push si
    push di
    push ax
    xor  ax, ax
    mov  ds, ax
    mov  si, 0x0500
    mov  ax, 0xFFFF
    mov  es, ax
    mov  di, 0x0510
    mov  al, [ds:si]
    push ax
    mov  al, [es:di]
    push ax
    mov  byte [ds:si], 0xAA
    mov  byte [es:di], 0x55
    cmp  byte [ds:si], 0x55
    pop  ax
    mov  byte [es:di], al
    pop  ax
    mov  byte [ds:si], al
    pop  ax
    pop  di
    pop  si
    pop  es
    pop  ds
    ret

; ══════════════════════════════════════════════════════════════════════════════
; a20_via_kbc
; ══════════════════════════════════════════════════════════════════════════════
a20_via_kbc:
    push ax
    call .wait_w
    mov  al, 0xAD
    out  0x64, al
    call .wait_w
    mov  al, 0xD0
    out  0x64, al
    call .wait_r
    in   al, 0x60
    push ax
    call .wait_w
    mov  al, 0xD1
    out  0x64, al
    call .wait_w
    pop  ax
    or   al, 0x02
    out  0x60, al
    call .wait_w
    mov  al, 0xAE
    out  0x64, al
    call .wait_w
    pop  ax
    ret
.wait_w:
    in   al, 0x64
    test al, 0x02
    jnz  .wait_w
    ret
.wait_r:
    in   al, 0x64
    test al, 0x01
    jz   .wait_r
    ret

; ══════════════════════════════════════════════════════════════════════════════
; try_vesa_mode
; ══════════════════════════════════════════════════════════════════════════════
try_vesa_mode:
    push ax
    push cx
    push di
    mov  ax, 0x4F01
    mov  cx, [vesa_mode]
    and  cx, 0x01FF
    mov  di, VESA_BUF
    int  0x10
    cmp  ax, 0x004F
    jne  .fail
    test byte [VESA_BUF], 0x80
    jz   .fail
    cmp  dword [VESA_BUF + 0x28], 0
    je   .fail
    or   ax, 1
    jmp  .done
.fail:
    xor  ax, ax
.done:
    pop  di
    pop  cx
    pop  ax
    ret

; ══════════════════════════════════════════════════════════════════════════════
; pci_fallback_fb
;
; Fallback cuando VESA no encuentra framebuffer.
; Escanea PCI (I/O ports 0xCF8/0xCFC) buscando controlador VGA (class 0x0300),
; luego itera los 6 BARs (0x10..0x24) para hallar el primer MMIO BAR.
; En VirtualBox el framebuffer está en BAR2 (BAR0 es I/O, BAR1 es VBE I/O).
; Configura BINFO con defaults 1024x768x32.
; Solo modifica BINFO si BINFO_LFB == 0.
; ══════════════════════════════════════════════════════════════════════════════
pci_fallback_fb:
    cmp  dword [BINFO_LFB], 0
    jne  .done

    pusha
    mov  al, 'E'
    call print_char

    mov  byte [pci_bus], 0
.bus_loop:
    mov  byte [pci_dev], 0
.dev_loop:
    xor  ax, ax
    mov  al, [pci_bus]
    mov  cl, [pci_dev]
    xor  ch, ch
    xor  dl, dl
    call pci_read32
    mov  bx, ax
    cmp  bx, 0xFFFF
    je   .next_dev

    mov  al, [pci_bus]
    mov  cl, [pci_dev]
    xor  ch, ch
    mov  dl, 8
    call pci_read32
    shr  eax, 16
    cmp  ax, 0x0300
    jne  .next_dev

    ; Found VGA controller — scan BARs 0-5 (offsets 0x10..0x24)
    mov  byte [pci_bar], 0x10
.bar_loop:
    mov  al, [pci_bus]
    mov  cl, [pci_dev]
    xor  ch, ch
    mov  dl, [pci_bar]
    call pci_read32
    test al, 1           ; bit 0 = 1 → I/O BAR, skip
    jnz  .next_bar
    and  eax, 0xFFFFFFF0
    jz   .next_bar       ; zero address, skip

    ; Valid MMIO BAR found
    mov  [BINFO_LFB], eax
    mov  al, 'F'
    call print_char
    mov  word [BINFO_WIDTH], 1024
    mov  word [BINFO_HEIGHT], 768
    mov  word [BINFO_PITCH], 4096
    mov  byte [BINFO_BPP], 32
    mov  word [BINFO_FLAGS], 2

    popa
    ret

.next_bar:
    add  byte [pci_bar], 4
    cmp  byte [pci_bar], 0x24
    jbe  .bar_loop

.next_dev:
    inc  byte [pci_dev]
    cmp  byte [pci_dev], 32
    jb   .dev_loop
.next_bus:
    inc  byte [pci_bus]
    cmp  byte [pci_bus], 2
    jb   .bus_loop

    popa
.done:
    ret

; ── pci_read32 ──
; Lee un DWORD del espacio de configuración PCI (I/O 0xCF8/0xCFC).
; Input:  al = bus, cl = device, ch = function, dl = register
; Output: eax = valor 32-bit
pci_read32:
    push bx
    push cx

    xor  ebx, ebx
    mov  bl, al
    shl  ebx, 16

    xor  eax, eax
    mov  al, cl
    shl  eax, 11
    or   ebx, eax

    xor  eax, eax
    mov  al, ch
    shl  eax, 8
    or   ebx, eax

    xor  eax, eax
    mov  al, dl
    and  al, 0xFC
    or   ebx, eax

    or   ebx, 0x80000000

    mov  dx, 0xCF8
    mov  eax, ebx
    out  dx, eax

    mov  dx, 0xCFC
    in   eax, dx

    pop  cx
    pop  bx
    ret

