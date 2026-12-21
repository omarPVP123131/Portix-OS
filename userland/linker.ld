OUTPUT_FORMAT("elf64-x86-64")
ENTRY(_start)
/* [T-058, RFC-0012 §2.3] Nota PT_NOTE "Portix", tipo 1, con la versión de la ABI nativa
   (u32): el núcleo da a este binario la personalidad portix (sin ella sería linux). Va
   delante, en el segmento de sólo lectura de .rodata, para caer en la cabecera que lee
   execve (64 KiB). */
SECTIONS
{
    . = 0x20000000;
    .note.portix (TYPE = SHT_NOTE) : ALIGN(4) {
        LONG(7) LONG(4) LONG(1)
        BYTE(0x50) BYTE(0x6F) BYTE(0x72) BYTE(0x74) BYTE(0x69) BYTE(0x78) BYTE(0) BYTE(0)
        LONG(1)
    }
    .rodata : { *(.rodata*) }
    .text : ALIGN(0x1000) { *(.text*) }
    .data : ALIGN(0x1000) { *(.data*) }
    .bss : ALIGN(0x1000) { *(.bss*) *(COMMON) }
}
