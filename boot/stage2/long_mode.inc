; stage2.asm → stage2/long_mode.inc — Datos, GDT de 64 bits, entrada en modo largo y construcción de BootInfo.
; Separado de `boot/stage2.asm` sin cambios en el código (T-262); se ensambla con %include.

; ══════════════════════════════════════════════════════════════════════════════
; DATOS
; ══════════════════════════════════════════════════════════════════════════════
msg_stage2       db "S2 v9.11 OK", 13, 10, 0
msg_kernel_ok    db "Kernel OK", 13, 10, 0
msg_err_disk     db "DISK ERR ", 0
msg_a20_warn     db "A20 WARN", 13, 10, 0
msg_kern_warn    db "KERN EMPTY?", 13, 10, 0
msg_no_cpuid     db "NO CPUID!", 13, 10, 0
msg_no_lm        db "NO LM CPU!", 13, 10, 0
msg_stack_smash  db "STACK WARN", 13, 10, 0
msg_cdrom_native db "CD INT13", 13, 10, 0
msg_cdrom_bit    db "CD BIT OK", 13, 10, 0
msg_crlf         db 13, 10, 0
msg_rd_load      db "Raiz ext2 (ISO) ", 0
msg_rd_ok        db " OK", 13, 10, 0
msg_rd_err       db " ERROR DE LECTURA", 13, 10, 0
str_0x           db "0x", 0

boot_drive      db 0
lba_drive       db 0x80
chs_drive       db 0x80
is_cdrom        db 0
bit_valid       db 0
is_disk_bounced db 0
base_lba        dd 0
lba_remain      dw 0
part1_sectors   dw KERNEL_SECTORS
cd_remain       dw 0
chs_cur_lba     dw 0
chs_dest_seg    dw KERNEL_LOAD_SEG
disk_err_code   db 0
kernel_from_cd  db 0
align 4
rd_size         dd 0
rd_total        dd 0
rd_remain       dd 0
rd_lecturas     dw 0
; [T-236] La marca la busca scripts/iso_rootfs.py en la imagen de arranque de
; la ISO y escribe detrás el dword: sectores de CD hasta ROOTFS.PXR de efi.img.
align 4
rootfs_cd_marker db 'PXRCDREL'
rootfs_cd_rel    dd 0
vesa_mode       dw 0
spt             dw 63
heads           dw 255
pci_bus         db 0
pci_dev         db 0
pci_bar         db 0

align 4
dap:
    db 0x10, 0x00
dap_count:   dw 1
dap_offset:  dw 0
dap_segment: dw KERNEL_LOAD_SEG
dap_lba_lo:  dd KERNEL_LBA
dap_lba_hi:  dd 0

align 4
cdap:
    db 0x10, 0x00
cdap_count:   dw 1
cdap_offset:  dw 0
cdap_segment: dw KERNEL_LOAD_SEG
cdap_lba_lo:  dd 0
cdap_lba_hi:  dd 0
copy_dst:     dd KERNEL_BOUNCE_STAGING
copy_saved_sp: dw 0

align 4
drive_params_buf: times 66 db 0

align 8
gdt64:
    dq 0x0000000000000000       ; 0x00 null
    dq 0x00AF9A000000FFFF       ; 0x08 64-bit code
    dq 0x00CF92000000FFFF       ; 0x10 32/64-bit data
    dq 0x00CF9A000000FFFF       ; 0x18 32-bit code
    dq 0x008F9A000000FFFF       ; 0x20 16-bit code selector
gdt64_end:

gdt64_desc:
    dw gdt64_end - gdt64 - 1
    dd gdt64

idt_null_desc:
    dw 0x0000
    dd 0x00000000

align 4
far_jump_ptr:
    dd long_mode_entry
    dw 0x08

; ══════════════════════════════════════════════════════════════════════════════
; LONG MODE ENTRY — 64 bits
; ══════════════════════════════════════════════════════════════════════════════
BITS 64
long_mode_entry:
    cli

    mov  ax, 0x10
    mov  ds, ax
    mov  es, ax
    mov  ss, ax
    xor  ax, ax
    mov  fs, ax
    mov  gs, ax

    mov  rsp, BOOT_STACK_TOP
    xor  rbp, rbp

    ; BIOS EDD/CD copia el kernel completo al staging alto; CHS conserva el bajo.
    mov  rsi, KERNEL_STAGING
    cmp  byte [is_cdrom], 1
    je   .copy_source_bounced
    cmp  byte [is_disk_bounced], 1
    jne  .copy_source_ready
