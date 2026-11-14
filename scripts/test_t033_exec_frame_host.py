#!/usr/bin/env python3
"""Compile the actual pure frame predicate, with the kernel's actual frame size."""
from pathlib import Path
import re
import shutil
import subprocess
import os

ROOT = Path(__file__).resolve().parents[1]

def main():
    text = (ROOT / 'kernel/src/syscall/mod.rs').read_text()
    start = text.index('fn exec_frame_valido(')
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
#[test] fn exact_top() { assert!(exec_frame_valido(0x1000, 0x2000, 0x2000 - process::signals::KERNEL_FRAME_SIZE)); }
#[test] fn one_byte_over_top() { assert!(!exec_frame_valido(0x1000, 0x2000, 0x2001 - process::signals::KERNEL_FRAME_SIZE)); }
#[test] fn rsp_at_top() { assert!(!exec_frame_valido(0x1000, 0x2000, 0x2000)); }
#[test] fn below_bottom() { assert!(!exec_frame_valido(0x1000, 0x2000, 0xfff)); }
#[test] fn margin_255() { assert!(!exec_frame_valido(0x1000, 0x2000, 0x10ff)); }
#[test] fn margin_256() { assert!(exec_frame_valido(0x1000, 0x2000, 0x1100)); }
#[test] fn overflow() { assert!(!exec_frame_valido(0, usize::MAX, usize::MAX - 100)); }
#[test] fn inverted_or_empty() { assert!(!exec_frame_valido(0x2000, 0x1000, 0x1800)); assert!(!exec_frame_valido(0x1000, 0x1000, 0x1000)); }
'''
    evidence = ROOT / 'docs/evidencias/t033-lifecycle'
    harness = evidence / 'exec-frame-host.rs'
    harness.write_text(header + body + tests)
    binary = ROOT / 'build/tests/t033_exec_frame_host'
    binary.parent.mkdir(parents=True, exist_ok=True)
    rustc = shutil.which('rustc') or str(Path.home() / '.cargo/bin/rustc')
    subprocess.run([rustc, '--edition=2021', '--test', str(harness), '-o', str(binary)], check=True)
    return subprocess.run([str(binary), '--nocapture']).returncode

if __name__ == '__main__':
    raise SystemExit(main())
