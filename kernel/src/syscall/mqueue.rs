//! Colas de mensajes POSIX (`mq_*`).
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

pub(super) fn sys_mq_open(name_ptr: usize, oflag: i32, _mode: u32, _attr_ptr: usize) -> i32 {
    if name_ptr == 0 || !verify_user_string(name_ptr, 64) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let name = match read_user_path_raw(name_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    if !name.starts_with('/') || name == "/" || name.len() > 63 {
        return -22; // -EINVAL
    }

    let mut table = process::POSIX_MQ_TABLE.lock();
    let mut found_idx: Option<usize> = None;
    for (i, q) in table.queues.iter().enumerate() {
        if q.in_use && q.name_len == name.len() && &q.name[..name.len()] == name.as_bytes() {
            found_idx = Some(i);
            break;
        }
    }

    let is_create = (oflag & 0x40) != 0; // O_CREAT
    let is_excl = (oflag & 0x80) != 0;   // O_EXCL

    let target_idx = match found_idx {
        Some(_) if is_create && is_excl => return -17, // -EEXIST
        Some(idx) => idx,
        None => {
            if !is_create {
                return -2; // -ENOENT
            }
            let mut free_slot = None;
            for (i, q) in table.queues.iter().enumerate() {
                if !q.in_use {
                    free_slot = Some(i);
                    break;
                }
            }
            let slot = match free_slot {
                Some(s) => s,
                None => return -24, // -EMFILE
            };
            let q = &mut table.queues[slot];
            q.in_use = true;
            q.ref_count = 1;
            q.name_len = name.len();
            q.name[..name.len()].copy_from_slice(name.as_bytes());
            q.flags = oflag as i64;
            q.maxmsg = 10;
            q.msgsize = 128;
            q.curmsgs = 0;
            slot
        }
    };

    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    match process::fd_alloc(proc, process::FdEntry::new(process::FdType::Mq(target_idx as u32))) {
        Some(fd) => fd as i32,
        None => -24,
    }
}

pub(super) fn sys_mq_unlink(name_ptr: usize) -> i32 {
    if name_ptr == 0 || !verify_user_string(name_ptr, 64) {
        return -14; // -EFAULT
    }
    let mut buf = [0u8; 256];
    let name = match read_user_path_raw(name_ptr, &mut buf) {
        Some(s) => s,
        None => return -14,
    };
    let mut table = process::POSIX_MQ_TABLE.lock();
    for q in table.queues.iter_mut() {
        if q.in_use && q.name_len == name.len() && &q.name[..name.len()] == name.as_bytes() {
            q.in_use = false;
            return 0;
        }
    }
    -2 // -ENOENT
}

pub(super) fn sys_mq_timedsend(mqdes: i32, msg_ptr: usize, msg_len: usize, msg_prio: u32, _abs_timeout_ptr: usize) -> i32 {
    if mqdes < 0 || mqdes as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let q_id = match process::fd_get(proc, mqdes as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Mq(id) => id,
            _ => return -9,
        },
        None => return -9,
    };
    let mut table = process::POSIX_MQ_TABLE.lock();
    let q = match table.queues.get_mut(q_id as usize) {
        Some(q) if q.in_use => q,
        _ => return -9,
    };
    if msg_len > q.msgsize as usize {
        return -90; // -EMSGSIZE
    }
    if msg_ptr == 0 || !verify_user_buffer(msg_ptr, msg_len) {
        return -14; // -EFAULT
    }
    if q.curmsgs >= q.maxmsg as usize {
        return -11; // -EAGAIN
    }

    let mut msg_buf = [0u8; 256];
    if paging::copy_from_user(&mut msg_buf[..msg_len], msg_ptr, msg_len).is_err() {
        return -14;
    }

    let slot = q.curmsgs;
    q.messages[slot] = process::MqMessage {
        len: msg_len,
        prio: msg_prio,
        data: msg_buf,
    };
    q.curmsgs += 1;

    for i in (1..q.curmsgs).rev() {
        if q.messages[i].prio > q.messages[i - 1].prio {
            q.messages.swap(i, i - 1);
        }
    }
    0
}

pub(super) fn sys_mq_timedreceive(mqdes: i32, msg_ptr: usize, msg_len: usize, msg_prio_ptr: usize, _abs_timeout_ptr: usize) -> i32 {
    if mqdes < 0 || mqdes as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let q_id = match process::fd_get(proc, mqdes as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Mq(id) => id,
            _ => return -9,
        },
        None => return -9,
    };
    let mut table = process::POSIX_MQ_TABLE.lock();
    let q = match table.queues.get_mut(q_id as usize) {
        Some(q) if q.in_use => q,
        _ => return -9,
    };
    if msg_len < q.msgsize as usize {
        return -90; // -EMSGSIZE
    }
    if msg_ptr == 0 || !verify_user_buffer(msg_ptr, msg_len) {
        return -14; // -EFAULT
    }
    if q.curmsgs == 0 {
        return -11; // -EAGAIN
    }

    let msg = q.messages[0];
    for i in 1..q.curmsgs {
        q.messages[i - 1] = q.messages[i];
    }
    q.curmsgs -= 1;

    if paging::copy_to_user(msg_ptr, &msg.data[..msg.len]).is_err() {
        return -14;
    }
    if msg_prio_ptr != 0 && verify_user_buffer(msg_prio_ptr, 4) {
        let _ = paging::copy_to_user(msg_prio_ptr, &msg.prio.to_ne_bytes());
    }
    msg.len as i32
}

pub(super) fn sys_mq_notify(mqdes: i32, _sevp_ptr: usize) -> i32 {
    if mqdes < 0 || mqdes as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    match process::fd_get(proc, mqdes as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Mq(_) => 0,
            _ => -9,
        },
        None => -9,
    }
}

pub(super) fn sys_mq_getsetattr(mqdes: i32, newattr_ptr: usize, oldattr_ptr: usize) -> i32 {
    if mqdes < 0 || mqdes as usize >= process::MAX_FDS {
        return -9; // -EBADF
    }
    let proc = match process::current_process() {
        Some(p) => p,
        None => return -9,
    };
    let q_id = match process::fd_get(proc, mqdes as usize) {
        Some(e) => match e.fd_type {
            process::FdType::Mq(id) => id,
            _ => return -9,
        },
        None => return -9,
    };
    let mut table = process::POSIX_MQ_TABLE.lock();
    let q = match table.queues.get_mut(q_id as usize) {
        Some(q) if q.in_use => q,
        _ => return -9,
    };

    if oldattr_ptr != 0 {
        if !verify_user_buffer(oldattr_ptr, 64) {
            return -14; // -EFAULT
        }
        let old = [q.flags as i64, q.maxmsg as i64, q.msgsize as i64, q.curmsgs as i64, 0i64, 0i64, 0i64, 0i64];
        let bytes = crate::mem::plain::as_bytes(&old);
        if paging::copy_to_user(oldattr_ptr, bytes).is_err() {
            return -14;
        }
    }
    if newattr_ptr != 0 {
        if !verify_user_buffer(newattr_ptr, 64) {
            return -14; // -EFAULT
        }
        let mut nbuf = [0u8; 64];
        if paging::copy_from_user(&mut nbuf, newattr_ptr, 64).is_err() {
            return -14;
        }
        let new_flags = i64::from_ne_bytes(nbuf[0..8].try_into().unwrap_or_default());
        q.flags = new_flags;
    }
    0
}
