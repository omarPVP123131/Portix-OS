; boot/stage2.asm — PORTIX Stage-2 v9.11
; nasm -f bin -DKERNEL_SECTORS=N [-DKERNEL_LBA=N] stage2.asm -o stage2.bin
;
; ══════════════════════════════════════════════════════════════════════════════
; NOTAS
; ══════════════════════════════════════════════════════════════════════════════
;
;   Disco (portix.img/.vdi/.vmdk): stage2 en LBA 1-64, kernel desde KERNEL_LBA.
;   CD (portix.iso, El Torito no-emul): stage2 detecta el CD por la Boot
;   Information Table (BIT) en los bytes 8-23 del boot image (0x7C08-0x7C17
;   en RAM). scripts/build.py (_parchear_bit) la escribe a mano tras xorriso;
;   no se usa -boot-info-table (falla con boot images grandes).
;
;   Historial: v9.10 movió los offsets a 0x7C00-0x7C0C y rompió el arranque
;   desde CD (kernel leído de un LBA basura). Los valores de abajo son los de
;   la especificación El Torito y están verificados contra ISOs reales.
;   Otros arreglos heredados: detección de CD por BIT y no por INT 13h/48h
;   (VirtualBox), page tables en 0x1000..0x4FFF.
;
; ══════════════════════════════════════════════════════════════════════════════

BITS 16
ORG 0x8000

; ──────────────────────────────────────────────────────────────────────────────
; Parámetros de build
; ──────────────────────────────────────────────────────────────────────────────
%ifndef KERNEL_SECTORS
  %error "KERNEL_SECTORS no definido. Usar: nasm -DKERNEL_SECTORS=N"
%endif
%ifndef KERNEL_LBA
  %define KERNEL_LBA 68
%endif

%if (KERNEL_LBA % 4) != 0
  %error "KERNEL_LBA debe ser múltiplo de 4"
%endif

; ──────────────────────────────────────────────────────────────────────────────
; Constantes de layout de memoria
; ──────────────────────────────────────────────────────────────────────────────
KERNEL_LOAD_SEG  equ 0x1000
KERNEL_STAGING   equ 0x10000
KERNEL_BOUNCE_STAGING equ 0x800000 ; shared BIOS/CD and BIOS/ATA bounce staging
MAX_REAL_SECTORS equ 1152
KERNEL_PHYS_ADDR equ 0x200000
VESA_BUF         equ 0x6000
BASE_LBA_ADDR    equ 0x7E00
STACK_TOP        equ 0x7C00
CANARY_ADDR      equ 0x7800
CANARY_VAL       equ 0xDEAD

; ──────────────────────────────────────────────────────────────────────────────
; BIT (Boot Information Table) — offsets VERIFICADOS contra ISO real
;
; La BIT ocupa los bytes 8-23 del boot image (NO el byte 0). El boot image se
; carga en 0x7C00, así que en RAM queda en:
;
;   0x7C08  bi_pvd    LBA del PVD en el CD       (u32 LE)
;   0x7C0C  bi_file   LBA absoluto del boot image (u32 LE, sectores 2048B)
;   0x7C10  bi_length longitud del boot image     (u32 LE, bytes)
;   0x7C14  bi_csum   checksum del boot image     (u32 LE)
;
; La escribe scripts/build.py (_parchear_bit); no cambiar estos offsets.
; ──────────────────────────────────────────────────────────────────────────────
BIT_PVD_LBA   equ 0x7C08   ; bi_pvd
BIT_BOOT_LBA  equ 0x7C0C   ; bi_file  (LBA del boot image en CD)
BIT_IMAGE_LEN equ 0x7C10   ; bi_length
BIT_CHECKSUM  equ 0x7C14   ; bi_csum

