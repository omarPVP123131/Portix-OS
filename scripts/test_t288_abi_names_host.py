#!/usr/bin/env python3
"""T-288: la frontera de ABI sin nombres en español en lo vivo.

Desde T-282 los modos de la frontera son `watch` y `strict`, lo único que aceptan
`/etc/portix/abi` y `/proc/sys/portix/abi`. Los documentos vivos no pueden nombrar otro
modo (un lector que escribiera `vigilar` en `/etc/portix/abi` recibiría «modo desconocido»).
Tampoco vuelven la clave `AbiCruces:` de `/proc/<pid>/status` ni el rótulo
`[T058-FRONTERA-PASS]`.

Los registros de la serie dentro de bloques de código son históricos y no se miran.
"""
from __future__ import annotations

import re
import subprocess
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OLD_MODES = re.compile(r"`(?:abi=)?(?:vigilar|estricto)`")
OLD_NAMES = ("AbiCruces", "T058-FRONTERA-")
LIVE_DOCS = [
    *sorted((ROOT / "docs" / "plan").rglob("*.md")),
    *sorted((ROOT / "docs" / "evidencias" / "t058").glob("*.md")),
    *sorted((ROOT / "docs" / "evidencias" / "t283").glob("*.md")),
    ROOT / "readme.md",
]
# Las entradas que describen el cambio de nombre citan los nombres viejos a propósito.
RENAME_ENTRIES = ("| T-282 ", "| T-288 ", "| 2026-12-22 | Lo que lee una máquina")


def outside_code_blocks(text: str) -> str:
    return "".join(part for i, part in enumerate(text.split("```")) if i % 2 == 0)


def unreleased_changelog() -> str:
    text = (ROOT / "CHANGELOG.md").read_text(encoding="utf-8")
    start = text.index("## [Sin publicar]")
    return text[start:text.index("\n## [", start + 5)]


class AbiModeNames(unittest.TestCase):
    def test_kernel_accepts_only_english_modes(self):
        gate = (ROOT / "kernel" / "src" / "syscall" / "abi_gate.rs").read_text(encoding="utf-8")
        self.assertEqual(sorted(re.findall(r'"(\w+)" => MODE_', gate)), ["strict", "watch"])

    def test_live_docs_name_only_accepted_modes(self):
        found = []
        for path in LIVE_DOCS:
            for n, line in enumerate(outside_code_blocks(path.read_text(encoding="utf-8")).splitlines(), 1):
                if line.startswith(RENAME_ENTRIES) or "(T-288)" in line or "hasta T-282" in line:
                    continue
                if OLD_MODES.search(line):
                    found.append(f"{path.relative_to(ROOT)}: {line.strip()[:120]}")
        self.assertEqual(found, [], "\n".join(found))

    def test_unreleased_changelog_names_only_accepted_modes(self):
        found = [line.strip()[:120] for line in unreleased_changelog().splitlines()
                 if OLD_MODES.search(line) and "estaban en español" not in line
                 and not line.lstrip().startswith(("- *Antes:*", "**Lo que quedaba"))]
        self.assertEqual(found, [], "\n".join(found))

    def test_old_key_and_banner_are_gone_from_code(self):
        out = subprocess.run(["git", "grep", "-n", "-e", OLD_NAMES[0], "-e", OLD_NAMES[1], "--",
                              "kernel", "userland", "scripts", ":!scripts/test_t288_abi_names_host.py"],
                             cwd=ROOT, capture_output=True, text=True)
        self.assertEqual(out.stdout.strip(), "")


if __name__ == "__main__":
    unittest.main()
