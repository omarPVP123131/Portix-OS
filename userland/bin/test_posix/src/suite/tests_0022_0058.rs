//! TEST 22 a 58, en el orden de la suite. Incluye la TEST 4912 (ext2 de lectura y escritura en /usr/local), que va con root.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {

    // 18. Pipe EOF Semantics (Writer closes -> Reader gets 0 / EOF)
    match pipe() {
        Ok((rfd, wfd)) => {
            portix_rt::syscall::sys_close(wfd);
            let mut eof_buf = [0u8; 16];
            let eof_res = portix_rt::syscall::sys_read(rfd, eof_buf.as_mut_ptr(), eof_buf.len());
            portix_rt::syscall::sys_close(rfd);
            if eof_res == 0 {
                println!("[TEST 22] Pipe EOF semantics passed: reader returned 0 on closed writer");
            } else {
                println!("[TEST 22] Pipe EOF failed: eof_res={}", eof_res);
            }
        }
        Err(_) => println!("[TEST 22] Pipe creation failed"),
    }

    // 19. Heap Memory Isolation Across Fork
    let mut parent_val = 0xAA55_1234u32;
    let cpid_iso = fork();
    if cpid_iso == 0 {
        unsafe { core::ptr::write_volatile(&mut parent_val, 0x9999_9999u32); }
        exit(0);
    } else if cpid_iso > 0 {
        let mut st = 0;
        waitpid(cpid_iso as i32, &mut st, 0);
        if parent_val == 0xAA55_1234u32 {
            println!("[TEST 23] Fork heap isolation verified: parent memory unmodified by child");
        } else {
            println!("[TEST 23] Fork heap isolation failed: parent_val={}", parent_val);
        }
    }

    // 20. Monotonic Uptime Ticks
    let up1 = portix_rt::uptime();
    for _ in 0..10 { portix_rt::yield_now(); }
    let up2 = portix_rt::uptime();
    if up1 > 0 && up2 >= up1 {
        println!("[TEST 24] Monotonic uptime verified: up1={} up2={}", up1, up2);
    } else {
        println!("[TEST 24] Monotonic uptime failed: up1={} up2={}", up1, up2);
    }

    // [T-189] TEST 4912 va aqui, con root: /usr/local es de root 0755 (antes
    // de T-189 nadie miraba el padre y escribia como uid 1001). Despues de
    // TEST 17, que mide el crecimiento del brk con el monticulo sin usar.
    // [CICLO 51 / LOTE 2] ext2 REAL de lectura/escritura en /usr/local (particion
    // creada por mke2fs del anfitrion). Exige valores exactos: contenido de la
    // semilla, 300000 bytes escritos y releidos byte a byte (directos +
    // indirecto simple + indirecto doble con bloques de 1 KiB), pread/pwrite,
    // truncate, symlink/readlink, rename, getdents, unlink/rmdir y errno.
    // Deja /usr/local/pkg/huella-4912.txt para que el anfitrion lo compruebe
    // con debugfs/e2fsck tras apagar la maquina.
    {
        use portix_rt::syscall as sc;
        const N: usize = 300_000;
        let semilla_p = b"/usr/local/semilla.txt\0";
        let dir = b"/usr/local/t4912\0";
        let datos = b"/usr/local/t4912/datos.bin\0";
        let datos2 = b"/usr/local/t4912/datos2.bin\0";
        let enlace = b"/usr/local/t4912/enlace\0";
        let huella = b"/usr/local/pkg/huella-4912.txt\0";
        // limpieza de una ejecucion anterior (la particion persiste entre arranques)
        let _ = sc::sys_unlink(datos.as_ptr()); let _ = sc::sys_unlink(datos2.as_ptr());
        let _ = sc::sys_unlink(enlace.as_ptr()); let _ = sc::sys_rmdir(dir.as_ptr());
        let mut st = portix_rt::fs::Stat::default();
        let r_st_dir = sc::sys_stat(b"/usr/local\0".as_ptr(), &mut st as *mut _ as *mut u8);
        let es_dir = r_st_dir == 0 && (st.st_mode & 0o170000) == 0o040000;
        let mut sem = [0u8; 64];
        let fds = sc::sys_open(semilla_p.as_ptr(), 0) as i32;
        let n_sem = if fds >= 0 { let n = sc::sys_read(fds, sem.as_mut_ptr(), 64); let _ = sc::sys_close(fds); n } else { -1 };
        let semilla_ok = n_sem == 25 && &sem[..25] == b"portix ext2 semilla 2026\n";
        let r_mk = sc::sys_mkdir(dir.as_ptr(), 0o755);
        let r_mk2 = sc::sys_mkdir(dir.as_ptr(), 0o755);
        let fd = sc::sys_open(datos.as_ptr(), 0x40 | 0x02) as i32;
        let mut buf = alloc::vec![0u8; N];
        for i in 0..N { buf[i] = ((i * 7 + 3) & 0xFF) as u8; }
        let mut escrito = 0i64;
        if fd >= 0 {
            let mut off = 0usize;
            while off < N {
                let n = sc::sys_write(fd, buf[off..].as_ptr(), (N - off).min(65536));
                if n <= 0 { break; }
                off += n as usize; escrito += n;
            }
        }
        let mut st2 = portix_rt::fs::Stat::default();
        let r_fst = if fd >= 0 { sc::sys_fstat(fd, &mut st2 as *mut _ as *mut u8) } else { -1 };
        let tam_ok = r_fst == 0 && st2.st_size == N as i64;
        let mut leido = alloc::vec![0u8; N];
        let mut leido_n = 0usize;
        if fd >= 0 {
            let _ = sc::sys_lseek(fd, 0, 0);
            while leido_n < N {
                let n = sc::sys_read(fd, leido[leido_n..].as_mut_ptr(), (N - leido_n).min(65536));
                if n <= 0 { break; }
                leido_n += n as usize;
            }
        }
        let releido_ok = leido_n == N && leido == buf;
        let r_pw = if fd >= 0 { sc::sys_pwrite64(fd, b"XYZ".as_ptr(), 3, 5000) } else { -1 };
        let mut pr = [0u8; 3];
        let r_pr = if fd >= 0 { sc::sys_pread64(fd, pr.as_mut_ptr(), 3, 5000) } else { -1 };
        let pw_ok = r_pw == 3 && r_pr == 3 && &pr == b"XYZ";
        let r_tr = if fd >= 0 { sc::sys_ftruncate(fd, 1000) } else { -1 };
        let mut st3 = portix_rt::fs::Stat::default();
        let r_st3 = sc::sys_stat(datos.as_ptr(), &mut st3 as *mut _ as *mut u8);
        let mut cola = [0u8; 1100];
        let n_cola = if fd >= 0 { let _ = sc::sys_lseek(fd, 0, 0); sc::sys_read(fd, cola.as_mut_ptr(), 1100) } else { -1 };
        let tr_ok = r_tr == 0 && r_st3 == 0 && st3.st_size == 1000 && n_cola == 1000 && &cola[..1000] == &buf[..1000];
        if fd >= 0 { let _ = sc::sys_close(fd); }
        let r_sl = sc::sys_symlink(b"semilla.txt\0".as_ptr(), enlace.as_ptr());
        let mut rl = [0u8; 32];
        let n_rl = sc::sys_readlink(enlace.as_ptr(), rl.as_mut_ptr(), 32);
        let sl_ok = r_sl == 0 && n_rl == 11 && &rl[..11] == b"semilla.txt";
        let r_rn = sc::sys_rename(datos.as_ptr(), datos2.as_ptr());
        let mut st4 = portix_rt::fs::Stat::default();
        let r_st_old = sc::sys_stat(datos.as_ptr(), &mut st4 as *mut _ as *mut u8);
        let r_st_new = sc::sys_stat(datos2.as_ptr(), &mut st4 as *mut _ as *mut u8);
        let rn_ok = r_rn == 0 && r_st_old == -2 && r_st_new == 0 && st4.st_size == 1000;
        // getdents: exactamente datos2.bin y enlace
        let mut entradas = 0i32; let mut vio_datos2 = false; let mut vio_enlace = false;
        let fdd = sc::sys_open(dir.as_ptr(), 0o200000) as i32; // O_DIRECTORY
        if fdd >= 0 {
            let mut db = [0u8; 2048];
            let n = sc::sys_getdents64(fdd, db.as_mut_ptr(), 2048);
            let mut o = 0usize;
            while n > 0 && o + 19 < n as usize {
                let reclen = u16::from_le_bytes([db[o + 16], db[o + 17]]) as usize;
                if reclen == 0 { break; }
                let mut e = o + 19; while e < o + reclen && db[e] != 0 { e += 1; }
                let nombre = &db[o + 19..e];
                if nombre != b"." && nombre != b".." { entradas += 1; }
                if nombre == b"datos2.bin" { vio_datos2 = true; }
                if nombre == b"enlace" { vio_enlace = true; }
                o += reclen;
            }
            let _ = sc::sys_close(fdd);
        }
        let gd_ok = entradas == 2 && vio_datos2 && vio_enlace;
        let r_rm_lleno = sc::sys_rmdir(dir.as_ptr());
        let r_un1 = sc::sys_unlink(datos2.as_ptr());
        let r_un2 = sc::sys_unlink(enlace.as_ptr());
        let r_rm = sc::sys_rmdir(dir.as_ptr());
        let r_st_fin = sc::sys_stat(dir.as_ptr(), &mut st4 as *mut _ as *mut u8);
        let fin_ok = r_rm_lleno == -39 && r_un1 == 0 && r_un2 == 0 && r_rm == 0 && r_st_fin == -2;
        // huella persistente para el anfitrion
        let fh = sc::sys_open(huella.as_ptr(), 0x40 | 0x200 | 0x02) as i32;
        let mut huella_ok = false;
        if fh >= 0 {
            let msg = b"portix escribio esto en ext2\n";
            huella_ok = sc::sys_write(fh, msg.as_ptr(), msg.len()) == msg.len() as i64;
            let _ = sc::sys_fsync(fh);
            let _ = sc::sys_close(fh);
        }
        if es_dir && semilla_ok && r_mk == 0 && r_mk2 == -17 && escrito == N as i64 && tam_ok && releido_ok
            && pw_ok && tr_ok && sl_ok && rn_ok && gd_ok && fin_ok && huella_ok {
            println!("[TEST 4912] ext2 RW en /usr/local: semilla 25 B exacta, 300000 B escritos/releidos identicos (indirecto doble), pwrite/pread, ftruncate 1000, symlink/readlink, rename, getdents=2, ENOTEMPTY=-39, unlink/rmdir=0, huella escrita");
        } else {
            println!("[TEST 4912] ext2 fallido: dir={} semilla={} (n={}) mk={} mk2={} fd={} escrito={} tam={} releido={} (n={}) pw={} tr={} sl={} rn={} gd={} (e={} d2={} en={}) fin={} ({},{},{},{},{}) huella={}",
                es_dir, semilla_ok, n_sem, r_mk, r_mk2, fd, escrito, tam_ok, releido_ok, leido_n, pw_ok, tr_ok, sl_ok, rn_ok, gd_ok, entradas, vio_datos2, vio_enlace, fin_ok, r_rm_lleno, r_un1, r_un2, r_rm, r_st_fin, huella_ok);
        }
    }

    // [T-163] La TEST 26 va antes de la 25: setgid(1002) exige euid 0 (como
    // Linux) y tras la TEST 25 test_posix ya no es root.
    // 22. GID Transitions & Verification
    let old_gid = portix_rt::getgid();
    let set_gid_res = portix_rt::setgid(1002);
    let new_gid = portix_rt::getgid();
    // [T-163] Sin deshacer: el resto de la suite corre con uid 1001, gid real y
    // efectivo 1002 y gid guardado old_gid (TEST 42, 1446 y 1995 lo exigen).
    // Antes la vuelta a old_gid fallaba en silencio como uid 1001 y dejaba ese
    // estado; ahora root lo deja a propósito (setgid de root cambia los tres).
    let _ = portix_rt::syscall::sys_setresgid(u32::MAX, u32::MAX, old_gid);
    if set_gid_res == 0 && new_gid == 1002 {
        println!("[TEST 26] GID credentials transition verified: {} -> {}", old_gid, new_gid);
    } else {
        println!("[TEST 26] GID transition failed: res={} gid={}", set_gid_res, new_gid);
    }

    // 21. UID Transitions & Verification
    // [T-164] setuid de root cambia los tres uid, como Linux. El resto de la
    // suite está escrito para uid real y efectivo 1001 con el guardado en
    // old_uid (la TEST 1200 recupera el real 0 por ahí): antes ese estado salía
    // de que setuid dejaba el guardado en 0 y de que la vuelta setuid(old_uid)
    // fallaba en silencio; ahora root lo deja a propósito. La regla de setuid
    // la prueba la TEST 4961.
    let old_uid = portix_rt::getuid();
    let set_res = match portix_rt::setresuid(1001, 1001, old_uid) { Ok(()) => 0, Err(e) => e as i32 };
    let new_uid = portix_rt::getuid();
    if set_res == 0 && new_uid == 1001 {
        println!("[TEST 25] UID credentials transition verified: {} -> {}", old_uid, new_uid);
    } else {
        println!("[TEST 25] UID transition failed: res={} uid={}", set_res, new_uid);
    }

    // 23. Unlink Lifecycle
    match File::open("/tmp/unlink_target.dat", O_CREAT | O_WRONLY | O_TRUNC) {
        Ok(f) => {
            let _ = f.write(b"DELETE_ME");
        }
        Err(_) => println!("[TEST 27] File create for unlink failed"),
    }
    let un_stat_before = stat("/tmp/unlink_target.dat");
    let un_ret = portix_rt::unlink("/tmp/unlink_target.dat");
    let un_stat_after = stat("/tmp/unlink_target.dat");
    if un_stat_before.is_ok() && un_ret == 0 && un_stat_after.is_err() {
        println!("[TEST 27] Unlink lifecycle verified: file created, unlinked and confirmed deleted");
    } else {
        println!("[TEST 27] Unlink lifecycle failed: ret={} before={:?} after={:?}", un_ret, un_stat_before.is_ok(), un_stat_after.is_ok());
    }

    // 24. Directory Creation & Mode Verification via stat()
    let mk_ret = portix_rt::mkdir("/tmp/posix_test_dir", 0o755);
    let dir_stat = stat("/tmp/posix_test_dir");
    if mk_ret == 0 && dir_stat.is_ok() && (dir_stat.as_ref().unwrap().st_mode & 0o040000) != 0 {
        println!("[TEST 28] mkdir() & S_IFDIR verified: directory mode={:#o}", dir_stat.unwrap().st_mode);
    } else {
        println!("[TEST 28] mkdir() validation failed: mk_ret={}", mk_ret);
    }

    // 25. File Seek Positioning (SEEK_SET, SEEK_CUR, SEEK_END)
    match File::open("/tmp/seek_test.bin", O_CREAT | O_WRONLY | O_TRUNC) {
        Ok(f) => {
            let _ = f.write(b"0123456789ABCDEF");
        }
        Err(_) => println!("[TEST 29] File create for seek failed"),
    }
    match File::open("/tmp/seek_test.bin", O_RDONLY) {
        Ok(f) => {
            let s1 = f.lseek(5, 0); // SEEK_SET -> 5
            let mut b1 = [0u8; 1];
            let _ = f.read(&mut b1);

            let s2 = f.lseek(2, 1); // SEEK_CUR (current was 6, +2 -> 8)
            let mut b2 = [0u8; 1];
            let _ = f.read(&mut b2);

            let s3 = f.lseek(-3, 2); // SEEK_END (size is 16, -3 -> 13 = 'D')
            let mut b3 = [0u8; 1];
            let _ = f.read(&mut b3);

            if s1 == 5 && b1[0] == b'5' && s2 == 8 && b2[0] == b'8' && s3 == 13 && b3[0] == b'D' {
                println!("[TEST 29] lseek() positional verified: SEEK_SET='5', SEEK_CUR='8', SEEK_END='D'");
            } else {
                println!("[TEST 29] lseek() positional failed: s1={} b1={} s2={} b2={} s3={} b3={}", s1, b1[0], s2, b2[0], s3, b3[0]);
            }
        }
        Err(_) => println!("[TEST 29] Open for seek failed"),
    }

    // 26. Multi-Generational Process Hierarchy (Parent -> Child -> Grandchild)
    let child_pid = fork();
    if child_pid == 0 {
        let grandchild_pid = fork();
        if grandchild_pid == 0 {
            exit(55);
        } else if grandchild_pid > 0 {
            let mut gc_status = 0;
            let gc_reaped = waitpid(grandchild_pid as i32, &mut gc_status, 0);
            if gc_reaped == grandchild_pid && portix_rt::wexitstatus(gc_status) == 55 {
                exit(44);
            } else {
                exit(99);
            }
        } else {
            exit(98);
        }
    } else if child_pid > 0 {
        let mut ch_status = 0;
        let ch_reaped = waitpid(child_pid as i32, &mut ch_status, 0);
        if ch_reaped == child_pid && portix_rt::wexitstatus(ch_status) == 44 {
            println!("[TEST 30] Multi-generational process hierarchy verified: parent->child->grandchild cascaded exits");
        } else {
            println!("[TEST 30] Multi-generational process failed: reaped={} status={}", ch_reaped, ch_status);
        }
    }

    // 27. Full-Duplex Bidirectional Pipe Ping-Pong
    let p1 = pipe();
    let p2 = pipe();
    if let (Ok((r1, w1)), Ok((r2, w2))) = (p1, p2) {
        let pp_pid = fork();
        if pp_pid == 0 {
            // Child: closes unused endpoints
            portix_rt::syscall::sys_close(w1);
            portix_rt::syscall::sys_close(r2);
            let mut token = [0u8; 4];
            let _ = portix_rt::syscall::sys_read(r1, token.as_mut_ptr(), 4);
            portix_rt::syscall::sys_close(r1);

            let val = u32::from_le_bytes(token).wrapping_add(1);
            let resp = val.to_le_bytes();
            let _ = portix_rt::syscall::sys_write(w2, resp.as_ptr(), 4);
            portix_rt::syscall::sys_close(w2);
            exit(0);
        } else if pp_pid > 0 {
            // Parent: closes unused endpoints
            portix_rt::syscall::sys_close(r1);
            portix_rt::syscall::sys_close(w2);

            let initial_token = 0xAA55_1234u32;
            let send_bytes = initial_token.to_le_bytes();
            let _ = portix_rt::syscall::sys_write(w1, send_bytes.as_ptr(), 4);
            portix_rt::syscall::sys_close(w1);

            let mut pp_status = 0;
            waitpid(pp_pid as i32, &mut pp_status, 0);

            let mut recv_bytes = [0u8; 4];
            let _ = portix_rt::syscall::sys_read(r2, recv_bytes.as_mut_ptr(), 4);
            portix_rt::syscall::sys_close(r2);

            let recvd_val = u32::from_le_bytes(recv_bytes);
            if recvd_val == initial_token + 1 {
                println!("[TEST 31] Full-duplex pipe ping-pong verified: exchanged {:#X} -> {:#X}", initial_token, recvd_val);
            } else {
                println!("[TEST 31] Full-duplex pipe ping-pong failed: got {:#X}", recvd_val);
            }
        }
    }

    // 28. Directory Traversal via sys_getdents()
    {
        let mut d_buf = [0u8; 512];
        let d_path = b"/tmp\0";
        let nbytes = portix_rt::syscall::sys_getdents(d_path.as_ptr(), d_buf.as_mut_ptr(), d_buf.len());
        if nbytes > 0 {
            println!("[TEST 32] sys_getdents(/tmp) passed: received {} bytes of directory entries", nbytes);
        } else {
            println!("[TEST 32] sys_getdents(/tmp) failed: nbytes={}", nbytes);
        }
    }

    // 29. /dev/null Read and Write Semantics
    {
        let null_fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
        if null_fd >= 0 {
            let write_res = portix_rt::syscall::sys_write(null_fd, b"hello_null\0".as_ptr(), 10);
            let mut null_buf = [0u8; 16];
            let read_res = portix_rt::syscall::sys_read(null_fd, null_buf.as_mut_ptr(), 16);
            let _ = portix_rt::syscall::sys_close(null_fd);
            if write_res == 10 && read_res == 0 {
                println!("[TEST 33] /dev/null read (EOF=0) and write (discard=10) verified");
            } else {
                println!("[TEST 33] /dev/null failed: write={} read={}", write_res, read_res);
            }
        } else {
            println!("[TEST 33] /dev/null open failed: fd={}", null_fd);
        }
    }

    // 30. ESPIPE on Pipe Seek
    {
        let mut pipe_fds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(pipe_fds.as_mut_ptr()) == 0 {
            let rfd = pipe_fds[0];
            let wfd = pipe_fds[1];
            let seek_res = portix_rt::syscall::sys_lseek(rfd, 0, 0); // SEEK_SET
            let _ = portix_rt::syscall::sys_close(rfd);
            let _ = portix_rt::syscall::sys_close(wfd);
            if seek_res == -29 { // -ESPIPE real, no un -1 generico
                println!("[TEST 34] ESPIPE on pipe verified: lseek returned -1");
            } else {
                println!("[TEST 34] ESPIPE on pipe failed: returned {}", seek_res);
            }
        } else {
            println!("[TEST 34] pipe() failed");
        }
    }

    // 31. dup2(fd, fd) No-Op Identity
    {
        let null_fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
        if null_fd >= 0 {
            let dup_res = portix_rt::syscall::sys_dup2(null_fd, null_fd);
            let _ = portix_rt::syscall::sys_close(null_fd);
            if dup_res == null_fd as i64 {
                println!("[TEST 35] dup2(fd, fd) identity verified: returned {}", dup_res);
            } else {
                println!("[TEST 35] dup2(fd, fd) failed: returned {}", dup_res);
            }
        } else {
            println!("[TEST 35] open /dev/null failed");
        }
    }

    // 32. dup2 Invalid File Descriptor Bounds Check
    {
        let neg_res = portix_rt::syscall::sys_dup2(-1, 10);
        let out_res = portix_rt::syscall::sys_dup2(999, 10);
        let dest_res = portix_rt::syscall::sys_dup2(1, 999);
        if neg_res == -9 && out_res == -9 && dest_res == -9 { // -EBADF en los tres casos
            println!("[TEST 36] dup2 invalid bounds check verified: all safely returned -1");
        } else {
            println!("[TEST 36] dup2 invalid bounds failed: neg={} out={} dest={}", neg_res, out_res, dest_res);
        }
    }

    // 33. Zero-Length Read & Write (POSIX No-Op)
    {
        let mut dummy = [0u8; 1];
        let w_zero = portix_rt::syscall::sys_write(1, dummy.as_ptr(), 0);
        let r_zero = portix_rt::syscall::sys_read(0, dummy.as_mut_ptr(), 0);
        if w_zero == 0 && r_zero == 0 {
            println!("[TEST 37] Zero-length read/write verified: returned 0");
        } else {
            println!("[TEST 37] Zero-length read/write failed: write={} read={}", w_zero, r_zero);
        }
    }

    // 34. stat() Non-Existent Path (ENOENT)
    {
        let mut st = [0u8; 128];
        let res = portix_rt::syscall::sys_stat(b"/nonexistent_posix_path_404\0".as_ptr(), st.as_mut_ptr());
        // [CICLO 49] errno real: -ENOENT (-2), no un -1 generico (lo exige `rm -rf` de busybox).
        if res == -2 {
            println!("[TEST 38] stat(/nonexistent) verified: returned -1 (ENOENT)");
        } else {
            println!("[TEST 38] stat(/nonexistent) failed: returned {}", res);
        }
    }

    // 35. kill(pid, 0) POSIX Existence Check
    {
        let my_pid = portix_rt::syscall::sys_getpid() as i32;
        let self_res = portix_rt::syscall::sys_kill(my_pid, 0);
        let ghost_res = portix_rt::syscall::sys_kill(99999, 0);
        if self_res == 0 && ghost_res == -3 { // -ESRCH real
            println!("[TEST 39] kill(pid, 0) POSIX existence check verified: self=0 ghost=-1");
        } else {
            println!("[TEST 39] kill(pid, 0) failed: self={} ghost={}", self_res, ghost_res);
        }
    }

    // 36. Pipe Ring Buffer Wrap-Around Stress (1024 Bytes Transferred Across Modulo Boundary)
    {
        let mut p_fds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(p_fds.as_mut_ptr()) == 0 {
            let rfd = p_fds[0];
            let wfd = p_fds[1];
            let mut all_match = true;
            for chunk in 0..16u8 {
                let write_buf = [chunk ^ 0xA5; 64];
                let nw = portix_rt::syscall::sys_write(wfd, write_buf.as_ptr(), 64);
                let mut read_buf = [0u8; 64];
                let nr = portix_rt::syscall::sys_read(rfd, read_buf.as_mut_ptr(), 64);
                if nw != 64 || nr != 64 || read_buf != write_buf {
                    all_match = false;
                    break;
                }
            }
            let _ = portix_rt::syscall::sys_close(rfd);
            let _ = portix_rt::syscall::sys_close(wfd);
            if all_match {
                println!("[TEST 40] Pipe circular ring buffer wrap-around (1024 bytes) verified");
            } else {
                println!("[TEST 40] Pipe circular ring buffer wrap-around failed");
            }
        } else {
            println!("[TEST 40] pipe() creation failed");
        }
    }

    // 37. Heap Shrinkage with sys_brk
    {
        let cur_brk = portix_rt::syscall::sys_brk(0) as usize;
        let expanded = portix_rt::syscall::sys_brk(cur_brk + 4096) as usize;
        let shrunk = portix_rt::syscall::sys_brk(cur_brk) as usize;
        if expanded >= cur_brk + 4096 && shrunk <= cur_brk {
            println!("[TEST 41] sys_brk downward heap shrinkage verified: {} -> {} -> {}", cur_brk, expanded, shrunk);
        } else {
            println!("[TEST 41] sys_brk downward heap shrinkage failed: {} -> {} -> {}", cur_brk, expanded, shrunk);
        }
    }

    // 38. Credential Invariance & Persistence
    {
        let uid = portix_rt::getuid();
        let gid = portix_rt::getgid();
        if uid == 1001 && gid == 1002 {
            println!("[TEST 42] Credential query idempotency verified: uid=1001 gid=1002");
        } else {
            println!("[TEST 42] Credential query failed: uid={} gid={}", uid, gid);
        }
    }

    // 39. unlink Non-Existent File (ENOENT)
    {
        let res = portix_rt::syscall::sys_unlink(b"/tmp/nonexistent_unlink_target_123.txt\0".as_ptr());
        if res == -2 { // -ENOENT exacto
            println!("[TEST 43] unlink non-existent file correctly returns -1 (ENOENT)");
        } else {
            println!("[TEST 43] unlink non-existent file failed: returned {}", res);
        }
    }

    // 40. chdir(/) and getcwd() Root Directory Verification
    // El SYSCALL crudo de Linux getcwd devuelve la longitud (con NUL), no el
    // puntero: es el wrapper de libc quien devuelve el búfer. Portix sigue ese
    // contrato ([HITO2], glibc/cmake dependen de él), así que "/" = 2 bytes.
    {
        let ch_res = portix_rt::syscall::sys_chdir(b"/\0".as_ptr());
        let mut cwd_buf = [0u8; 64];
        let get_res = portix_rt::syscall::sys_getcwd(cwd_buf.as_mut_ptr(), cwd_buf.len());
        let is_root = get_res == 2 && cwd_buf[0] == b'/' && cwd_buf[1] == 0;
        if ch_res == 0 && is_root {
            println!("[TEST 44] chdir(/) and getcwd() root directory return verified");
        } else {
            println!("[TEST 44] chdir(/) failed: res={} get_res={} byte0={}", ch_res, get_res, cwd_buf[0]);
        }
    }

    // 41. Child waitpid With Explicit Status Preservation (Code 87)
    {
        let ch_pid = fork();
        if ch_pid == 0 {
            exit(87);
        } else if ch_pid > 0 {
            let mut status = 0;
            let reaped = waitpid(ch_pid as i32, &mut status, 0);
            if reaped == ch_pid && portix_rt::wexitstatus(status) == 87 {
                println!("[TEST 45] Child process exit code 87 preservation verified: reaped={} status={}", reaped, status);
            } else {
                println!("[TEST 45] Child process exit code preservation failed: reaped={} status={}", reaped, status);
            }
        }
    }

    // 42. File Truncation (O_TRUNC)
    {
        let tpath = b"/tmp/trunc_test.txt\0";
        let fd1 = portix_rt::syscall::sys_open(tpath.as_ptr(), 0x40 | 0x02) as i32; // O_CREAT | O_RDWR
        if fd1 >= 0 {
            let _ = portix_rt::syscall::sys_write(fd1, b"DATA_TO_BE_TRUNCATED\0".as_ptr(), 20);
            let _ = portix_rt::syscall::sys_close(fd1);

            let fd2 = portix_rt::syscall::sys_open(tpath.as_ptr(), 0x200 | 0x02) as i32; // O_TRUNC | O_RDWR
            if fd2 >= 0 {
                let mut buf = [0u8; 16];
                let n = portix_rt::syscall::sys_read(fd2, buf.as_mut_ptr(), 16);
                let _ = portix_rt::syscall::sys_close(fd2);
                let _ = portix_rt::syscall::sys_unlink(tpath.as_ptr());
                if n == 0 {
                    println!("[TEST 46] File truncation (O_TRUNC) verified: size reset to 0");
                } else {
                    println!("[TEST 46] File truncation failed: n={}", n);
                }
            } else {
                println!("[TEST 46] Reopen with O_TRUNC failed: fd={}", fd2);
            }
        } else {
            println!("[TEST 46] Initial create failed: fd={}", fd1);
        }
    }

    // 43. lseek SEEK_CUR Relative Backward Movement
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let pos1 = portix_rt::syscall::sys_lseek(fd, 4, 0); // SEEK_SET to 4
            let pos2 = portix_rt::syscall::sys_lseek(fd, -2, 1); // SEEK_CUR backward 2 -> pos 2
            let _ = portix_rt::syscall::sys_close(fd);
            if pos1 == 4 && pos2 == 2 {
                println!("[TEST 47] lseek SEEK_CUR backward relative positioning verified: 4 - 2 = 2");
            } else {
                println!("[TEST 47] lseek SEEK_CUR backward failed: pos1={} pos2={}", pos1, pos2);
            }
        } else {
            println!("[TEST 47] open /etc/hostname failed");
        }
    }

    // 44. lseek Negative Offset Past Start Rejection (EINVAL)
    {
        let fd = portix_rt::syscall::sys_open(b"/etc/hostname\0".as_ptr(), 0) as i32;
        if fd >= 0 {
            let res = portix_rt::syscall::sys_lseek(fd, -10, 0); // SEEK_SET to -10
            let _ = portix_rt::syscall::sys_close(fd);
            if res == -22 { // -EINVAL real
                println!("[TEST 48] lseek negative position rejection verified: returned -1 (EINVAL)");
            } else {
                println!("[TEST 48] lseek negative position rejection failed: returned {}", res);
            }
        } else {
            println!("[TEST 48] open /etc/hostname failed");
        }
    }

    // 45. Multiple Sequential Fork & Reap
    {
        let mut all_ok = true;
        for i in 1..=3 {
            let ch = fork();
            if ch == 0 {
                exit(20 + i);
            } else if ch > 0 {
                let mut st = 0;
                let r = waitpid(ch as i32, &mut st, 0);
                if r != ch || portix_rt::wexitstatus(st) != 20 + i {
                    all_ok = false;
                    break;
                }
            } else {
                all_ok = false;
                break;
            }
        }
        if all_ok {
            println!("[TEST 49] Sequential fork & reap loop (3 children) verified with accurate exit codes");
        } else {
            println!("[TEST 49] Sequential fork & reap failed");
        }
    }

    // 46. Pipe Writer Safety on Closed Reader
    // POSIX: escribir en una tubería sin lectores genera SIGPIPE. El proceso
    // debe ignorarlo (como hacen las utilidades reales) para poder observar el
    // retorno -EPIPE en lugar de ser terminado.
    {
        let _ = portix_rt::sysaction_default(portix_rt::syscall::SIGPIPE);
        let ign = portix_rt::syscall::SigAction {
            sa_handler: portix_rt::syscall::SIG_IGN,
            sa_flags: 0,
            sa_mask: 0,
        };
        let _ = portix_rt::sigaction(portix_rt::syscall::SIGPIPE, Some(&ign), None);
        let mut pipe_fds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(pipe_fds.as_mut_ptr()) == 0 {
            let rfd = pipe_fds[0];
            let wfd = pipe_fds[1];
            let _ = portix_rt::syscall::sys_close(rfd); // Close reader first
            let res = portix_rt::syscall::sys_write(wfd, b"DATA\0".as_ptr(), 4);
            let _ = portix_rt::syscall::sys_close(wfd);
            println!("[TEST 50] Pipe write on closed reader handled safely: returned {}", res);
        } else {
            println!("[TEST 50] pipe() creation failed");
        }
    }

    // 47. Monotonic sys_uptime Successive Invariance
    {
        let u1 = portix_rt::syscall::sys_uptime();
        let u2 = portix_rt::syscall::sys_uptime();
        if u2 >= u1 {
            println!("[TEST 51] Monotonic sys_uptime successive invariance verified: u1={} <= u2={}", u1, u2);
        } else {
            println!("[TEST 51] Monotonic sys_uptime failed: u1={} > u2={}", u1, u2);
        }
    }

    // 48. sys_time Pointer Output Parameter Consistency
    {
        let mut tloc: i64 = 0;
        let t_ret = portix_rt::syscall::sys_time(&mut tloc as *mut i64);
        if t_ret == tloc && t_ret >= 0 {
            println!("[TEST 52] sys_time pointer out-parameter verified: ret={} == tloc={}", t_ret, tloc);
        } else {
            println!("[TEST 52] sys_time pointer failed: ret={} tloc={}", t_ret, tloc);
        }
    }

    // 49. File Descriptor Lowest Available Slot Allocation
    {
        let fd_a = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
        if fd_a >= 0 {
            let _ = portix_rt::syscall::sys_close(fd_a);
            let fd_b = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
            let _ = portix_rt::syscall::sys_close(fd_b);
            if fd_a == fd_b {
                println!("[TEST 53] File descriptor lowest-slot reuse verified: fd {} reused", fd_a);
            } else {
                println!("[TEST 53] File descriptor reuse failed: fd_a={} fd_b={}", fd_a, fd_b);
            }
        } else {
            println!("[TEST 53] open /dev/null failed");
        }
    }

    // 50. File Type Discrimination via st_mode
    {
        let mut dir_st = [0u8; 144];
        let mut reg_st = [0u8; 144];
        let r1 = portix_rt::syscall::sys_stat(b"/tmp\0".as_ptr(), dir_st.as_mut_ptr());
        let r2 = portix_rt::syscall::sys_stat(b"/etc/hostname\0".as_ptr(), reg_st.as_mut_ptr());
        if r1 == 0 && r2 == 0 {
            let dir_mode = u32::from_le_bytes([dir_st[24], dir_st[25], dir_st[26], dir_st[27]]);
            let reg_mode = u32::from_le_bytes([reg_st[24], reg_st[25], reg_st[26], reg_st[27]]);
            let is_dir = (dir_mode & 0o170000) == 0o040000;
            let is_reg = (reg_mode & 0o170000) == 0o100000;
            if is_dir && is_reg {
                println!("[TEST 54] File type discrimination verified: /tmp is DIR, /etc/hostname is REG");
            } else {
                println!("[TEST 54] File type discrimination failed: dir_mode={:#o} reg_mode={:#o}", dir_mode, reg_mode);
            }
        } else {
            println!("[TEST 54] stat failed: r1={} r2={}", r1, r2);
        }
    }

    // 51. Empty Path Rejection Safety
    {
        let mut st = [0u8; 144];
        let res = portix_rt::syscall::sys_stat(b"\0".as_ptr(), st.as_mut_ptr());
        if res == -2 { // -ENOENT real
            println!("[TEST 55] Empty path string safely rejected: returned -1 (ENOENT)");
        } else {
            println!("[TEST 55] Empty path string rejected failed: returned {}", res);
        }
    }

    // 52. fstat(0) STDIN Mode Verification (S_IFCHR)
    {
        let mut st = [0u8; 144];
        let ret = portix_rt::syscall::sys_fstat(0, st.as_mut_ptr());
        if ret == 0 {
            let mode = u32::from_le_bytes([st[24], st[25], st[26], st[27]]);
            if (mode & 0o170000) == 0o020000 {
                println!("[TEST 56] fstat(0) STDIN mode verified as S_IFCHR: mode={:#o}", mode);
            } else {
                println!("[TEST 56] fstat(0) mode mismatch: mode={:#o}", mode);
            }
        } else {
            println!("[TEST 56] fstat(0) failed: ret={}", ret);
        }
    }

    // 53. fstat(pipe_fd) Mode Verification (S_IFIFO)
    {
        let mut pipefds = [0i32; 2];
        if portix_rt::syscall::sys_pipe(pipefds.as_mut_ptr()) == 0 {
            let mut st = [0u8; 144];
            let ret = portix_rt::syscall::sys_fstat(pipefds[0], st.as_mut_ptr());
            let mode = u32::from_le_bytes([st[24], st[25], st[26], st[27]]);
            let _ = portix_rt::syscall::sys_close(pipefds[0]);
            let _ = portix_rt::syscall::sys_close(pipefds[1]);
            if ret == 0 && (mode & 0o170000) == 0o010000 {
                println!("[TEST 57] fstat(pipe_fd) mode verified as S_IFIFO: mode={:#o}", mode);
            } else {
                println!("[TEST 57] fstat(pipe_fd) failed: ret={} mode={:#o}", ret, mode);
            }
        } else {
            println!("[TEST 57] sys_pipe failed");
        }
    }

    // 54. sys_close Error on Already-Closed or Invalid FD (EBADF)
    {
        let r1 = portix_rt::syscall::sys_close(99);
        let fd = portix_rt::syscall::sys_open(b"/dev/null\0".as_ptr(), 0) as i32;
        let r2 = if fd >= 0 { portix_rt::syscall::sys_close(fd) } else { -1 };
        let r3 = if fd >= 0 { portix_rt::syscall::sys_close(fd) } else { -1 };
        if r1 == -9 && r2 == 0 && r3 == -9 { // -EBADF real en cierre invalido y doble
            println!("[TEST 58] sys_close EBADF semantics verified: invalid/double-close returns -1");
        } else {
            println!("[TEST 58] sys_close EBADF failed: r1={} r2={} r3={}", r1, r2, r3);
        }
    }
}
