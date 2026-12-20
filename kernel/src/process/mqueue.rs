//! Colas de mensajes POSIX.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

// Sin deuda de `// SAFETY:` (RFC-0024, regla 7; T-214): clippy vigila que siga así.
#![deny(clippy::undocumented_unsafe_blocks)]

use super::*;

// ── POSIX Message Queues ──────────────────────────────────────────────────
pub const MQ_MAX_QUEUES: usize = 16;
pub const MQ_MAX_MSG_COUNT: usize = 16;
pub const MQ_MAX_MSG_SIZE: usize = 256;

#[derive(Copy, Clone)]
pub struct MqMessage {
    pub len: usize,
    pub prio: u32,
    pub data: [u8; MQ_MAX_MSG_SIZE],
}

#[derive(Copy, Clone)]
pub struct PosixMqQueue {
    pub in_use: bool,
    pub ref_count: usize,
    pub name: [u8; 64],
    pub name_len: usize,
    pub flags: i64,
    pub maxmsg: i64,
    pub msgsize: i64,
    pub curmsgs: usize,
    pub messages: [MqMessage; MQ_MAX_MSG_COUNT],
}

impl PosixMqQueue {
    pub const fn empty() -> Self {
        Self {
            in_use: false,
            ref_count: 0,
            name: [0u8; 64],
            name_len: 0,
            flags: 0,
            maxmsg: 10,
            msgsize: 128,
            curmsgs: 0,
            messages: [MqMessage { len: 0, prio: 0, data: [0u8; MQ_MAX_MSG_SIZE] }; MQ_MAX_MSG_COUNT],
        }
    }
}

pub struct PosixMqTable {
    pub queues: [PosixMqQueue; MQ_MAX_QUEUES],
}

pub static POSIX_MQ_TABLE: Spinlock<PosixMqTable> = Spinlock::new(PosixMqTable {
    queues: [PosixMqQueue::empty(); MQ_MAX_QUEUES],
});

pub fn mq_retain(id: u32) {
    let mut table = POSIX_MQ_TABLE.lock();
    if let Some(q) = table.queues.get_mut(id as usize) {
        if q.in_use {
            q.ref_count += 1;
        }
    }
}

pub fn mq_close(id: u32) {
    let mut table = POSIX_MQ_TABLE.lock();
    if let Some(q) = table.queues.get_mut(id as usize) {
        if q.in_use {
            if q.ref_count > 1 {
                q.ref_count -= 1;
            } else {
                q.ref_count = 0;
            }
        }
    }
}
