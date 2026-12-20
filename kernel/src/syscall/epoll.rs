//! epoll: crear, controlar y esperar.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_epoll_create1(flags: i32) -> i64 {
    const VALID_FLAGS: i32 = 0x80000; // EPOLL_CLOEXEC
    if (flags & !VALID_FLAGS) != 0 {
        return -22; // -EINVAL
    }
    let id = match process::epoll_alloc(flags as u32) {
        Some(i) => i,
        None => return -24, // -EMFILE
    };
    let proc = match process::current_process() {
        Some(p) => p,
        None => {
            process::epoll_close(id);
            return -24;
        }
    };
    let cloexec = (flags & 0x80000) != 0;
    let mut entry = process::FdEntry::new(process::FdType::Epoll(id));
    entry.flags = if cloexec { 1 } else { 0 };

    match process::fd_alloc(proc, entry) {
        Some(fd) => fd as i64,
        None => {
            process::epoll_close(id);
            -24 // -EMFILE
        }
    }
}

pub(super) fn sys_epoll_ctl(epfd: i32, op: i32, fd: i32, event_ptr: usize) -> i64 {
    let mut event = process::EpollEvent::default();
    if op != EPOLL_CTL_DEL {
        if !verify_user_buffer(event_ptr, core::mem::size_of::<process::EpollEvent>()) {
            return -14;
        }
        let ev_bytes = crate::mem::plain::as_bytes_mut(&mut event);
        if paging::copy_from_user(ev_bytes, event_ptr, ev_bytes.len()).is_err() {
            return -14;
        }
    }
    epoll_ctl_impl(epfd, op, fd, event)
}

// [T-006] Linux x86-64 empaqueta epoll_event a 12 bytes (events + data),
// mientras que la ABI nativa conserva repr(C) y 16 bytes.
pub(super) fn sys_linux_epoll_ctl(epfd: i32, op: i32, fd: i32, event_ptr: usize) -> i64 {
    let mut event = process::EpollEvent::default();
    if op != EPOLL_CTL_DEL {
        if !verify_user_buffer(event_ptr, 12) { return -14; }
        let mut raw = [0u8; 12];
        if paging::copy_from_user(&mut raw, event_ptr, 12).is_err() { return -14; }
        event.events = u32::from_ne_bytes([raw[0], raw[1], raw[2], raw[3]]);
        event.data = u64::from_ne_bytes([
            raw[4], raw[5], raw[6], raw[7], raw[8], raw[9], raw[10], raw[11],
        ]);
    }
    epoll_ctl_impl(epfd, op, fd, event)
}

fn epoll_ctl_impl(epfd: i32, op: i32, fd: i32, event: process::EpollEvent) -> i64 {
    if epfd < 0 || epfd as usize >= process::MAX_FDS { return -9; }
    if fd < 0 || fd as usize >= process::MAX_FDS { return -9; }
    if epfd == fd { return -22; }

    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };

    let ep_id = match process::fd_get(proc, epfd as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Epoll(id) => id,
            _ => return -22,
        },
        None => return -9,
    };

    if process::fd_get(proc, fd as usize).is_none() {
        return -9;
    }

    let mut table = process::EPOLL_TABLE.lock();
    let inst = match table.instances.get_mut(ep_id as usize) {
        Some(i) if i.in_use => i,
        _ => return -9,
    };

    match op {
        EPOLL_CTL_ADD => {
            for w in inst.watches.iter() {
                if w.in_use && w.fd == fd {
                    return -17; // -EEXIST
                }
            }
            for w in inst.watches.iter_mut() {
                if !w.in_use {
                    w.fd = fd;
                    w.event = event;
                    w.in_use = true;
                    return 0;
                }
            }
            -28 // -ENOSPC
        }
        EPOLL_CTL_DEL => {
            for w in inst.watches.iter_mut() {
                if w.in_use && w.fd == fd {
                    w.in_use = false;
                    w.fd = -1;
                    return 0;
                }
            }
            -2 // -ENOENT
        }
        EPOLL_CTL_MOD => {
            for w in inst.watches.iter_mut() {
                if w.in_use && w.fd == fd {
                    w.event = event;
                    return 0;
                }
            }
            -2 // -ENOENT
        }
        _ => -22, // -EINVAL
    }
}

