#!/usr/bin/env python3
"""Compile the actual pure frame predicate, with the kernel's actual frame size."""
from pathlib import Path
import re
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
import rust_anfitrion  # noqa: E402
import rust_source  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]

def arnes() -> str:
    """El arnés de Rust: el código real del núcleo con sus dobles y las pruebas."""
    # T-076: `syscall/mod.rs` está partido en submódulos; se lee el módulo entero.
    text = rust_source.read_module(ROOT / 'kernel/src/syscall/mod.rs')
    start = text.index('fn is_exec_frame_valid(')
    brace = text.index('{', start)
    depth = 0
    for end in range(brace, len(text)):
        depth += (text[end] == '{') - (text[end] == '}')
        if depth == 0:
            body = text[start:end + 1]
            break
    signals = (ROOT / 'kernel/src/process/signals.rs').read_text()
    size = re.search(r'pub const KERNEL_FRAME_SIZE: usize = (\d+);', signals).group(1)
    header = 'mod process { pub mod signals { pub const KERNEL_FRAME_SIZE: usize = ' + size + '; } }\n'
    tests = '''
#[test] fn exact_top() { assert!(is_exec_frame_valid(0x1000, 0x2000, 0x2000 - process::signals::KERNEL_FRAME_SIZE)); }
#[test] fn one_byte_over_top() { assert!(!is_exec_frame_valid(0x1000, 0x2000, 0x2001 - process::signals::KERNEL_FRAME_SIZE)); }
#[test] fn rsp_at_top() { assert!(!is_exec_frame_valid(0x1000, 0x2000, 0x2000)); }
#[test] fn below_bottom() { assert!(!is_exec_frame_valid(0x1000, 0x2000, 0xfff)); }
#[test] fn margin_255() { assert!(!is_exec_frame_valid(0x1000, 0x2000, 0x10ff)); }
#[test] fn margin_256() { assert!(is_exec_frame_valid(0x1000, 0x2000, 0x1100)); }
#[test] fn overflow() { assert!(!is_exec_frame_valid(0, usize::MAX, usize::MAX - 100)); }
#[test] fn inverted_or_empty() { assert!(!is_exec_frame_valid(0x2000, 0x1000, 0x1800)); assert!(!is_exec_frame_valid(0x1000, 0x1000, 0x1000)); }
'''
    return header + body + tests


class MarcoDelExec(unittest.TestCase):
    def test_predicado_del_marco(self):
        rust_anfitrion.correr(self, "t033_exec_frame_host", arnes(), args=("--nocapture",))


if __name__ == '__main__':
    unittest.main()
