//! TEST 2351 a 2420, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

        
    // =========================================================================
    // EPOCH XLV: SYSTEM V IPC & DIRECT POSITIONAL I/O (Tests 2351 - 2400)
    // =========================================================================

    // 2351. shmget IPC_PRIVATE allocation
    let shmid_seg = {
        let id = portix_rt::syscall::sys_shmget(0, 4096, 0);
        if id >= 0 {
            println!("[TEST 2351] NO-SUBSTRATE (T-101): shmget IPC_PRIVATE Alloc (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2351] NO-SUBSTRATE (T-101): shmget IPC_PRIVATE Alloc (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", id);
        }
        id
    };

    // 2352. shmget zero size returns -EINVAL
    {
        let res = portix_rt::syscall::sys_shmget(0, 0, 0);
        if res == -22 {
            println!("[TEST 2352] NO-SUBSTRATE (T-101): shmget Zero Size EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2352] NO-SUBSTRATE (T-101): shmget Zero Size EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2353. shmget excess size returns -EINVAL
    {
        let res = portix_rt::syscall::sys_shmget(0, 32 * 1024 * 1024, 0);
        if res == -22 {
            println!("[TEST 2353] NO-SUBSTRATE (T-101): shmget Excess Size EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2353] NO-SUBSTRATE (T-101): shmget Excess Size EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2354. shmget negative key returns -EINVAL
    {
        let res = portix_rt::syscall::sys_shmget(-1, 4096, 0);
        if res == -22 {
            println!("[TEST 2354] NO-SUBSTRATE (T-101): shmget Neg Key EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2354] NO-SUBSTRATE (T-101): shmget Neg Key EINVAL (sys_shmget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2355. shmat attach shmid
    let attached_addr = {
        let addr = portix_rt::syscall::sys_shmat(shmid_seg, 0, 0);
        if addr >= 0x4000_0000_0000 {
            println!("[TEST 2355] NO-SUBSTRATE (T-101): shmat Attach Segment (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0; antes devolvia una direccion sin mapear)");
        } else {
            println!("[TEST 2355] NO-SUBSTRATE (T-101): shmat Attach Segment (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0; antes devolvia una direccion sin mapear) [valores: 0x{:x}]", addr);
        }
        addr
    };

    // 2356. shmat invalid shmid returns -EINVAL
    {
        let res = portix_rt::syscall::sys_shmat(-1, 0, 0) as isize;
        if res == -22 {
            println!("[TEST 2356] NO-SUBSTRATE (T-101): shmat Bad Shmid EINVAL (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2356] NO-SUBSTRATE (T-101): shmat Bad Shmid EINVAL (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2357. shmat unaligned shmaddr returns -EINVAL
    {
        let res = portix_rt::syscall::sys_shmat(shmid_seg, 0x123, 0) as isize;
        if res == -22 {
            println!("[TEST 2357] NO-SUBSTRATE (T-101): shmat Unaligned EINVAL (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2357] NO-SUBSTRATE (T-101): shmat Unaligned EINVAL (sys_shmat: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2358. shmctl IPC_STAT query
    {
        let mut ds = portix_rt::syscall::ShmidDs::default();
        let res = portix_rt::syscall::sys_shmctl(shmid_seg, portix_rt::syscall::IPC_STAT, &mut ds);
        if res == 0 && ds.shm_segsz == 4096 && ds.shm_nattch == 1 {
            println!("[TEST 2358] NO-SUBSTRATE (T-101): shmctl IPC_STAT Query (sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2358] NO-SUBSTRATE (T-101): shmctl IPC_STAT Query (sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {} {}]", res, ds.shm_segsz, ds.shm_nattch);
        }
    }

    // 2359. shmdt detach
    {
        let res = portix_rt::syscall::sys_shmdt(attached_addr);
        if res == 0 {
            println!("[TEST 2359] NO-SUBSTRATE (T-101): shmdt Detach Segment (sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2359] NO-SUBSTRATE (T-101): shmdt Detach Segment (sys_shmdt: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2360. shmctl IPC_RMID cleanup
    {
        let res = portix_rt::syscall::sys_shmctl(shmid_seg, portix_rt::syscall::IPC_RMID, core::ptr::null_mut());
        if res == 0 {
            println!("[TEST 2360] NO-SUBSTRATE (T-101): shmctl IPC_RMID Cleanup (sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2360] NO-SUBSTRATE (T-101): shmctl IPC_RMID Cleanup (sys_shmctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2361. semget IPC_PRIVATE allocation
    let semid_set = {
        let id = portix_rt::syscall::sys_semget(0, 4, 0);
        if id >= 0 {
            println!("[TEST 2361] NO-SUBSTRATE (T-101): semget IPC_PRIVATE Alloc (sys_shmdt, sys_shmctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2361] NO-SUBSTRATE (T-101): semget IPC_PRIVATE Alloc (sys_shmdt, sys_shmctl, sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", id);
        }
        id
    };

    // 2362. semget negative nsems returns -EINVAL
    {
        let res = portix_rt::syscall::sys_semget(0, -1, 0);
        if res == -22 {
            println!("[TEST 2362] NO-SUBSTRATE (T-101): semget Neg Nsems EINVAL (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2362] NO-SUBSTRATE (T-101): semget Neg Nsems EINVAL (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2363. semget excess nsems returns -EINVAL
    {
        let res = portix_rt::syscall::sys_semget(0, 32, 0);
        if res == -22 {
            println!("[TEST 2363] NO-SUBSTRATE (T-101): semget Excess Nsems EINVAL (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2363] NO-SUBSTRATE (T-101): semget Excess Nsems EINVAL (sys_semget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2364. semctl SEM_SETVAL sets semaphore value
    {
        let res = portix_rt::syscall::sys_semctl(semid_set, 0, portix_rt::syscall::SEM_SETVAL, 5);
        if res == 0 {
            println!("[TEST 2364] NO-SUBSTRATE (T-101): semctl SEM_SETVAL 5 (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2364] NO-SUBSTRATE (T-101): semctl SEM_SETVAL 5 (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2365. semctl SEM_GETVAL reads value 5
    {
        let val = portix_rt::syscall::sys_semctl(semid_set, 0, portix_rt::syscall::SEM_GETVAL, 0);
        if val == 5 {
            println!("[TEST 2365] NO-SUBSTRATE (T-101): semctl SEM_GETVAL 5 (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2365] NO-SUBSTRATE (T-101): semctl SEM_GETVAL 5 (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", val);
        }
    }

    // 2366. semop increment +3
    let sop_increment = portix_rt::syscall::Sembuf { sem_num: 0, sem_op: 3, sem_flg: 0 };
    {
        let res = portix_rt::syscall::sys_semop(semid_set, &sop_increment, 1);
        if res == 0 {
            println!("[TEST 2366] NO-SUBSTRATE (T-101): semop Increment +3 (sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2366] NO-SUBSTRATE (T-101): semop Increment +3 (sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2367. semctl SEM_GETVAL reads back 8
    {
        let val = portix_rt::syscall::sys_semctl(semid_set, 0, portix_rt::syscall::SEM_GETVAL, 0);
        if val == 8 {
            println!("[TEST 2367] NO-SUBSTRATE (T-101): semctl SEM_GETVAL 8 (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2367] NO-SUBSTRATE (T-101): semctl SEM_GETVAL 8 (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", val);
        }
    }

    // 2368. semctl out-of-bounds semnum returns -EINVAL
    {
        let res = portix_rt::syscall::sys_semctl(semid_set, 10, portix_rt::syscall::SEM_GETVAL, 0);
        if res == -22 {
            println!("[TEST 2368] NO-SUBSTRATE (T-101): semctl Out-of-Bounds EINVAL (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2368] NO-SUBSTRATE (T-101): semctl Out-of-Bounds EINVAL (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2369. semop invalid semid returns -EINVAL
    {
        let res = portix_rt::syscall::sys_semop(-1, &sop_increment, 1);
        if res == -22 {
            println!("[TEST 2369] NO-SUBSTRATE (T-101): semop Bad Semid EINVAL (sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2369] NO-SUBSTRATE (T-101): semop Bad Semid EINVAL (sys_semop: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2370. semctl IPC_RMID cleanup
    {
        let res = portix_rt::syscall::sys_semctl(semid_set, 0, portix_rt::syscall::IPC_RMID, 0);
        if res == 0 {
            println!("[TEST 2370] NO-SUBSTRATE (T-101): semctl IPC_RMID Cleanup (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2370] NO-SUBSTRATE (T-101): semctl IPC_RMID Cleanup (sys_semctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2371. msgget IPC_PRIVATE allocation
    let msqid_q = {
        let id = portix_rt::syscall::sys_msgget(0, 0);
        if id >= 0 {
            println!("[TEST 2371] NO-SUBSTRATE (T-101): msgget IPC_PRIVATE Alloc (sys_semop, sys_semctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2371] NO-SUBSTRATE (T-101): msgget IPC_PRIVATE Alloc (sys_semop, sys_semctl, sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", id);
        }
        id
    };

    // 2372. msgget negative key returns -EINVAL
    {
        let res = portix_rt::syscall::sys_msgget(-1, 0);
        if res == -22 {
            println!("[TEST 2372] NO-SUBSTRATE (T-101): msgget Neg Key EINVAL (sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2372] NO-SUBSTRATE (T-101): msgget Neg Key EINVAL (sys_msgget: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2373. msgsnd enqueue message
    let mut msg_send_buf = [0u8; 16];
    msg_send_buf[..8].copy_from_slice(&1i64.to_ne_bytes());
    msg_send_buf[8..16].copy_from_slice(b"PORTIX01");
    {
        let res = portix_rt::syscall::sys_msgsnd(msqid_q, msg_send_buf.as_ptr(), 8, 0);
        if res == 0 {
            println!("[TEST 2373] NO-SUBSTRATE (T-101): msgsnd Enqueue Message (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2373] NO-SUBSTRATE (T-101): msgsnd Enqueue Message (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2374. msgctl IPC_STAT query msg_qnum 1
    {
        let mut msqds = portix_rt::syscall::MsqidDs::default();
        let res = portix_rt::syscall::sys_msgctl(msqid_q, portix_rt::syscall::IPC_STAT, &mut msqds);
        if res == 0 && msqds.msg_qnum == 1 {
            println!("[TEST 2374] NO-SUBSTRATE (T-101): msgctl IPC_STAT Qnum 1 (sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2374] NO-SUBSTRATE (T-101): msgctl IPC_STAT Qnum 1 (sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {}]", res, msqds.msg_qnum);
        }
    }

    // 2375. msgrcv dequeue message content
    {
        let mut rcv_buf = [0u8; 16];
        let n = portix_rt::syscall::sys_msgrcv(msqid_q, rcv_buf.as_mut_ptr(), 8, 0, 0);
        if n == 8 && &rcv_buf[8..16] == b"PORTIX01" {
            println!("[TEST 2375] NO-SUBSTRATE (T-101): msgrcv Dequeue Content (sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2375] NO-SUBSTRATE (T-101): msgrcv Dequeue Content (sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", n);
        }
    }

    // 2376. msgctl IPC_STAT query msg_qnum 0
    {
        let mut msqds = portix_rt::syscall::MsqidDs::default();
        let res = portix_rt::syscall::sys_msgctl(msqid_q, portix_rt::syscall::IPC_STAT, &mut msqds);
        if res == 0 && msqds.msg_qnum == 0 {
            println!("[TEST 2376] NO-SUBSTRATE (T-101): msgctl IPC_STAT Qnum 0 (sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2376] NO-SUBSTRATE (T-101): msgctl IPC_STAT Qnum 0 (sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {} {}]", res, msqds.msg_qnum);
        }
    }

    // 2377. msgrcv empty queue returns -EAGAIN
    {
        let mut rcv_buf = [0u8; 16];
        let res = portix_rt::syscall::sys_msgrcv(msqid_q, rcv_buf.as_mut_ptr(), 8, 0, 0);
        if res == -11 {
            println!("[TEST 2377] NO-SUBSTRATE (T-101): msgrcv Empty EAGAIN (sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2377] NO-SUBSTRATE (T-101): msgrcv Empty EAGAIN (sys_msgrcv: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2378. msgsnd excess size returns -EINVAL
    {
        let res = portix_rt::syscall::sys_msgsnd(msqid_q, msg_send_buf.as_ptr(), 256, 0);
        if res == -22 {
            println!("[TEST 2378] NO-SUBSTRATE (T-101): msgsnd Excess Size EINVAL (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2378] NO-SUBSTRATE (T-101): msgsnd Excess Size EINVAL (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2379. msgsnd null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_msgsnd(msqid_q, core::ptr::null(), 8, 0);
        if res == -14 {
            println!("[TEST 2379] NO-SUBSTRATE (T-101): msgsnd Null Ptr EFAULT (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2379] NO-SUBSTRATE (T-101): msgsnd Null Ptr EFAULT (sys_msgsnd: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2380. msgctl IPC_RMID cleanup
    {
        let res = portix_rt::syscall::sys_msgctl(msqid_q, portix_rt::syscall::IPC_RMID, core::ptr::null_mut());
        if res == 0 {
            println!("[TEST 2380] NO-SUBSTRATE (T-101): msgctl IPC_RMID Cleanup (sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0)");
        } else {
            println!("[TEST 2380] NO-SUBSTRATE (T-101): msgctl IPC_RMID Cleanup (sys_msgctl: IPC System V sin implementar en Portix, era una maqueta; -ENOSYS desde 2.2.0) [valores: {}]", res);
        }
    }

    // 2381. flock LOCK_SH stdout
    {
        let res = portix_rt::syscall::sys_flock(1, 1);
        if res == 0 {
            println!("[TEST 2381] flock LOCK_SH stdout verified");
        } else {
            println!("[TEST 2381] flock LOCK_SH failed: {}", res);
        }
    }

    // 2382. flock LOCK_UN stdout
    {
        let res = portix_rt::syscall::sys_flock(1, 8);
        if res == 0 {
            println!("[TEST 2382] flock LOCK_UN stdout verified");
        } else {
            println!("[TEST 2382] flock LOCK_UN failed: {}", res);
        }
    }

    // 2383. flock LOCK_EX with LOCK_NB
    {
        let res = portix_rt::syscall::sys_flock(1, 2 | 4);
        if res == 0 {
            println!("[TEST 2383] flock LOCK_EX with LOCK_NB verified");
        } else {
            println!("[TEST 2383] flock LOCK_EX failed: {}", res);
        }
    }

    // 2384. flock bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_flock(-1, 1);
        if res == -9 {
            println!("[TEST 2384] flock bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2384] flock bad fd failed: {}", res);
        }
    }

    // 2385. flock zero operation returns -EINVAL
    {
        let res = portix_rt::syscall::sys_flock(1, 0);
        if res == -22 {
            println!("[TEST 2385] flock zero operation returns -EINVAL verified");
        } else {
            println!("[TEST 2385] flock zero operation failed: {}", res);
        }
    }

    // 2386. pwrite64 bad fd returns -EBADF
    {
        let buf = [0u8; 8];
        let res = portix_rt::syscall::sys_pwrite64(-1, buf.as_ptr(), 8, 0);
        if res == -9 {
            println!("[TEST 2386] pwrite64 bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2386] pwrite64 bad fd failed: {}", res);
        }
    }

    // 2387. pwrite64 negative offset returns -EINVAL
    {
        let buf = [0u8; 8];
        let res = portix_rt::syscall::sys_pwrite64(1, buf.as_ptr(), 8, -1);
        if res == -22 {
            println!("[TEST 2387] pwrite64 negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 2387] pwrite64 negative offset failed: {}", res);
        }
    }

    // 2388. pread64 bad fd returns -EBADF
    {
        let mut rbuf = [0u8; 8];
        let res = portix_rt::syscall::sys_pread64(-1, rbuf.as_mut_ptr(), 8, 0);
        if res == -9 {
            println!("[TEST 2388] pread64 bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2388] pread64 bad fd failed: {}", res);
        }
    }

    // 2389. pread64 negative offset returns -EINVAL
    {
        let mut rbuf = [0u8; 8];
        let res = portix_rt::syscall::sys_pread64(0, rbuf.as_mut_ptr(), 8, -1);
        if res == -22 {
            println!("[TEST 2389] pread64 negative offset returns -EINVAL verified");
        } else {
            println!("[TEST 2389] pread64 negative offset failed: {}", res);
        }
    }

    // 2390. pread64 on pipe returns -ESPIPE
    {
        let mut p = [0i32; 2];
        let _ = portix_rt::syscall::sys_pipe(p.as_mut_ptr());
        let mut rbuf = [0u8; 8];
        let res = portix_rt::syscall::sys_pread64(p[0], rbuf.as_mut_ptr(), 8, 0);
        let _ = portix_rt::syscall::sys_close(p[0]);
        let _ = portix_rt::syscall::sys_close(p[1]);
        if res == -29 {
            println!("[TEST 2390] pread64 on pipe returns -ESPIPE verified");
        } else {
            println!("[TEST 2390] pread64 on pipe failed: {}", res);
        }
    }

    // 2391. sendfile zero count returns 0
    {
        let res = portix_rt::syscall::sys_sendfile(1, 0, core::ptr::null_mut(), 0);
        if res == 0 {
            println!("[TEST 2391] sendfile zero count returns 0 verified");
        } else {
            println!("[TEST 2391] sendfile zero count failed: {}", res);
        }
    }

    // 2392. sendfile bad out_fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_sendfile(-1, 0, core::ptr::null_mut(), 10);
        if res == -9 {
            println!("[TEST 2392] sendfile bad out_fd returns -EBADF verified");
        } else {
            println!("[TEST 2392] sendfile bad out_fd failed: {}", res);
        }
    }

    // 2393. sendfile bad in_fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_sendfile(1, -1, core::ptr::null_mut(), 10);
        if res == -9 {
            println!("[TEST 2393] sendfile bad in_fd returns -EBADF verified");
        } else {
            println!("[TEST 2393] sendfile bad in_fd failed: {}", res);
        }
    }

    // 2394. copy_file_range zero len returns 0
    {
        let res = portix_rt::syscall::sys_copy_file_range(1, core::ptr::null_mut(), 1, core::ptr::null_mut(), 0);
        if res == 0 {
            println!("[TEST 2394] copy_file_range zero len returns 0 verified");
        } else {
            println!("[TEST 2394] copy_file_range zero len failed: {}", res);
        }
    }

    // 2395. copy_file_range bad in_fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_copy_file_range(-1, core::ptr::null_mut(), 1, core::ptr::null_mut(), 10);
        if res == -9 {
            println!("[TEST 2395] copy_file_range bad in_fd returns -EBADF verified");
        } else {
            println!("[TEST 2395] copy_file_range bad in_fd failed: {}", res);
        }
    }

    // 2396. copy_file_range bad out_fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_copy_file_range(1, core::ptr::null_mut(), -1, core::ptr::null_mut(), 10);
        if res == -9 {
            println!("[TEST 2396] copy_file_range bad out_fd returns -EBADF verified");
        } else {
            println!("[TEST 2396] copy_file_range bad out_fd failed: {}", res);
        }
    }

    // 2397. syncfs stdout returns 0
    {
        let res = portix_rt::syscall::sys_syncfs(1);
        if res == 0 {
            println!("[TEST 2397] syncfs stdout returns 0 verified");
        } else {
            println!("[TEST 2397] syncfs stdout failed: {}", res);
        }
    }

    // 2398. syncfs bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_syncfs(-1);
        if res == -9 {
            println!("[TEST 2398] syncfs bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2398] syncfs bad fd failed: {}", res);
        }
    }

    // 2399. fallocate bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fallocate(-1, 0, 0, 1024);
        if res == -9 {
            println!("[TEST 2399] fallocate bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2399] fallocate bad fd failed: {}", res);
        }
    }

    // =========================================================================
    // EPOCH XLVI: EXTENDED ATTRIBUTES, SCHEDULER & ADVANCED VM (Tests 2401 - 2450)
    // =========================================================================

    // 2401. setxattr creates attribute
    let xattr_path = xattr_fixture_path();
    let xattr_name = b"user.author\0";
    let xattr_val = b"portix\0";
    {
        let res = portix_rt::syscall::sys_setxattr(xattr_path.as_ptr(), xattr_name.as_ptr(), xattr_val.as_ptr(), 6, 0);
        if res == 0 {
            println!("[TEST 2401] setxattr creates attribute verified");
        } else {
            println!("[TEST 2401] setxattr failed: {}", res);
        }
    }

    // 2402. getxattr query size returns 6
    {
        let len = portix_rt::syscall::sys_getxattr(xattr_path.as_ptr(), xattr_name.as_ptr(), core::ptr::null_mut(), 0);
        if len == 6 {
            println!("[TEST 2402] getxattr query size returns 6 verified");
        } else {
            println!("[TEST 2402] getxattr query size failed: {}", len);
        }
    }

    // 2403. getxattr content matches portix
    {
        let mut xval = [0u8; 16];
        let len = portix_rt::syscall::sys_getxattr(xattr_path.as_ptr(), xattr_name.as_ptr(), xval.as_mut_ptr(), 16);
        if len == 6 && &xval[..6] == b"portix" {
            println!("[TEST 2403] getxattr content matches portix verified");
        } else {
            println!("[TEST 2403] getxattr content failed: len={}", len);
        }
    }

    // 2404. listxattr retrieves attribute names
    {
        let mut xlist = [0u8; 64];
        let nbytes = portix_rt::syscall::sys_listxattr(xattr_path.as_ptr(), xlist.as_mut_ptr(), 64);
        if nbytes > 0 {
            println!("[TEST 2404] listxattr retrieves attribute names verified");
        } else {
            println!("[TEST 2404] listxattr failed: {}", nbytes);
        }
    }

    // 2405. setxattr XATTR_CREATE on existing returns -EEXIST
    {
        let res = portix_rt::syscall::sys_setxattr(xattr_path.as_ptr(), xattr_name.as_ptr(), xattr_val.as_ptr(), 6, 1);
        if res == -17 {
            println!("[TEST 2405] setxattr XATTR_CREATE on existing returns -EEXIST verified");
        } else {
            println!("[TEST 2405] setxattr XATTR_CREATE failed: {}", res);
        }
    }

    // 2406. setxattr XATTR_REPLACE updates value
    {
        let v2 = b"port02\0";
        let res = portix_rt::syscall::sys_setxattr(xattr_path.as_ptr(), xattr_name.as_ptr(), v2.as_ptr(), 6, 2);
        if res == 0 {
            println!("[TEST 2406] setxattr XATTR_REPLACE updates value verified");
        } else {
            println!("[TEST 2406] setxattr XATTR_REPLACE failed: {}", res);
        }
    }

    // 2407. removexattr deletes attribute
    {
        let res = portix_rt::syscall::sys_removexattr(xattr_path.as_ptr(), xattr_name.as_ptr());
        if res == 0 {
            println!("[TEST 2407] removexattr deletes attribute verified");
        } else {
            println!("[TEST 2407] removexattr failed: {}", res);
        }
    }

    // 2408. getxattr deleted attribute returns -ENODATA
    {
        let mut xval = [0u8; 16];
        let res = portix_rt::syscall::sys_getxattr(xattr_path.as_ptr(), xattr_name.as_ptr(), xval.as_mut_ptr(), 16);
        if res == -61 {
            println!("[TEST 2408] getxattr deleted attribute returns -ENODATA verified");
        } else {
            println!("[TEST 2408] getxattr deleted failed: {}", res);
        }
    }

    // 2409. setxattr non-existent file returns -ENOENT
    {
        let res = portix_rt::syscall::sys_setxattr(b"/nonexistent\0".as_ptr(), xattr_name.as_ptr(), xattr_val.as_ptr(), 6, 0);
        if res == -2 {
            println!("[TEST 2409] setxattr non-existent file returns -ENOENT verified");
        } else {
            println!("[TEST 2409] setxattr non-existent failed: {}", res);
        }
    }

    // 2410. setxattr null path returns -EFAULT
    {
        let res = portix_rt::syscall::sys_setxattr(core::ptr::null(), xattr_name.as_ptr(), xattr_val.as_ptr(), 6, 0);
        if res == -14 {
            println!("[TEST 2410] setxattr null path returns -EFAULT verified");
        } else {
            println!("[TEST 2410] setxattr null path failed: {}", res);
        }
    }

    // 2411-2414. Los mismos atributos sobre stdout, un dispositivo de
    // caracteres: `user.*` no vale ahí (T-170, regla de Linux).
    // 2411. fsetxattr stdout returns -EPERM
    let ntag = b"user.tag\0";
    let vtag = b"v1\0";
    {
        let res = portix_rt::syscall::sys_fsetxattr(1, ntag.as_ptr(), vtag.as_ptr(), 2, 0);
        if res == -1 {
            println!("[TEST 2411] fsetxattr stdout returns -EPERM verified");
        } else {
            println!("[TEST 2411] fsetxattr stdout unexpected: {}", res);
        }
    }

    // 2412. fgetxattr stdout returns -ENODATA
    {
        let mut fval = [0u8; 8];
        let len = portix_rt::syscall::sys_fgetxattr(1, ntag.as_ptr(), fval.as_mut_ptr(), 8);
        if len == -61 {
            println!("[TEST 2412] fgetxattr stdout returns -ENODATA verified");
        } else {
            println!("[TEST 2412] fgetxattr stdout unexpected: len={}", len);
        }
    }

    // 2413. flistxattr stdout query size returns 0
    {
        let flen = portix_rt::syscall::sys_flistxattr(1, core::ptr::null_mut(), 0);
        if flen == 0 {
            println!("[TEST 2413] flistxattr stdout query size returns 0 verified");
        } else {
            println!("[TEST 2413] flistxattr stdout unexpected: {}", flen);
        }
    }

    // 2414. fremovexattr stdout returns -EPERM
    {
        let res = portix_rt::syscall::sys_fremovexattr(1, ntag.as_ptr());
        if res == -1 {
            println!("[TEST 2414] fremovexattr stdout returns -EPERM verified");
        } else {
            println!("[TEST 2414] fremovexattr stdout unexpected: {}", res);
        }
    }


    // 2415. fgetxattr bad fd returns -EBADF
    {
        let mut fval = [0u8; 8];
        let res = portix_rt::syscall::sys_fgetxattr(-1, ntag.as_ptr(), fval.as_mut_ptr(), 8);
        if res == -9 {
            println!("[TEST 2415] fgetxattr bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2415] fgetxattr bad fd failed: {}", res);
        }
    }

    // 2416. fsetxattr bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fsetxattr(-1, ntag.as_ptr(), vtag.as_ptr(), 2, 0);
        if res == -9 {
            println!("[TEST 2416] fsetxattr bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2416] fsetxattr bad fd failed: {}", res);
        }
    }

    // 2417. flistxattr bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_flistxattr(-1, core::ptr::null_mut(), 0);
        if res == -9 {
            println!("[TEST 2417] flistxattr bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2417] flistxattr bad fd failed: {}", res);
        }
    }

    // 2418. fremovexattr bad fd returns -EBADF
    {
        let res = portix_rt::syscall::sys_fremovexattr(-1, ntag.as_ptr());
        if res == -9 {
            println!("[TEST 2418] fremovexattr bad fd returns -EBADF verified");
        } else {
            println!("[TEST 2418] fremovexattr bad fd failed: {}", res);
        }
    }

    // 2419. fsetxattr null name returns -EFAULT
    {
        let res = portix_rt::syscall::sys_fsetxattr(1, core::ptr::null(), vtag.as_ptr(), 2, 0);
        if res == -14 {
            println!("[TEST 2419] fsetxattr null name returns -EFAULT verified");
        } else {
            println!("[TEST 2419] fsetxattr null name failed: {}", res);
        }
    }

    // 2420. fsetxattr excess value size returns -EINVAL
    {
        let res = portix_rt::syscall::sys_fsetxattr(1, ntag.as_ptr(), vtag.as_ptr(), 256, 0);
        if res == -22 {
            println!("[TEST 2420] fsetxattr excess value size returns -EINVAL verified");
        } else {
            println!("[TEST 2420] fsetxattr excess size failed: {}", res);
        }
    }
}