pub(super) fn sys_epoll_wait(epfd: i32, events_ptr: usize, maxevents: i32, timeout: i32) -> i64 {
    if maxevents <= 0 { return -22; }
    let required_size = (maxevents as usize).saturating_mul(core::mem::size_of::<process::EpollEvent>());
    if !verify_user_buffer(events_ptr, required_size) { return -14; }
    let mut events = [process::EpollEvent::default(); 16];
    let capacity = (maxevents as usize).min(events.len());
    let count = epoll_wait_impl(epfd, &mut events[..capacity], timeout);
    if count <= 0 { return count; }
    let slice = crate::mem::plain::slice_as_bytes(&events[..count as usize]);
    if paging::copy_to_user(events_ptr, slice).is_err() { return -14; }
    count
}

pub(super) fn sys_linux_epoll_wait(epfd: i32, events_ptr: usize, maxevents: i32, timeout: i32) -> i64 {
    if maxevents <= 0 { return -22; }
    let required_size = (maxevents as usize).saturating_mul(12);
    if !verify_user_buffer(events_ptr, required_size) { return -14; }
    let mut events = [process::EpollEvent::default(); 16];
    let capacity = (maxevents as usize).min(events.len());
    let count = epoll_wait_impl(epfd, &mut events[..capacity], timeout);
    if count <= 0 { return count; }
    let mut packed = [0u8; 16 * 12];
    for (idx, event) in events[..count as usize].iter().enumerate() {
        let base = idx * 12;
        packed[base..base + 4].copy_from_slice(&event.events.to_ne_bytes());
        packed[base + 4..base + 12].copy_from_slice(&event.data.to_ne_bytes());
    }
    let bytes_to_copy = count as usize * 12;
    if paging::copy_to_user(events_ptr, &packed[..bytes_to_copy]).is_err() { return -14; }
    count
}

