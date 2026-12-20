; stage2.asm → stage2/disk_load.inc — Carga del núcleo y la raíz desde CD, LBA y CHS; mensajes y errores por la BIOS.
; Separado de `boot/stage2.asm` sin cambios en el código (T-262); se ensambla con %include.

; ══════════════════════════════════════════════════════════════════════════════
; do_cdrom_load
;
; Calcula el LBA del kernel en el CD.
;
; Modo BIT (bit_valid=1 — VirtualBox, hardware real):
;   bi_file = [0x7C04] = LBA absoluto del boot image en sectores CD (2048B)
;   kernel  = bi_file + KERNEL_LBA/4
;
;   Por qué KERNEL_LBA/4:
;     boot image = 65 sectores×512B = 33280 bytes
;     ceil(33280 / 2048) = 17 sectores CD
;     KERNEL_LBA/4 = 68/4 = 17  → coincide exactamente
;
; Modo SeaBIOS (bit_valid=0 — QEMU):
;   SeaBIOS virtualiza el acceso: LBA 0 en INT 13h/42h = boot image[0]
;   kernel = 0 + KERNEL_LBA/4 = 17
; ══════════════════════════════════════════════════════════════════════════════
do_cdrom_load:
    pusha

    cmp  byte [bit_valid], 1
    jne  .use_seabios

    ; Modo BIT: bi_file está en [0x7C04] (corregido de 0x7C0C en v9.9)
    mov  eax, [BIT_BOOT_LBA]          ; = [0x7C04] = bi_file
    mov  ecx, KERNEL_LBA
    shr  ecx, 2                        ; KERNEL_LBA/4 = sectores CD
    add  eax, ecx                      ; LBA CD absoluto del kernel
    mov  [cdap_lba_lo], eax
    mov  dword [cdap_lba_hi], 0
    jmp  .load

.use_seabios:
    ; Modo SeaBIOS: LBA relativo al boot image
    mov  eax, KERNEL_LBA
    shr  eax, 2
    mov  [cdap_lba_lo], eax
    mov  dword [cdap_lba_hi], 0

.load:
    mov  eax, KERNEL_SECTORS
    add  eax, 3
    shr  eax, 2
    mov  [cd_remain], ax

    ; BIOS CD: BIOS-safe bounce buffer in conventional memory below 640 KiB.
    mov  word [cdap_offset],  0x0000
    mov  word [cdap_segment], 0x5000
    mov  dword [copy_dst], KERNEL_BOUNCE_STAGING

.block:
    mov  ax, [cd_remain]
    test ax, ax
    jz   .ok
    cmp  ax, 32
    jbe  .set_cnt
    mov  ax, 32
.set_cnt:
    mov  [cdap_count], ax

    mov  cx, 3
.retry:
    push cx
    mov  si, cdap
    mov  ah, 0x42
    mov  dl, [boot_drive]
    int  0x13
    pop  cx
    jnc  .blk_ok
    mov  [disk_err_code], ah
    push cx
    xor  ah, ah
    mov  dl, [boot_drive]
    int  0x13
    pop  cx
    loop .retry

    popa
    stc
    ret

.blk_ok:
    call  copy_cd_bounce
    movzx eax, word [cdap_count]
    add   [cdap_lba_lo], eax
    mov   ax, [cdap_count]
    sub   [cd_remain], ax
    jmp   .block

.ok:
    mov  byte [kernel_from_cd], 1
    popa
    clc
    ret

