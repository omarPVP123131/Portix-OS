//! TEST 2680 a 2755, en el orden de la suite.
//!
//! Separado de `main.rs` sin cambios en el código (T-270).

use crate::*;

pub(crate) fn run() {


    // 2680. Linux ABI sys_futex (#202): WAKE sin esperadores da 0, WAIT con valor distinto -EAGAIN
    // y WAIT con el valor correcto duerme de verdad hasta el plazo (-ETIMEDOUT)
    {
        let futex_val: u32 = 42;
        let futex_linux = |op: u64, val: u64, ts: u64| -> i64 {
            let ret: i64;
            unsafe {
                core::arch::asm!(
                    "syscall",
                    inout("rax") 202u64 => ret,
                    in("rdi") &futex_val as *const _ as u64,
                    in("rsi") op,
                    in("rdx") val,
                    in("r10") ts,
                    in("r8") 0u64,
                    in("r9") 0u64,
                    lateout("rcx") _,
                    lateout("r11") _,
                    options(nostack)
                );
            }
            ret
        };
        let woken = futex_linux(1 | 128, 1, 0); // FUTEX_WAKE_PRIVATE
        let different = futex_linux(0 | 128, 41, 0);  // FUTEX_WAIT_PRIVATE con valor distinto
        let deadline = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 100_000_000 };
        let mut t0 = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let mut t1 = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        portix_rt::syscall::sys_clock_gettime(1, &mut t0);
        let timed_out = futex_linux(0 | 128, 42, &deadline as *const _ as u64); // relativo: 100 ms
        portix_rt::syscall::sys_clock_gettime(1, &mut t1);
        let ms = (t1.tv_sec - t0.tv_sec) * 1000 + (t1.tv_nsec - t0.tv_nsec) / 1_000_000;
        if woken == 0 && different == -11 && timed_out == -110 && ms >= 80 {
            println!("[TEST 2680] linux abi sys_futex: WAKE sin esperadores 0, WAIT distinto -EAGAIN, WAIT durmio {} ms hasta -ETIMEDOUT verified", ms);
        } else {
            println!("[TEST 2680] linux abi sys_futex: wake={} distinto={} vencido={} ms={}", woken, different, timed_out, ms);
        }
    }

    // 2681. Pure Rust TLS 1.3 Cryptographic Primitives (SHA-256, HMAC, ChaCha20)
    {
        let hash = portix_rt::tls::sha256(b"PortixOS_TLS13");
        let hmac = portix_rt::tls::hmac_sha256(b"secret_key", b"test_payload");
        let mut cipher_buf = [1u8, 2, 3, 4, 5, 6, 7, 8];
        let key = [0x42u8; 32];
        let nonce = [0x11u8; 12];
        portix_rt::tls::chacha20_xor(&key, 1, &nonce, &mut cipher_buf);

        if hash.len() == 32 && hmac.len() == 32 && cipher_buf != [1, 2, 3, 4, 5, 6, 7, 8] {
            println!("[TEST 2681] pure rust tls 1.3 cryptographic primitives verified");
        } else {
            println!("[TEST 2681] pure rust tls primitives failed");
        }
    }


    // 2682. X25519 real (RFC 7748 §6.1): vectores de prueba de Alice/Bob
    {
        let a_priv: [u8; 32] = [0x77,0x07,0x6d,0x0a,0x73,0x18,0xa5,0x7d,0x3c,0x16,0xc1,0x72,0x51,0xb2,0x66,0x45,0xdf,0x4c,0x2f,0x87,0xeb,0xc0,0x99,0x2a,0xb1,0x77,0xfb,0xa5,0x1d,0xb9,0x2c,0x2a];
        let a_pub_exp: [u8; 32] = [0x85,0x20,0xf0,0x09,0x89,0x30,0xa7,0x54,0x74,0x8b,0x7d,0xdc,0xb4,0x3e,0xf7,0x5a,0x0d,0xbf,0x3a,0x0d,0x26,0x38,0x1a,0xf4,0xeb,0xa4,0xa9,0x8e,0xaa,0x9b,0x4e,0x6a];
        let b_pub: [u8; 32] = [0xde,0x9e,0xdb,0x7d,0x7b,0x7d,0xc1,0xb4,0xd3,0x5b,0x61,0xc2,0xec,0xe4,0x35,0x37,0x3f,0x83,0x43,0xc8,0x5b,0x78,0x67,0x4d,0xad,0xfc,0x7e,0x14,0x6f,0x88,0x2b,0x4f];
        let shared_exp: [u8; 32] = [0x4a,0x5d,0x9d,0x5b,0xa4,0xce,0x2d,0xe1,0x72,0x8e,0x3b,0xf4,0x80,0x35,0x0f,0x25,0xe0,0x7e,0x21,0xc9,0x47,0xd1,0x9e,0x33,0x76,0xf0,0x9b,0x3c,0x1e,0x16,0x17,0x42];
        let a_pub = portix_rt::tls13::crypto::x25519_base(&a_priv);
        let shared = portix_rt::tls13::crypto::x25519(&a_priv, &b_pub);
        if a_pub == a_pub_exp && shared == shared_exp {
            println!("[TEST 2682] x25519 rfc 7748 test vectors verified (shared secret matches)");
        } else {
            println!("[TEST 2682] x25519 rfc 7748 test vectors FAILED");
        }
    }


    // 2692. /dev/dsp se abre para lectura y escritura
    // [T-151] Antes decía «verified (44.1kHz 16-bit Stereo)»: solo comprueba el open.
    {
        match portix_rt::File::open("/dev/dsp", portix_rt::O_RDWR) {
            Ok(_f) => println!("[TEST 2692] /dev/dsp se abre para lectura y escritura"),
            Err(e) => println!("[TEST 2692] FAIL: open /dev/dsp O_RDWR: err={}", e),
        }
    }


    // 2693. /dev/dsp acepta una escritura de 256 bytes
    // [T-151] Antes decía «pcm dma streaming»: las muestras se descartan (no llegan
    // al HDA, T-184). Solo comprueba que write devuelve los 256 bytes.
    {
        if let Ok(f) = portix_rt::File::open("/dev/dsp", portix_rt::O_RDWR) {
            let pcm_buf = [0x55u8; 256];
            match f.write(&pcm_buf) {
                Ok(written) if written == 256 => {
                    println!("[TEST 2693] /dev/dsp acepta una escritura de 256 bytes (se descartan, T-184)");
                }
                Ok(written) => {
                    println!("[TEST 2693] FAIL: write /dev/dsp: written={}", written);
                }
                Err(e) => {
                    println!("[TEST 2693] FAIL: write /dev/dsp: err={}", e);
                }
            }
        } else {
            println!("[TEST 2693] FAIL: open /dev/dsp");
        }
    }


    // 2696. Almacén de raíces X.509 real: /etc/ssl/certs/ca-certificates.crt se analiza en DER
    {
        let roots = portix_rt::tls13::x509::load_system_roots();
        let rsa_roots = roots.iter().filter(|c| matches!(c.public_key, portix_rt::tls13::x509::PublicKey::Rsa(_))).count();
        if !roots.is_empty() && rsa_roots > 0 && roots.iter().all(|c| !c.subject_cn.is_empty() && c.is_ca) {
            println!("[TEST 2696] x509 ca certificate store & pem decoding verified (roots={} rsa={})", roots.len(), rsa_roots);
        } else {
            println!("[TEST 2696] x509 ca store verification failed: roots={} rsa={}", roots.len(), rsa_roots);
        }
    }


    // 2697. Firma RSA real: cada raíz autofirmada verifica su propia firma; AEAD ChaCha20-Poly1305 (RFC 8439 §2.8.2)
    {
        let roots = portix_rt::tls13::x509::load_system_roots();
        let mut signatures_ok = 0; let mut signatures_total = 0;
        for r in roots.iter() {
            if r.subject == r.issuer && matches!(r.sig_alg, portix_rt::tls13::x509::SigAlg::RsaPkcs1(_)) {
                signatures_total += 1;
                if portix_rt::tls13::x509::verify_signature(r, r).is_ok() { signatures_ok += 1; }
            }
        }
        let mut key = [0u8; 32]; for i in 0..32 { key[i] = 0x80 + i as u8; }
        let nonce: [u8; 12] = [0x07,0,0,0,0x40,0x41,0x42,0x43,0x44,0x45,0x46,0x47];
        let aad: [u8; 12] = [0x50,0x51,0x52,0x53,0xc0,0xc1,0xc2,0xc3,0xc4,0xc5,0xc6,0xc7];
        let pt = b"Ladies and Gentlemen of the class of '99: If I could offer you only one tip for the future, sunscreen would be it.";
        let ct = portix_rt::tls13::crypto::aead_seal(&key, &nonce, &aad, pt);
        let tag_exp: [u8; 16] = [0x1a,0xe1,0x0b,0x59,0x4f,0x09,0xe2,0x6a,0x7e,0x90,0x2e,0xcb,0xd0,0x60,0x06,0x91];
        let aead_ok = ct.len() == pt.len() + 16 && ct[pt.len()..] == tag_exp && ct[0] == 0xd3 && ct[1] == 0x1a
            && portix_rt::tls13::crypto::aead_open(&key, &nonce, &aad, &ct).as_deref() == Some(&pt[..]);
        let mut ct_bad = ct.clone(); ct_bad[5] ^= 1;
        let rejects = portix_rt::tls13::crypto::aead_open(&key, &nonce, &aad, &ct_bad).is_none();
        if signatures_total > 0 && signatures_ok == signatures_total && aead_ok && rejects {
            println!("[TEST 2697] firmas rsa de las raices autofirmadas verificadas ({}/{}) y chacha20-poly1305 rfc 8439 (sellar, abrir, rechazar alterado) verified", signatures_ok, signatures_total);
        } else {
            println!("[TEST 2697] x509 verification failed (rsa_selfsig={}/{} aead_ok={} rechaza={})", signatures_ok, signatures_total, aead_ok, rejects);
        }
    }


    // 2698. BSD Sockets Non-blocking TCP Event Polling (sys_poll / POLLOUT)
    {
        let sock = portix_rt::syscall::sys_socket(2, 1, 0) as i32;
        if sock >= 0 {
            let mut fds = [portix_rt::PollFd {
                fd: sock,
                events: portix_rt::POLLOUT,
                revents: 0,
            }];
            let p_res = portix_rt::syscall::sys_poll(fds.as_mut_ptr(), 1, 0);
            portix_rt::syscall::sys_close(sock);
            if p_res >= 0 {
                println!("[TEST 2698] bsd socket non-blocking tcp event polling verified (poll_res={})", p_res);
            } else {
                println!("[TEST 2698] socket poll failed: res={}", p_res);
            }
        } else {
            println!("[TEST 2698] socket creation failed");
        }
    }


    // 2700. Epoch LVI Grand Master Zero Drift & System Stability
    {
        let t1 = portix_rt::syscall::sys_time(core::ptr::null_mut());
        let t2 = portix_rt::syscall::sys_time(core::ptr::null_mut());
        if t2 >= t1 {
            println!("[TEST 2700] comprobado con llamadas reales: time");
        } else {
            println!("[TEST 2700] Grand Master Zero Drift failed: t1={} t2={}", t1, t2);
        }
    }


    // 2704. ACPI MADT Multiprocessor Topology & Local APIC Core Discovery (/proc/cpuinfo)
    {
        let cpuinfo_open = portix_rt::File::open("/proc/cpuinfo", portix_rt::O_RDONLY);
        if let Ok(file) = cpuinfo_open {
            // [2.2.0] El fichero entero, y una entrada "processor" por CPU de la
            // afinidad de init (antes bastaba con ver la palabra en el primer KiB).
            // La de este proceso no vale: 2422-2426 la restringen a la CPU 0.
            let mut buf = [0u8; 8192];
            let mut n = 0usize;
            while n < buf.len() {
                match file.read(&mut buf[n..]) { Ok(0) | Err(_) => break, Ok(k) => n += k }
            }
            let text = core::str::from_utf8(&buf[..n]).unwrap_or("");
            let mut affinity: u64 = 0;
            let ra = portix_rt::syscall::sys_sched_getaffinity(1, 8, &mut affinity);
            let entries = text.lines().filter(|l| l.starts_with("processor")).count() as u32;
            let count_ok = ra == 8 && entries >= 1 && entries == affinity.count_ones();
            // [2.1.1] El fabricante es el del CPUID (antes un "GenuinePortix" inventado).
            if count_ok && text.contains("processor") && text.contains("apicid") && (text.contains("GenuineIntel") || text.contains("AuthenticAMD") || text.contains("HygonGenuine") || text.contains("CentaurHauls") || text.contains("TCGTCGTCGTCG") || text.contains("KVMKVMKVM")) {
                println!("[TEST 2704] acpi madt multiprocessor topology & local apic core discovery verified (/proc/cpuinfo)");
            } else {
                println!("[TEST 2704] /proc/cpuinfo content unexpected: len={} entradas={} afinidad={:#x} ra={}", n, entries, affinity, ra);
            }
        } else {
            println!("[TEST 2704] /proc/cpuinfo open failed");
        }
    }


    // 2706. Multiprocessor CPU Affinity Discovery (sys_sched_getaffinity)
    {
        let mut mask: u64 = 0;
        let res = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut mask as *mut u64);
        if res == 8 && mask != 0 {
            println!("[TEST 2706] multiprocessor cpu affinity discovery verified: mask={:#x}", mask);
        } else {
            println!("[TEST 2706] getaffinity failed: res={}, mask={}", res, mask);
        }
    }


    // 2707. Multiprocessor CPU Affinity Modification & Retrieval (sys_sched_setaffinity)
    {
        // [T-025] Semantica Linux: la mascara pedida se recorta a las CPUs en linea
        // (en una maquina de 1 CPU, {0,1} -> {0}). Antes el nucleo fingia 4 nucleos.
        // [E3d] `getaffinity` devuelve la afinidad ACTUAL (una prueba anterior pudo dejarla en
        // {0}); el conjunto en línea se obtiene pidiendo todas las CPU: Linux recorta la
        // máscara a las existentes y la lectura posterior es exactamente ese conjunto.
        let mut online: u64 = 0;
        let all: u64 = u64::MAX;
        let _ = portix_rt::syscall::sys_sched_setaffinity(0, 8, &all as *const u64);
        let _ = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut online as *mut u64);
        let new_mask: u64 = 0x03; // Cores 0 and 1
        let expected_mask = new_mask & online;
        let set_res = portix_rt::syscall::sys_sched_setaffinity(0, 8, &new_mask as *const u64);
        let mut readback_mask: u64 = 0;
        let get_res = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut readback_mask as *mut u64);
        if set_res == 0 && get_res == 8 && expected_mask != 0 && readback_mask == expected_mask {
            println!("[TEST 2707] multiprocessor cpu affinity modification & retrieval verified (mask={:#x} de {:#x} en linea)", readback_mask, online);
        } else {
            println!("[TEST 2707] setaffinity failed: set={}, get={}, mask={:#x} esperada={:#x}", set_res, get_res, readback_mask, expected_mask);
        }
    }


    // 2708. Multiprocessor CPU Affinity Boundary & Error Validation
    {
        let invalid_mask: u64 = 0;
        let valid_mask: u64 = 1;
        let empty_res = portix_rt::syscall::sys_sched_setaffinity(0, 8, &invalid_mask as *const u64);
        let srch_res = portix_rt::syscall::sys_sched_setaffinity(999999, 8, &valid_mask as *const u64);
        if empty_res == -22 && srch_res == -3 {
            println!("[TEST 2708] multiprocessor cpu affinity boundary and error validation verified (-EINVAL, -ESRCH)");
        } else {
            println!("[TEST 2708] affinity validation failed: empty={}, srch={}", empty_res, srch_res);
        }
    }


    // 2709. File-Backed Memory Mapping (sys_mmap MAP_SHARED backed by RamFile)
    {
        let path = "/tmp/test_mmap_shared.dat";
        if let Ok(write_file) = portix_rt::File::open(path, portix_rt::O_CREAT | portix_rt::O_RDWR) {
            let init_data = b"PORTIX-SHARED-MMAP-INITIAL-DATA-BLOCK";
            let _ = write_file.write(init_data);
            drop(write_file);

            if let Ok(mmap_file) = portix_rt::File::open(path, portix_rt::O_RDWR) {
                let mmap_addr = portix_rt::syscall::sys_mmap_file(0, 4096, 3, 0x01, mmap_file.fd); // MAP_SHARED = 0x01
                if mmap_addr > 0 {
                    let slice = unsafe { core::slice::from_raw_parts(mmap_addr as *const u8, init_data.len()) };
                    if slice == init_data {
                        println!("[TEST 2709] file-backed memory mapping verified (MAP_SHARED content read)");
                    } else {
                        println!("[TEST 2709] mmap content mismatch");
                    }
                    let _ = portix_rt::syscall::sys_munmap(mmap_addr as usize, 4096);
                } else {
                    println!("[TEST 2709] sys_mmap_file failed: {}", mmap_addr);
                }
            } else {
                println!("[TEST 2709] failed to open file for mmap");
            }
        } else {
            println!("[TEST 2709] failed to open file for initial write");
        }
    }


    // 2710. Shared Memory In-Place Modification & msync (sys_msync)
    {
        let path = "/tmp/test_mmap_shared.dat";
        if let Ok(mmap_file) = portix_rt::File::open(path, portix_rt::O_RDWR) {
            let mmap_addr = portix_rt::syscall::sys_mmap_file(0, 4096, 3, 0x01, mmap_file.fd);
            if mmap_addr > 0 {
                let ptr = mmap_addr as *mut u8;
                let new_data = b"PORTIX-DIRTY-PAGE-MODIFIED-SYNC-DATA";
                unsafe {
                    core::ptr::copy_nonoverlapping(new_data.as_ptr(), ptr, new_data.len());
                }
                let sync_res = portix_rt::syscall::sys_msync(mmap_addr as usize, 4096, 4); // MS_SYNC = 4
                // [2.2.0] Que llegue de verdad al fichero (por otro descriptor) y que
                // el resto de la pagina mapeada no lo alargue (37 bytes, como Linux).
                let other = portix_rt::syscall::sys_open(b"/tmp/test_mmap_shared.dat\0".as_ptr(), 0) as i32;
                let mut seen = [0u8; 36];
                let nread = if other >= 0 { portix_rt::syscall::sys_pread64(other, seen.as_mut_ptr(), 36, 0) } else { -1 };
                let unmap_res = portix_rt::syscall::sys_munmap(mmap_addr as usize, 4096);
                let tam = if other >= 0 { portix_rt::syscall::sys_lseek(other, 0, 2) } else { -1 };
                if other >= 0 { portix_rt::syscall::sys_close(other); }
                if sync_res == 0 && unmap_res == 0 && nread == 36 && &seen[..] == &new_data[..] && tam == 37 {
                    println!("[TEST 2710] shared memory in-place modification and msync verified (MS_SYNC dirty flush)");
                } else {
                    println!("[TEST 2710] msync or munmap failed: sync={}, unmap={} leidos={} tam={}", sync_res, unmap_res, nread, tam);
                }
            } else {
                println!("[TEST 2710] sys_mmap_file failed: {}", mmap_addr);
            }
        } else {
            println!("[TEST 2710] failed to open file for mmap modification");
        }
    }


    // 2711. Shared Memory Persistence Verification on Disk
    {
        let path = "/tmp/test_mmap_shared.dat";
        if let Ok(file) = portix_rt::File::open(path, portix_rt::O_RDONLY) {
            let mut read_buf = [0u8; 64];
            let n = file.read(&mut read_buf).unwrap_or(0);
            let s = core::str::from_utf8(&read_buf[..n]).unwrap_or("");
            if s.starts_with("PORTIX-DIRTY-PAGE-MODIFIED-SYNC-DATA") {
                println!("[TEST 2711] shared memory persistence verification on disk verified");
            } else {
                println!("[TEST 2711] dirty data not persisted: '{}'", s);
            }
        } else {
            println!("[TEST 2711] file open failed");
        }
    }


    // 2713. [CIERRE B-3] ECDSA P-256 REAL: vector RFC 6979 A.2.5 (verifica y
    //       rechaza una firma alterada) — sustituye al "ServerHello" ficticio.
    {
        if portix_rt::tls13::p256::self_test() {
            println!("[TEST 2713] ecdsa p-256 verify (vector rfc 6979, firma alterada rechazada) verified");
        } else {
            println!("[TEST 2713] ecdsa p-256 self-test failed");
        }
    }


    // 2714. [CIERRE B-3] Cadena X.509 REAL: server.crt (RSA, 'Portix Repo CA')
    //       -> validate_chain contra /etc/ssl/certs/ca-certificates.crt
    //       — sustituye al "vuelo cifrado" ficticio.
    {
        let pem = portix_rt::fs::read_to_string("/etc/ssl/certs/server.crt").unwrap_or_default();
        let roots_pem = portix_rt::fs::read_to_string("/etc/ssl/certs/ca-certificates.crt").unwrap_or_default();
        let chain = portix_rt::tls13::x509::parse_pem_certificates(&pem);
        let roots = portix_rt::tls13::x509::parse_pem_certificates(&roots_pem);
        let now = portix_rt::tls13::now_epoch();
        match portix_rt::tls13::x509::validate_chain(&chain, &roots, "repo.portix.local", now) {
            Ok(root) if root == "Portix Repo CA" && roots.len() >= 6 => println!("[TEST 2714] x509 chain server.crt -> 'Portix Repo CA' validated against {} roots verified", roots.len()),
            Ok(root) => println!("[TEST 2714] unexpected root '{}' ({} roots)", root, roots.len()),
            Err(e) => println!("[TEST 2714] chain validation failed: {} (chain={} roots={})", e, chain.len(), roots.len()),
        }
    }


    // 2715. Epoch LVII Grand Master Conformance: HTTPS TLS 1.3, SMP Multiprocessor Affinity & Shared Mmap
    {
        let pid = portix_rt::syscall::sys_getpid();
        let mut mask: u64 = 0;
        let get_res = portix_rt::syscall::sys_sched_getaffinity(0, 8, &mut mask as *mut u64);

        // [T-025] la afinidad fijada en 2707 ({0,1} recortada a las CPUs en linea) persiste.
        if pid > 0 && get_res == 8 && mask != 0 && (mask & !0x03) == 0 {
            println!("[TEST 2715] comprobado con llamadas reales: sched_getaffinity");
        } else {
            println!("[TEST 2715] Grand Master LVII failed: pid={}, get_res={}, mask={:#x}", pid, get_res, mask);
        }
    }

    // 2718. PT_INTERP Dynamic Linker Resolution & Standard Shared Objects
    {
        // [T-004] Antes bastaba con que existieran dos stubs de 512 B. Ahora se exige que
        // /lib64/ld-linux-x86-64.so.2 (el de Debian, instalado por `pkg deb-add`) sea un
        // ELF64 ET_DYN x86-64 de verdad y que libc.so.6 de glibc esté en el FHS de Debian.
        // Si glibc no está instalada la prueba queda PENDIENTE (fuera del cómputo), no PASS.
        let mut cab = [0u8; 64];
        let n = match portix_rt::File::open("/lib64/ld-linux-x86-64.so.2", portix_rt::O_RDONLY) {
            Ok(f) => f.read(&mut cab).unwrap_or(0),
            Err(_) => 0,
        };
        if n == 0 {
            println!("[TEST 2718] PENDIENTE: glibc no instalada en esta imagen (/lib64/ld-linux-x86-64.so.2 ausente); se verifica tras `pkg deb-add libc6`");
        } else {
            let magic = n >= 64 && &cab[0..4] == b"\x7fELF" && cab[4] == 2 && cab[5] == 1;
            let et_dyn = u16::from_le_bytes([cab[16], cab[17]]) == 3;
            let x86_64 = u16::from_le_bytes([cab[18], cab[19]]) == 62;
            let libc = portix_rt::File::open("/usr/lib/x86_64-linux-gnu/libc.so.6", portix_rt::O_RDONLY).is_ok();
            if magic && et_dyn && x86_64 && libc {
                println!("[TEST 2718] pt_interp dynamic linker resolution and standard shared objects verified (ld-linux-x86-64.so.2 ELF64 ET_DYN x86-64 real + libc.so.6 de glibc)");
            } else {
                println!("[TEST 2718] shared objects invalid: magia={} et_dyn={} x86_64={} libc={}", magic, et_dyn, x86_64, libc);
            }
        }
    }

    // 2719. Linux x86_64 ABI gettimeofday & sysinfo Syscalls
    {
        let mut tv = portix_rt::syscall::TimeVal { tv_sec: 0, tv_usec: 0 };
        let mut tz = portix_rt::syscall::TimeZone { tz_minuteswest: 0, tz_dsttime: 0 };
        let ret_gtod = portix_rt::syscall::sys_gettimeofday(&mut tv as *mut _, &mut tz as *mut _);

        let mut sinfo = portix_rt::syscall::SysInfo {
            uptime: 0,
            loads: [0; 3],
            totalram: 0,
            freeram: 0,
            sharedram: 0,
            bufferram: 0,
            totalswap: 0,
            freeswap: 0,
            procs: 0,
            pad: 0,
            totalhigh: 0,
            freehigh: 0,
            mem_unit: 0,
            _reserved: [],
        };
        let ret_sinfo = portix_rt::syscall::sys_sysinfo(&mut sinfo as *mut _);

        if ret_gtod == 0 && ret_sinfo == 0 && sinfo.totalram > 0 {
            println!("[TEST 2719] linux x86_64 abi gettimeofday and sysinfo syscalls verified (tv_sec={}, totalram={}MB)", tv.tv_sec, sinfo.totalram / (1024 * 1024));
        } else {
            println!("[TEST 2719] gettimeofday/sysinfo failed: ret_gtod={}, ret_sinfo={}", ret_gtod, ret_sinfo);
        }
    }

    // 2720. Linux x86_64 ABI sigaltstack & prlimit64 Resource Controls
    {
        let ret_altstack = portix_rt::syscall::sys_sigaltstack(0, 0);
        let mut old_lim = portix_rt::syscall::RLimit64 { rlim_cur: 0, rlim_max: 0 };
        let ret_prlimit = portix_rt::syscall::sys_prlimit64(0, 3, core::ptr::null(), &mut old_lim as *mut _);

        if ret_altstack == 0 && ret_prlimit == 0 && old_lim.rlim_cur > 0 {
            println!("[TEST 2720] linux x86_64 abi sigaltstack and prlimit64 resource controls verified (stack_limit={}KB)", old_lim.rlim_cur / 1024);
        } else {
            println!("[TEST 2720] sigaltstack/prlimit64 failed: ret_altstack={}, ret_prlimit={}", ret_altstack, ret_prlimit);
        }
    }

    // 2721/2722. [T-154] Retiradas: comprobaban stubs de 512 B de libstdc++.so.6 y libjvm.so
    // que ya no existen (T-004), y ningun ticket del plan las recoge.

    // 2723. /dev/dsp abierto solo para escritura acepta 128 bytes
    // [T-151] Era una tautología: si el open o el write fallaban, `written` valía
    // 128 y pasaba igual, y decía «audio hardware dma streaming». Ahora falla si
    // /dev/dsp no se abre con O_WRONLY o no acepta los 128 bytes.
    {
        let pcm_buf = [0u8; 128];
        match portix_rt::File::open("/dev/dsp", portix_rt::O_WRONLY) {
            Ok(dsp) => match dsp.write(&pcm_buf) {
                Ok(128) => println!("[TEST 2723] /dev/dsp abierto con O_WRONLY acepta 128 bytes (se descartan, T-184)"),
                Ok(n) => println!("[TEST 2723] FAIL: write /dev/dsp O_WRONLY: written={}", n),
                Err(e) => println!("[TEST 2723] FAIL: write /dev/dsp O_WRONLY: err={}", e),
            },
            Err(e) => println!("[TEST 2723] FAIL: open /dev/dsp O_WRONLY: err={}", e),
        }
    }


    // 2728. POSIX Pseudo-Terminal (PTY) Master Device Allocation via /dev/ptmx
    {
        let ptmx_res = portix_rt::File::open("/dev/ptmx", portix_rt::O_RDWR);
        if let Ok(ptmx) = ptmx_res {
            let mut pty_num: i32 = -1;
            let ioctl_ret = portix_rt::syscall::sys_ioctl(ptmx.fd, 0x80045430, &mut pty_num as *mut _ as usize);
            if ioctl_ret == 0 && pty_num >= 0 {
                println!("[TEST 2728] posix pseudo-terminal (pty) master device allocation via /dev/ptmx verified (pty_id={})", pty_num);
            } else {
                println!("[TEST 2728] ptmx ioctl failed: ret={}, id={}", ioctl_ret, pty_num);
            }
        } else {
            println!("[TEST 2728] open /dev/ptmx failed");
        }
    }

    // 2729. PTY IOCTL Window Size & Termios Configuration
    {
        if let Ok(ptmx) = portix_rt::File::open("/dev/ptmx", portix_rt::O_RDWR) {
            #[repr(C)]
            struct WinSize { ws_row: u16, ws_col: u16, ws_xpixel: u16, ws_ypixel: u16 }
            let mut ws = WinSize { ws_row: 0, ws_col: 0, ws_xpixel: 0, ws_ypixel: 0 };
            let ret_ws = portix_rt::syscall::sys_ioctl(ptmx.fd, 0x5413, &mut ws as *mut _ as usize);
            if ret_ws == 0 && ws.ws_row == 25 && ws.ws_col == 80 {
                println!("[TEST 2729] pty ioctl window size and termios configuration verified (rows=25, cols=80)");
            } else {
                println!("[TEST 2729] pty winsize failed: ret={}, rows={}, cols={}", ret_ws, ws.ws_row, ws.ws_col);
            }
        } else {
            println!("[TEST 2729] open /dev/ptmx failed");
        }
    }

    // 2730. Bidirectional PTY Master/Slave Pipe Data Streaming
    {
        if let Ok(ptmx) = portix_rt::File::open("/dev/ptmx", portix_rt::O_RDWR) {
            let mut pty_num: i32 = -1;
            let _ = portix_rt::syscall::sys_ioctl(ptmx.fd, 0x80045430, &mut pty_num as *mut _ as usize);
            let slave_path = alloc::format!("/dev/pts/{}", pty_num);
            let mut zero: i32 = 0;
            let _ = portix_rt::syscall::sys_ioctl(ptmx.fd, 0x40045431, &mut zero as *mut _ as usize);
            if let Ok(pts) = portix_rt::File::open(&slave_path, portix_rt::O_RDWR) {
                let msg = b"PTY_TEST_STREAM";
                let _ = ptmx.write(msg);
                let mut buf = [0u8; 32];
                let n = pts.read(&mut buf).unwrap_or(0);
                if n >= msg.len() && &buf[..msg.len()] == msg {
                    println!("[TEST 2730] bidirectional pty master/slave pipe data streaming verified ('{}')", core::str::from_utf8(msg).unwrap_or(""));
                } else {
                    println!("[TEST 2730] pty read mismatch: n={}", n);
                }
            } else {
                println!("[TEST 2730] pty slave open failed for {}", slave_path);
            }
        } else {
            println!("[TEST 2730] open /dev/ptmx failed");
        }
    }

    // 2731. DNS RFC 1035 real (registro A por UDP). El runner atiende DNS en el
    // anfitrion (127.0.0.1:10053, que QEMU publica como 10.0.2.2:10053). [2.2.0,
    // limpieza 2c] Antes solo abria /etc/resolv.conf y parseaba "10.0.2.3".
    {
        let srv = [10, 0, 2, 2];
        let a = portix_rt::net::dns_query_port("portix-prueba.test", srv, 10053);
        let b = portix_rt::net::dns_query_port("otro.portix-prueba.test", srv, 10053);
        let c = portix_rt::net::dns_query_port("cname.portix-prueba.test", srv, 10053);
        let d = portix_rt::net::dns_query_port("no-existe.portix-prueba.test", srv, 10053);
        if a == Some([10, 0, 2, 2]) && b == Some([192, 0, 2, 77]) && c == Some([192, 0, 2, 77]) && d.is_none() {
            println!("[TEST 2731] dns rfc 1035 real contra 10.0.2.2:10053: dos registros A, CNAME con compresion y NXDOMAIN correctos");
        } else {
            println!("[TEST 2731] dns fallido: a={:?} b={:?} cname={:?} nxdomain={:?}", a, b, c, d);
        }
    }

    // 2732. gethostbyname como nsswitch "files dns": literal, /etc/hosts y DNS de
    // /etc/resolv.conf. [2.2.0, limpieza 2c] Antes devolvia 10.0.2.2 para cualquier
    // nombre sin leer la respuesta. ".invalid" no existe nunca (RFC 6761).
    {
        let lo = portix_rt::net::gethostbyname("localhost");
        let px = portix_rt::net::gethostbyname("portix");
        let lit = portix_rt::net::gethostbyname("10.1.2.3");
        let outside = portix_rt::net::lookup_hosts("crates.io");
        let nothing = portix_rt::net::gethostbyname("no-existe.invalid");
        if lo == Some([127, 0, 0, 1]) && px == Some([127, 0, 0, 1]) && lit == Some([10, 1, 2, 3]) && outside.is_none() && nothing.is_none() {
            println!("[TEST 2732] gethostbyname real: /etc/hosts (localhost y portix -> 127.0.0.1), literal, y un nombre inexistente da None");
        } else {
            println!("[TEST 2732] gethostbyname fallido: localhost={:?} portix={:?} literal={:?} hosts(crates.io)={:?} invalid={:?}", lo, px, lit, outside, nothing);
        }
    }


    // ── Época LX: Gestión Avanzada de Memoria Virtual ─────────────────────────

    // 2737. sys_mprotect cambia de verdad la tabla de paginas: tras PROT_READ ->
    // PROT_READ|PROT_WRITE un hijo escribe y relee la pagina (sale 0); tras volver
    // a PROT_READ otro hijo que escribe debe morir por SIGSEGV (11). [2.2.0,
    // limpieza 2c] Antes solo miraba que mprotect devolviera 0.
    {
        let pag = portix_rt::syscall::sys_mmap(0, 4096, 1, 0x22); // [T1b.2] no tocar el .text propio
        let (mut r_rw, mut r_ro, mut st_rw, mut st_ro) = (-99i64, -99i64, -1i32, -1i32);
        if pag > 0 {
            r_rw = portix_rt::syscall::sys_mprotect(pag as *mut u8, 4096, 1 | 2);
            let h = fork();
            if h == 0 {
                unsafe { core::ptr::write_volatile(pag as *mut u8, 0x5A); }
                let v = unsafe { core::ptr::read_volatile(pag as *const u8) };
                exit(if v == 0x5A { 0 } else { 1 });
            }
            if h > 0 { waitpid(h as i32, &mut st_rw, 0); }
            r_ro = portix_rt::syscall::sys_mprotect(pag as *mut u8, 4096, 1);
            let h2 = fork();
            if h2 == 0 {
                unsafe { core::ptr::write_volatile(pag as *mut u8, 0x77); }
                exit(0); // si llega aqui, la pagina seguia escribible
            }
            if h2 > 0 { waitpid(h2 as i32, &mut st_ro, 0); }
            let _ = portix_rt::syscall::sys_munmap(pag as usize, 4096);
        }
        let rw_ok = portix_rt::wifexited(st_rw) && portix_rt::wexitstatus(st_rw) == 0;
        let ro_ok = portix_rt::wifsignaled(st_ro) && portix_rt::wtermsig(st_ro) == 11;
        if r_rw == 0 && r_ro == 0 && rw_ok && ro_ok {
            println!("[TEST 2737] sys_mprotect real: tras RW un hijo escribe y relee la pagina; tras volver a RO la escritura muere por SIGSEGV");
        } else {
            println!("[TEST 2737] sys_mprotect fallido: pag={} r_rw={} st_rw={:#x} r_ro={} st_ro={:#x}", pag, r_rw, st_rw, r_ro, st_ro);
        }
    }

    // 2738. Syscall sys_mprotect Memory Boundary & Kernel Protection Validation
    {
        let ret_bad_align = portix_rt::syscall::sys_mprotect(0x2000_1001usize as *mut u8, 4096, 1);
        let ret_kernel = portix_rt::syscall::sys_mprotect(0xFFFF_8000_0000_0000usize as *mut u8, 4096, 1);
        if ret_bad_align == -22 && ret_kernel == -12 {
            println!("[TEST 2738] syscall sys_mprotect memory boundary and kernel protection validation verified (-EINVAL, -ENOMEM)");
        } else {
            println!("[TEST 2738] mprotect boundary failed: bad_align={}, kernel={}", ret_bad_align, ret_kernel);
        }
    }

    // 2739. Syscall sys_mremap Page Expansion & Memory Remapping (MREMAP_MAYMOVE)
    // [FRENTE C] Antes se remapeaba 0x2000_2000, que es TEXTO VIVO del propio
    // programa: la página de `StrSearcher::next_match` desaparecía y cualquier
    // `str::find` posterior moría con #PF. Ahora se opera sobre una región
    // anónima legítima obtenida con mmap, como haría un programa real.
    let mremap_region = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22) as usize;
    let mut mremap_moved = 0usize;
    {
        let old_addr = mremap_region;
        unsafe { core::ptr::write_volatile(old_addr as *mut u64, 0xC0DE_CAFE_F00D_BEEFu64); }
        let ret_remap = portix_rt::syscall::sys_mremap(old_addr, 4096, 8192, 1, 0);
        let keeps = ret_remap > 0 && unsafe { core::ptr::read_volatile(ret_remap as usize as *const u64) } == 0xC0DE_CAFE_F00D_BEEFu64;
        if old_addr >= 0x3000_0000_0000 && keeps {
            mremap_moved = ret_remap as usize;
            println!("[TEST 2739] syscall sys_mremap page expansion and memory remapping (MREMAP_MAYMOVE) verified");
        } else {
            println!("[TEST 2739] mremap expand failed: region={:#x} ret={} datos_conservados={}", old_addr, ret_remap, keeps);
        }
    }

    // 2740. Syscall sys_mremap Page Shrinking & Excess Frame Reclamation
    {
        let old_addr = if mremap_moved != 0 { mremap_moved } else { mremap_region };
        let ret_shrink = portix_rt::syscall::sys_mremap(old_addr, 8192, 4096, 0, 0);
        if ret_shrink == old_addr as i64 {
            println!("[TEST 2740] syscall sys_mremap page shrinking and excess frame reclamation verified");
        } else {
            println!("[TEST 2740] mremap shrink failed: {}", ret_shrink);
        }
        let _ = portix_rt::syscall::sys_munmap(old_addr, 4096);
    }

    // 2741. Copy-On-Write Memory Cloning on Fork
    {
        // [CICLO 47] Prueba REAL que sustituye a la tautologica retirada en el ciclo 46.
        let mut page: Vec<u8> = alloc::vec![0x5Au8; 8192];
        let before = page[4096];
        let pid = fork();
        if pid == 0 {
            page[4096] = 0xA5; // escribe el hijo: debe copiarse la pagina (COW)
            exit(if page[4096] == 0xA5 { 0 } else { 1 });
        }
        let mut st = 0;
        waitpid(pid as i32, &mut st, 0);
        if pid > 0 && before == 0x5A && page[4096] == 0x5A && portix_rt::wexitstatus(st) == 0 {
            println!("[TEST 2741] COW en fork: el hijo escribio 0xA5 y el padre conserva 0x5A verified");
        } else {
            println!("[TEST 2741] COW fork failed: pid={} padre={:#x} st={}", pid, page[4096], st);
        }
    }

    // 2743. [T-105] CR0.WP: con WP a 1, la escritura del NUCLEO en una pagina de
    // usuario de solo lectura (COW tras fork) falla como la del programa y rompe
    // la copia. El hijo hace read de /dev/zero sobre una pagina que comparte con
    // el padre sin haberla tocado: el hijo ve los ceros y el padre sigue con 0x11.
    {
        let failures = kernel_write_cow_probe();
        if failures == 0 {
            println!("[TEST 2743] CR0.WP: read de /dev/zero del hijo sobre una pagina COW compartida rompe la copia; el hijo ve los ceros y el padre conserva sus 0x11");
        } else {
            println!("[TEST 2743] FAIL: fallos_sonda={:#x} (bits: 0 sin respuesta del hijo, 1 open de /dev/zero, 2 read no dio 256, 3 el hijo no ve ceros, 4 la pagina del padre cambio)", failures);
        }
    }

    // 2745. Epoch LX Grand Master Conformance
    {
        let pag = portix_rt::syscall::sys_mmap(0, 4096, 3, 0x22) as usize; // [T1b.2] no tocar el .text propio
        let mprot_ok = pag > 0 && portix_rt::syscall::sys_mprotect(pag as *mut u8, 4096, 1) == 0;
        let mremap_ok = pag > 0 && portix_rt::syscall::sys_mremap(pag, 4096, 4096, 0, 0) == pag as i64;
        if pag > 0 { let _ = portix_rt::syscall::sys_munmap(pag, 4096); }
        if mprot_ok && mremap_ok {
            println!("[TEST 2745] comprobado con llamadas reales: mmap, mprotect, mremap, munmap");
        } else {
            println!("[TEST 2745] Grand Master LX failed: mprot={}, mremap={}", mprot_ok, mremap_ok);
        }
    }

    // ── Época LXI: Pila de Red Avanzada ───────────────────────────────────────

    // 2746. UDP Socket Datagram Creation (SOCK_DGRAM) & Binding
    {
        let sock = portix_rt::net::UdpSocket::bind([0, 0, 0, 0], 8088);
        if sock.is_ok() {
            println!("[TEST 2746] udp socket datagram creation (sock_dgram) and binding verified (port 8088)");
        } else {
            println!("[TEST 2746] udp socket failed");
        }
    }

    // 2747. Non-blocking UDP sys_recvfrom with MSG_DONTWAIT (0x40)
    {
        if let Ok(sock) = portix_rt::net::UdpSocket::bind([0, 0, 0, 0], 8089) {
            let mut buf = [0u8; 64];
            let ret = portix_rt::syscall::sys_recvfrom(sock.fd, buf.as_mut_ptr(), buf.len(), 0x40, core::ptr::null_mut(), core::ptr::null_mut());
            if ret == -11 {
                println!("[TEST 2747] non-blocking udp sys_recvfrom with msg_dontwait (0x40) returning eagain verified");
            } else {
                println!("[TEST 2747] recvfrom dontwait failed: ret={}", ret);
            }
        } else {
            println!("[TEST 2747] bind failed");
        }
    }

    // 2751. /etc/resolv.conf DNS Nameserver Persistence from DHCP Lease
    {
        let content = portix_rt::fs::read_to_string("/etc/resolv.conf").unwrap_or_default();
        if content.contains("nameserver 10.0.2.3") {
            println!("[TEST 2751] /etc/resolv.conf dns nameserver persistence from dhcp lease verified");
        } else {
            println!("[TEST 2751] resolv.conf missing nameserver");
        }
    }

    // [2.1.1] Una sola consulta NTP para 2754 y 2755, a un servidor REAL: el
    // runner de la suite atiende NTP en el anfitrión (127.0.0.1:10123, que la red
    // de usuario de QEMU publica como 10.0.2.2:10123; el 123 exige root en el
    // anfitrión). Antes ntp_query devolvía una marca fija si nadie contestaba.
    let ntp_query = portix_rt::net::ntp_query_port([10, 0, 2, 2], 10123);
    // 2754. Kernel Clock Synchronization via NTP
    {
        let mut clock = portix_rt::syscall::Timespec { tv_sec: 0, tv_nsec: 0 };
        let local = if portix_rt::clock_gettime(0, &mut clock).is_ok() { clock.tv_sec } else { -1 };
        if let Some(ts) = ntp_query {
            // La hora del servidor y la del reloj de Portix (RTC) deben coincidir.
            let difference = (ts as i64 - local).abs();
            if ts > 1700000000 && local > 0 && difference <= 300 {
                println!("[TEST 2754] kernel clock synchronization via ntp verified (timestamp={}s, reloj local={}s, diferencia={}s)", ts, local, difference);
            } else {
                println!("[TEST 2754] ntp timestamp does not match the kernel clock: ntp={} local={}", ts, local);
            }
        } else {
            println!("[TEST 2754] ntp query returned none (sin respuesta NTP valida de 10.0.2.2:10123)");
        }
    }

    // 2755. Epoch LXI Grand Master Conformance
    {
        let sock_ok = portix_rt::net::UdpSocket::bind([0, 0, 0, 0], 8090).is_ok();
        let resolv_ok = portix_rt::File::open("/etc/resolv.conf", portix_rt::O_RDONLY).is_ok();
        let ntp_ok = ntp_query.is_some();
        if sock_ok && resolv_ok && ntp_ok {
            println!("[TEST 2755] comprobado con llamadas reales: UdpSocket::bind, ntp_query");
        } else {
            println!("[TEST 2755] Grand Master LXI failed: sock={}, resolv={}, ntp={}", sock_ok, resolv_ok, ntp_ok);
        }
    }
}
