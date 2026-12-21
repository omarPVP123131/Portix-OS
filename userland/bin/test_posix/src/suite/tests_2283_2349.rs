//! TEST 2283 a 2349, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 2283. sys_readv null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_readv(1, core::ptr::null_mut(), 1);
        if res == -14 {
            println!("[TEST 2283] sys_readv null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2283] sys_readv null pointer failed: {}", res);
        }
    }

    // 2284. sys_query_module query buffer
    {
        let mut buf = [0u8; 256];
        let res = portix_rt::syscall::sys_query_module(buf.as_mut_ptr(), 256);
        if res >= 0 {
            println!("[TEST 2284] sys_query_module query buffer verified");
        } else {
            println!("[TEST 2284] sys_query_module failed: {}", res);
        }
    }

    // 2285. sys_query_module null pointer returns error
    {
        let res = portix_rt::syscall::sys_query_module(core::ptr::null_mut(), 256);
        if res == -14 { // -EFAULT (puntero/longitud invalidos)
            println!("[TEST 2285] sys_query_module null pointer returns error verified");
        } else {
            println!("[TEST 2285] sys_query_module null failed: {}", res);
        }
    }

    // 2286. sys_query_module zero length returns error
    {
        let mut buf = [0u8; 256];
        let res = portix_rt::syscall::sys_query_module(buf.as_mut_ptr(), 0);
        if res == -14 { // -EFAULT (puntero/longitud invalidos)
            println!("[TEST 2286] sys_query_module zero length returns error verified");
        } else {
            println!("[TEST 2286] sys_query_module zero len failed: {}", res);
        }
    }

    // 2287. delete_module de un modulo inexistente sin privilegio -> -EPERM
    {
        // [2.2.0] Como Linux: sin CAP_SYS_MODULE el permiso se comprueba antes que
        // los argumentos. test_posix ya no es root aqui (antes cualquier proceso
        // podia cargar codigo en el Ring 0). La carga real la prueba TEST 4928.
        let r = portix_rt::syscall::sys_delete_module(b"nonexistent_mod\0".as_ptr(), 0);
        if r == -1 {
            println!("[TEST 2287] delete_module sin privilegio devuelve -EPERM antes de buscar el modulo");
        } else {
            println!("[TEST 2287] modulos sin privilegio fallido: {}", r);
        }
    }

    // 2288. delete_module con nombre NULL sin privilegio -> -EPERM
    {
        // [2.2.0] Como Linux: sin CAP_SYS_MODULE el permiso se comprueba antes que
        // los argumentos. test_posix ya no es root aqui (antes cualquier proceso
        // podia cargar codigo en el Ring 0). La carga real la prueba TEST 4928.
        let r = portix_rt::syscall::sys_delete_module(core::ptr::null(), 0);
        if r == -1 {
            println!("[TEST 2288] delete_module sin privilegio devuelve -EPERM antes de leer el nombre (NULL)");
        } else {
            println!("[TEST 2288] modulos sin privilegio fallido: {}", r);
        }
    }

    // 2289. init_module con imagen NULL sin privilegio -> -EPERM
    {
        // [2.2.0] Como Linux: sin CAP_SYS_MODULE el permiso se comprueba antes que
        // los argumentos. test_posix ya no es root aqui (antes cualquier proceso
        // podia cargar codigo en el Ring 0). La carga real la prueba TEST 4928.
        let r = portix_rt::syscall::sys_init_module(core::ptr::null(), 100, core::ptr::null());
        if r == -1 {
            println!("[TEST 2289] init_module sin privilegio devuelve -EPERM antes de leer la imagen (NULL)");
        } else {
            println!("[TEST 2289] modulos sin privilegio fallido: {}", r);
        }
    }

    // 2290. init_module con longitud 0 sin privilegio -> -EPERM
    {
        // [2.2.0] Ver 793. Como root seria -ENOEXEC (TEST 4928).
        let buf = [0u8; 8];
        let r = portix_rt::syscall::sys_init_module(buf.as_ptr(), 0, core::ptr::null());
        if r == -1 {
            println!("[TEST 2290] init_module sin privilegio con longitud 0 devuelve -EPERM");
        } else {
            println!("[TEST 2290] modulos sin privilegio fallido: {}", r);
        }
    }

    // 2291. init_module con longitud excesiva sin privilegio -> -EPERM
    {
        // [2.2.0] Ver 793. Como root seria -EFAULT (TEST 4928).
        let buf = [0u8; 8];
        let r = portix_rt::syscall::sys_init_module(buf.as_ptr(), 10 * 1024 * 1024, core::ptr::null());
        if r == -1 {
            println!("[TEST 2291] init_module sin privilegio con 10 MiB devuelve -EPERM");
        } else {
            println!("[TEST 2291] modulos sin privilegio fallido: {}", r);
        }
    }

    // 2292. sys_mmap_device sin privilegio y argumentos malos (fis 0) -> -EPERM
    {
        // [T-057] Como los modulos (TEST 2287-2289): sin root el permiso se comprueba
        // antes que los argumentos. test_posix ya no es root aqui. La validacion de
        // argumentos con root la prueba TEST 4943.
        let res = portix_rt::syscall::sys_mmap_device(0, 4096);
        if res == -1 {
            println!("[TEST 2292] mmap_device sin privilegio devuelve -EPERM antes de validar (fis 0)");
        } else {
            println!("[TEST 2292] mmap_device sin privilegio fallido: {}", res);
        }
    }

    // 2293. sys_mmap_device sin privilegio y argumentos malos (tamano 0) -> -EPERM
    {
        // [T-057] Como los modulos (TEST 2287-2289): sin root el permiso se comprueba
        // antes que los argumentos. test_posix ya no es root aqui. La validacion de
        // argumentos con root la prueba TEST 4943.
        let res = portix_rt::syscall::sys_mmap_device(0x1000, 0);
        if res == -1 {
            println!("[TEST 2293] mmap_device sin privilegio devuelve -EPERM antes de validar (tamano 0)");
        } else {
            println!("[TEST 2293] mmap_device sin privilegio fallido: {}", res);
        }
    }

    // 2294. sys_mmap_device sin privilegio y argumentos malos (32 MiB) -> -EPERM
    {
        // [T-057] Como los modulos (TEST 2287-2289): sin root el permiso se comprueba
        // antes que los argumentos. test_posix ya no es root aqui. La validacion de
        // argumentos con root la prueba TEST 4943.
        let res = portix_rt::syscall::sys_mmap_device(0x1000, 0x200_0000);
        if res == -1 {
            println!("[TEST 2294] mmap_device sin privilegio devuelve -EPERM antes de validar (32 MiB)");
        } else {
            println!("[TEST 2294] mmap_device sin privilegio fallido: {}", res);
        }
    }

    // 2295. sys_get_mouse query state
    // [T-171] GET_MOUSE y POLL_KEY son solo de root y aquí test_posix ya es
    // 1001/1001/0: las dos consultas suben el euid a 0 con el uid guardado y lo
    // devuelven a 1001 al terminar, como un programa setuid (uid 1001 lo
    // comprueba la TEST 4966).
    {
        let raise = portix_rt::setresuid(u32::MAX, 0, u32::MAX).is_ok();
        let mut ev = portix_rt::syscall::MouseEvent { x: 0, y: 0, buttons: 0, scroll_delta: 0 };
        let res = portix_rt::syscall::sys_get_mouse(&mut ev);
        let lower = portix_rt::setresuid(u32::MAX, 1001, u32::MAX).is_ok();
        if raise && lower && res == 0 {
            println!("[TEST 2295] sys_get_mouse query state verified");
        } else {
            println!("[TEST 2295] sys_get_mouse failed: {} (subir={} bajar={})", res, raise, lower);
        }
    }

    // 2296. sys_poll_key query
    {
        // Drena las teclas pendientes (la consola serie puede dejar el '\n' de la
        // propia orden): cada valor debe ser un byte valido y, al vaciarse, el
        // centinela documentado -1. Cualquier otro valor es fallo.
        let raise = portix_rt::setresuid(u32::MAX, 0, u32::MAX).is_ok();
        let mut res = -1i64; let mut valid = true; let mut flushed = false;
        for _ in 0..64 {
            res = portix_rt::syscall::sys_poll_key();
            if res == -1 { flushed = true; break; }
            if res < 0 || res > 255 { valid = false; break; }
        }
        let lower = portix_rt::setresuid(u32::MAX, 1001, u32::MAX).is_ok();
        if raise && lower && valid && flushed {
            println!("[TEST 2296] sys_poll_key query verified");
        } else {
            println!("[TEST 2296] sys_poll_key failed: {} (subir={} bajar={})", res, raise, lower);
        }
    }

    // 2297. sys_yield voluntary execution
    {
        // Prueba REAL: sched_yield devuelve 0 y el proceso sigue vivo con el mismo pid.
        let pid_before = portix_rt::getpid();
        let r = portix_rt::syscall::sys_sched_yield();
        portix_rt::syscall::sys_yield();
        if r == 0 && portix_rt::getpid() == pid_before {
            println!("[TEST 2297] sys_yield voluntary execution verified");
        } else {
            println!("[TEST 2297] yield failed: r={}", r);
        }
    }

    // 2298. sys_setresuid self identity idempotency
    {
        let res = portix_rt::syscall::sys_setresuid(1001, 1001, 1001);
        if res == 0 {
            println!("[TEST 2298] sys_setresuid self identity idempotency verified");
        } else {
            println!("[TEST 2298] sys_setresuid self identity failed: {}", res);
        }
    }

    // 2299. sys_setresgid self identity idempotency
    {
        let res = portix_rt::syscall::sys_setresgid(1002, 1002, 1002);
        if res == 0 {
            println!("[TEST 2299] sys_setresgid self identity idempotency verified");
        } else {
            println!("[TEST 2299] sys_setresgid self identity failed: {}", res);
        }
    }

    // =========================================================================
    // EPOCH XLIV: Credentials Security, Pipes, Memoria & Descriptores (Tests 2301-2350)
    // =========================================================================

    // 2301. sys_setresuid unprivileged root escalation returns -EPERM
    {
        let res = portix_rt::syscall::sys_setresuid(0, 0, 0);
        if res == -1 {
            println!("[TEST 2301] sys_setresuid unprivileged root escalation returns -EPERM verified");
        } else {
            println!("[TEST 2301] sys_setresuid root escalation failed: {}", res);
        }
    }

    // 2302. sys_setresgid unprivileged root escalation returns -EPERM
    {
        let res = portix_rt::syscall::sys_setresgid(0, 0, 0);
        if res == -1 {
            println!("[TEST 2302] sys_setresgid unprivileged root escalation returns -EPERM verified");
        } else {
            println!("[TEST 2302] sys_setresgid root escalation failed: {}", res);
        }
    }

    // 2303. sys_pipe2 O_CLOEXEC flag allocation
    let mut cloexec_pipe = [-1i32; 2];
    {
        let res = portix_rt::syscall::sys_pipe2(cloexec_pipe.as_mut_ptr(), 0x80000);
        if res == 0 && cloexec_pipe[0] >= 3 && cloexec_pipe[1] >= 3 {
            println!("[TEST 2303] sys_pipe2 O_CLOEXEC flag allocation verified");
        } else {
            println!("[TEST 2303] sys_pipe2 cloexec failed: res={} fds={:?}", res, cloexec_pipe);
        }
    }

    // 2304. sys_fcntl F_GETFD pipe reader has FD_CLOEXEC
    {
        let res = portix_rt::syscall::sys_fcntl(cloexec_pipe[0], 1, 0);
        if res == 1 {
            println!("[TEST 2304] sys_fcntl F_GETFD pipe reader has FD_CLOEXEC verified");
        } else {
            println!("[TEST 2304] sys_fcntl F_GETFD reader failed: {}", res);
        }
    }

    // 2305. sys_fcntl F_GETFD pipe writer has FD_CLOEXEC
    {
        let res = portix_rt::syscall::sys_fcntl(cloexec_pipe[1], 1, 0);
        if res == 1 {
            println!("[TEST 2305] sys_fcntl F_GETFD pipe writer has FD_CLOEXEC verified");
        } else {
            println!("[TEST 2305] sys_fcntl F_GETFD writer failed: {}", res);
        }
    }

    // 2306. sys_close_range cloexec pipe cleanup
    {
        let res = portix_rt::syscall::sys_close_range(cloexec_pipe[0] as u32, cloexec_pipe[1] as u32, 0);
        if res == 0 {
            println!("[TEST 2306] sys_close_range cloexec pipe cleanup verified");
        } else {
            println!("[TEST 2306] sys_close_range cloexec cleanup failed: {}", res);
        }
    }

    // 2307. sys_pipe2 O_NONBLOCK flag allocation
    let mut nb_pipe = [-1i32; 2];
    {
        let res = portix_rt::syscall::sys_pipe2(nb_pipe.as_mut_ptr(), 0x0800);
        if res == 0 && nb_pipe[0] >= 3 && nb_pipe[1] >= 3 {
            println!("[TEST 2307] sys_pipe2 O_NONBLOCK flag allocation verified");
        } else {
            println!("[TEST 2307] sys_pipe2 nb failed: res={} fds={:?}", res, nb_pipe);
        }
    }

    // 2308. sys_close_range nonblock pipe cleanup
    {
        let res = portix_rt::syscall::sys_close_range(nb_pipe[0] as u32, nb_pipe[1] as u32, 0);
        if res == 0 {
            println!("[TEST 2308] sys_close_range nonblock pipe cleanup verified");
        } else {
            println!("[TEST 2308] sys_close_range nb cleanup failed: {}", res);
        }
    }

    // 2309. sys_dup3 O_CLOEXEC duplicate stdout
    {
        let res = portix_rt::syscall::sys_dup3(1, 20, 0x80000);
        if res == 20 {
            println!("[TEST 2309] sys_dup3 O_CLOEXEC duplicate stdout verified");
        } else {
            println!("[TEST 2309] sys_dup3 duplicate stdout failed: {}", res);
        }
    }

    // 2310. sys_fcntl F_GETFD duped fd 20 has FD_CLOEXEC
    {
        let res = portix_rt::syscall::sys_fcntl(20, 1, 0);
        if res == 1 {
            println!("[TEST 2310] sys_fcntl F_GETFD duped fd 20 has FD_CLOEXEC verified");
        } else {
            println!("[TEST 2310] sys_fcntl F_GETFD fd 20 failed: {}", res);
        }
    }

    // 2311. sys_close duped fd 20 cleanup
    {
        let res = portix_rt::syscall::sys_close(20);
        if res == 0 {
            println!("[TEST 2311] sys_close duped fd 20 cleanup verified");
        } else {
            println!("[TEST 2311] sys_close fd 20 failed: {}", res);
        }
    }

    // 2312. sys_dup3 identical fds returns -EINVAL
    {
        let res = portix_rt::syscall::sys_dup3(1, 1, 0);
        if res == -22 {
            println!("[TEST 2312] sys_dup3 identical fds returns -EINVAL verified");
        } else {
            println!("[TEST 2312] sys_dup3 identical failed: {}", res);
        }
    }

    // 2313. sys_dup3 bad flags returns -EINVAL
    {
        let res = portix_rt::syscall::sys_dup3(1, 20, 0xFF);
        if res == -22 {
            println!("[TEST 2313] sys_dup3 bad flags returns -EINVAL verified");
        } else {
            println!("[TEST 2313] sys_dup3 bad flags failed: {}", res);
        }
    }

    // 2314. sys_eventfd2 EFD_SEMAPHORE allocation
    let mut sem_efd = -1i32;
    {
        let res = portix_rt::syscall::sys_eventfd2(10, 1); // EFD_SEMAPHORE
        if res >= 3 {
            sem_efd = res;
            println!("[TEST 2314] sys_eventfd2 EFD_SEMAPHORE allocation verified");
        } else {
            println!("[TEST 2314] sys_eventfd2 semaphore alloc failed: {}", res);
        }
    }

    // 2315. sys_read eventfd semaphore returns 1
    {
        let mut val = 0u64;
        let res = portix_rt::syscall::sys_read(sem_efd, &mut val as *mut u64 as *mut u8, 8);
        if res == 8 && val == 1 {
            println!("[TEST 2315] sys_read eventfd semaphore returns 1 verified");
        } else {
            println!("[TEST 2315] sys_read semaphore 1 failed: res={} val={}", res, val);
        }
    }

    // 2316. sys_read eventfd semaphore second read returns 1
    {
        let mut val = 0u64;
        let res = portix_rt::syscall::sys_read(sem_efd, &mut val as *mut u64 as *mut u8, 8);
        if res == 8 && val == 1 {
            println!("[TEST 2316] sys_read eventfd semaphore second read returns 1 verified");
        } else {
            println!("[TEST 2316] sys_read semaphore 2 failed: res={} val={}", res, val);
        }
    }

    // 2317. sys_close semaphore eventfd cleanup
    {
        let res = portix_rt::syscall::sys_close(sem_efd);
        if res == 0 {
            println!("[TEST 2317] sys_close semaphore eventfd cleanup verified");
        } else {
            println!("[TEST 2317] sys_close semaphore efd failed: {}", res);
        }
    }

    // 2318. sys_fcntl F_DUPFD stdout duplicate
    let mut duped_fd = -1i64;
    {
        let res = portix_rt::syscall::sys_fcntl(1, 0, 10);
        if res >= 10 {
            duped_fd = res;
            println!("[TEST 2318] sys_fcntl F_DUPFD stdout duplicate verified");
        } else {
            println!("[TEST 2318] sys_fcntl F_DUPFD failed: {}", res);
        }
    }

    // 2319. sys_close duped fd cleanup
    {
        let res = portix_rt::syscall::sys_close(duped_fd as i32);
        if res == 0 {
            println!("[TEST 2319] sys_close duped fd cleanup verified");
        } else {
            println!("[TEST 2319] sys_close duped fd failed: {}", res);
        }
    }

    // 2320. sys_fcntl bad command returns -1
    {
        let res = portix_rt::syscall::sys_fcntl(1, 99, 0);
        if res == -22 { // -EINVAL
            println!("[TEST 2320] sys_fcntl bad command returns -1 verified");
        } else {
            println!("[TEST 2320] sys_fcntl bad cmd failed: {}", res);
        }
    }

    // 2321. sys_fcntl bad fd returns -1
    {
        let res = portix_rt::syscall::sys_fcntl(-1, 1, 0);
        if res == -9 { // -EBADF
            println!("[TEST 2321] sys_fcntl bad fd returns -1 verified");
        } else {
            println!("[TEST 2321] sys_fcntl bad fd failed: {}", res);
        }
    }

    // 2322. sys_nanosleep zero timespec returns 0
    {
        let req = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let res = portix_rt::syscall::sys_nanosleep(&req, core::ptr::null_mut());
        if res == 0 {
            println!("[TEST 2322] sys_nanosleep zero timespec returns 0 verified");
        } else {
            println!("[TEST 2322] sys_nanosleep zero failed: {}", res);
        }
    }

    // 2323. sys_nanosleep excessive nanoseconds returns -EINVAL
    {
        let req = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 1_500_000_000 };
        let res = portix_rt::syscall::sys_nanosleep(&req, core::ptr::null_mut());
        if res == -22 {
            println!("[TEST 2323] sys_nanosleep excessive nanoseconds returns -EINVAL verified");
        } else {
            println!("[TEST 2323] sys_nanosleep excessive nsec failed: {}", res);
        }
    }

    // 2324. sys_nanosleep null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_nanosleep(core::ptr::null(), core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2324] sys_nanosleep null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2324] sys_nanosleep null pointer failed: {}", res);
        }
    }

    // 2325. sys_clock_gettime CLOCK_REALTIME valid query
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::syscall::sys_clock_gettime(0, &mut ts);
        if res == 0 && ts.tv_sec > 0 {
            println!("[TEST 2325] sys_clock_gettime CLOCK_REALTIME valid query verified");
        } else {
            println!("[TEST 2325] sys_clock_gettime REALTIME failed: res={} sec={}", res, ts.tv_sec);
        }
    }

    // 2326. sys_clock_gettime CLOCK_MONOTONIC valid query
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::syscall::sys_clock_gettime(1, &mut ts);
        if res == 0 && ts.tv_sec > 0 {
            println!("[TEST 2326] sys_clock_gettime CLOCK_MONOTONIC valid query verified");
        } else {
            println!("[TEST 2326] sys_clock_gettime MONOTONIC failed: res={} sec={}", res, ts.tv_sec);
        }
    }

    // 2327. sys_clock_gettime bad clockid returns -EINVAL
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::syscall::sys_clock_gettime(99, &mut ts);
        if res == -22 {
            println!("[TEST 2327] sys_clock_gettime bad clockid returns -EINVAL verified");
        } else {
            println!("[TEST 2327] sys_clock_gettime bad clockid failed: {}", res);
        }
    }

    // 2328. sys_clock_gettime null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_clock_gettime(0, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2328] sys_clock_gettime null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2328] sys_clock_gettime null pointer failed: {}", res);
        }
    }

    // 2329. sys_clock_getres CLOCK_REALTIME resolution query
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::syscall::sys_clock_getres(0, &mut ts);
        if res == 0 && ts.tv_sec == 0 && ts.tv_nsec == 1 { // [2.2.0] interpolado con el TSC
            println!("[TEST 2329] sys_clock_getres CLOCK_REALTIME resolution query verified");
        } else {
            println!("[TEST 2329] sys_clock_getres REALTIME failed: res={} nsec={}", res, ts.tv_nsec);
        }
    }

    // 2330. sys_clock_getres CLOCK_MONOTONIC resolution query
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::syscall::sys_clock_getres(1, &mut ts);
        if res == 0 && ts.tv_sec == 0 && ts.tv_nsec == 1 { // [2.2.0] interpolado con el TSC
            println!("[TEST 2330] sys_clock_getres CLOCK_MONOTONIC resolution query verified");
        } else {
            println!("[TEST 2330] sys_clock_getres MONOTONIC failed: res={} nsec={}", res, ts.tv_nsec);
        }
    }

    // 2331. sys_clock_getres bad clockid returns -EINVAL
    {
        let mut ts = portix_rt::syscall::Timespec::default();
        let res = portix_rt::syscall::sys_clock_getres(99, &mut ts);
        if res == -22 {
            println!("[TEST 2331] sys_clock_getres bad clockid returns -EINVAL verified");
        } else {
            println!("[TEST 2331] sys_clock_getres bad clockid failed: {}", res);
        }
    }

    // 2332. sys_clock_getres null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_clock_getres(0, core::ptr::null_mut());
        if res == 0 {
            println!("[TEST 2332] sys_clock_getres null pointer allowed returns 0 verified");
        } else {
            println!("[TEST 2332] sys_clock_getres null pointer failed: {}", res);
        }
    }

    // 2333. sys_sysinfo valid query
    {
        let mut info = portix_rt::syscall::SysInfo::default();
        let res = portix_rt::syscall::sys_sysinfo(&mut info);
        if res == 0 && info.uptime > 0 && info.totalram > 0 {
            println!("[TEST 2333] sys_sysinfo valid query verified");
        } else {
            println!("[TEST 2333] sys_sysinfo failed: res={} uptime={} ram={}", res, info.uptime, info.totalram);
        }
    }

    // 2334. sys_sysinfo null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_sysinfo(core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2334] sys_sysinfo null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2334] sys_sysinfo null pointer failed: {}", res);
        }
    }

    // 2335. sys_uname valid query
    {
        let mut uts = portix_rt::syscall::UtsName {
            sysname: [0; 65],
            nodename: [0; 65],
            release: [0; 65],
            version: [0; 65],
            machine: [0; 65],
            domainname: [0; 65],
        };
        let res = portix_rt::syscall::sys_uname(&mut uts);
        if res == 0 && &uts.sysname[..6] == b"Portix" {
            println!("[TEST 2335] sys_uname valid query verified");
        } else {
            println!("[TEST 2335] sys_uname failed: res={} sys={:?}", res, &uts.sysname[..6]);
        }
    }

    // 2336. sys_uname null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_uname(core::ptr::null_mut());
        if res == -14 { // -EFAULT
            println!("[TEST 2336] sys_uname null pointer returns error verified");
        } else {
            println!("[TEST 2336] sys_uname null pointer failed: {}", res);
        }
    }

    // 2337. sys_getrlimit RLIMIT_NOFILE valid query
    {
        let mut rlim = portix_rt::syscall::Rlimit::default();
        let res = portix_rt::syscall::sys_getrlimit(7, &mut rlim);
        if res == 0 && rlim.rlim_cur >= 32 {
            println!("[TEST 2337] sys_getrlimit RLIMIT_NOFILE valid query verified");
        } else {
            println!("[TEST 2337] sys_getrlimit NOFILE failed: res={} cur={}", res, rlim.rlim_cur);
        }
    }

    // 2338. sys_getrlimit RLIMIT_STACK valid query
    {
        let mut rlim = portix_rt::syscall::Rlimit::default();
        let res = portix_rt::syscall::sys_getrlimit(3, &mut rlim);
        if res == 0 && rlim.rlim_cur == 8 * 1024 * 1024 {
            println!("[TEST 2338] sys_getrlimit RLIMIT_STACK valid query verified");
        } else {
            println!("[TEST 2338] sys_getrlimit STACK failed: res={} cur={}", res, rlim.rlim_cur);
        }
    }

    // 2339. sys_getrlimit bad resource returns -EINVAL
    {
        let mut rlim = portix_rt::syscall::Rlimit::default();
        let res = portix_rt::syscall::sys_getrlimit(99, &mut rlim);
        if res == -22 {
            println!("[TEST 2339] sys_getrlimit bad resource returns -EINVAL verified");
        } else {
            println!("[TEST 2339] sys_getrlimit bad res failed: {}", res);
        }
    }

    // 2340. sys_getrlimit null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_getrlimit(7, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2340] sys_getrlimit null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2340] sys_getrlimit null pointer failed: {}", res);
        }
    }

    // 2341. sys_getrusage RUSAGE_SELF query
    {
        let mut usage = portix_rt::syscall::RUsage::default();
        let res = portix_rt::syscall::sys_getrusage(0, &mut usage);
        if res == 0 {
            println!("[TEST 2341] sys_getrusage RUSAGE_SELF query verified");
        } else {
            println!("[TEST 2341] sys_getrusage SELF failed: {}", res);
        }
    }

    // 2342. sys_getrusage RUSAGE_CHILDREN query
    {
        let mut usage = portix_rt::syscall::RUsage::default();
        let res = portix_rt::syscall::sys_getrusage(-1, &mut usage);
        if res == 0 {
            println!("[TEST 2342] sys_getrusage RUSAGE_CHILDREN query verified");
        } else {
            println!("[TEST 2342] sys_getrusage CHILDREN failed: {}", res);
        }
    }

    // 2343. sys_getrusage bad who returns -EINVAL
    {
        let mut usage = portix_rt::syscall::RUsage::default();
        let res = portix_rt::syscall::sys_getrusage(99, &mut usage);
        if res == -22 {
            println!("[TEST 2343] sys_getrusage bad who returns -EINVAL verified");
        } else {
            println!("[TEST 2343] sys_getrusage bad who failed: {}", res);
        }
    }

    // 2344. sys_getrusage null pointer returns -EFAULT
    {
        let res = portix_rt::syscall::sys_getrusage(0, core::ptr::null_mut());
        if res == -14 {
            println!("[TEST 2344] sys_getrusage null pointer returns -EFAULT verified");
        } else {
            println!("[TEST 2344] sys_getrusage null pointer failed: {}", res);
        }
    }

    // 2345. sys_times query ticks
    {
        let mut tms = portix_rt::syscall::Tms::default();
        let res = portix_rt::syscall::sys_times(&mut tms);
        if res >= 0 {
            println!("[TEST 2345] sys_times query ticks verified");
        } else {
            println!("[TEST 2345] sys_times failed: {}", res);
        }
    }

    // 2346. sys_getppid query parent
    {
        // Prueba REAL: getppid del padre es estable y distinto del propio pid; el hijo ve al padre.
        let yo = portix_rt::getpid() as u64;
        let ppid = portix_rt::syscall::sys_getppid();
        let child = portix_rt::fork();
        if child == 0 { portix_rt::exit(if portix_rt::syscall::sys_getppid() == yo { 7 } else { 1 }); }
        let mut st = 0; portix_rt::waitpid(child as i32, &mut st, 0);
        if child > 0 && ((st >> 8) & 0xff) == 7 && ppid != yo && ppid == portix_rt::syscall::sys_getppid() {
            println!("[TEST 2346] sys_getppid query parent verified (ppid={})", ppid);
        } else {
            println!("[TEST 2346] getppid failed: ppid={} hijo={} st={}", ppid, child, st);
        }
    }

    // 2347. sys_getpgrp query process group
    {
        let pgid = portix_rt::syscall::sys_getpgrp();
        if pgid > 0 {
            println!("[TEST 2347] sys_getpgrp query process group verified");
        } else {
            println!("[TEST 2347] sys_getpgrp failed: {}", pgid);
        }
    }

    // 2348. sys_gettid query thread id
    {
        let tid = portix_rt::syscall::sys_gettid();
        if tid > 0 {
            println!("[TEST 2348] sys_gettid query thread id verified");
        } else {
            println!("[TEST 2348] sys_gettid failed: {}", tid);
        }
    }

    // 2349. sys_getpid query matches thread id
    {
        let pid = portix_rt::syscall::sys_getpid();
        let tid = portix_rt::syscall::sys_gettid();
        if pid > 0 && pid == tid {
            println!("[TEST 2349] sys_getpid matches thread id verified");
        } else {
            println!("[TEST 2349] sys_getpid / gettid mismatch: pid={} tid={}", pid, tid);
        }
    }
}