BINFO_BASE    equ 0x5000
BINFO_E820CNT equ BINFO_BASE + 0x00
BINFO_FLAGS   equ BINFO_BASE + 0x02
BINFO_LFB     equ BINFO_BASE + 0x04
BINFO_WIDTH   equ BINFO_BASE + 0x08
BINFO_HEIGHT  equ BINFO_BASE + 0x0A
BINFO_PITCH   equ BINFO_BASE + 0x0C
BINFO_BPP     equ BINFO_BASE + 0x0E
BINFO_E820    equ 0x5100

; [T-025 E3b, Hallazgo 5] Antes 0x600000: el .bss del nucleo (cargado en
; 0x200000) crecio hasta 0x61C000 y lo piso. Ahora en 0xE00000 (14 MiB), bajo
; el monticulo del nucleo (0x1000000) y lejos de la imagen. El nucleo recibe la
; direccion en RDI y no la supone.
BOOTINFO_BASE            equ 0xE00000
BOOTINFO_HDR_SIZE        equ 0xE0
BOOTINFO_MEMMAP_OFFSET   equ 0x100
BOOTINFO_MEMMAP_ENTRY_SIZE equ 48
BOOTINFO_MEMMAP_MAX      equ 128
BOOTINFO_RANGES_OFFSET   equ 0x1900
BOOTINFO_RANGE_ENTRY_SIZE equ 32
BOOTINFO_RANGES_COUNT    equ 7
BOOTINFO_FW_OFFSET       equ 0x1A00
BOOTINFO_FW_ENTRY_SIZE   equ 24
BOOTINFO_FW_COUNT        equ 0
; [ISO-ROOT] Tabla de módulos (una entrada de 32 bytes: base, longitud, tipo,
; flags, reservado). Mismo tamaño total que el cargador UEFI (0x1B00).
BOOTINFO_MOD_OFFSET      equ 0x1A80
BOOTINFO_MOD_ENTRY_SIZE  equ 32
BOOTINFO_TOTAL_SIZE      equ 0x1B00
MODULE_ROOTFS            equ 1
BI_FLAG_MODULES          equ 0x00000100

; [ISO-ROOT] Raíz ext2 empaquetada (blob PXRDISK1) que sigue al núcleo dentro
; de boot_cd.img. Se copia aquí: tras el back buffer del núcleo (0x5000000 +
; 3 MiB) y dentro del mapa físico directo de 1 GiB. El núcleo lo recibe como
; módulo MODULE_ROOTFS en el bootinfo y lo excluye del asignador de marcos.
RAMDISK_PHYS             equ 0x06000000
RAMDISK_MAX              equ 0x30000000

BOOT_MAGIC_LO equ 0x424F4F54
BOOT_MAGIC_HI equ 0x50525458

BI_FLAG_FB_VALID  equ 0x00000001
BI_FLAG_MEM_VALID equ 0x00000002

MEM_USABLE_MAPPED   equ 1
MEM_USABLE_UNMAPPED equ 2
MEM_RESERVED        equ 3
MEM_ACPI_RECLAIM    equ 4
MEM_ACPI_NVS        equ 5
MEM_FRAMEBUFFER     equ 7
MEM_KERNEL          equ 8
MEM_KERNEL_STACK    equ 9
MEM_PAGE_TABLES     equ 10
MEM_LOADER_CODE     equ 11
MEM_LOADER_DATA     equ 12
MEM_LOADER_STACK    equ 13
MEM_BAD_MEMORY      equ 16

OWNER_FIRMWARE equ 1
OWNER_LOADER   equ 2
OWNER_KERNEL   equ 3
OWNER_DEVICE   equ 4
OWNER_RESERVED equ 5

RECLAIM_NEVER                   equ 0
RECLAIM_AFTER_KERNEL_INIT       equ 1
RECLAIM_AFTER_PAGING_TRANSITION equ 2
RECLAIM_AFTER_ACPI_INIT         equ 3

CACHE_UNKNOWN equ 0
CACHE_UC      equ 1
CACHE_WB      equ 4

PML4_ADDR     equ 0x1000
PDPT_ADDR     equ 0x2000
PD_IDENT_ADDR equ 0x3000
PD_LFB_ADDR   equ 0x4000

