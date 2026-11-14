#!/usr/bin/env python3
"""elf_link.py — enlaza objetos ELF64 relocalizables (.o) en un ejecutable ELF64.

Uso:
    python scripts/elf_link.py entrada.o [-más.o…] -o salida.elf \
        [--vaddr=0x20000000] [--stack=0x10000]

Diseño: una única PT_LOAD (lo que espera el cargador de Portix), con las
secciones en orden .text → .rodata → .data → .bss, alineadas, y las
relocalizaciones x86-64 aplicadas de verdad.

Errores corregidos en la auditoría del 2026-11-11 (el script no se podía ni
ejecutar, y si se hubiera ejecutado habría producido binarios corruptos):
  * `global VADDR` después de leerse en los valores por defecto de argparse
    → SyntaxError en cada arranque.
  * Imports inexistentes (SH_TYPE/SHT_TYPE/PT_TYPE/P_TYPE) y
    ENUM_RELOC_TYPE_x64 pedido al módulo equivocado → ImportError.
  * `main()` instanciaba `Elflinker`, con typo; la clase es `ElfLinker`.
  * NullSection/Section sin `.sh_type`/`.data_size` → AttributeError con
    cualquier objeto real.
  * Cabecera ELF: `p_filesz`/`p_memsz` escritos 4 bytes desalineados (encima
    de p_paddr) y el tramo en blanco anterior a p_align → readelf mostraba
    p_memsz=0 y "file size larger than memory size".
  * Origen incoherente: el payload empieza después de la cabecera (64+56),
    pero los símbolos se calculaban desde VADDR → todo apuntaba 120 bytes
    antes de su destino real.
  * `.bss` guardaba su tamaño en una variable inexistente (siempre 0) y el
    filtro `.debug_*` era una comparación literal, así que no filtraba nada.
  * Las relocalizaciones se recogían y NUNCA se aplicaban; además un símbolo
    INDEFINIDO de un objeto posterior pisaba la definición real de otro
    (`hola` quedaba UNDEF para siempre), y al fusionar .text/.rodata de varios
    objetos se sumaban tamaños sin tener en cuenta el desplazamiento de cada
    objeto dentro de la sección fusionada.
"""

import argparse
import os
import struct
import sys

from elftools.elf.elffile import ELFFile
from elftools.elf.relocation import RelocationSection
from elftools.elf.sections import NullSection

VADDR = 0x20000000
STACK_SIZE = 0x10000

# Cabecera ELF64 (64 B) + un program header (56 B).
HDR_SIZE = 64 + 56

# R_X86_64_* (System V ABI, x86-64, tabla 4.10)
R_X86_64_64 = 1
R_X86_64_PC32 = 2
R_X86_64_PLT32 = 4
R_X86_64_32 = 10
R_X86_64_32S = 11
R_X86_64_16 = 12
R_X86_64_PC16 = 13
R_X86_64_8 = 14
R_X86_64_PC8 = 15

CANONICAL = ('.text', '.rodata', '.data', '.bss')


def align_up(x, a):
    return (x + a - 1) & ~(a - 1)