; ══════════════════════════════════════════════════════════════════════════════
; load_ramdisk_cd — [ISO-RAIZ]
;
; [T-236] La ISO lleva la raíz una sola vez, como \PORTIX\ROOTFS.PXR dentro de
; la FAT de UEFI (efi.img). build.py (scripts/iso_rootfs.py) escribe en
; `rootfs_cd_rel` cuántos sectores de CD hay desde la imagen de arranque hasta
; ella, y aquí se suman a la misma base que el núcleo (bi_file con la Boot
; Information Table, 0 sin ella). Con `rootfs_cd_rel` a 0 (ISO solo BIOS, sin
; efi.img) el blob va detrás del núcleo, donde deja `cdap_lba_lo` su lectura.
; Se lee con la misma INT 13h/42h que el núcleo (vale para IDE, SATA/AHCI o lo
; que emule el BIOS) y se copia a RAMDISK_PHYS por el mismo puente a modo plano
; de 32 bits. Sin blob (o con error) `rd_size` queda a 0 y no se declara ningún
; módulo.
; ══════════════════════════════════════════════════════════════════════════════
load_ramdisk_cd:
    pusha
    mov  dword [rd_size], 0
    cmp  byte [kernel_from_cd], 1
    jne  .fin

    mov  eax, [rootfs_cd_rel]
    test eax, eax
    jz   .read_header                ; ISO solo BIOS: detrás del núcleo
    xor  edx, edx
    cmp  byte [bit_valid], 1
    jne  .base_ready
    mov  edx, [BIT_BOOT_LBA]           ; bi_file: LBA de la imagen de arranque
.base_ready:
    add  eax, edx
    mov  [cdap_lba_lo], eax
    mov  dword [cdap_lba_hi], 0

.read_header:
    ; Cabecera: un sector de 2048 bytes en 0x50000.
    mov  word [cdap_count],   1
    mov  word [cdap_offset],  0x0000
    mov  word [cdap_segment], 0x5000
    mov  si, cdap
    mov  ah, 0x42
    mov  dl, [boot_drive]
    int  0x13
    jc   .fin

    push es
    mov  ax, 0x5000
    mov  es, ax
    cmp  dword [es:0], 'PXRD'
    jne  .no_blob
    cmp  dword [es:4], 'ISK1'
    jne  .no_blob
    cmp  dword [es:36], 0          ; tamaño total < 4 GiB
    jne  .no_blob
    mov  eax, [es:32]
    pop  es
    cmp  eax, 8192
    jb   .fin
    cmp  eax, RAMDISK_MAX
    ja   .fin
    mov  [rd_total], eax
    add  eax, 2047
    shr  eax, 11
    mov  [rd_remain], eax

    mov  si, msg_rd_load
    call print

    mov  dword [copy_dst], RAMDISK_PHYS
.bloque:
    call copy_cd_bounce            ; copia cdap_count sectores de 0x50000
    movzx eax, word [cdap_count]
    add  [cdap_lba_lo], eax
    sub  [rd_remain], eax
    jz   .hecho
    ; Un punto cada 64 lecturas (4 MiB).
    inc  word [rd_lecturas]
    test word [rd_lecturas], 63
    jnz  .sin_punto
    mov  al, '.'
    call print_char
.sin_punto:
    mov  eax, [rd_remain]
    cmp  eax, 32
    jbe  .cnt
    mov  eax, 32
.cnt:
    mov  [cdap_count], ax
    mov  cx, 3
.retry:
    push cx
    mov  si, cdap
    mov  ah, 0x42
    mov  dl, [boot_drive]
    int  0x13
    pop  cx
    jnc  .bloque
    push cx
    xor  ah, ah
    mov  dl, [boot_drive]
    int  0x13
    pop  cx
    loop .retry
    mov  si, msg_rd_err
    call print
    jmp  .fin

.hecho:
    mov  eax, [rd_total]
    mov  [rd_size], eax
    mov  si, msg_rd_ok
    call print
    jmp  .fin
.no_blob:
    pop  es
.fin:
    popa
    ret

; BIOS CD: BIOS writes only to conventional memory. Relocate each block of up
; to 64 KiB from 0x50000 into high staging via a short flat 32-bit mode window.
copy_cd_bounce:
    mov  [copy_saved_sp], sp
    cli
    lgdt [gdt64_desc]
    mov  eax, cr0
    or   eax, 1
    mov  cr0, eax
    jmp  dword 0x18:copy_cd_pm32

BITS 32
copy_cd_pm32:
    mov  ax, 0x10
    mov  ds, ax
    mov  es, ax
    mov  ss, ax
    movzx esp, word [copy_saved_sp]
    pushad
    mov  esi, 0x00050000
    mov  edi, [copy_dst]
    movzx ecx, word [cdap_count]
    shl  ecx, 9                  ; 512 dwords per 2048-byte optical block
    rep  movsd
    cmp  dword [copy_dst], KERNEL_BOUNCE_STAGING
    jne  .copy_mirror_done
    mov  esi, 0x00050000
    mov  edi, KERNEL_LOAD_SEG * 16
    movzx ecx, word [cdap_count]
    shl  ecx, 9
    rep  movsd
