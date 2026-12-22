"""[T-058, RFC-0012 §2.3 y §10] La nota ELF «Portix» de los binarios nativos.

Un ELF con un `PT_NOTE` de nombre «Portix», tipo 1 y un `u32` (la versión de la ABI nativa)
tiene la personalidad `portix`; sin ella el núcleo lo trata como un binario de Linux y cada
`int 0x80` suyo cruza la frontera. La pone `userland/linker.ld` (y `portix-cc` en los suyos):
la build se niega a meter en la imagen un nativo que no la lleve.
"""
from __future__ import annotations

import struct
from pathlib import Path

NOTE_NAME = b"Portix\0"
NOTE_TYPE = 1
PT_NOTE = 4
PT_NULL = 0


def _align4(n: int) -> int:
    return (n + 3) & ~3


def notes_version(notes: bytes) -> int | None:
    """Versión de la nota «Portix» entre las notas de un segmento (None si no está)."""
    off = 0
    while off + 12 <= len(notes):
        namesz, descsz, kind = struct.unpack_from("<III", notes, off)
        name_at = off + 12
        desc_at = name_at + _align4(namesz)
        if notes[name_at:name_at + namesz] == NOTE_NAME and kind == NOTE_TYPE and descsz >= 4 \
                and desc_at + 4 <= len(notes):
            return struct.unpack_from("<I", notes, desc_at)[0]
        off = desc_at + _align4(descsz)
    return None


def note_version(data: bytes) -> int | None:
    """Versión de la ABI nativa que declara un ELF64 (None: sin nota o no es un ELF64)."""
    if len(data) < 64 or data[:4] != b"\x7fELF" or data[4] != 2:
        return None
    phoff, = struct.unpack_from("<Q", data, 32)
    phentsize, phnum = struct.unpack_from("<HH", data, 54)
    for i in range(phnum):
        at = phoff + i * phentsize
        if at + 56 > len(data):
            break
        p_type, _flags, p_offset, _vaddr, _paddr, p_filesz = struct.unpack_from("<IIQQQQ", data, at)
        if p_type == PT_NOTE:
            version = notes_version(data[p_offset:p_offset + p_filesz])
            if version is not None:
                return version
    return None


def check_binaries(paths: list[Path]) -> None:
    """Falla si alguno de los nativos que existen no lleva la nota."""
    missing = sorted(p.name for p in paths if p.is_file() and note_version(p.read_bytes()) is None)
    if missing:
        raise RuntimeError(f"nativos sin la nota ELF Portix (T-058): {', '.join(missing)}")


def without_note(data: bytes) -> bytes:
    """[T-283] El mismo ELF con el `PT_NOTE` de la nota «Portix» convertido en `PT_NULL`.

    Los programas de prueba con personalidad `linux` (`LINUX_BINS` en `builder/userland.py`)
    se enlazan con el `linker.ld` común, que pone la nota; la build se la quita así al
    copiarlos a la imagen. Los bytes de la nota quedan en `.rodata`, pero el núcleo sólo mira
    los `PT_NOTE` (`elf.rs`). Falla si el ELF no lleva la nota.
    """
    if len(data) < 64 or data[:4] != b"\x7fELF" or data[4] != 2:
        raise ValueError("no es un ELF64")
    out = bytearray(data)
    phoff, = struct.unpack_from("<Q", data, 32)
    phentsize, phnum = struct.unpack_from("<HH", data, 54)
    removed = 0
    for i in range(phnum):
        at = phoff + i * phentsize
        if at + 56 > len(data):
            break
        p_type, _flags, p_offset, _vaddr, _paddr, p_filesz = struct.unpack_from("<IIQQQQ", data, at)
        if p_type == PT_NOTE and notes_version(data[p_offset:p_offset + p_filesz]) is not None:
            struct.pack_into("<I", out, at, PT_NULL)
            removed += 1
    if not removed:
        raise ValueError("el ELF no lleva la nota «Portix»")
    return bytes(out)