class ElfLinker:
    def __init__(self):
        # nombre de sección → dict(data, size, nobits, align)
        self.sections = {}
        self.order = []
        # nombre de símbolo → (sección o None si es ABS, offset_en_la_sección, tamaño)
        self.symbols = {}
        # relocalizaciones: (offset, tipo, nombre_de_símbolo, addend, sección destino)
        self.relocs = []

    # ── lectura ────────────────────────────────────────────────────────────
    def add_object(self, path):
        with open(path, 'rb') as f:
            elf = ELFFile(f)
            if elf.elfclass != 64:
                raise ValueError(f"{path}: se esperaba ELF de 64 bits")
            if elf['e_machine'] != 'EM_X86_64':
                raise ValueError(f"{path}: se esperaba x86-64, no {elf['e_machine']}")

            symtab = elf.get_section_by_name('.symtab')

            # 1) secciones cargables; se fusionan por nombre recordando el
            #    desplazamiento de ESTE objeto dentro de la sección fusionada.
            base_in_merged = {}
            idx_to_name = {}
            for i, sec in enumerate(elf.iter_sections()):
                if isinstance(sec, NullSection):
                    continue
                name = sec.name
                idx_to_name[i] = name
                if name in ('', '.symtab', '.strtab', '.shstrtab',
                            '.note.GNU-stack', '.comment', '.note.gnu.property'):
                    continue
                if name.startswith(('.rela', '.rel.', '.debug_', '.zdebug_')):
                    continue
                align = max(1, getattr(sec, 'sh_addralign', 1) or 1)
                nobits = getattr(sec, 'sh_type', '') == 'SHT_NOBITS'
                size = getattr(sec, 'data_size', 0)
                data = b'' if nobits else (sec.data() if size else b'')

                if name not in self.sections:
                    self.sections[name] = {
                        'data': bytearray(data),
                        'size': size if nobits else len(data),
                        'nobits': nobits,
                        'align': align,
                    }
                    self.order.append(name)
                    base_in_merged[name] = 0
                else:
                    cur = self.sections[name]
                    base_in_merged[name] = len(cur['data'])
                    if not cur['nobits'] and not nobits:
                        pad = (-len(cur['data'])) % align
                        cur['data'].extend(b'\x00' * pad)
                        base_in_merged[name] = len(cur['data'])
                        cur['data'].extend(data)
                        cur['size'] = len(cur['data'])
                    elif cur['nobits'] and nobits:
                        cur['size'] += size
                    else:
                        # NOBITS contra PROGBITS con el mismo nombre: se
                        # convierte en datos para no perder bytes.
                        if cur['nobits']:
                            cur['data'] = bytearray(cur['size'])
                            cur['nobits'] = False
                        pad = (-len(cur['data'])) % align
                        cur['data'].extend(b'\x00' * pad)
                        base_in_merged[name] = len(cur['data'])
                        cur['data'].extend(data)
                        cur['size'] = len(cur['data'])

            # 2) símbolos: (sección, offset dentro de la sección fusionada)
            if symtab is not None:
                for sym in symtab.iter_symbols():
                    nm = sym.name
                    if not nm:
                        continue
                    shndx = sym.entry.st_shndx
                    val = sym.entry.st_value
                    secname = idx_to_name.get(shndx) if isinstance(shndx, int) else None
                    prev = self.symbols.get(nm)
                    if secname is not None:
                        nuevo = (secname, base_in_merged.get(secname, 0) + val,
                                 sym.entry.st_size)
                        # una definición real siempre gana a un INDEFINIDO
                        self.symbols[nm] = nuevo
                    elif prev is None:
                        self.symbols[nm] = (None, val if not isinstance(shndx, int) else 0,
                                            sym.entry.st_size)

            # 3) relocalizaciones (sección destino = sh_info del .rela)
            for sec in elf.iter_sections():
                if isinstance(sec, NullSection):
                    continue
                if getattr(sec, 'sh_type', '') not in ('SHT_RELA', 'SHT_REL') and \
                   not isinstance(sec, RelocationSection):
                    continue
                self._add_relocs(sec, symtab, idx_to_name)

    def _add_relocs(self, sec, symtab, idx_to_name):
        if symtab is None:
            return
        # pyelftools no expone `.sh_info` como atributo: vive en `.header`.
        sh_info = getattr(sec, 'sh_info', None)
        if sh_info is None:
            sh_info = sec.header.get('sh_info', -1) if hasattr(sec, 'header') else -1
        target = idx_to_name.get(sh_info, '')
        for rel in sec.iter_relocations():
            r = rel.entry
            sym_idx = getattr(r, 'r_info_sym', 0)
            try:
                sym = symtab.get_symbol(sym_idx)
            except Exception:
                sym = None
            self.relocs.append((r.r_offset, r.r_info_type,
                                sym.name if sym is not None else '',
                                getattr(r, 'r_addend', 0) or 0, target))

    # ── salida ─────────────────────────────────────────────────────────────
    def link(self, output_path):
        # direcciones virtuales: el payload empieza tras la cabecera
        addr, end = {}, {}
        cur = VADDR + HDR_SIZE
        ordered = [n for n in CANONICAL if n in self.sections] + \
                  [n for n in self.order if n not in CANONICAL]
        for name in ordered:
            sec = self.sections[name]
            cur = align_up(cur, max(16, sec['align']))
            addr[name] = cur
            cur += sec['size'] if sec['nobits'] else len(sec['data'])
            end[name] = cur

        # aplicar relocalizaciones
        for off, rtype, sym_name, addend, sec_name in self.relocs:
            sec = self.sections.get(sec_name)
            if sec is None or sec['nobits']:
                continue
            if sym_name not in self.symbols:
                print(f"[WARN] símbolo no definido: {sym_name}", file=sys.stderr)
                continue
            sym_sec, sym_off, _ = self.symbols[sym_name]
            S = sym_off if sym_sec is None else addr[sym_sec] + sym_off
            P = addr[sec_name] + off
            A = addend
            data = sec['data']
            try:
                if rtype == R_X86_64_64:
                    struct.pack_into('<Q', data, off, (S + A) & 0xFFFFFFFFFFFFFFFF)
                elif rtype in (R_X86_64_PC32, R_X86_64_PLT32):
                    struct.pack_into('<i', data, off, S + A - P)
                elif rtype == R_X86_64_32:
                    struct.pack_into('<I', data, off, (S + A) & 0xFFFFFFFF)
                elif rtype == R_X86_64_32S:
                    struct.pack_into('<i', data, off, ((S + A) & 0xFFFFFFFF)
                                     if 0 <= S + A < 2**31 else (S + A))
                elif rtype == R_X86_64_16:
                    struct.pack_into('<H', data, off, (S + A) & 0xFFFF)
                elif rtype == R_X86_64_PC16:
                    struct.pack_into('<h', data, off, S + A - P)
                elif rtype == R_X86_64_8:
                    struct.pack_into('<B', data, off, (S + A) & 0xFF)
                elif rtype == R_X86_64_PC8:
                    struct.pack_into('<b', data, off, S + A - P)
                else:
                    print(f"[WARN] relocalización no soportada: tipo {rtype} "
                          f"en {sec_name}+0x{off:x}", file=sys.stderr)
            except struct.error:
                print(f"[WARN] relocalización fuera de rango en "
                      f"{sec_name}+0x{off:x}", file=sys.stderr)

        # imagen: todos los bytes PROGBITS en orden
        payload = bytearray()
        for name in ordered:
            sec = self.sections[name]
            if not sec['nobits']:
                payload.extend(sec['data'])

        total_file_size = HDR_SIZE + len(payload)
        total_mem_size = (max(end.values()) if end else VADDR + HDR_SIZE) - VADDR

        entry = addr.get('.text', VADDR + HDR_SIZE)
        st = self.symbols.get('_start')
        if st is not None:
            entry = st[1] if st[0] is None else addr.get(st[0], VADDR + HDR_SIZE) + st[1]

        elf = bytearray(64)
        elf[0:4] = b'\x7fELF'
        elf[4] = 2   # ELFCLASS64
        elf[5] = 1   # little endian
        elf[6] = 1   # EV_CURRENT
        elf[7] = 0   # System V
        struct.pack_into('<H', elf, 16, 2)        # e_type = ET_EXEC
        struct.pack_into('<H', elf, 18, 0x3E)     # e_machine = x86-64
        struct.pack_into('<I', elf, 20, 1)        # e_version
        struct.pack_into('<Q', elf, 24, entry)    # e_entry
        struct.pack_into('<Q', elf, 32, 64)       # e_phoff
        struct.pack_into('<Q', elf, 40, 0)        # e_shoff (sin tabla de secciones)
        struct.pack_into('<I', elf, 48, 0)        # e_flags
        struct.pack_into('<H', elf, 52, 64)       # e_ehsize
        struct.pack_into('<H', elf, 54, 56)       # e_phentsize
        struct.pack_into('<H', elf, 56, 1)        # e_phnum
        struct.pack_into('<H', elf, 58, 0)        # e_shentsize
        struct.pack_into('<H', elf, 60, 0)        # e_shnum
        struct.pack_into('<H', elf, 62, 0)        # e_shstrndx

        ph = bytearray(56)
        struct.pack_into('<I', ph, 0, 1)                 # p_type  = PT_LOAD
        struct.pack_into('<I', ph, 4, 7)                 # p_flags = R|W|X
        struct.pack_into('<Q', ph, 8, 0)                 # p_offset
        struct.pack_into('<Q', ph, 16, VADDR)            # p_vaddr
        struct.pack_into('<Q', ph, 24, VADDR)            # p_paddr
        struct.pack_into('<Q', ph, 32, total_file_size)  # p_filesz
        struct.pack_into('<Q', ph, 40, total_mem_size)   # p_memsz
        struct.pack_into('<Q', ph, 48, 0x1000)           # p_align

        result = bytes(elf) + bytes(ph) + bytes(payload)
        os.makedirs(os.path.dirname(output_path) or '.', exist_ok=True)
        with open(output_path, 'wb') as f:
            f.write(result)
        print(f"[OK] {output_path} — {len(result)} bytes, entry=0x{entry:x}")


def main():
    # `global` antes de cualquier lectura de las variables: si no, Python
    # aborta con "name 'VADDR' is used prior to global declaration".
    global VADDR, STACK_SIZE
    ap = argparse.ArgumentParser(description="Enlaza objetos ELF64 en un ejecutable")
    ap.add_argument('input', nargs='+')
    ap.add_argument('-o', '--output', required=True)
    ap.add_argument('--vaddr', type=lambda x: int(x, 0), default=VADDR)
    ap.add_argument('--stack', type=lambda x: int(x, 0), default=STACK_SIZE)
    args = ap.parse_args()

    VADDR = args.vaddr
    STACK_SIZE = args.stack

    linker = ElfLinker()
    for path in args.input:
        linker.add_object(path)
    linker.link(args.output)


if __name__ == '__main__':
    main()