.copy_source_bounced:
    mov  rsi, KERNEL_BOUNCE_STAGING
.copy_source_ready:
    mov  rdi, KERNEL_PHYS_ADDR
    movzx rax, word [part1_sectors]
    imul rax, 512
    mov  rcx, rax
    shr  rcx, 3
    rep  movsq

    ; El camino BIOS EDD marca todo KERNEL_SECTORS y no llega al PIO primario:
    ; ya leyó el kernel completo por INT 13h, sin depender del canal IDE.

.copy_done:
    call build_bootinfo

    ; Red pixel on LFB to confirm kernel entry
    mov  edi, [dword BINFO_LFB]
    test edi, edi
    jz   .no_lfb
    mov  dword [edi], 0x00FF0000
.no_lfb:

    mov  rdi, BOOTINFO_BASE
    mov  rax, KERNEL_PHYS_ADDR
    jmp  rax

; ══════════════════════════════════════════════════════════════════════════════
; build_bootinfo
; ══════════════════════════════════════════════════════════════════════════════
build_bootinfo:
    push rax
    push rbx
    push rcx
    push rdx
    push rsi
    push rdi
    push r8
    push r9
    push r10
    push r11

    mov  rdi, BOOTINFO_BASE
    xor  eax, eax
    mov  rcx, BOOTINFO_TOTAL_SIZE / 8
    rep  stosq

    mov  dword [BOOTINFO_BASE + 0x00], BOOT_MAGIC_LO
    mov  dword [BOOTINFO_BASE + 0x04], BOOT_MAGIC_HI
    mov  dword [BOOTINFO_BASE + 0x08], 1
    mov  dword [BOOTINFO_BASE + 0x0C], 1
    mov  dword [BOOTINFO_BASE + 0x10], 1
    mov  dword [BOOTINFO_BASE + 0x14], BOOTINFO_HDR_SIZE
    mov  dword [BOOTINFO_BASE + 0x18], BOOTINFO_TOTAL_SIZE
    mov  dword [BOOTINFO_BASE + 0x1C], 0
    mov  qword [BOOTINFO_BASE + 0x20], BI_FLAG_MEM_VALID
    test word [BINFO_FLAGS], 0x0001
    jz   .flags_done
    or   qword [BOOTINFO_BASE + 0x20], BI_FLAG_FB_VALID
.flags_done:
    mov  qword [BOOTINFO_BASE + 0x28], 0
    mov  qword [BOOTINFO_BASE + 0x30], 0
    mov  qword [BOOTINFO_BASE + 0x38], 0
    mov  dword [BOOTINFO_BASE + 0x40], 1
    mov  dword [BOOTINFO_BASE + 0x44], 1
    mov  qword [BOOTINFO_BASE + 0x48], 0

    xor  rax, rax
    mov  eax, [BINFO_LFB]
    mov  [BOOTINFO_BASE + 0x50], rax
    movzx rax, word [BINFO_PITCH]
    movzx rbx, word [BINFO_HEIGHT]
    mul  rbx
    mov  [BOOTINFO_BASE + 0x58], rax
    movzx eax, word [BINFO_WIDTH]
    mov  [BOOTINFO_BASE + 0x60], eax
    movzx eax, word [BINFO_HEIGHT]
    mov  [BOOTINFO_BASE + 0x64], eax
    movzx eax, word [BINFO_PITCH]
    mov  [BOOTINFO_BASE + 0x68], eax
    movzx eax, byte [BINFO_BPP]
    mov  [BOOTINFO_BASE + 0x6C], eax
    mov  dword [BOOTINFO_BASE + 0x70], 1
    test word [BINFO_FLAGS], 2
    jz   .fb_src_done
    mov  dword [BOOTINFO_BASE + 0x70], 2
