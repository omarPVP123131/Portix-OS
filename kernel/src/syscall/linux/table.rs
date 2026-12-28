//! Tabla de traducción: número de Linux → implementación de Portix (`linux_syscall_match`).
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

#[inline(always)]
pub(in crate::syscall) fn linux_syscall_match(
    num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64,
    current_rsp: u64,
) -> SyscallResult {
    match num {
        0 => { // sys_read(fd, buf, count)
            let (res, sw) = sys_read_reiniciable(a1 as i32, a2 as usize, a3 as usize, current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(0, sw) } else { SyscallResult(res as u64, sw) }
        }
        1 => { // sys_write(fd, buf, count)
            SyscallResult(sys_write(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        2 => { // sys_open(filename, flags, mode)
            SyscallResult(sys_open(a1 as usize, a2 as u32, a3 as u32) as u64, 0)
        }
        3 => { // sys_close(fd)
            SyscallResult(sys_close(a1 as i32) as u64, 0)
        }
        4 => { // sys_stat(filename, statbuf)
            SyscallResult(sys_stat(a1 as usize, a2 as usize) as u64, 0)
        }
        5 => { // sys_fstat(fd, statbuf)
            SyscallResult(sys_fstat(a1 as i32, a2 as usize) as u64, 0)
        }
        6 => { // [CICLO 49 / T1] sys_lstat(path, statbuf): lo usa `ls -l` de busybox (musl)
            SyscallResult(sys_lstat(a1 as usize, a2 as usize) as u64, 0)
        }
        103 => { // [2.2.0] syslog(type, buf, len): `dmesg` de busybox/util-linux (klogctl)
            SyscallResult(syslog::sys_syslog(a1 as i32, a2 as usize, a3 as i32) as u64, 0)
        }
        329 => { // [2.2.0] pkey_mprotect(addr, len, prot, pkey): sin PKU, sólo -1/0 (pkeys.rs)
            SyscallResult(pkeys::sys_pkey_mprotect(a1 as usize, a2 as usize, a3 as i32, a4 as i32) as u64, 0)
        }
        330 => { // [2.2.0] pkey_alloc(flags, access_rights): -ENOSPC sin PKU
            SyscallResult(pkeys::sys_pkey_alloc(a1, a2) as u64, 0)
        }
        310 => { // [2.2.0] process_vm_readv(pid, lvec, liovcnt, rvec, riovcnt, flags): copia real (vm_remoto.rs)
            SyscallResult(remote_vm::process_vm_rw(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize, saved_r9_from_rsp(current_rsp), false) as u64, 0)
        }
        311 => { // [2.2.0] process_vm_writev
            SyscallResult(remote_vm::process_vm_rw(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize, saved_r9_from_rsp(current_rsp), true) as u64, 0)
        }
        161 => { // [2.2.0] chroot(path): raíz por proceso (raiz.rs)
            SyscallResult(root::sys_chroot(a1 as usize) as u64, 0)
        }
        331 => { // [2.2.0] pkey_free(pkey)
            SyscallResult(pkeys::sys_pkey_free(a1 as i32) as u64, 0)
        }
        332 => { // [CICLO 49 / T1] sys_statx(dirfd, path, flags, mask, buf)
            SyscallResult(sys_statx(a1 as i32, a2 as usize, a3 as i32, a4 as u32, a5 as usize) as u64, 0)
        }
        7 => { // sys_poll(fds, nfds, timeout)
            SyscallResult(sys_poll(a1 as usize, a2 as usize, a3 as i32) as u64, 0)
        }
        8 => { // sys_lseek(fd, offset, whence)
            SyscallResult(sys_lseek(a1 as i32, a2 as i64, a3 as i32) as u64, 0)
        }
        9 => { // sys_mmap(addr, len, prot, flags, fd, offset)
            // [CICLO 50 / T1b] el 6.º argumento (offset de fichero) viaja en r9.
            let a6 = saved_r9_from_rsp(current_rsp);
            SyscallResult(sys_mmap(a1 as usize, a2 as usize, a3 as u32, a4 as u32, a5 as i32, a6 as i64) as u64, 0)
        }
        10 => { // sys_mprotect
            SyscallResult(sys_mprotect(a1 as usize, a2 as usize, a3 as i32) as u64, 0)
        }
        11 => { // sys_munmap(addr, len)
            SyscallResult(sys_munmap(a1 as usize, a2 as usize) as u64, 0)
        }
        12 => { // sys_brk(brk)
            SyscallResult(sys_brk(a1 as usize) as u64, 0)
        }
        13 => { // Linux rt_sigaction: handler, flags, restorer, mask (32 B)
            SyscallResult(sys_linux_rt_sigaction(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0)
        }
        14 => { // Linux rt_sigprocmask: sigset_t del kernel tiene 8 bytes
            SyscallResult(sys_linux_rt_sigprocmask(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0)
        }
        15 => { // Linux rt_sigreturn no recibe argumentos; usa RSP de usuario
            sys_rt_sigreturn(0, current_rsp)
        }
        16 => { // sys_ioctl
            SyscallResult(sys_ioctl(a1 as i32, a2 as u64, a3 as usize) as u64, 0)
        }
        23 => { // Linux select: timeval y fd_sets mutables
            SyscallResult(sys_select(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize) as u64, 0)
        }
        17 => { // sys_pread64
            SyscallResult(sys_pread64(a1 as i32, a2 as usize, a3 as usize, a4 as i64) as u64, 0)
        }
        18 => { // sys_pwrite64
            SyscallResult(sys_pwrite64(a1 as i32, a2 as usize, a3 as usize, a4 as i64) as u64, 0)
        }
        19 => { // sys_readv(fd, iov, iovcnt) [T-003] musl fread() grande (gas) lo usa
            let (n, new_rsp) = sys_readv(a1 as i32, a2 as usize, a3 as i32, current_rsp);
            SyscallResult(n as u64, new_rsp)
        }
        20 => { // sys_writev(fd, iov, iovcnt)
            SyscallResult(sys_writev(a1 as i32, a2 as usize, a3 as i32) as u64, 0)
        }
        95 => { // sys_umask(mask) [T-003] gcc al crear temporales
            SyscallResult(crate::process::set_current_umask(a1 as u32) as u64, 0)
        }
        201 => { // sys_time(tloc) [T-004] glibc sin vDSO: time(NULL)
            let seg = crate::time::rtc::now_epoch() as u64; // RTC CMOS real
            if a1 != 0 {
                if !verify_user_buffer(a1 as usize, 8) { return SyscallResult((-14i64) as u64, 0); }
                if paging::copy_to_user(a1 as usize, &seg.to_le_bytes()).is_err() { return SyscallResult((-14i64) as u64, 0); }
            }
            SyscallResult(seg, 0)
        }
        98 => { // sys_getrusage(who, usage) [T-003] gcc/collect2 lo piden al terminar
            SyscallResult(sys_getrusage(a1 as i32, a2 as usize) as u64, 0)
        }
        21 => { // sys_access(filename, mode)
            SyscallResult(sys_access(a1 as usize, a2 as i32) as u64, 0)
        }
        26 => { // sys_msync(addr, len, flags)
            SyscallResult(sys_msync(a1 as usize, a2 as usize, a3 as i32) as u64, 0)
        }
        22 => { // sys_pipe(fildes)
            SyscallResult(sys_pipe(a1 as usize) as u64, 0)
        }
        24 => { // sys_sched_yield
            SyscallResult(0, sys_yield_switch(current_rsp))
        }
        39 => { // sys_getpid
            SyscallResult(sys_getpid(), 0)
        }
        41 => { // sys_socket
            SyscallResult(sys_socket(a1 as i32, a2 as i32, a3 as i32) as u64, 0)
        }
        42 => { // sys_connect
            SyscallResult(sys_connect(a1 as i32, a2 as usize, a3 as u32) as u64, 0)
        }
        43 => { // sys_accept
            SyscallResult(sys_accept(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        44 => { // sys_sendto
            SyscallResult(sys_sendto(a1 as i32, a2 as usize, a3 as usize, a4 as i32, a5 as usize, 16) as u64, 0)
        }
        45 => { // sys_recvfrom
            SyscallResult(sys_recvfrom(a1 as i32, a2 as usize, a3 as usize, a4 as i32, a5 as usize, 0) as u64, 0)
        }
        46 => { // [T-006] sys_sendmsg: mensajes Wayland y SCM_RIGHTS
            SyscallResult(sys_sendmsg(a1 as i32, a2 as usize, a3 as i32) as u64, 0)
        }
        47 => { // [T-006] sys_recvmsg: eventos Wayland y descriptores recibidos
            SyscallResult(sys_recvmsg(a1 as i32, a2 as usize, a3 as i32) as u64, 0)
        }
        49 => { // sys_bind
            SyscallResult(sys_bind(a1 as i32, a2 as usize, a3 as u32) as u64, 0)
        }
        50 => { // sys_listen
            SyscallResult(sys_listen(a1 as i32, a2 as i32) as u64, 0)
        }
        52 => { // [T-004] sys_getpeername: bash lo llama sobre stdin para saber si es un socket
            SyscallResult(sys_getpeername(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        54 => { // [b191] sys_setsockopt: la JVM (suite 71) lo pedía y recibía ENOSYS; misma firma que la nativa
            SyscallResult(sys_setsockopt(a1 as i32, a2 as i32, a3 as i32, a4 as usize, a5 as u32) as u64, 0)
        }
        55 => { // [b191] sys_getsockopt
            SyscallResult(sys_getsockopt(a1 as i32, a2 as i32, a3 as i32, a4 as usize, a5 as usize) as u64, 0)
        }
        53 => { // [T-038] sys_socketpair(domain, type, protocol, sv): la capa Linux NO la tenía
                // (sólo existía con el número 105 del dialecto nativo), así que cualquier binario
                // de distro recibía ENOSYS. Devuelve 0 y dos descriptores en sv[0], sv[1].
            SyscallResult(sys_socketpair(a1 as i32, a2 as i32, a3 as i32, a4 as usize) as u64, 0)
        }
        111 => { // [T-004] sys_getpgrp: bash (control de trabajos) = getpgid(0)
            SyscallResult(match crate::process::get_pgid(0) { Some(pgid) => pgid, None => (-3i64) as u64 }, 0)
        }
        51 => { // sys_getsockname
            SyscallResult(sys_getsockname(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        56 => { // sys_clone
            SyscallResult(sys_clone(a1, a2 as usize, a3 as usize, a4 as usize, a5 as usize, current_rsp) as u64, 0)
        }
        57 => { // sys_fork
            SyscallResult(sys_fork(current_rsp) as u64, 0)
        }
        59 => { // sys_execve
            sys_execve(a1 as usize, a2 as usize, a3 as usize, current_rsp)
        }
        60 => { // sys_exit: termina SOLO el hilo llamador (T-005)
            sys_exit_thread(a1 as usize, current_rsp)
        }
        231 => { // sys_exit_group: termina todos los hilos del proceso
            sys_exit_group(a1 as usize)
        }
        61 => { // sys_wait4(pid, status, options, rusage)
            let (res, sw) = sys_wait4(a1 as i64, a2 as usize, a3 as u32, a4 as usize, current_rsp);
            // [FRENTE C-4] Reinicio transparente (semantica ERESTARTSYS de Linux).
            if res == SYSCALL_RESTART { SyscallResult(61, sw) } else { SyscallResult(res as u64, sw) }
        }
        234 => { // [T-005] sys_tgkill(tgid, tid, sig): tid debe pertenecer al grupo tgid
            let ok = match process::process_by_pid(a2) { Some(t) => t.tgid == a1 || t.pid == a1, None => false };
            if !ok { SyscallResult((-3i64) as u64, 0) } else { SyscallResult(sys_kill(a2, a3 as i32) as u64, 0) }
        }
        200 => { // [T-004] sys_tkill(tid, sig)
            SyscallResult(sys_kill(a1, a2 as i32) as u64, 0)
        }
        221 => { // [T-004] sys_fadvise64(fd, offset, len, advice): consejo de caché; coreutils sort/cat lo emiten
            if a1 as i32 >= 0 && process::current_process().and_then(|p| process::fd_get(p, a1 as usize)).is_some() { SyscallResult(0, 0) } else { SyscallResult((-9i64) as u64, 0) }
        }
        62 => { // sys_kill
            SyscallResult(sys_kill(a1, a2 as i32) as u64, 0)
        }
        63 => { // sys_uname
            SyscallResult(sys_uname(a1 as usize) as u64, 0)
        }
        72 => { // sys_fcntl
            SyscallResult(sys_fcntl(a1 as i32, a2 as i32, a3 as usize) as u64, 0)
        }
        79 => { // sys_getcwd
            SyscallResult(sys_getcwd(a1 as usize, a2 as usize) as u64, 0)
        }
        81 => { // [T-004] sys_fchdir: find(1) de findutils lo usa para descender
            SyscallResult(sys_fchdir(a1 as i32) as u64, 0)
        }
        137 => { // [T-004] sys_statfs(path, buf): struct statfs de 120 B con datos reales del FS
            SyscallResult(sys_statfs_linux(a1 as usize, a2 as usize) as u64, 0)
        }
        138 => { // [T-004] sys_fstatfs(fd, buf)
            SyscallResult(sys_fstatfs_linux(a1 as i32, a2 as usize) as u64, 0)
        }
        80 => { // sys_chdir
            SyscallResult(sys_chdir(a1 as usize) as u64, 0)
        }
        83 => { // sys_mkdir
            SyscallResult(sys_mkdir(a1 as usize, a2 as u32) as u64, 0)
        }
        84 => { // sys_rmdir
            SyscallResult(sys_rmdir(a1 as usize) as u64, 0)
        }
        87 => { // sys_unlink
            SyscallResult(sys_unlink(a1 as usize) as u64, 0)
        }
        280 => { // [CICLO 49 / T1] sys_utimensat(dirfd, path, times, flags): `touch` de busybox
            SyscallResult(sys_utimensat(a1 as i32, a2 as usize, a3 as usize, a4 as i32) as u64, 0)
        }
        88 => { // sys_symlink
            SyscallResult(sys_symlink(a1 as usize, a2 as usize) as u64, 0)
        }
        89 => { // sys_readlink
            SyscallResult(sys_readlink(a1 as usize, a2 as usize, a3 as usize) as u64, 0)
        }
        96 => { // sys_gettimeofday
            SyscallResult(sys_gettimeofday(a1 as usize, a2 as usize) as u64, 0)
        }
        99 => { // sys_sysinfo
            SyscallResult(sys_sysinfo(a1 as usize) as u64, 0)
        }
        101 => { // sys_ptrace
            SyscallResult(sys_ptrace(a1 as i64, a2 as i64, a3 as usize, a4 as usize) as u64, 0)
        }
        102 => { // sys_getuid
            SyscallResult(crate::process::current_uid() as u64, 0)
        }
        104 => { // sys_getgid
            SyscallResult(crate::process::current_gid() as u64, 0)
        }
        105 => { // sys_setuid [T-152]
            SyscallResult(identity::sys_setuid(a1 as u32) as u64, 0)
        }
        106 => { // sys_setgid [T-152]
            SyscallResult(identity::sys_setgid(a1 as u32) as u64, 0)
        }
        107 => { // sys_geteuid
            SyscallResult(crate::process::current_euid() as u64, 0)
        }
        108 => { // sys_getegid
            SyscallResult(crate::process::current_egid() as u64, 0)
        }
        110 => { // sys_getppid
            SyscallResult(sys_getppid(), 0)
        }
        127 => { // Linux rt_sigpending(set, sigsetsize)
            SyscallResult(sys_linux_rt_sigpending(a1 as usize, a2 as usize) as u64, 0)
        }
        128 => { // Linux rt_sigtimedwait(set, info, timeout, sigsetsize)
            SyscallResult(sys_rt_sigtimedwait(a1 as usize, a2 as usize, a3 as usize, a4 as usize, true) as u64, 0)
        }
        130 => { // sys_rt_sigsuspend(mask, sigsetsize)
            let (res, sw) = sys_rt_sigsuspend(a1 as usize, a2 as usize, current_rsp, true);
            if res == SYSCALL_RESTART { SyscallResult(130, sw) } else { SyscallResult(res as u64, sw) }
        }
        131 => { // sys_sigaltstack
            SyscallResult(sys_sigaltstack(a1 as usize, a2 as usize) as u64, 0)
        }
        157 => { // sys_prctl
            SyscallResult(sys_prctl(a1 as i32, a2 as u64, a3 as u64, a4 as u64, a5 as u64) as u64, 0)
        }
        158 => { // sys_arch_prctl
            SyscallResult(sys_arch_prctl(a1 as i32, a2 as usize) as u64, 0)
        }
        165 => { // sys_mount
            SyscallResult(sys_mount(a1 as usize, a2 as usize, a3 as usize, a4 as u64, a5 as usize) as u64, 0)
        }
        166 => { // sys_umount2
            SyscallResult(sys_umount2(a1 as usize, a2 as i32) as u64, 0)
        }
        186 => { // sys_gettid: el tid propio (distinto por hilo desde T-005)
            SyscallResult(sys_gettid(), 0)
        }
        27 => { // sys_mincore(addr, len, vec): SDL2/glibc lo consultan; existia
                // como syscall nativo pero sin entrada en el traductor Linux.
            SyscallResult(sys_mincore(a1 as usize, a2 as usize, a3 as usize) as u64, 0)
        }
        28 => { // sys_madvise(addr, len, advice): glibc lo emite al liberar pilas de hilos
            SyscallResult(sys_madvise(a1 as usize, a2 as usize, a3 as i32) as u64, 0)
        }
        25 => { // sys_mremap(old, old_size, new_size, flags, new_addr) [b190]: realloc() de glibc
                // sobre trozos mmap-eados (CPython al crecer listas/dicts grandes) pasa por aqui.
            SyscallResult(sys_mremap(a1 as usize, a2 as usize, a3 as usize, a4 as i32, a5 as usize) as u64, 0)
        }
        36 => { // sys_getitimer(which, curr) [b190]
            SyscallResult(sys_getitimer(a1 as i32, a2 as usize) as u64, 0)
        }
        37 => { // sys_alarm(seconds) [b190]
            SyscallResult(process::alarm(a1 as u32) as u64, 0)
        }
        38 => { // sys_setitimer(which, new, old) [b190]: signal.setitimer de CPython (solo it_value;
                // it_interval no se rearma: limite anotado en TICKETS)
            SyscallResult(sys_setitimer(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        436 => { // sys_close_range(first, last, flags) [b190]: posix_spawn de glibc 2.41 (closefrom)
                 // lo usa en el hijo; sin el, subprocess de CPython muere con rc=127.
            SyscallResult(sys_close_range(a1 as u32, a2 as u32, a3 as u32) as u64, 0)
        }
        35 => { // sys_nanosleep(req, rem) [b190]: lo usa el codigo sin libc (nasm) y libcs antiguas;
                // glibc moderna pasa por clock_nanosleep (230). Equivale a CLOCK_MONOTONIC relativo.
            let (res, sw) = sys_clock_nanosleep(1, 0, a1 as usize, a2 as usize, current_rsp);
            SyscallResult(res as u64, sw)
        }
        219 => { // [2.2.0] restart_syscall: reanuda la espera de un bloque de reinicio; sin él, -EINTR
            let (r, sw) = sys_restart_syscall(current_rsp);
            SyscallResult(r as u64, sw)
        }
        230 => { // sys_clock_nanosleep(clock, flags, req, rem): nanosleep() de glibc pasa por aquí
            let (res, sw) = sys_clock_nanosleep(a1 as i32, a2 as i32, a3 as usize, a4 as usize, current_rsp);
            SyscallResult(res as u64, sw)
        }
        202 => { // sys_futex(uaddr, op, val, timeout, uaddr2, val3) — val3 viaja en r9
            let (res, sw) = sys_futex(a1 as usize, a2 as i32, a3 as u32, a4 as usize, a5 as usize, saved_r9_from_rsp(current_rsp) as u32, current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(202, sw) } else { SyscallResult(res as u64, sw) }
        }
        203 => { // sys_sched_setaffinity
            SyscallResult(sys_sched_setaffinity(a1 as i64, a2 as usize, a3 as usize) as u64, 0)
        }
        204 => { // sys_sched_getaffinity
            SyscallResult(sys_sched_getaffinity(a1 as i64, a2 as usize, a3 as usize) as u64, 0)
        }
        217 => { // sys_getdents64
            SyscallResult(sys_getdents64(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        218 => { // sys_set_tid_address
            SyscallResult(sys_set_tid_address(a1 as usize) as u64, 0)
        }
        164 => { // [T-103] settimeofday(tv, tz): real, solo root
            SyscallResult(sys_settimeofday(a1 as usize, a2 as usize) as u64, 0)
        }
        227 => { // [T-103] clock_settime(clockid, tp): real, solo root
            SyscallResult(sys_clock_settime(a1 as i32, a2 as usize) as u64, 0)
        }
        228 => { // sys_clock_gettime
            SyscallResult(sys_clock_gettime(a1 as i32, a2 as usize) as u64, 0)
        }
        229 => { // sys_clock_getres [b191]: el JVM la usa para decidir si hay reloj monotónico
            // utilizable. [2.2.0] La misma tabla que la ABI nativa (antes: 1 ns para
            // cualquier id ≥ 0, aunque el reloj avanzara a saltos de 10 ms o no
            // existiera). Los relojes de CPU de un pid/hilo (ids negativos) van por
            // ticks: 10 ms.
            if (a1 as i32) >= 0 {
                return SyscallResult(sys_clock_getres(a1 as i32, a2 as usize) as i64 as u64, 0);
            }
            if a2 != 0 {
                let ts = [0u64, 10_000_000u64];
                let bytes = crate::mem::plain::as_bytes(&ts);
                if paging::copy_to_user(a2 as usize, bytes).is_err() { return SyscallResult((-14i64) as u64, 0); }
            }
            SyscallResult(0, 0)
        }
        309 => { // sys_getcpu [b191]; sin esto glibc cae al vsyscall 0xFFFFFFFFFF600800 (#PF). [T-017] núcleo real.
            let cpu = crate::arch::percpu::current_index() as u32;
            if a1 != 0 && paging::copy_to_user(a1 as usize, &cpu.to_ne_bytes()).is_err() { return SyscallResult((-14i64) as u64, 0); }
            if a2 != 0 && paging::copy_to_user(a2 as usize, &0u32.to_ne_bytes()).is_err() { return SyscallResult((-14i64) as u64, 0); }
            SyscallResult(0, 0)
        }
        257 => { // sys_openat
            SyscallResult(sys_openat(a1 as i32, a2 as usize, a3 as u32, a4 as u32) as u64, 0)
        }
        262 => { // sys_newfstatat
            SyscallResult(sys_fstatat(a1 as i32, a2 as usize, a3 as usize, a4 as i32) as u64, 0)
        }
        452 => { // [2.1.0] fchmodat2 (Linux 6.6): glibc >= 2.39 lo prueba primero en fchmodat con flags
            SyscallResult(sys_fchmodat2(a1 as i32, a2 as usize, a3 as u32, a4 as i32) as i64 as u64, 0)
        }
        267 => { // sys_readlinkat
            SyscallResult(sys_readlinkat(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0)
        }
        269 => { // sys_faccessat: TRES argumentos en Linux (flags sólo en faccessat2, 439)
            SyscallResult(sys_faccessat(a1 as i32, a2 as usize, a3 as i32, 0) as u64, 0)
        }
        270 => { // Linux pselect6: el sexto argumento es el par {sigset*, size}
            SyscallResult(sys_pselect6(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as usize,
                saved_r9_from_rsp(current_rsp) as usize, true) as u64, 0)
        }
        271 => { // [T-006] sys_ppoll: bucle de eventos de GLib/GTK4
            SyscallResult(sys_linux_ppoll(a1 as usize, a2 as usize, a3 as usize,
                                          a4 as usize, a5 as usize) as u64, 0)
        }
        73 => { // sys_flock [b191]: misma rutina nativa (valida fd y operación)
            SyscallResult(sys_flock(a1 as i32, a2 as i32) as u64, 0)
        }
        273 => { // sys_set_robust_list
            SyscallResult(sys_set_robust_list(a1 as usize, a2 as usize) as u64, 0)
        }
        274 => { // sys_get_robust_list
            SyscallResult(sys_get_robust_list(a1 as i32, a2 as usize, a3 as usize) as u64, 0)
        }
        112 => { // [T-006] setsid: forkpty/login_tty de weston-terminal
            SyscallResult(match crate::process::setsid() { Ok(sid) => sid, Err(e) => e as u64 }, 0)
        }
        117 => { // sys_setresuid
            SyscallResult(sys_setresuid(a1 as u32, a2 as u32, a3 as u32) as u64, 0)
        }
        118 => { // sys_getresuid: GLib comprueba credenciales al inicializar
            SyscallResult(sys_getresuid(a1 as usize, a2 as usize, a3 as usize) as u64, 0)
        }
        119 => { // sys_setresgid
            SyscallResult(sys_setresgid(a1 as u32, a2 as u32, a3 as u32) as u64, 0)
        }
        120 => { // sys_getresgid
            SyscallResult(sys_getresgid(a1 as usize, a2 as usize, a3 as usize) as u64, 0)
        }
        122 => { // [2.1.1] setfsuid: devuelve siempre el fsuid anterior (nunca -errno)
            SyscallResult(process::setfsuid(a1 as u32) as u64, 0)
        }
        123 => { // [2.1.1] setfsgid
            SyscallResult(process::setfsgid(a1 as u32) as u64, 0)
        }
        109 => { // [MILESTONE2] setpgid: los hijos de posix_spawn (ninja) lo exigen
            SyscallResult(match process::set_pgid(a1 as u64, a2 as u64) {
                Ok(()) => 0u64, Err(e) => e as u64,
            }, 0)
        }
        121 => { // [MILESTONE2] getpgid
            SyscallResult(match process::get_pgid(a1 as u64) {
                Some(v) => v, None => -3i64 as u64,
            }, 0)
        }
        124 => { // [MILESTONE2] getsid
            SyscallResult(match process::getsid(a1 as u64) {
                Some(v) => v, None => -3i64 as u64,
            }, 0)
        }
        213 => { // [MILESTONE2] epoll_create (glibc lo mapea a create1 con flags=0)
            SyscallResult(sys_epoll_create1(0) as u64, 0)
        }
        281 => { // [MILESTONE2] epoll_pwait (a5 = sigmask, ignorada como en wait)
            SyscallResult(sys_linux_epoll_wait(a1 as i32, a2 as usize, a3 as i32, a4 as i32) as u64, 0)
        }
        425 => { SyscallResult(-38i64 as u64, 0) } // [MILESTONE2] io_uring_setup: ENOSYS explicito
        426 => { SyscallResult(-38i64 as u64, 0) } // [MILESTONE2] io_uring_enter: ENOSYS explicito
        427 => { SyscallResult(-38i64 as u64, 0) } // [MILESTONE2] io_uring_register: ENOSYS explicito
        232 => { // [T-006] epoll_wait: adaptador del evento Linux empaquetado
            SyscallResult(sys_linux_epoll_wait(a1 as i32, a2 as usize, a3 as i32, a4 as i32) as u64, 0)
        }
        233 => { // [T-006] epoll_ctl
            SyscallResult(sys_linux_epoll_ctl(a1 as i32, a2 as i32, a3 as i32, a4 as usize) as u64, 0)
        }
        283 => { // [T-006] timerfd_create: cursores/temporizadores de clientes Wayland
            SyscallResult(sys_timerfd_create(a1 as i32, a2 as i32) as u64, 0)
        }
        285 => { // [T-006] sys_fallocate: posix_fallocate del pool wl_shm
            SyscallResult(sys_fallocate(a1 as i32, a2 as i32, a3 as i64, a4 as i64) as u64, 0)
        }
        286 => { // [T-006] timerfd_settime
            SyscallResult(sys_timerfd_settime(a1 as i32, a2 as i32, a3 as usize, a4 as usize) as u64, 0)
        }
        287 => { // [T-006] timerfd_gettime
            SyscallResult(sys_timerfd_gettime(a1 as i32, a2 as usize) as u64, 0)
        }
        288 => { // sys_accept4
            SyscallResult(sys_accept4(a1 as i32, a2 as usize, a3 as usize, a4 as i32) as u64, 0)
        }
        290 => { // sys_eventfd2
            SyscallResult(sys_eventfd2(a1 as u32, a2 as i32) as u64, 0)
        }
        291 => { // sys_epoll_create1
            SyscallResult(sys_epoll_create1(a1 as i32) as u64, 0)
        }
        32 => { // [CICLO 49 / T1] sys_dup: faltaba en el traductor (ash lo usa en cada tuberia)
            SyscallResult(sys_dup(a1 as i32) as u64, 0)
        }
        34 => { // sys_pause [T-001/FIFO]: faltaba en el traductor
            let (res, sw) = sys_pause(current_rsp);
            if res == SYSCALL_RESTART { SyscallResult(34, sw) } else { SyscallResult(res as u64, sw) }
        }
        33 => { // [CICLO 49 / T1] sys_dup2: idem (redirecciones `>`, `|`)
            SyscallResult(sys_dup2(a1 as i32, a2 as i32) as u64, 0)
        }
        // [T-001] Syscalls de ficheros de la ABI Linux que faltaban en la tabla
        // (devolvian ENOSYS a busybox/musl): se traducen a las nativas, que ya
        // operan por el contrato sobre ext2/ramfs.
        74 => SyscallResult(sys_fsync(a1 as i32) as u64, 0),
        75 => SyscallResult(sys_fdatasync(a1 as i32) as u64, 0),
        76 => SyscallResult(sys_truncate(a1 as usize, a2 as i64) as u64, 0),
        77 => SyscallResult(sys_ftruncate(a1 as i32, a2 as i64) as u64, 0),
        82 => SyscallResult(sys_rename(a1 as usize, a2 as usize) as i64 as u64, 0),
        85 => SyscallResult(sys_open(a1 as usize, 0o1101, a2 as u32) as u64, 0), // creat(2) = open(O_CREAT|O_WRONLY|O_TRUNC, mode)
        86 => SyscallResult(sys_link(a1 as usize, a2 as usize) as u64, 0),
        90 => SyscallResult(sys_chmod(a1 as usize, a2 as u32) as u64, 0),
        91 => SyscallResult(sys_fchmod(a1 as i32, a2 as u32) as u64, 0),
        92 => SyscallResult(sys_chown(a1 as usize, a2 as u32, a3 as u32) as u64, 0),
        93 => SyscallResult(sys_fchown(a1 as i32, a2 as u32, a3 as u32) as u64, 0),
        94 => SyscallResult(sys_lchown(a1 as usize, a2 as u32, a3 as u32) as i64 as u64, 0),
        133 => SyscallResult(sys_mknod(a1 as usize, a2 as u32, a3) as u64, 0),
        162 => SyscallResult(sys_sync() as u64, 0),
        258 => SyscallResult(sys_mkdirat(a1 as i32, a2 as usize, a3 as u32) as i64 as u64, 0),
        259 => SyscallResult(sys_mknodat(a1 as i32, a2 as usize, a3 as u32, a4) as i64 as u64, 0),
        260 => SyscallResult(sys_fchownat(a1 as i32, a2 as usize, a3 as u32, a4 as u32, a5 as i32) as i64 as u64, 0),
        263 => SyscallResult(sys_unlinkat(a1 as i32, a2 as usize, a3 as i32) as i64 as u64, 0),
        264 => SyscallResult(sys_renameat(a1 as i32, a2 as usize, a3 as i32, a4 as usize) as i64 as u64, 0),
        265 => SyscallResult(sys_linkat(a1 as i32, a2 as usize, a3 as i32, a4 as usize, a5 as i32) as i64 as u64, 0),
        266 => SyscallResult(sys_symlinkat(a1 as usize, a2 as i32, a3 as usize) as i64 as u64, 0),
        // [2.1.0] fchmodat de Linux tiene TRES argumentos (los flags llegaron con
        // fchmodat2, nr 452): leer r10 como flags daba EINVAL con basura en r10
        // y GNU chmod fallaba («changing permissions of ...: Invalid argument»).
        268 => SyscallResult(sys_fchmodat(a1 as i32, a2 as usize, a3 as u32, 0) as i64 as u64, 0),
        // [2.1.0] xattr con numeración Linux (188-199). Los manejadores existían
        // sólo en la tabla nativa (SYS_*XATTR 295-306): `ls -l` de coreutils
        // recibía ENOSYS en lgetxattr/llistxattr por cada fichero listado.
        188 => SyscallResult(sys_setxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize, a5 as i32) as i64 as u64, 0),
        189 => SyscallResult(sys_lsetxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize, a5 as i32) as i64 as u64, 0),
        190 => SyscallResult(sys_fsetxattr(a1 as i32, a2 as usize, a3 as usize, a4 as usize, a5 as i32) as i64 as u64, 0),
        191 => SyscallResult(sys_getxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        192 => SyscallResult(sys_lgetxattr(a1 as usize, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        193 => SyscallResult(sys_fgetxattr(a1 as i32, a2 as usize, a3 as usize, a4 as usize) as u64, 0),
        194 => SyscallResult(sys_listxattr(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        195 => SyscallResult(sys_llistxattr(a1 as usize, a2 as usize, a3 as usize) as u64, 0),
        196 => SyscallResult(sys_flistxattr(a1 as i32, a2 as usize, a3 as usize) as u64, 0),
        197 => SyscallResult(sys_removexattr(a1 as usize, a2 as usize) as i64 as u64, 0),
        198 => SyscallResult(sys_lremovexattr(a1 as usize, a2 as usize) as i64 as u64, 0),
        199 => SyscallResult(sys_fremovexattr(a1 as i32, a2 as usize) as i64 as u64, 0),
        306 => SyscallResult(sys_syncfs(a1 as i32) as u64, 0),
        292 => { // sys_dup3
            SyscallResult(sys_dup3(a1 as i32, a2 as i32, a3 as i32) as u64, 0)
        }
        293 => { // sys_pipe2
            SyscallResult(sys_pipe2(a1 as usize, a2 as i32) as u64, 0)
        }
        302 => { // sys_prlimit64
            SyscallResult(sys_prlimit64(a1 as i32, a2 as i32, a3 as usize, a4 as usize) as u64, 0)
        }
        318 => { // sys_getrandom
            SyscallResult(sys_getrandom(a1 as usize, a2 as usize, a3 as u32) as u64, 0)
        }
        319 => { // [T-006] sys_memfd_create: objeto anónimo para wl_shm
            SyscallResult(sys_memfd_create(a1 as usize, a2 as u32) as u64, 0)
        }
        334 => { // [2.2.0, limpieza 2c] rseq: antes devolvia 0 sin registrar nada; glibc
            // trata -ENOSYS como un nucleo sin rseq (sched_getcpu cae a getcpu).
            SyscallResult((-38i64) as u64, 0)
        }
        435 => { // sys_clone3
            SyscallResult(sys_clone3(a1 as usize, a2 as usize, current_rsp) as u64, 0)
        }
        439 => { // sys_faccessat2
            SyscallResult(sys_faccessat2(a1 as i32, a2 as usize, a3 as i32, a4 as i32) as u64, 0)
        }
        #[cfg(portix_tlb_fault_test)]
        491 => SyscallResult(process::exec_test_dispatch_arm(true) as u64, 0),
        #[cfg(portix_tlb_fault_test)]
        492 => SyscallResult(process::exec_test_dispatch_held(), 0),
        #[cfg(portix_tlb_fault_test)]
        493 => SyscallResult(process::exec_test_dispatch_arm(false) as u64, 0),
        #[cfg(portix_tlb_fault_test)]
        495 => SyscallResult(process::exec_test_ownership_busy() as u64, 0),
        #[cfg(portix_tlb_fault_test)]
        496 => SyscallResult(process::exec_test_hold_ownership() as u64, 0),
        #[cfg(portix_tlb_fault_test)]
        497 => {
            process::exec_test_no_ack();
            SyscallResult(0, 0)
        }
        #[cfg(portix_tlb_fault_test)]
        498 => {
            T033_RETIRE_TIMEOUT.store(true, core::sync::atomic::Ordering::SeqCst);
            SyscallResult(0, 0)
        }
        #[cfg(portix_tlb_fault_test)]
        499 => { // Sólo en imagen desechable: hacer fallar el próximo TLB shootdown.
            crate::arch::smp::tlb_test_fail_next();
            SyscallResult(0, 0)
        }
        #[cfg(portix_tlb_fault_test)]
        500 => { // Disposable-image negative probe: current context has no handoff.
            let pid = crate::arch::percpu::pid_actual();
            assert!(pid != 0, "negative exit-contract probe requires a running process");
            serial::write_str("[T033-EXIT-CONTRACT-TRIGGER] pid=");
            serial::write_usize(pid as usize);
            serial::write_str(" own_cpu=1 handoff=0\n");
            process::process_exit(pid, 0);
            serial::write_str("[T033-EXIT-CONTRACT-FAIL] process_exit returned\n");
            SyscallResult(0, 0)
        }
        _ => {
            // [FRENTE C-5] Número Linux SIN traducción explícita. Antes se
            // delegaba al despachador nativo con el MISMO número, pero las
            // tablas no coinciden (Linux 0=read vs Portix 0=exit, Linux
            // 23=select vs Portix 23=waitpid...): un binario Linux podía
            // ejecutar un syscall arbitrario de Portix. Ahora se contabiliza
            // (contador + mapa de bits, visible en /proc/abi y `abicoverage`)
            // y se devuelve -ENOSYS (38), que es lo que glibc/musl esperan.
            crate::system::devsuite::note_linux_fallback(num);
            { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
                serial::write_str("[ABI] syscall Linux untranslated nr=");
                serial::write_usize(num as usize);
                serial::write_str(" -> ENOSYS\n");
            }
            SyscallResult((-38i64) as u64, 0)
        }
    }
}
