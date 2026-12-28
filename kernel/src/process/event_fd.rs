//! Descriptores de eventos: eventfd, epoll, timerfd y signalfd.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

pub const MAX_EVENTFDS: usize = 16;

#[derive(Copy, Clone)]
pub struct EventFdEntry {
    pub val: u64,
    pub flags: u32,
    pub in_use: bool,
    pub ref_count: usize,
}

pub struct EventFdTable {
    pub fds: [EventFdEntry; MAX_EVENTFDS],
}

pub static EVENTFD_TABLE: Spinlock<EventFdTable> = Spinlock::new(EventFdTable {
    fds: [EventFdEntry { val: 0, flags: 0, in_use: false, ref_count: 0 }; MAX_EVENTFDS],
});

pub fn eventfd_alloc(initval: u64, flags: u32) -> Option<u32> {
    let mut table = EVENTFD_TABLE.lock();
    for (i, ef) in table.fds.iter_mut().enumerate() {
        if !ef.in_use {
            ef.val = initval;
            ef.flags = flags;
            ef.in_use = true;
            ef.ref_count = 1;
            return Some(i as u32);
        }
    }
    None
}

pub fn eventfd_retain(id: u32) {
    let mut table = EVENTFD_TABLE.lock();
    if let Some(ef) = table.fds.get_mut(id as usize) {
        if ef.in_use {
            ef.ref_count += 1;
        }
    }
}

pub fn eventfd_close(id: u32) {
    let mut table = EVENTFD_TABLE.lock();
    if let Some(ef) = table.fds.get_mut(id as usize) {
        if ef.in_use {
            if ef.ref_count > 1 {
                ef.ref_count -= 1;
            } else {
                ef.in_use = false;
                ef.ref_count = 0;
                ef.val = 0;
            }
        }
    }
}

pub const MAX_EPOLLS: usize = 16;
pub const MAX_EPOLL_WATCHES: usize = 16;

crate::mem::plain::plain_struct! {
    #[repr(C)]
    #[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
    pub struct EpollEvent {
        pub events: u32,
        // [T-224] Relleno explícito (el que antes ponía el compilador): `Plain` no admite huecos.
        pub _pad0: u32,
        pub data: u64,
    }
}

#[derive(Copy, Clone)]
pub struct EpollWatch {
    pub fd: i32,
    pub event: EpollEvent,
    pub in_use: bool,
}

#[derive(Copy, Clone)]
pub struct EpollInstance {
    pub watches: [EpollWatch; MAX_EPOLL_WATCHES],
    pub flags: u32,
    pub in_use: bool,
    pub ref_count: usize,
}

pub struct EpollTable {
    pub instances: [EpollInstance; MAX_EPOLLS],
}

pub static EPOLL_TABLE: Spinlock<EpollTable> = Spinlock::new(EpollTable {
    instances: [EpollInstance {
        watches: [EpollWatch { fd: -1, event: EpollEvent { events: 0, _pad0: 0, data: 0 }, in_use: false }; MAX_EPOLL_WATCHES],
        flags: 0,
        in_use: false,
        ref_count: 0,
    }; MAX_EPOLLS],
});

pub fn epoll_alloc(flags: u32) -> Option<u32> {
    let mut table = EPOLL_TABLE.lock();
    for (i, inst) in table.instances.iter_mut().enumerate() {
        if !inst.in_use {
            inst.flags = flags;
            inst.in_use = true;
            inst.ref_count = 1;
            for w in inst.watches.iter_mut() {
                w.in_use = false;
                w.fd = -1;
                w.event = EpollEvent { events: 0, _pad0: 0, data: 0 };
            }
            return Some(i as u32);
        }
    }
    None
}

pub fn epoll_retain(id: u32) {
    let mut table = EPOLL_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            inst.ref_count += 1;
        }
    }
}

pub fn epoll_close(id: u32) {
    let mut table = EPOLL_TABLE.lock();
    if let Some(inst) = table.instances.get_mut(id as usize) {
        if inst.in_use {
            if inst.ref_count > 1 {
                inst.ref_count -= 1;
            } else {
                inst.in_use = false;
                inst.ref_count = 0;
                for w in inst.watches.iter_mut() {
                    w.in_use = false;
                    w.fd = -1;
                }
            }
        }
    }
}

// ── TimerFd subsystem ──────────────────────────────────────────────────
pub const MAX_TIMERFDS: usize = 16;

