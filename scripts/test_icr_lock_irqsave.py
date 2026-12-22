"""[T-286] `ICR_LOCK` se toma con las interrupciones cerradas fuera del arranque.

Con IF=1 una interrupción dentro de la sección (la IPI de replanificar que la
CPU se envía a sí misma en `resend_pending_reschedule`, con `preempt_ok`
puesto) cambiaba de proceso con el cerrojo tomado. El siguiente `send_ipi`
giraba para siempre con el cerrojo grande en la mano y la otra CPU giraba en
`bkl::acquire`: `pipe 5 cross` con `pipe_poll_us` = 0 no terminaba, y el
perfil KVM de la CI se quedaba 300 s en `pipe_cross_no_poll`.

Esta prueba falla si algún `ICR_LOCK.lock()` del núcleo queda fuera de
`with_icr_lock` (en `arch/smp/ipi.rs`) o de `boot_ap` (en `arch/smp/boot.rs`, que
corre antes de que haya procesos), y si `with_icr_lock` deja de cerrar IF antes
de tomar el cerrojo.
"""
import re
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
KERNEL = ROOT / "kernel/src"
ALLOWED = {("arch/smp/ipi.rs", "with_icr_lock"), ("arch/smp/boot.rs", "boot_ap")}


def enclosing_fn(lines, i):
    for j in range(i, -1, -1):
        m = re.match(r"\s*(?:pub(?:\([a-z]+\))?\s+)?(?:unsafe\s+)?(?:extern\s+\"C\"\s+)?fn\s+(\w+)", lines[j])
        if m:
            return m.group(1)
    return None


def icr_lock_sites():
    sites = []
    for f in sorted(KERNEL.rglob("*.rs")):
        lines = f.read_text(encoding="utf-8", errors="replace").splitlines()
        for i, line in enumerate(lines):
            if "ICR_LOCK.lock" in line and not line.lstrip().startswith("//"):
                sites.append((f.relative_to(KERNEL).as_posix(), enclosing_fn(lines, i), i + 1))
    return sites


class IcrLockIrqsave(unittest.TestCase):
    def test_every_icr_lock_is_inside_an_allowed_function(self):
        sites = icr_lock_sites()
        self.assertTrue(sites, "no se encontró ningún ICR_LOCK.lock()")
        bad = [f"{p}:{n} ({fn})" for p, fn, n in sites if (p, fn) not in ALLOWED]
        self.assertEqual(bad, [], "ICR_LOCK tomado fuera de with_icr_lock/boot_ap")

    def test_with_icr_lock_clears_if_before_locking(self):
        src = (KERNEL / "arch/smp/ipi.rs").read_text(encoding="utf-8")
        body = src[src.index("fn with_icr_lock"):]
        body = body[:body.index("\n}\n")]
        self.assertLess(body.index("cli"), body.index("ICR_LOCK.lock()"))
        self.assertIn("sti", body[body.index("ICR_LOCK.lock()"):])

    def test_send_and_broadcast_use_with_icr_lock(self):
        src = (KERNEL / "arch/smp/ipi.rs").read_text(encoding="utf-8")
        for name in ("pub fn send_ipi(", "pub fn broadcast_ipi("):
            body = src[src.index(name):]
            body = body[:body.index("\n}\n")]
            self.assertIn("with_icr_lock(", body, name)


if __name__ == "__main__":
    unittest.main()