.copy_mirror_done:
    movzx eax, word [cdap_count]
    shl  eax, 11
    add  [copy_dst], eax
    popad
    mov  ax, 0x20
    jmp  dword 0x20:copy_cd_pm16

BITS 16
; Reload a 16-bit protected CS before clearing PE, then enter real mode.
copy_cd_pm16:
    mov  eax, cr0
    and  eax, 0xFFFFFFFE
    mov  cr0, eax
    jmp  word 0x0000:copy_cd_real

copy_cd_real:
    xor  ax, ax
    mov  ds, ax
    mov  es, ax
    mov  ss, ax
    mov  sp, [copy_saved_sp]
    sti
    ret

; BIOS HDD: copiar sectores del bounce buffer convencional 0x50000 a staging
; alto. Cada DAP trae hasta 64 sectores (32 KiB); mirror inicial para verificar.
copy_disk_bounce:
    mov  [copy_saved_sp], sp
    cli
    lgdt [gdt64_desc]
    mov  eax, cr0
    or   eax, 1
    mov  cr0, eax
    jmp  dword 0x18:copy_disk_pm32

BITS 32
copy_disk_pm32:
    mov  ax, 0x10
    mov  ds, ax
    mov  es, ax
    mov  ss, ax
    movzx esp, word [copy_saved_sp]
    pushad
    mov  esi, 0x00050000
    mov  edi, [copy_dst]
    movzx ecx, word [dap_count]
    shl  ecx, 7                  ; 128 dwords (512 bytes) per disk sector
    rep  movsd
    cmp  dword [copy_dst], KERNEL_BOUNCE_STAGING
    jne  .copy_disk_mirror_done
    mov  esi, 0x00050000
    mov  edi, KERNEL_LOAD_SEG * 16
    movzx ecx, word [dap_count]
    shl  ecx, 7
    rep  movsd
.copy_disk_mirror_done:
    movzx eax, word [dap_count]
    shl  eax, 9                  ; sectors * 512 bytes
    add  [copy_dst], eax
    popad
    mov  ax, 0x20
    jmp  dword 0x20:copy_cd_pm16

BITS 16

; ══════════════════════════════════════════════════════════════════════════════
; do_lba_load — leer el kernel completo por BIOS EDD a un bounce buffer seguro.
; Evita asumir que el disco está en el canal IDE primario (1F0/1F7).
; ══════════════════════════════════════════════════════════════════════════════
do_lba_load:
    pusha

    mov  eax, [base_lba]
    add  eax, KERNEL_LBA
    mov  [dap_lba_lo], eax
    mov  dword [dap_lba_hi], 0
    mov  word [dap_segment], 0x5000
    mov  word [dap_offset],  0
    mov  dword [copy_dst], KERNEL_BOUNCE_STAGING
    mov  byte [is_disk_bounced], 0
    mov  word [part1_sectors], 0

    mov  ax, KERNEL_SECTORS
    mov  word [lba_remain], ax

.block:
    mov  ax, [lba_remain]
    test ax, ax
    jz   .ok
    cmp  ax, 64
    jbe  .set_count
    mov  ax, 64
.set_count:
    mov  [dap_count], ax

    mov  cx, 3
.retry:
    push cx
    mov  si, dap
    mov  ah, 0x42
    mov  dl, [lba_drive]
    int  0x13
    pop  cx
    jnc  .block_ok
    mov  [disk_err_code], ah
    push cx
    xor  ah, ah
    mov  dl, [lba_drive]
    int  0x13
    pop  cx
    loop .retry

    popa
    stc
    ret

.block_ok:
    call  copy_disk_bounce
    movzx eax, word [dap_count]
    add   [dap_lba_lo], eax
    jnc   .no_carry
    inc   dword [dap_lba_hi]
