//! [T-156, RFC-0004] TEST 5040: los plazos absolutos sobre CLOCK_REALTIME
//! (`TIMER_ABSTIME`) siguen los saltos de la hora, como pide POSIX.
//!
//! Tres caminos, un mismo fenómeno: se arma el plazo para dentro de 5 s
//! (30 s en el sueño), se comprueba que no salta, root adelanta la hora
//! 10 s (60 s) y el plazo salta de inmediato. La hora se restaura siempre
//! antes del veredicto, también si algo falla (molde: TEST 4944 de
//! basics.rs). Antes de T-156 los tres convertían la hora absoluta a un
//! tick monótono al armar y el salto no les afectaba; el timerfd ni
//! siquiera restaba la época en la rama abstime.

use crate::*;
use core::sync::atomic::{AtomicU64, Ordering};

static ALRM_HITS: AtomicU64 = AtomicU64::new(0);

extern "C" fn t156_handler(_sig: u64) {
    ALRM_HITS.fetch_add(1, Ordering::SeqCst);
}

pub(crate) fn run() {
    use portix_rt::syscall as sc;

    const TIMER_ABSTIME: i32 = 1; // POSIX; el timerfd usa sc::TFD_TIMER_ABSTIME (1)
    const SIGUSR1: i32 = 10;

    let now_rt = || {
        let mut t = sc::Timespec::default();
        let _ = sc::sys_clock_gettime(0, &mut t);
        t
    };
    let plus_sec = |t: &sc::Timespec, sec: i64| sc::Timespec { tv_sec: t.tv_sec + sec, tv_nsec: t.tv_nsec };
    // Salto de reloj de `delta` segundos: devuelve (rc, objetivo de vuelta).
    // La vuelta se calcula desde la hora ya saltada menos el mismo delta,
    // así que restaura la hora original salvo el tiempo de reloj real que
    // haya pasado entre medias (como en TEST 4944).
    let jump = |delta: i64| {
        let before = now_rt();
        let target = plus_sec(&before, delta);
        let rc = sc::sys_clock_settime(0, &target);
        let after = now_rt();
        let back = plus_sec(&after, -delta);
        (rc, back)
    };
    let nap = |ms: i64| {
        let req = sc::Timespec { tv_sec: 0, tv_nsec: ms * 1_000_000 };
        let _ = sc::sys_nanosleep(&req, core::ptr::null_mut());
    };

    // ── A: timerfd abstime sobre CLOCK_REALTIME ──────────────────────────
    // bits: 1 crear, 2 armar, 4 saltó antes de tiempo, 8 salto, 16 no saltó
    // tras el salto, 32 read/expiraciones, 64 restaurar.
    let mut fa = 0i32;
    let fd = sc::sys_timerfd_create(0, 0);
    if fd < 0 {
        fa |= 1;
    }
    let fd32 = fd as i32;
    let spec_a = sc::ITimerSpec { it_interval: sc::Timespec::default(), it_value: plus_sec(&now_rt(), 5) };
    if sc::sys_timerfd_settime(fd32, sc::TFD_TIMER_ABSTIME, &spec_a, core::ptr::null_mut()) != 0 {
        fa |= 2;
    }
    let mut pfd = sc::PollFd { fd: fd32, events: sc::POLLIN, revents: 0 };
    if sc::sys_poll(&mut pfd, 1, 300) != 0 {
        fa |= 4;
    }
    let (jrc_a, back_a) = jump(10);
    if jrc_a != 0 {
        fa |= 8;
    }
    let mut pfd = sc::PollFd { fd: fd32, events: sc::POLLIN, revents: 0 };
    let late = sc::sys_poll(&mut pfd, 1, 2000);
    if !(late == 1 && pfd.revents & sc::POLLIN != 0) {
        fa |= 16;
    }
    let mut buf = [0u8; 8];
    let nr = sc::sys_read(fd32, buf.as_mut_ptr(), 8);
    if nr != 8 || u64::from_ne_bytes(buf) < 1 {
        fa |= 32;
    }
    if sc::sys_clock_settime(0, &back_a) != 0 {
        fa |= 64;
    }
    let _ = sc::sys_close(fd32);

    // ── B: timer_settime abstime sobre CLOCK_REALTIME → señal ───────────
    // bits: 1 crear, 2 armar, 4 señal antes de tiempo, 8 salto, 16 sin
    // señal tras el salto, 32 restaurar.
    let mut fb = 0i32;
    let act = sc::SigAction { sa_handler: t156_handler as *const () as usize, sa_flags: 0, sa_mask: 0 };
    let _ = sc::sys_sigaction(SIGUSR1, &act, core::ptr::null_mut());
    let mut sevp = [0u8; 20];
    sevp[8..12].copy_from_slice(&SIGUSR1.to_ne_bytes()); // sigev_signo; notify = SIGEV_SIGNAL (0)
    let mut tid: i32 = -1;
    if sc::sys_timer_create(0, sevp.as_ptr(), &mut tid) != 0 {
        fb |= 1;
    }
    let spec_b = sc::ITimerSpec { it_interval: sc::Timespec::default(), it_value: plus_sec(&now_rt(), 5) };
    if sc::sys_timer_settime(tid, TIMER_ABSTIME, &spec_b, core::ptr::null_mut()) != 0 {
        fb |= 2;
    }
    nap(300);
    if ALRM_HITS.load(Ordering::SeqCst) != 0 {
        fb |= 4;
    }
    let (jrc_b, back_b) = jump(10);
    if jrc_b != 0 {
        fb |= 8;
    }
    nap(500);
    if ALRM_HITS.load(Ordering::SeqCst) < 1 {
        fb |= 16;
    }
    let _ = sc::sys_timer_delete(tid);
    let dfl = sc::SigAction { sa_handler: sc::SIG_DFL, sa_flags: 0, sa_mask: 0 };
    let _ = sc::sys_sigaction(SIGUSR1, &dfl, core::ptr::null_mut());
    if sc::sys_clock_settime(0, &back_b) != 0 {
        fb |= 32;
    }

    // ── C: clock_nanosleep abstime sobre CLOCK_REALTIME ─────────────────
    // El hijo duerme hasta dentro de 30 s de pared; el padre salta +60 s y
    // el hijo debe volver enseguida (su plazo ya pasó en hora de pared).
    // bits: 1 pipe, 2 salto, 4 rc del hijo, 8 tardó demasiado, 16 no volvió
    // (matado), 32 restaurar.
    let mut fc = 0i32;
    let mut pr = [0i32; 2];
    if sc::sys_pipe(pr.as_mut_ptr()) != 0 {
        fc |= 1;
    }
    let deadline_c = plus_sec(&now_rt(), 30);
    let child = sc::sys_fork();
    if child == 0 {
        let _ = sc::sys_close(pr[0]);
        let mut m0 = sc::Timespec::default();
        let _ = sc::sys_clock_gettime(1, &mut m0);
        let rc = sc::sys_clock_nanosleep(0, TIMER_ABSTIME, &deadline_c, core::ptr::null_mut());
        let mut m1 = sc::Timespec::default();
        let _ = sc::sys_clock_gettime(1, &mut m1);
        let elapsed_ms = (m1.tv_sec - m0.tv_sec) * 1000 + (m1.tv_nsec - m0.tv_nsec) / 1_000_000;
        let mut out = [0u8; 16];
        out[0..8].copy_from_slice(&rc.to_ne_bytes());
        out[8..16].copy_from_slice(&elapsed_ms.to_ne_bytes());
        let _ = sc::sys_write(pr[1], out.as_ptr(), 16);
        sc::sys_exit(0);
    }
    let _ = sc::sys_close(pr[1]);
    nap(300); // que el hijo llegue a dormirse contra su plazo
    let (jrc_c, back_c) = jump(60);
    if jrc_c != 0 {
        fc |= 2;
    }
    let mut pfd = sc::PollFd { fd: pr[0], events: sc::POLLIN, revents: 0 };
    let ready = sc::sys_poll(&mut pfd, 1, 3000);
    let (mut crc, mut cel) = (-99i64, -99i64);
    if ready == 1 {
        let mut buf = [0u8; 16];
        if sc::sys_read(pr[0], buf.as_mut_ptr(), 16) == 16 {
            let mut a = [0u8; 8];
            a.copy_from_slice(&buf[0..8]);
            crc = i64::from_ne_bytes(a);
            a.copy_from_slice(&buf[8..16]);
            cel = i64::from_ne_bytes(a);
        }
    }
    if crc != 0 {
        fc |= 4;
    }
    if cel < 0 || cel >= 5000 {
        fc |= 8;
    }
    if ready != 1 {
        let _ = sc::sys_kill(child as i32, 9); // SIGKILL: que no duerma los 30 s
        fc |= 16;
    }
    if child > 0 {
        let mut st = 0i32;
        let _ = sc::sys_waitpid(child as i32, &mut st, 0);
    }
    if sc::sys_clock_settime(0, &back_c) != 0 {
        fc |= 32;
    }
    let _ = sc::sys_close(pr[0]);

    if fa == 0 && fb == 0 && fc == 0 {
        println!("[TEST 5040] los plazos absolutos sobre CLOCK_REALTIME siguen los saltos de la hora: timerfd y timer_settime a +5 s saltan al adelantar la hora +10 s (antes no), y clock_nanosleep a +30 s vuelve al adelantar +60 s; la hora se restaura siempre (T-156)");
    } else {
        println!(
            "[TEST 5040] FAIL: timerfd=0x{:x} (1 crear, 2 armar, 4 antes, 8 salto, 16 no salto, 32 leer, 64 restaurar) timer=0x{:x} (1 crear, 2 armar, 4 antes, 8 salto, 16 sin senal, 32 restaurar) nanosleep=0x{:x} (1 pipe, 2 salto, 4 rc hijo, 8 tardo, 16 no volvio, 32 restaurar) child_rc={} child_ms={}",
            fa, fb, fc, crc, cel
        );
    }
}