; [T-025 E3b] Antes 0x508000: quedaba DENTRO de la imagen del nucleo (.data/.bss
; en 0x4xxxxx-0x6xxxxx). Ahora 0xF08000, pegada al bootinfo y fuera de la imagen.
BOOT_STACK_TOP equ 0xF08000

section .text

; ══════════════════════════════════════════════════════════════════════════════
; PUNTO DE ENTRADA
; ══════════════════════════════════════════════════════════════════════════════
start2:
    mov  [boot_drive], dl

    cli
    xor  ax, ax
    mov  ds, ax
    mov  es, ax
    mov  ss, ax
    mov  sp, STACK_TOP
    sti

    ; Debug: '0' = stage2 entered
    mov  ah, 0x0E
    mov  al, '0'
    xor  bx, bx
    int  0x10

    mov  word [CANARY_ADDR], CANARY_VAL

    mov  eax, [BASE_LBA_ADDR]
    mov  [base_lba], eax

    ; Debug: '1' = about to print title
    mov  ah, 0x0E
    mov  al, '1'
    xor  bx, bx
    int  0x10

    mov  si, msg_stage2
    call print

    call detect_cdrom_bit
    mov  al, 'A'
    call print_char

    ; Debug: 'L' = about to check long mode
    mov  al, 'L'
    call print_char
    call check_long_mode
    ; Debug: 'M' = long mode OK
    mov  al, 'M'
    call print_char
    call enable_a20
    ; Debug: 'N' = A20 done
    mov  al, 'N'
    call print_char
    call probe_e820
    ; Debug: 'O' = E820 done
    mov  al, 'O'
    call print_char
    ; Debug: 'P' = about to set up VESA
    mov  al, 'P'
    call print_char
    call setup_vesa
    ; Debug: 'Q' = VESA done (may display 'D' if failed)
    mov  al, 'Q'
    call print_char

    call pci_fallback_fb

    ; Debug: 'R' = about to load kernel
    mov  al, 'R'
    call print_char
    call load_kernel
    jnc  .kernel_loaded
    jmp  error_disk

.kernel_loaded:
    call load_ramdisk_cd
    mov  al, 'B'
    call print_char
    mov  si, msg_kernel_ok
    call print

    call verify_kernel
    jnc  .kernel_ok
    mov  si, msg_kern_warn
    call print
.kernel_ok:
    mov  al, 'C'
    call print_char

    cmp  word [CANARY_ADDR], CANARY_VAL
    je   .canary_ok
    mov  si, msg_stack_smash
    call print
.canary_ok:
    call setup_paging
    mov  al, 'G'
    call print_char

    mov  al, 0x02
    mov  dx, 0x3F6
    out  dx, al
    out  0x80, al
    mov  dx, 0x376
    out  dx, al
    out  0x80, al

    call remap_pic
    mov  al, 'H'
    call print_char
    call enter_long_mode
    cli
    hlt

; ══════════════════════════════════════════════════════════════════════════════
; detect_cdrom_bit
;
; Lee [BIT_BOOT_LBA] = [0x7C0C] = bi_file (LBA absoluto del boot image).
;
; xorriso -boot-info-table escribe bi_file en byte 12 del boot image
; (= RAM 0x7C0C). Si != 0 → CD no-emul con BIT parchado.
;
; NOTA HISTÓRICA:
;   v9.9 leía [0x7C0C] = bi_csum (checksum) por error → siempre != 0,
;   bit_valid=1 con LBA basura → kernel cargado de posición incorrecta.
;   v9.10 "fix" cambió BIT_BOOT_LBA a 0x7C04 pero eso también era
;   incorrecto (leyó padding). v9.13 finalmente usa 0x7C0C que es
;   donde xorriso realmente escribe bi_file.
; ══════════════════════════════════════════════════════════════════════════════
detect_cdrom_bit:
    push ax
    push bx
    push cx
    push dx
    push es
    push di

    xor  ax, ax
    mov  ds, ax

    ; Leer bi_file = LBA absoluto del boot image (offset +0x04 del boot image)
    ; El boot image está en 0x7C00, por tanto bi_file está en 0x7C04
    mov  eax, [BIT_BOOT_LBA]    ; = [0x7C04]
    test eax, eax
    jz   .try_int13

    ; bi_file != 0 → BIT fue parchado por xorriso → es CD no-emul
    mov  byte [is_cdrom], 1
    mov  byte [bit_valid], 1
    mov  si, msg_cdrom_bit
    call print
    jmp  .done

