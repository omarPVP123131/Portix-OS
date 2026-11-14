use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::io::{self, Write};
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::time::{Duration, Instant};
std::thread_local! { static FAULT_TLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) }; }
static DONE: AtomicBool = AtomicBool::new(false);
static READY: AtomicBool = AtomicBool::new(false);
static HEART: AtomicUsize = AtomicUsize::new(0);
unsafe extern "C" {
    fn sched_setaffinity(pid: i32, size: usize, mask: *const u64) -> i32;
    fn sched_getcpu() -> i32;
    fn syscall(number: isize, ...) -> isize;
}
fn pin(cpu: u32) {
    let mask = 1u64 << cpu;
    assert_eq!(unsafe { sched_setaffinity(0, 8, &mask) }, 0);
}
fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode == "cpu-fault" {
        use std::os::unix::process::ExitStatusExt;
        pin(0);
        FAULT_TLS.with(|v| v.set(77));
        let pid = unsafe { syscall(39) };
        for child in ["ud2-main", "ud2-thread"] {
            let status = Command::new("/usr/local/t033_exec_lifecycle").arg(child).status().unwrap();
            assert_eq!(status.signal(), Some(4), "UD2 must report SIGILL");
            assert_eq!(unsafe { syscall(39) }, pid);
            FAULT_TLS.with(|v| assert_eq!(v.get(), 77));
        }
        let successor = Command::new("/usr/local/t033_exec_lifecycle").arg("fault-successor").status().unwrap();
        assert!(successor.success());
        println!("[T033-CPU-FAULT-PASS] ud2=2 signal=4 reaped=2 successor_tls_pid=1");
        return;
    }
    if mode == "exit-contract" {
        pin(0);
        println!("[T033-EXIT-CONTRACT-FIXTURE] entering probe");
        io::stdout().flush().unwrap();
        let result = unsafe { syscall(500) };
        panic!("[T033-EXIT-CONTRACT-FAIL] syscall returned {result}");
    }
    if mode == "fault-successor" {
        let pid = unsafe { syscall(39) };
        assert_eq!(pid, unsafe { syscall(186) });
        FAULT_TLS.with(|v| v.set(77));
        std::thread::spawn(move || {
            assert_eq!(unsafe { syscall(39) }, pid);
            assert_ne!(unsafe { syscall(186) }, pid);
            FAULT_TLS.with(|v| { assert_eq!(v.get(), 0); v.set(99); });
        }).join().unwrap();
        FAULT_TLS.with(|v| assert_eq!(v.get(), 77));
        println!("[T033-CPU-FAULT-SUCCESSOR] pid_tls=1");
        return;
    }
    if mode == "ud2-main" {
        pin(0);
        println!("[T033-CPU-FAULT-TRIGGER] ud2_cpu=0 secondary=0");
        io::stdout().flush().unwrap();
        unsafe { core::arch::asm!("ud2", options(noreturn)); }
    }
    if mode == "ud2-thread" {
        pin(0);
        let _worker = std::thread::spawn(|| {
            pin(1);
            let start = Instant::now();
            while unsafe { sched_getcpu() } != 1 {
                assert!(start.elapsed() < Duration::from_secs(4));
                std::thread::yield_now();
            }
            println!("[T033-CPU-FAULT-TRIGGER] ud2_cpu=1 secondary=1");
            io::stdout().flush().unwrap();
            unsafe { core::arch::asm!("ud2", options(noreturn)); }
        });
        loop { std::thread::yield_now(); }
    }
    if mode == "leader-dispatch" {
        use std::os::unix::process::ExitStatusExt;
        pin(0);
        let status = Command::new("/usr/local/t033_exec_lifecycle").arg("leader-dispatch-child").status().unwrap();
        assert_eq!(status.signal(), Some(15));
        println!("[T033-LEADER-DISPATCH-PASS] child_signal=15 reaped=1");
        return;
    }
    if mode == "leader-dispatch-child" {
        pin(0);
        assert_eq!(unsafe { syscall(491) }, 0, "leader dispatch arm unavailable");
        let _worker = std::thread::spawn(|| {
            pin(0);
            let start = Instant::now();
            while unsafe { syscall(492) } <= 0 {
                assert!(start.elapsed() < Duration::from_secs(4), "leader not held");
                std::thread::sleep(Duration::from_millis(1));
            }
            println!("[T033-LEADER-DISPATCH-TRIGGER] leader_reserved=1 secondary_cpu=0");
            io::stdout().flush().unwrap();
            let pid = unsafe { syscall(39) };
            let tid = unsafe { syscall(186) };
            unsafe { syscall(234, pid, tid, 15isize); }
            panic!("[T033-EXEC-FAIL] fatal closure returned");
        });
        pin(1);
        loop { std::thread::yield_now(); }
    }
    if mode == "leader-close" {
        use std::os::unix::process::ExitStatusExt;
        pin(0);
        for child_mode in ["leader-child-exit", "leader-child-signal"] {
            let status = Command::new("/usr/local/t033_exec_lifecycle").arg(child_mode).status().unwrap();
            if child_mode == "leader-child-exit" {
                assert_eq!(status.code(), Some(42));
            } else {
                assert_eq!(status.signal(), Some(15));
            }
        }
        println!("[T033-LEADER-CLOSE-PASS] child_exit=42 child_signal=15 reaped=2");
        return;
    }
    if mode == "leader-child-exit" || mode == "leader-child-signal" {
        pin(0);
        let fatal = mode == "leader-child-signal";
        let _worker = std::thread::spawn(move || {
            pin(1);
            let start = Instant::now();
            while unsafe { sched_getcpu() } != 1 {
                assert!(start.elapsed() < Duration::from_secs(4));
                std::thread::yield_now();
            }
            println!("[T033-LEADER-CLOSE-TRIGGER] secondary_cpu=1 fatal={}", fatal as u8);
            io::stdout().flush().unwrap();
            if fatal {
                let pid = unsafe { syscall(39) };
                let tid = unsafe { syscall(186) };
                unsafe { syscall(234, pid, tid, 15isize); }
            } else {
                unsafe { syscall(231, 42isize); }
            }
            panic!("[T033-EXEC-FAIL] group closure returned");
        });
        loop { std::thread::yield_now(); }
    }
    if std::env::args().nth(1).as_deref() == Some("dispatch-retire") {
        pin(0);
        assert_eq!(unsafe { syscall(493) }, 0, "test-only arm unavailable");
        let _worker = std::thread::spawn(|| {
            pin(1);
            loop { std::thread::yield_now(); }
        });
        let start = Instant::now();
        while unsafe { syscall(492) } <= 0 {
            assert!(start.elapsed() < Duration::from_secs(4), "dispatch not held");
            std::thread::sleep(Duration::from_millis(1));
        }
        println!("[T033-DISPATCH-TRIGGER] reserved_before_pid=1");
        io::stdout().flush().unwrap();
        let error = Command::new("/usr/local/t033_exec_lifecycle").arg("after").exec();
        panic!("[T033-EXEC-FAIL] dispatch retirement exec returned: {error}");
    }
    let clone_owner = std::env::args().nth(1).as_deref() == Some("clone-owner");
    if clone_owner || std::env::args().nth(1).as_deref() == Some("owner") {
        pin(0);
        let holder = std::thread::spawn(|| {
            pin(1);
            let start = Instant::now();
            while unsafe { sched_getcpu() } != 1 {
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(1));
            }
            assert_eq!(unsafe { syscall(496) }, 0, "owner holder did not observe competitor");
        });
        let start = Instant::now();
        while unsafe { syscall(495) } != 1 {
            assert!(start.elapsed() < Duration::from_secs(5), "owner not acquired");
            std::thread::sleep(Duration::from_millis(1));
        }
        if clone_owner {
            println!("[T033-CLONE-OWNER-TRIGGER] holder_cpu=1 creator_cpu=0");
        } else {
            println!("[T033-OWNER-TRIGGER] holder_cpu=1 competitor_cpu=0");
        }
        io::stdout().flush().unwrap();
        if clone_owner {
            let attempted = std::thread::Builder::new().spawn(|| {
                HEART.fetch_add(1, Ordering::SeqCst);
            });
            match attempted {
                Ok(handle) => { handle.join().unwrap(); panic!("clone admitted during exec"); }
                Err(error) => assert_eq!(error.raw_os_error(), Some(11), "clone error: {error}"),
            }
            assert_eq!(HEART.load(Ordering::SeqCst), 0, "rejected child executed");
        } else {
            let error = Command::new("/usr/local/t033_exec_lifecycle").arg("after").exec();
            assert_eq!(error.raw_os_error(), Some(11), "competing exec not rejected: {error}");
        }
        holder.join().unwrap();
        assert_eq!(unsafe { syscall(495) }, 0, "owner leaked on holder return");
        if clone_owner {
            std::thread::spawn(|| { HEART.fetch_add(1, Ordering::SeqCst); }).join().unwrap();
            assert_eq!(HEART.load(Ordering::SeqCst), 1);
            println!("[T033-CLONE-OWNER-PASS] eagain=1 rejected_child_ran=0 retry=1");
            return;
        }
        let error = Command::new("/this/path/does/not/exist/t033").exec();
        assert_eq!(error.raw_os_error(), Some(2));
        assert_eq!(unsafe { syscall(495) }, 0, "owner leaked on ENOENT");
        println!("[T033-OWNER-PASS] contender_eagain=1 error_release=1");
        io::stdout().flush().unwrap();
        let error = Command::new("/usr/local/t033_exec_lifecycle").arg("after-owner").exec();
        panic!("[T033-EXEC-FAIL] owner retry: {error}");
    }
    if std::env::args().nth(1).as_deref() == Some("after-owner") {
        assert_eq!(unsafe { syscall(495) }, 0, "owner leaked across successful exec");
        println!("[T033-OWNER-AFTER-PASS] released=1");
        println!("[T033-EXEC-PASS] new_image=1 leader_exec=1");
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("cancel") {
        pin(0);
        let worker = std::thread::spawn(|| {
            pin(1);
            let start = Instant::now();
            while unsafe { sched_getcpu() } != 1 {
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(1));
            }
            println!("[T033-CANCEL-TRIGGER] caller_cpu=1 leader_cpu=0");
            io::stdout().flush().unwrap();
            assert_eq!(unsafe { syscall(497) }, 0, "test-only cancellation hook unavailable");
            let error = Command::new("/usr/local/t033_exec_lifecycle").arg("after").exec();
            assert_eq!(error.raw_os_error(), Some(11), "expected EAGAIN: {error}");
            assert_eq!(unsafe { syscall(495) }, 0, "owner leaked on cancellation");
            let before = HEART.load(Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(300));
            assert!(HEART.load(Ordering::SeqCst) > before, "leader did not resume after cancellation");
            DONE.store(true, Ordering::SeqCst);
        });
        while !DONE.load(Ordering::SeqCst) {
            HEART.fetch_add(1, Ordering::SeqCst);
            std::hint::spin_loop();
        }
        worker.join().unwrap();
        println!("[T033-CANCEL-PASS] eagain=1 leader_alive=1 no_late_park=1");
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("rollback") {
        println!("[T033-ROLLBACK-TRIGGER] e2big_attempts=3");
        io::stdout().flush().unwrap();
        let argument = "a".repeat(100_000);
        let mut free_kb = Vec::new();
        for _ in 0..3 {
            let mut command = Command::new("/usr/local/t033_exec_lifecycle");
            for _ in 0..6 { command.arg(&argument); }
            let error = command.exec();
            assert_eq!(error.raw_os_error(), Some(7), "expected E2BIG: {error}");
            let mem = std::fs::read_to_string("/proc/meminfo").unwrap();
            let free: usize = mem.lines().find(|line| line.starts_with("MemFree:"))
                .unwrap().split_whitespace().nth(1).unwrap().parse().unwrap();
            free_kb.push(free);
        }
        println!("[T033-ROLLBACK-MEM] free_kb={:?} tolerance_kb=256", free_kb);
        assert!(free_kb[2].saturating_add(256) >= free_kb[0], "candidate memory accumulates");
        println!("[T033-ROLLBACK-PASS] e2big=3 old_image_alive=1");
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("after") {
        let error = Command::new("/usr/local/t033_exec_lifecycle").arg("after-final").exec();
        panic!("[T033-EXEC-FAIL] consecutive exec: {error}");
    }
    if std::env::args().nth(1).as_deref() == Some("after-final") {
        println!("[T033-EXEC-PASS] new_image=1 leader_exec=1");
        return;
    }
    if std::env::args().nth(1).as_deref() == Some("timeout") {
        assert_eq!(unsafe { syscall(498) }, 0, "test-only syscall unavailable");
        println!("[T033-TIMEOUT-TRIGGER] armed=1");
        io::stdout().flush().unwrap();
        let err = Command::new("/usr/local/t033_exec_lifecycle").arg("after").exec();
        panic!("[T033-EXEC-FAIL] timeout exec returned: {err}");
    }
    if std::env::args().nth(1).as_deref() == Some("secondary") {
        pin(0);
        let _worker = std::thread::spawn(|| {
            pin(1);
            let start = Instant::now();
            while unsafe { sched_getcpu() } != 1 {
                assert!(start.elapsed() < Duration::from_secs(5));
                std::thread::sleep(Duration::from_millis(1));
            }
            println!("[T033-SECONDARY-TRIGGER] caller_cpu=1 leader_cpu=0");
            io::stdout().flush().unwrap();
            let err = Command::new("/usr/local/t033_exec_lifecycle").arg("after").exec();
            panic!("[T033-EXEC-FAIL] secondary exec returned: {err}");
        });
        loop { std::hint::spin_loop(); }
    }
    pin(0);
    let _worker = std::thread::spawn(|| {
        pin(1);
        let start = Instant::now();
        while unsafe { sched_getcpu() } != 1 {
            assert!(start.elapsed() < Duration::from_secs(5), "worker migration timeout");
            std::thread::sleep(Duration::from_millis(1));
        }
        READY.store(true, Ordering::SeqCst);
        loop { HEART.fetch_add(1, Ordering::SeqCst); std::hint::spin_loop(); }
    });
    let start = Instant::now();
    while !READY.load(Ordering::SeqCst) || HEART.load(Ordering::SeqCst) < 1000 {
        assert!(start.elapsed() < Duration::from_secs(10), "worker not active");
        std::thread::yield_now();
    }
    println!("[T033-EXEC-TRIGGER] leader_cpu=0 worker_cpu=1 heartbeat=1");
    io::stdout().flush().unwrap();
    let err = Command::new("/usr/local/t033_exec_lifecycle").arg("after").exec();
    panic!("[T033-EXEC-FAIL] exec returned: {err}");
}