.fb_src_done:
    mov  dword [BOOTINFO_BASE + 0x74], 1
    cmp  eax, 16
    jne  .fb_not_565
    mov  dword [BOOTINFO_BASE + 0x74], 4
.fb_not_565:
    cmp  eax, 24
    jne  .fb_not_888
    mov  dword [BOOTINFO_BASE + 0x74], 5
.fb_not_888:
    mov  dword [BOOTINFO_BASE + 0x78], 0
    movzx eax, word [BINFO_PITCH]
    movzx ebx, byte [BINFO_BPP]
    add  ebx, 7
    shr  ebx, 3
    test ebx, ebx
    jz   .pps_done
    xor  edx, edx
    div  ebx
    mov  [BOOTINFO_BASE + 0x7C], eax
.pps_done:
    mov  dword [BOOTINFO_BASE + 0x80], CACHE_UNKNOWN

    mov  qword [BOOTINFO_BASE + 0x98], KERNEL_PHYS_ADDR
    mov  qword [BOOTINFO_BASE + 0xA0], KERNEL_SECTORS * 512

    mov  dword [BOOTINFO_BASE + 0xA8], BOOTINFO_MEMMAP_OFFSET
    movzx eax, word [BINFO_E820CNT]
    cmp  eax, BOOTINFO_MEMMAP_MAX
    jbe  .mm_count_ok
    mov  eax, BOOTINFO_MEMMAP_MAX
.mm_count_ok:
    mov  [BOOTINFO_BASE + 0xAC], eax
    mov  dword [BOOTINFO_BASE + 0xB0], BOOTINFO_MEMMAP_ENTRY_SIZE
    mov  dword [BOOTINFO_BASE + 0xB4], BOOTINFO_RANGES_OFFSET
    mov  dword [BOOTINFO_BASE + 0xB8], BOOTINFO_RANGES_COUNT
    mov  dword [BOOTINFO_BASE + 0xBC], BOOTINFO_RANGE_ENTRY_SIZE
    mov  dword [BOOTINFO_BASE + 0xC0], BOOTINFO_FW_OFFSET
    mov  dword [BOOTINFO_BASE + 0xC4], BOOTINFO_FW_COUNT
    mov  dword [BOOTINFO_BASE + 0xC8], BOOTINFO_FW_ENTRY_SIZE

    ; [ISO-RAIZ] Módulo MODULE_ROOTFS si se cargó la raíz desde el CD.
    mov  eax, [rd_size]
    test eax, eax
    jz   .sin_modulo
    or   qword [BOOTINFO_BASE + 0x20], BI_FLAG_MODULES
    mov  dword [BOOTINFO_BASE + 0xCC], BOOTINFO_MOD_OFFSET
    mov  dword [BOOTINFO_BASE + 0xD0], 1
    mov  qword [BOOTINFO_BASE + BOOTINFO_MOD_OFFSET + 0], RAMDISK_PHYS
    mov  [BOOTINFO_BASE + BOOTINFO_MOD_OFFSET + 8], rax
    mov  dword [BOOTINFO_BASE + BOOTINFO_MOD_OFFSET + 16], MODULE_ROOTFS
.sin_modulo:

    call build_memory_map
    call build_reserved_ranges
    call bootinfo_checksum

    pop r11
    pop r10
    pop r9
    pop r8
    pop rdi
    pop rsi
    pop rdx
    pop rcx
    pop rbx
    pop rax
    ret

build_memory_map:
    movzx ecx, word [BINFO_E820CNT]
    cmp  ecx, BOOTINFO_MEMMAP_MAX
    jbe  .count_ok
    mov  ecx, BOOTINFO_MEMMAP_MAX
.count_ok:
    mov  rsi, BINFO_E820
    mov  rdi, BOOTINFO_BASE + BOOTINFO_MEMMAP_OFFSET
    test ecx, ecx
    jz   .done