.try_int13:
    ; Fallback: INT 13h/48h (para QEMU SeaBIOS que no tiene BIT,
    ; o hardware donde xorriso no parchó el BIT por alguna razón)
    xor  ax, ax
    mov  es, ax

    mov  di, drive_params_buf
    mov  cx, 33
    rep  stosw

    mov  word [drive_params_buf], 0x0042

    mov  ah, 0x48
    mov  dl, [boot_drive]
    int  0x13
    jc   .not_cdrom

    xor  ax, ax
    mov  ds, ax

    cmp  word [drive_params_buf + 0x18], 2048
    jne  .not_cdrom

    mov  byte [is_cdrom], 1
    mov  si, msg_cdrom_native
    call print
    jmp  .done

.not_cdrom:
    mov  byte [is_cdrom], 0

.done:
    xor  ax, ax
    mov  ds, ax
    mov  es, ax
    pop  di
    pop  es
    pop  dx
    pop  cx
    pop  bx
    pop  ax
    ret

; ══════════════════════════════════════════════════════════════════════════════
; enable_a20
; ══════════════════════════════════════════════════════════════════════════════
enable_a20:
    call check_a20
    jnz  .done

    mov  ax, 0x2401
    int  0x15
    jnc  .verify

    in   al, 0x92
    test al, 0x02
    jnz  .verify
    or   al, 0x02
    and  al, 0xFE
    out  0x92, al

.verify:
    xor  cx, cx
.wait1:
    loop .wait1
    call check_a20
    jnz  .done

    call a20_via_kbc
    xor  cx, cx
.wait2:
    loop .wait2
    call check_a20
    jnz  .done

    mov  si, msg_a20_warn
    call print
    or   word [BINFO_FLAGS], 0x0002

.done:
    xor  ax, ax
    mov  ds, ax
    mov  es, ax
    ret

; ══════════════════════════════════════════════════════════════════════════════
; probe_e820
; ══════════════════════════════════════════════════════════════════════════════
probe_e820:
    xor  ax, ax
    mov  es, ax
    mov  di, BINFO_BASE
    mov  cx, (BINFO_E820 - BINFO_BASE) / 2
    rep  stosw

    mov  di, BINFO_E820
    xor  ebx, ebx
    xor  bp, bp

.loop:
    mov  eax, 0xE820
    mov  ecx, 24
    mov  edx, 0x534D4150
    int  0x15
    push ax
    xor  ax, ax
    mov  es, ax
    pop  ax
    jc   .done
    cmp  eax, 0x534D4150
    jne  .done
    cmp  ecx, 20
    jb   .next
    mov  eax, [di]
    or   eax, [di+4]
    or   eax, [di+8]
    or   eax, [di+12]
    jz   .next
    cmp  bp, 127
    jae  .done
    add  di, 24
    inc  bp
.next:
    test ebx, ebx
    jnz  .loop
.done:
    mov  [BINFO_E820CNT], bp
    xor  ax, ax
    mov  ds, ax
    mov  es, ax
    ret

; ══════════════════════════════════════════════════════════════════════════════
; load_kernel
; ══════════════════════════════════════════════════════════════════════════════
load_kernel:
    cmp  byte [is_cdrom], 0
    je   .skip_cd
    call do_cdrom_load
    jnc  .ok
.skip_cd:

    mov  dl, [boot_drive]
    call try_lba_on_drive
    jnc  .ok

    mov  dl, 0x80
