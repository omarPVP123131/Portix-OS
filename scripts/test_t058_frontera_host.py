#!/usr/bin/env python3
"""T-058: pruebas en el anfitrión de la personalidad por proceso (RFC-0005, RFC-0012 §2-§3).

- `portix_note_version` del núcleo (`kernel/src/syscall/abi_gate.rs`, extraída tal cual y
  compilada con un arnés de `#[test]`): encuentra la nota «Portix» detrás de otras notas, da su
  versión y no la confunde con otra de distinto tipo, nombre o cortada;
- las tres fuentes de la nota (el `linker.ld` del userland, `portix-cc` y `mkhello.py`) dan los
  mismos 24 bytes, y `scripts/portix_note.py` (la comprobación de la build) los lee;
- y lo que decide `scripts/border_check.py` con las líneas de la serie y de `/proc/abi`.
"""
from __future__ import annotations

import re
import struct
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import border_check  # noqa: E402
import portix_note  # noqa: E402
import rust_anfitrion  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
GATE = ROOT / "kernel/src/syscall/abi_gate.rs"
NOTE = struct.pack("<III", 7, 4, 1) + b"Portix\0\0" + struct.pack("<I", 1)

TESTS = r'''
fn note(name: &[u8], kind: u32, desc: &[u8]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&(name.len() as u32).to_le_bytes());
    v.extend_from_slice(&(desc.len() as u32).to_le_bytes());
    v.extend_from_slice(&kind.to_le_bytes());
    v.extend_from_slice(name);
    while v.len() % 4 != 0 { v.push(0); }
    v.extend_from_slice(desc);
    while v.len() % 4 != 0 { v.push(0); }
    v
}

#[test]
fn nota_sola() {
    assert_eq!(portix_note_version(&note(b"Portix\0", 1, &1u32.to_le_bytes())), Some(1));
}

#[test]
fn detras_de_la_de_gnu() {
    let mut v = note(b"GNU\0", 3, &[0xAB; 20]);
    v.extend(note(b"Portix\0", 1, &7u32.to_le_bytes()));
    assert_eq!(portix_note_version(&v), Some(7));
}

#[test]
fn otro_tipo_otro_nombre_o_cortada() {
    assert_eq!(portix_note_version(&note(b"Portix\0", 2, &1u32.to_le_bytes())), None);
    assert_eq!(portix_note_version(&note(b"Portiz\0", 1, &1u32.to_le_bytes())), None);
    assert_eq!(portix_note_version(&note(b"Portix\0", 1, &[1, 0])), None);
    let v = note(b"Portix\0", 1, &1u32.to_le_bytes());
    assert_eq!(portix_note_version(&v[..v.len() - 2]), None);
    assert_eq!(portix_note_version(&[]), None);
    assert_eq!(portix_note_version(&[0xFF; 12]), None);
}
'''


def extract_parser() -> str:
    text = GATE.read_text(encoding="utf-8")
    consts = "\n".join(l for l in text.splitlines() if l.startswith(("pub const NOTE_NAME", "pub const NOTE_TYPE")))
    start = text.index("pub fn portix_note_version")
    end = text.index("\n}\n", start) + 3
    return consts + "\n" + text[start:end]


def linker_note() -> bytes:
    body = (ROOT / "userland/linker.ld").read_text(encoding="utf-8")
    block = re.search(r"\.note\.portix[^{]*\{(.*?)\}", body, re.S).group(1)
    out = b""
    for kind, value in re.findall(r"\b(LONG|BYTE)\((0x[0-9A-Fa-f]+|\d+)\)", block):
        out += struct.pack("<I" if kind == "LONG" else "<B", int(value, 0))
    return out


class KernelParser(unittest.TestCase):
    def test_portix_note_version(self):
        out = rust_anfitrion.correr(self, "abi_gate", fuente=extract_parser() + TESTS)
        self.assertIn("3 passed; 0 failed", out)


class NoteSources(unittest.TestCase):
    def test_linker_ld(self):
        self.assertEqual(linker_note(), NOTE)

    def test_portix_cc(self):
        src = (ROOT / "userland/bin/portix-cc/src/codegen.rs").read_text(encoding="utf-8")
        body = re.search(r"PORTIX_NOTE: \[u8; 24\] = \[(.*?)\];", src, re.S).group(1)
        values = [ord(t[2]) if t.startswith("b'") else int(t, 0) for t in re.findall(r"b'.'|\d+", body)]
        self.assertEqual(bytes(values), NOTE)

    def test_mkhello_and_build_check(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / "hello.elf"
            subprocess.run([sys.executable, str(ROOT / "scripts/mkhello.py"), str(out)], check=True, capture_output=True)
            data = out.read_bytes()
            self.assertIn(NOTE, data)
            self.assertEqual(portix_note.note_version(data), 1)
            bare = Path(tmp) / "sin-nota"
            bare.write_bytes(data.replace(b"Portix", b"Linux!"))
            self.assertIsNone(portix_note.note_version(bare.read_bytes()))
            portix_note.check_binaries([out, Path(tmp) / "no-existe"])
            with self.assertRaises(RuntimeError):
                portix_note.check_binaries([out, bare])


SERIAL = """[T058] pids a=40 b=41 c=43 d=44 e=42
[ABI] aviso: pid=40 (/bin/abi-linux) personalidad portix uso la puerta syscall (nr 39): permitida (modo vigilar)
[ABI] aviso: pid=41 (/tmp/frontera-li) personalidad linux uso la puerta int 0x80 (nr 2): permitida (modo vigilar)
[ABI] aviso: pid=43 (/bin/abi-linux) personalidad portix uso la puerta syscall (nr 39): ENOSYS (modo estricto)
[ABI] aviso: pid=44 (/tmp/frontera-li) personalidad linux uso la puerta int 0x80 (nr 2): ENOSYS (modo estricto)
"""
REPORT = """    Modo de la frontera        : vigilar
    Cruces syscall desde portix: 812 (rechazados 1)
    Cruces int 0x80 desde linux: 2 (rechazados 1)
    Procesos que cruzaron      : 31
"""


class SuiteDecisions(unittest.TestCase):
    def test_warnings(self):
        pids = border_check.PIDS_RE.search(SERIAL).groups()
        self.assertTrue(border_check.warnings_ok(pids, SERIAL)[0])
        wrong = SERIAL.replace("ENOSYS (modo estricto)\n[ABI] aviso: pid=44", "permitida (modo vigilar)\n[ABI] aviso: pid=44")
        self.assertFalse(border_check.warnings_ok(pids, wrong)[0])
        self.assertFalse(border_check.warnings_ok(pids, SERIAL.splitlines()[0])[0])

    def test_report(self):
        self.assertTrue(border_check.report_ok(REPORT)[0])
        self.assertFalse(border_check.report_ok(REPORT.replace(": vigilar", ": estricto"))[0])
        self.assertFalse(border_check.report_ok(REPORT.replace("(rechazados 1)\n    Procesos", "(rechazados 0)\n    Procesos"))[0])


if __name__ == "__main__":
    unittest.main()