.loop:
    mov  rax, [rsi + 0]
    mov  [rdi + 0], rax
    mov  rax, [rsi + 8]
    mov  [rdi + 8], rax
    mov  eax, [rsi + 16]
    mov  [rdi + 32], eax
    mov  qword [rdi + 40], 0
    mov  dword [rdi + 24], RECLAIM_NEVER
    mov  dword [rdi + 28], CACHE_UNKNOWN
    cmp  eax, 1
    je   .usable
    cmp  eax, 3
    je   .acpi_reclaim
    cmp  eax, 4
    je   .acpi_nvs
    cmp  eax, 5
    je   .bad
    mov  dword [rdi + 16], MEM_RESERVED
    mov  dword [rdi + 20], OWNER_FIRMWARE
    jmp  .next
.usable:
    mov  dword [rdi + 16], MEM_USABLE_UNMAPPED
    mov  dword [rdi + 20], OWNER_FIRMWARE
    mov  dword [rdi + 28], CACHE_WB
    mov  rax, [rsi + 0]
    mov  rbx, [rsi + 8]
    add  rbx, rax
    cmp  rbx, 0x800000
    ja   .next
    mov  dword [rdi + 16], MEM_USABLE_MAPPED
    jmp  .next
.acpi_reclaim:
    mov  dword [rdi + 16], MEM_ACPI_RECLAIM
    mov  dword [rdi + 20], OWNER_FIRMWARE
    mov  dword [rdi + 24], RECLAIM_AFTER_ACPI_INIT
    jmp  .next
.acpi_nvs:
    mov  dword [rdi + 16], MEM_ACPI_NVS
    mov  dword [rdi + 20], OWNER_FIRMWARE
    jmp  .next
.bad:
    mov  dword [rdi + 16], MEM_BAD_MEMORY
    mov  dword [rdi + 20], OWNER_RESERVED
.next:
    add  rsi, 24
    add  rdi, BOOTINFO_MEMMAP_ENTRY_SIZE
    dec  ecx
    jnz  .loop
.done:
    ret

%macro RANGE 6
    mov qword [rdi + 0], %1
    mov qword [rdi + 8], %2
    mov dword [rdi + 16], %3
    mov dword [rdi + 20], %4
    mov dword [rdi + 24], %5
    mov dword [rdi + 28], %6
    add rdi, BOOTINFO_RANGE_ENTRY_SIZE
%endmacro

build_reserved_ranges:
    mov  rdi, BOOTINFO_BASE + BOOTINFO_RANGES_OFFSET
    RANGE KERNEL_PHYS_ADDR,  KERNEL_SECTORS * 512, MEM_KERNEL,       OWNER_KERNEL,  RECLAIM_NEVER,                   CACHE_WB
    RANGE BOOTINFO_BASE,     BOOTINFO_TOTAL_SIZE,  MEM_LOADER_DATA,  OWNER_LOADER,  RECLAIM_NEVER,                   CACHE_WB
    RANGE PML4_ADDR,         0x4000,               MEM_PAGE_TABLES,  OWNER_LOADER,  RECLAIM_AFTER_PAGING_TRANSITION, CACHE_WB
    RANGE 0x8000,            0x8000,               MEM_LOADER_CODE,  OWNER_LOADER,  RECLAIM_AFTER_KERNEL_INIT,       CACHE_WB
    RANGE KERNEL_STAGING,    KERNEL_SECTORS * 512, MEM_LOADER_DATA,  OWNER_LOADER,  RECLAIM_AFTER_KERNEL_INIT,       CACHE_WB
    RANGE KERNEL_BOUNCE_STAGING, KERNEL_SECTORS * 512, MEM_LOADER_DATA,  OWNER_LOADER,  RECLAIM_AFTER_KERNEL_INIT,       CACHE_WB
    RANGE BOOT_STACK_TOP - 0x8000, 0x8000,         MEM_LOADER_STACK, OWNER_LOADER,  RECLAIM_AFTER_KERNEL_INIT,       CACHE_WB
    ret

bootinfo_checksum:
    mov  dword [BOOTINFO_BASE + 0x1C], 0
    xor  eax, eax
    mov  rsi, BOOTINFO_BASE
    mov  ecx, BOOTINFO_TOTAL_SIZE / 4
.sum:
    mov  edx, [rsi]
    add  eax, edx
    add  rsi, 4
    loop .sum
    neg  eax
    mov  [BOOTINFO_BASE + 0x1C], eax
    ret

DEFAULT ABS