.scan_drives:
    cmp  dl, [boot_drive]
    je   .scan_next
    call try_lba_on_drive
    jnc  .ok
.scan_next:
    inc  dl
    cmp  dl, 0x83
    jb   .scan_drives

    mov  dl, 0x9F
    cmp  dl, [boot_drive]
    je   .skip_9F
    call try_lba_on_drive
    jnc  .ok
.skip_9F:

    mov  dl, 0xE0
    cmp  dl, [boot_drive]
    je   .skip_E0
    call try_lba_on_drive
    jnc  .ok
.skip_E0:

    mov  byte [lba_drive], 0x80
    call do_lba_load
    jnc  .ok

    mov  al, [boot_drive]
    mov  [chs_drive], al
    call do_chs_load
    jnc  .ok

    mov  byte [chs_drive], 0x80
    call do_chs_load
    jnc  .ok

    stc
    ret
.ok:
    clc
    ret

; ══════════════════════════════════════════════════════════════════════════════
; verify_kernel
; ══════════════════════════════════════════════════════════════════════════════
verify_kernel:
    push ax
    push cx
    push si
    push ds
    mov  ax, KERNEL_LOAD_SEG
    mov  ds, ax
    xor  si, si
    mov  cx, 8
    xor  ax, ax
.chk:
    or   ax, [si]
    add  si, 2
    loop .chk
    pop  ds
    pop  si
    pop  cx
    pop  ax
    test ax, ax
    jnz  .ok
    stc
    ret
.ok:
    clc
    ret

; ══════════════════════════════════════════════════════════════════════════════
; setup_vesa
; ══════════════════════════════════════════════════════════════════════════════
setup_vesa:
    xor  ax, ax
    mov  es, ax

    mov  word [vesa_mode], 0x4000 | 0x118
    call try_vesa_mode
    jnz  .activate
    mov  word [vesa_mode], 0x4000 | 0x11B
    call try_vesa_mode
    jnz  .activate
    mov  word [vesa_mode], 0x4000 | 0x115
    call try_vesa_mode
    jnz  .activate
    mov  word [vesa_mode], 0x4000 | 0x112
    call try_vesa_mode
    jnz  .activate
    mov  word [vesa_mode], 0x4000 | 0x111
    call try_vesa_mode
    jnz  .activate

    xor  eax, eax
    mov  [BINFO_LFB],    eax
    mov  [BINFO_WIDTH],  ax
    mov  [BINFO_HEIGHT], ax
    mov  [BINFO_PITCH],  ax
    mov  byte [BINFO_BPP], 0
    mov  word [BINFO_FLAGS], 0
    mov  al, 'D'
    call print_char
    ret

.activate:
    mov  ax, 0x4F01
    mov  cx, [vesa_mode]
    and  cx, 0x01FF
    mov  di, VESA_BUF
    int  0x10
    mov  eax, [VESA_BUF + 0x28]
    mov  [BINFO_LFB], eax
    mov  ax, [VESA_BUF + 0x12]
    mov  [BINFO_WIDTH], ax
    mov  ax, [VESA_BUF + 0x14]
    mov  [BINFO_HEIGHT], ax
    mov  ax, [VESA_BUF + 0x10]
    mov  [BINFO_PITCH], ax
    mov  al, [VESA_BUF + 0x19]
    mov  [BINFO_BPP], al
    mov  ax, 0x4F02
    mov  bx, [vesa_mode]
    int  0x10
    cmp  ax, 0x004F
    jne  .vesa_fail
    or   word [BINFO_FLAGS], 0x0001
    ret
.vesa_fail:
    xor  eax, eax
    mov  [BINFO_LFB], eax
    and  word [BINFO_FLAGS], ~0x0001
    ret