#[derive(Copy, Clone)]
pub struct TimerFdEntry {
    pub clock_id: i32,
    pub flags: i32,
    pub interval_ticks: u64,
    pub expire_ticks: u64,
    /// [T-156] Armado a hora absoluta sobre CLOCK_REALTIME: `expire_ticks`
    /// se desplaza con los saltos de la hora (barrido del planificador).
    pub abstime_realtime: bool,
    /// [T-156] Base de época (`EPOCH_NS`) de la última corrección por salto
    /// de la hora.
    pub abstime_epoch: i64,
    pub expirations: u64,
    pub in_use: bool,
    pub ref_count: usize,
}

pub struct TimerFdTable {
    pub fds: [TimerFdEntry; MAX_TIMERFDS],
}

pub static TIMERFD_TABLE: Spinlock<TimerFdTable> = Spinlock::new(TimerFdTable {
    fds: [TimerFdEntry {
        clock_id: 0,
        flags: 0,
        interval_ticks: 0,
        expire_ticks: 0,
        abstime_realtime: false,
        abstime_epoch: 0,
        expirations: 0,
        in_use: false,
        ref_count: 0,
    }; MAX_TIMERFDS],
});

pub fn timerfd_alloc(clock_id: i32, flags: i32) -> Option<u32> {
    let mut table = TIMERFD_TABLE.lock();
    for (i, tf) in table.fds.iter_mut().enumerate() {
        if !tf.in_use {
            tf.clock_id = clock_id;
            tf.flags = flags;
            tf.interval_ticks = 0;
            tf.expire_ticks = 0;
            tf.abstime_realtime = false; // [T-156]
            tf.abstime_epoch = 0;
            tf.expirations = 0;
            tf.in_use = true;
            tf.ref_count = 1;
            return Some(i as u32);
        }
    }
    None
}

pub fn timerfd_retain(id: u32) {
    let mut table = TIMERFD_TABLE.lock();
    if let Some(tf) = table.fds.get_mut(id as usize) {
        if tf.in_use {
            tf.ref_count += 1;
        }
    }
}

pub fn timerfd_close(id: u32) {
    let mut table = TIMERFD_TABLE.lock();
    if let Some(tf) = table.fds.get_mut(id as usize) {
        if tf.in_use {
            if tf.ref_count > 1 {
                tf.ref_count -= 1;
            } else {
                tf.in_use = false;
                tf.ref_count = 0;
                tf.abstime_realtime = false; // [T-156]
                tf.abstime_epoch = 0;
                tf.expire_ticks = 0;
                tf.expirations = 0;
            }
        }
    }
}

// ── SignalFd subsystem ─────────────────────────────────────────────────
pub const MAX_SIGNALFDS: usize = 16;

#[derive(Copy, Clone)]
pub struct SignalFdEntry {
    pub mask: u64,
    pub flags: i32,
    pub in_use: bool,
    pub ref_count: usize,
}

pub struct SignalFdTable {
    pub fds: [SignalFdEntry; MAX_SIGNALFDS],
}

pub static SIGNALFD_TABLE: Spinlock<SignalFdTable> = Spinlock::new(SignalFdTable {
    fds: [SignalFdEntry { mask: 0, flags: 0, in_use: false, ref_count: 0 }; MAX_SIGNALFDS],
});

pub fn signalfd_alloc(mask: u64, flags: i32) -> Option<u32> {
    let mut table = SIGNALFD_TABLE.lock();
    for (i, sf) in table.fds.iter_mut().enumerate() {
        if !sf.in_use {
            sf.mask = mask;
            sf.flags = flags;
            sf.in_use = true;
            sf.ref_count = 1;
            return Some(i as u32);
        }
    }
    None
}

pub fn signalfd_retain(id: u32) {
    let mut table = SIGNALFD_TABLE.lock();
    if let Some(sf) = table.fds.get_mut(id as usize) {
        if sf.in_use {
            sf.ref_count += 1;
        }
    }
}

pub fn signalfd_close(id: u32) {
    let mut table = SIGNALFD_TABLE.lock();
    if let Some(sf) = table.fds.get_mut(id as usize) {
        if sf.in_use {
            if sf.ref_count > 1 {
                sf.ref_count -= 1;
            } else {
                sf.in_use = false;
                sf.ref_count = 0;
                sf.mask = 0;
            }
        }
    }
}