.no_carry:
    ; El DAP siempre reutiliza 0x5000:0000; copiar cada bloque antes de leer el siguiente.
    mov   ax, [dap_count]
    sub   word [lba_remain], ax
    jmp   .block

.ok:
    mov  word [part1_sectors], KERNEL_SECTORS
    mov  byte [is_disk_bounced], 1
    popa
    clc
    ret

; ══════════════════════════════════════════════════════════════════════════════
; do_chs_load
; ══════════════════════════════════════════════════════════════════════════════
do_chs_load:
    pusha

    push es
    mov  ah, 0x08
    mov  dl, [chs_drive]
    int  0x13
    jc   .skip_geom
    and  cx, 0x003F
    jz   .skip_geom
    mov  [spt], cx
    movzx ax, dh
    inc  ax
    jz   .skip_geom
    mov  [heads], ax
.skip_geom:
    pop  es

    mov  word [chs_dest_seg], KERNEL_LOAD_SEG

    mov  eax, [base_lba]
    add  eax, KERNEL_LBA
    cmp  eax, 0x0000FFFF
    ja   .chs_too_far
    mov  [chs_cur_lba], ax

    mov  cx, KERNEL_SECTORS

.outer:
    push cx
    mov  ax, [chs_cur_lba]
    call lba_to_chs_hd
    mov  ax, [chs_dest_seg]
    mov  es, ax
    xor  bx, bx

    mov  cx, 3
.inner:
    push cx
    mov  ah, 0x02
    mov  al, 1
    mov  dl, [chs_drive]
    int  0x13
    pop  cx
    jnc  .sec_ok
    mov  [disk_err_code], ah
    push cx
    xor  ah, ah
    mov  dl, [chs_drive]
    int  0x13
    mov  ax, [chs_dest_seg]
    mov  es, ax
    xor  bx, bx
    mov  ax, [chs_cur_lba]
    call lba_to_chs_hd
    pop  cx
    loop .inner

    pop  cx
    popa
    stc
    ret

.sec_ok:
    mov  ax, [chs_dest_seg]
    add  ax, 0x20
    mov  [chs_dest_seg], ax
    inc  word [chs_cur_lba]
    pop  cx
    loop .outer
    popa
    clc
    ret

.chs_too_far:
    popa
    stc
    ret

; ══════════════════════════════════════════════════════════════════════════════
; lba_to_chs_hd
; ══════════════════════════════════════════════════════════════════════════════
lba_to_chs_hd:
    push ax
    push bx

    mov  bx, [spt]
    test bx, bx
    jz   .default
    xor  dx, dx
    div  bx
    inc  dx
    mov  cl, dl

    mov  bx, [heads]
    test bx, bx
    jz   .default
    xor  dx, dx
    div  bx
    mov  dh, dl
    mov  ch, al
    shl  ah, 6
    or   cl, ah

    pop  bx
    pop  ax
    ret

.default:
    mov  cl, 1
    xor  ch, ch
    xor  dh, dh
    pop  bx
    pop  ax
    ret

; ══════════════════════════════════════════════════════════════════════════════
; print / print_err_code / error_disk
; ══════════════════════════════════════════════════════════════════════════════
print:
    pusha
.lp:
    lodsb
    or   al, al
    jz   .dn
    mov  ah, 0x0E
    mov  bh, 0
    int  0x10
    jmp  .lp
.dn:
    popa
    ret

; ── print_char ──
; Imprime un carácter en AL (AH=0x0E, INT 0x10)
print_char:
    pusha
    mov  ah, 0x0E
    mov  bh, 0
    int  0x10
    popa
    ret

print_err_code:
    pusha
    mov  si, str_0x
    call print
    mov  al, [disk_err_code]
    mov  bl, al
    shr  al, 4
    call .nib
    mov  al, bl
    and  al, 0x0F
    call .nib
    popa
    ret
.nib:
    add  al, '0'
    cmp  al, '9'
    jbe  .em
    add  al, 7
.em:
    mov  ah, 0x0E
    mov  bh, 0
    int  0x10
    ret

error_disk:
    mov  si, msg_err_disk
    call print
    call print_err_code
    mov  si, msg_crlf
    call print
    cli
    hlt