fn epoll_wait_impl(epfd: i32, events_out: &mut [process::EpollEvent], timeout: i32) -> i64 {
    if epfd < 0 || epfd as usize >= process::MAX_FDS { return -9; }
    let maxevents = events_out.len() as i32;
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };

    let ep_id = match process::fd_get(proc, epfd as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Epoll(id) => id,
            _ => return -22,
        },
        None => return -9,
    };

    // [2.2.0] El plazo antes que el tick de inicio: si entre los dos pasa un
    // tick, la espera sólo se alarga (nunca vence antes de lo pedido).
    let wait_ticks = if timeout > 0 { crate::time::pit::ticks_relativos((timeout as u64) * 1_000_000) } else { 0 };
    let start_tick = crate::time::pit::ticks();

    loop {
        let mut ready_count = 0usize;
        let mut ready_events = [process::EpollEvent::default(); 16];

        {
            let table = process::EPOLL_TABLE.lock();
            let inst = match table.instances.get(ep_id as usize) {
                Some(i) if i.in_use => i,
                _ => return -9,
            };

            for w in inst.watches.iter() {
                if !w.in_use { continue; }
                let p_status = check_fd_poll(proc, w.fd, w.event.events as i16);
                let revents = (p_status & (w.event.events as i16)) | (p_status & (POLLERR | POLLHUP));
                if revents != 0 {
                    if ready_count < (maxevents as usize).min(ready_events.len()) {
                        ready_events[ready_count] = process::EpollEvent {
                            events: revents as u32,
                            _pad0: 0,
                            data: w.event.data,
                        };
                        ready_count += 1;
                    }
                }
            }
        }

        if ready_count > 0 || timeout == 0 {
            if ready_count > 0 {
                events_out[..ready_count].copy_from_slice(&ready_events[..ready_count]);
            }
            return ready_count as i64;
        }

        if timeout > 0 && crate::time::pit::ticks().wrapping_sub(start_tick) >= wait_ticks {
            return 0;
        }

        // [FIX EXIT-DEADLOCK-3] POSIX: una señal entregable (p. ej. el SIGCHLD
        // de un hijo que acaba de morir) interrumpe la espera con EINTR. Sin
        // esto, un padre (cmake/libuv) en epoll_wait no volvía a usuario, no
        // corría su manejador y el self-pipe de despertar nunca se llenaba:
        // lost wakeup total aunque los ticks siguieran re-chequeando.
        if process::signals::signal_interrupts() {
            return -4;
        }

        // [FIX EXIT-DEADLOCK-3] Aparcar en `Blocked` (convención de las esperas
        // con despertar por evento): un wake clásico (`Blocked -> Ready`, p. ej.
        // el SIGCHLD de un hijo zombie) rescata al durmiente aunque el bucle no
        // llegue a re-chequear; además lo hace reclamable desde otra CPU.
        //
        // Park with a one-tick deadline instead of `sleep_until == 0`:
        // `wake_blocked` (the per-tick sweep) only revives Blocked processes
        // whose deadline expired, so a waiter parked with no deadline that
        // loses the CPU here is never rescheduled: pipe/sockpair data, closes
        // and EOFs do not target generic epoll waiters, and the watched fds
        // would never be re-scanned (this is the ninja/CMake AUTOMOC hang).
        // The one-tick deadline makes the sweep revive the waiter every tick
        // so the loop re-scans the fds with level-triggered semantics; an
        // explicit wake (SIGCHLD, futex) only makes it faster.
        // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
        // que nadie más mueve ni libera mientras corre (ver `current_raw`).
        unsafe {
            let cur = process::current_raw();
            if !cur.is_null() {
                (*cur).state = process::ProcessState::Blocked;
                (*cur).sleep_until = crate::time::pit::ticks().wrapping_add(1);
            }
        }
        crate::process::scheduler::wait_hlt_preemptible();
        // SAFETY: `current_raw` da null (comprobado) o la ranura del proceso en curso de esta CPU,
        // que nadie más mueve ni libera mientras corre (ver `current_raw`).
        unsafe {
            let cur = process::current_raw();
            if !cur.is_null() {
                (*cur).sleep_until = 0;
                (*cur).state = process::ProcessState::Running;
            }
        }
    }
}

pub(super) fn sys_epoll_pwait(epfd: i32, events_ptr: usize, maxevents: i32, timeout: i32, sigmask_ptr: usize) -> i64 {
    let _ = sigmask_ptr;
    sys_epoll_wait(epfd, events_ptr, maxevents, timeout) as i64
}

pub(super) fn sys_epoll_pwait2(epfd: i32, events_ptr: usize, maxevents: i32, tmo_ts_ptr: usize, sigmask_ptr: usize) -> i64 {
    let _ = sigmask_ptr;
    let timeout_ms = if tmo_ts_ptr != 0 {
        if !verify_user_buffer(tmo_ts_ptr, core::mem::size_of::<Timespec>()) {
            return -14;
        }
        let mut ts = Timespec { tv_sec: 0, tv_nsec: 0 };
        let ts_bytes = crate::mem::plain::as_bytes_mut(&mut ts);
        if paging::copy_from_user(ts_bytes, tmo_ts_ptr, ts_bytes.len()).is_err() {
            return -14;
        }
        if ts.tv_nsec < 0 || ts.tv_nsec >= 1_000_000_000 || ts.tv_sec < 0 {
            return -22;
        }
        (ts.tv_sec * 1000) + ((ts.tv_nsec + 999_999) / 1_000_000)
    } else {
        -1
    };
    sys_epoll_wait(epfd, events_ptr, maxevents, timeout_ms as i32) as i64
}