; ══════════════════════════════════════════════════════════════════════════════
; setup_paging
; ══════════════════════════════════════════════════════════════════════════════
setup_paging:
    mov  edi, PML4_ADDR
    xor  eax, eax
    mov  ecx, 0x4000 / 4
    rep  stosd

    mov  dword [dword PML4_ADDR],     PDPT_ADDR | 0x03
    mov  dword [dword PML4_ADDR + 4], 0

    mov  dword [dword PDPT_ADDR],     PD_IDENT_ADDR | 0x03
    mov  dword [dword PDPT_ADDR + 4], 0

    mov  edi, PD_IDENT_ADDR
    mov  eax, 0x00000083
    mov  ecx, 48
.fill_pd:
    mov  [edi],         eax
    mov  dword [edi+4], 0
    add  eax, 0x200000
    add  edi, 8
    loop .fill_pd

    mov  ebx, [BINFO_LFB]
    test ebx, ebx
    jz   .done

    mov  eax, ebx
    shr  eax, 30
    and  eax, 0x1FF
    jz   .map_lfb_low

    shl  eax, 3
    cmp  dword [PDPT_ADDR + eax], 0
    jne  .done

    mov  dword [PDPT_ADDR + eax],     PD_LFB_ADDR | 0x03
    mov  dword [PDPT_ADDR + eax + 4], 0

    ; Map LFB in PD_LFB table at correct PD index
    mov  eax, ebx
    and  eax, 0xFFE00000              ; 2MB-aligned physical base
    or   eax, 0x83                     ; PRESENT | WRITABLE | HUGE
    mov  edi, ebx
    shr  edi, 21
    and  edi, 0x1FF                    ; PD index for LFB virtual address
    shl  edi, 3
    add  edi, PD_LFB_ADDR             ; PDE address in PD_LFB table
    mov  ecx, 8                        ; map 16MB (8 × 2MB huge pages)
.fill_lfb_high:
    cmp  edi, PD_LFB_ADDR + 512*8
    jae  .done
    mov  [edi],         eax
    mov  dword [edi+4], 0
    add  eax, 0x200000
    add  edi, 8
    loop .fill_lfb_high
    jmp  .done

.map_lfb_low:
    mov  eax, ebx
    and  eax, 0xFFE00000
    mov  edi, ebx
    shr  edi, 21
    and  edi, 0x1FF
    shl  edi, 3
    add  edi, PD_IDENT_ADDR
    or   eax, 0x83
    mov  ecx, 8
.fill_lfb_low:
    cmp  edi, PD_IDENT_ADDR + 512*8
    jae  .done
    mov  [edi], eax
    mov  dword [edi+4], 0
    add  eax, 0x200000
    add  edi, 8
    loop .fill_lfb_low

.done:
    ret

; ══════════════════════════════════════════════════════════════════════════════
; remap_pic
; ══════════════════════════════════════════════════════════════════════════════
remap_pic:
    cli
    mov  al, 0x11
    out  0x20, al
    out  0xA0, al
    out  0x80, al
    mov  al, 0x20
    out  0x21, al
    out  0x80, al
    mov  al, 0x28
    out  0xA1, al
    out  0x80, al
    mov  al, 0x04
    out  0x21, al
    out  0x80, al
    mov  al, 0x02
    out  0xA1, al
    out  0x80, al
    mov  al, 0x01
    out  0x21, al
    out  0xA1, al
    out  0x80, al
    mov  al, 0xFF
    out  0x21, al
    out  0xA1, al
    ret

; ══════════════════════════════════════════════════════════════════════════════
; enter_long_mode — Salta a Modo Protegido 32-bit (pm32_entry) y luego a Long Mode
; ══════════════════════════════════════════════════════════════════════════════
enter_long_mode:
    lgdt [gdt64_desc]
    lidt [idt_null_desc]

    ; Activar modo protegido (PE = 1)
    mov  eax, cr0
    or   eax, 1
    mov  cr0, eax

    ; Salto directo a código de 32 bits (segmento 0x18)
    jmp  dword 0x18:pm32_entry

%include "stage2/hardware.inc"
%include "stage2/disk_load.inc"
%include "stage2/long_mode.inc"
times (512*64)-($-$$) db 0
