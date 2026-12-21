#!/usr/bin/env python3
"""Prueba dirigida de exec del lider con hermano activo en otra CPU."""
import argparse
import os
import re
import sys
from pathlib import Path

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from headless_runner import PortixHeadlessRunner  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
BIN = ROOT / "build/packages/t033_exec_lifecycle"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--img", type=Path, default=ROOT / "build/dist/portix.img")
    group = ap.add_mutually_exclusive_group()
    group.add_argument("--cpu-fault", action="store_true")
    group.add_argument("--leader-dispatch-test", action="store_true")
    group.add_argument("--leader-close", action="store_true")
    group.add_argument("--dispatch-retire-test", action="store_true")
    group.add_argument("--secondary", action="store_true")
    group.add_argument("--timeout-test", action="store_true")
    group.add_argument("--rollback", action="store_true")
    group.add_argument("--cancel-test", action="store_true")
    group.add_argument("--owner-test", action="store_true")
    group.add_argument("--clone-owner-test", action="store_true")
    args = ap.parse_args()
    image = args.img.resolve()
    try:
        image.relative_to((ROOT / "build/dist").resolve())
    except ValueError:
        print("[FAIL] la imagen debe estar bajo build/dist", flush=True)
        return 1
    if not image.is_file() or not BIN.is_file():
        print("[FAIL] falta imagen o build/packages/t033_exec_lifecycle", flush=True)
        return 1

    runner = None
    try:
        runner = PortixHeadlessRunner(str(image), verbose=False, silicon=True, keep=False)
        runner.start_http_server(8000)
        runner.start_qemu()
        boot, _ = runner.wait_for_pattern("init process PID=1 registered", timeout=90)
        if not boot:
            print("[FAIL] init no llegó a PID 1", flush=True)
            return 1
        destination = "/usr/local/t033_exec_lifecycle"
        if not runner.execute_and_verify(
            f"run curl -o {destination} http://10.0.2.2:8000/t033_exec_lifecycle",
            f"guardado exitosamente en '{destination}' ({BIN.stat().st_size} bytes)",
            "descarga del fixture exec SMP", timeout=90,
        ):
            return 1
        start = runner.get_log_len()
        if not runner.execute_and_verify(
            f"run {destination}" + (" cpu-fault" if args.cpu_fault else " leader-dispatch" if args.leader_dispatch_test else " leader-close" if args.leader_close else " dispatch-retire" if args.dispatch_retire_test else " clone-owner" if args.clone_owner_test else " owner" if args.owner_test else " cancel" if args.cancel_test else " rollback" if args.rollback else " secondary" if args.secondary else " timeout" if args.timeout_test else ""),
            "[T033-CPU-FAULT-PASS] ud2=2 signal=4 reaped=2 successor_tls_pid=1" if args.cpu_fault else "[T033-LEADER-DISPATCH-PASS] child_signal=15 reaped=1" if args.leader_dispatch_test else "[T033-LEADER-CLOSE-PASS] child_exit=42 child_signal=15 reaped=2" if args.leader_close else "[T033-CLONE-OWNER-PASS] eagain=1 rejected_child_ran=0 retry=1" if args.clone_owner_test else "[T033-CANCEL-PASS] eagain=1 leader_alive=1 no_late_park=1" if args.cancel_test else "[T033-ROLLBACK-PASS] e2big=3 old_image_alive=1" if args.rollback else "[T033-EXEC-PASS] new_image=1 leader_exec=1",
            "rollback E2BIG" if args.rollback else "exec SMP con retiro de espacio antiguo", timeout=30,
        ):
            return 1
        runner.wait_for_pattern("[RUN] de vuelta en la consola", start_idx=start, timeout=10)
        with runner.log_lock:
            text = runner.log[start:]
        ok = (("[T033-CPU-FAULT-TRIGGER] ud2_cpu=1 secondary=1" if args.cpu_fault else "[T033-LEADER-DISPATCH-TRIGGER] leader_reserved=1 secondary_cpu=0" if args.leader_dispatch_test else "[T033-LEADER-CLOSE-TRIGGER] secondary_cpu=1 fatal=1" if args.leader_close else "[T033-DISPATCH-TRIGGER] reserved_before_pid=1" if args.dispatch_retire_test else "[T033-CLONE-OWNER-TRIGGER] holder_cpu=1 creator_cpu=0" if args.clone_owner_test else "[T033-OWNER-TRIGGER] holder_cpu=1 competitor_cpu=0" if args.owner_test else "[T033-CANCEL-TRIGGER] caller_cpu=1 leader_cpu=0" if args.cancel_test else "[T033-ROLLBACK-TRIGGER] e2big_attempts=3" if args.rollback else "[T033-TIMEOUT-TRIGGER] armed=1" if args.timeout_test else "[T033-SECONDARY-TRIGGER] caller_cpu=1 leader_cpu=0" if args.secondary else "[T033-EXEC-TRIGGER] leader_cpu=0 worker_cpu=1 heartbeat=1") in text
              and "[T033-EXEC-FAIL]" not in text
              and re.search(r"PROC: exit PID=\d+ name='/usr/local/t033_exec_lifecycle' code=0(?:\s|$)", text))
        if args.cpu_fault:
            ok = (ok and "[T033-CPU-FAULT-TRIGGER] ud2_cpu=0 secondary=0" in text
                  and text.count("[R3-EXC] invalid_opcode") == 2
                  and "[T033-CPU-FAULT-SUCCESSOR] pid_tls=1" in text)
        if args.leader_dispatch_test:
            ok = ok and "[T033-LEADER-DISPATCH] reserved=1 pid_unpublished=1 zombie=0 stack_owned=1 signal=1" in text
        if args.leader_close:
            ok = ok and "[T033-LEADER-CLOSE-TRIGGER] secondary_cpu=1 fatal=0" in text
        if args.dispatch_retire_test:
            ok = ok and "[T033-DISPATCH-RETIRE] reserved=1 pid_unpublished=1 stack_owned=1 signal=1" in text
        if args.owner_test:
            ok = ok and "[T033-OWNER-PASS] contender_eagain=1 error_release=1" in text and "[T033-OWNER-AFTER-PASS] released=1" in text
        if args.cancel_test:
            ok = ok and "[EXEC] leader retirement cancelled before acknowledgement" in text and "[T033-EXEC] leader quiesced" not in text
        if args.timeout_test:
            ok = (ok and "[T033-RETIRE-TIMEOUT] old_mm_and_stack_retained" in text
                  and re.search(r"\[T033-RETIRE-IF\] before=([01]) after=\1 bkl=1", text))
        if not ok:
            print("[FAIL] trigger/exit: " + text[-2500:], flush=True)
            return 1
        if args.cpu_fault:
            print("[PASS] CPU UD2 leader/secondary: SIGILL reaped twice, successor PID/TLS intact", flush=True)
        elif args.leader_dispatch_test:
            print("[PASS] reserved leader before PID publication: own handoff, signal15 and parent wait", flush=True)
        elif args.leader_close:
            print("[PASS] child leader closure: secondary exit_group 42, fatal signal 15, parent reaped both", flush=True)
        elif args.dispatch_retire_test:
            print("[PASS] reserved dispatch before PID publication: remote signal, stack retained, exec exit 0", flush=True)
        elif args.clone_owner_test:
            print("[PASS] clone during exec: EAGAIN, no rejected child executed, creation recovers", flush=True)
        elif args.owner_test:
            print("[PASS] exec group ownership: contention EAGAIN, error release, successful retry", flush=True)
        elif args.cancel_test:
            print("[PASS] EAGAIN: leader retirement cancelled, heartbeat resumed, exit 0", flush=True)
        elif args.rollback:
            print("[PASS] rollback E2BIG: tres errores, imagen antigua viva y salida 0", flush=True)
        else:
            print(f"[PASS] exec {'timeout inyectado' if args.timeout_test else 'secundario' if args.secondary else 'lider'} SMP, imagen nueva y salida 0", flush=True)
        return 0
    finally:
        if runner is not None:
            log = ROOT / ("docs/evidencias/t033-lifecycle/cpu-fault-serial.log" if args.cpu_fault else "docs/evidencias/t033-lifecycle/leader-dispatch-serial.log" if args.leader_dispatch_test else "docs/evidencias/t033-lifecycle/leader-close-serial.log" if args.leader_close else "docs/evidencias/t033-lifecycle/dispatch-retire-serial.log" if args.dispatch_retire_test else "docs/evidencias/t033-lifecycle/clone-owner-serial.log" if args.clone_owner_test else "docs/evidencias/t033-lifecycle/owner-serial.log" if args.owner_test else "docs/evidencias/t033-lifecycle/cancel-serial.log" if args.cancel_test else "docs/evidencias/t033-lifecycle/rollback-serial.log" if args.rollback else "docs/evidencias/t033-lifecycle/timeout-serial.log" if args.timeout_test else "docs/evidencias/t033-lifecycle/secondary-serial.log" if args.secondary else "docs/evidencias/t033-lifecycle/exec-serial.log")
            with runner.log_lock:
                log.write_text(runner.log, encoding="utf-8")
            runner.close()


if __name__ == "__main__":
    raise SystemExit(main())
