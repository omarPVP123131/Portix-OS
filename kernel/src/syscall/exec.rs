//! `execve` y `execveat`: candidato, comprobación del marco y la llamada.
//!
//! Separado de `syscall/mod.rs` sin cambios en el código (T-076).

use super::*;

// ── SYS_EXECVE ─────────────────────────────────────────────────────────────

fn copy_user_str_array(arr_ptr: usize) -> alloc::vec::Vec<alloc::vec::Vec<u8>> {
    let mut result: alloc::vec::Vec<alloc::vec::Vec<u8>> = alloc::vec::Vec::new();
    if arr_ptr == 0 { return result; }
    let mut ptr = arr_ptr;
    loop {
        let mut ptr_bytes = [0u8; 8];
        if paging::copy_from_user(&mut ptr_bytes, ptr, 8).is_err() { break; }
        let s_ptr = u64::from_le_bytes(ptr_bytes) as usize;
        if s_ptr == 0 { break; }
        // [FRENTE B-3] Copia de la cadena página a página: una cadena corta al
        // final de la última página mapeada del heap (justo bajo el `brk`) hacía
        // fallar la copia de 512 bytes en bloque y el argumento llegaba VACÍO
        // (`pkg: comando desconocido ''` en el segundo fork+execve del WM).
        // [T-004] Hasta 128 KiB por cadena (MAX_ARG_STRLEN de Linux); antes 512 B,
        // que truncaba `-D`/`--greeting=` largos y PATHs reales de glibc.
        const MAX_ARG_STRLEN: usize = 128 * 1024;
        let mut buf: alloc::vec::Vec<u8> = alloc::vec::Vec::new();
        let mut copied = 0usize;
        let mut done = false;
        let mut chunk = [0u8; 4096];
        while copied < MAX_ARG_STRLEN && !done {
            let src = s_ptr + copied;
            let up_to_page = 0x1000 - (src & 0xFFF);
            let n = up_to_page.min(MAX_ARG_STRLEN - copied);
            match paging::copy_from_user(&mut chunk[..n], src, n) {
                Ok(_) => {
                    let end = chunk[..n].iter().position(|&b| b == 0);
                    let useful = end.unwrap_or(n);
                    buf.extend_from_slice(&chunk[..useful]);
                    if end.is_some() { done = true; }
                    copied += n;
                }
                Err(_) => break,
            }
        }
        result.push(buf);
        ptr += 8;
    }
    result
}

// Owns only a never-published exec candidate. Publication transfers ownership
// to Process; every earlier Result/errno return runs this rollback.
struct ExecCandidate {
    cr3: u64,
    stack: usize,
}

impl Drop for ExecCandidate {
    fn drop(&mut self) {
        if self.cr3 == 0 { return; }
        assert!(self.cr3 != paging::read_cr3()
            && !crate::arch::percpu::cr3_on_other_cpu(self.cr3),
            "exec rollback: candidate is active");
        // The contiguous stack is one allocation, not sixteen independent
        // frames. Remove its mapped prefix before releasing it exactly once.
        if self.stack != 0 {
            let base = process::USER_STACK_TOP - process::USER_STACK_SIZE;
            for i in 0..process::USER_STACK_SIZE / PAGE_SIZE {
                let va = base + i * PAGE_SIZE;
                if paging::raw_pte(self.cr3, va).map_or(false, |pte|
                    pte & paging::PRESENT != 0 || paging::is_protected(pte)) {
                    paging::unmap_page(self.cr3, va).expect("exec rollback: stack unmap");
                }
            }
            paging::free_user_frames_contiguous(self.stack, process::USER_STACK_SIZE / PAGE_SIZE);
        }
        // Sparse walk of the lower canonical half: includes ELF/interpreter
        // and extended arguments. PTE removal prevents duplicate ref releases
        // when free_address_space subsequently destroys the private tables.
        paging::free_user_pages_scattered(self.cr3, 0, 0x0000_8000_0000_0000);
        paging::free_address_space(self.cr3);
    }
}

// Validate the whole saved frame, retaining 256 bytes of lower-stack margin.
// Pure helper so boundary/overflow cases can be tested without a live kernel.
fn is_exec_frame_valid(bottom: usize, top: usize, rsp: usize) -> bool {
    if bottom >= top { return false; }
    let Some(margin) = rsp.checked_sub(bottom) else { return false; };
    if margin < 256 { return false; }
    match rsp.checked_add(process::signals::KERNEL_FRAME_SIZE) {
        Some(end) => end <= top,
        None => false,
    }
}

pub(super) fn sys_execve(path_ptr: usize, argv: usize, envp: usize, current_rsp: u64) -> SyscallResult {
    let mut marks = exec_profile::Marks::new();
    // Reject an invalid frame before acquiring candidate resources or changing
    // group identity, CLOEXEC descriptors or the published address space.
    {
        let Some(proc) = process::current_process() else {
            return SyscallResult(-3i64 as u64, 0);
        };
        if !is_exec_frame_valid(proc.kernel_stack_base, proc.kernel_stack_top, current_rsp as usize) {
            serial::write_str("[EXEC] CRITICAL: invalid current_rsp in IRET frame\n");
            return SyscallResult(-14i64 as u64, 0);
        }
    }

    let exec_transaction = match process::start_exec() {
        Ok(owner) => owner,
        Err(e) => return SyscallResult(e as u64, 0),
    };

    // 1. Copy path from user
    let mut path_buf = [0u8; 256];
    let path_len = match paging::copy_cstr_from_user(&mut path_buf, path_ptr) {
        Ok(n) => n,
        Err(_) => return SyscallResult(-14i64 as u64, 0),
    };
    let actual_len = path_buf.iter().position(|&b| b == 0).unwrap_or(path_len);
    let raw_rel = alloc::string::String::from(core::str::from_utf8(&path_buf[..actual_len]).unwrap_or(""));
    let actual_len = if raw_rel.is_empty() { 0 } else { resolve_with_cwd(&raw_rel, &mut path_buf) };
    let path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");
    marks.mark(0);

    if serial::trace_enabled() {
        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] EXECVE path='");
            serial::write_str(path);
            serial::write_str("'\n");
        }
    }

    // 2. Leer el ELF: FAT32 o ramfs (/tmp). [CICLO 44] Antes solo FAT32, asi que
    // `sh` no podia ejecutar un binario recien compilado en /tmp por portix-cc
    // (la consola del nucleo si, via `elf::read_binary_file`).
    // [T-003] Por trozos si es grande (cc1 de gcc: 37 MiB), nunca entero al montículo.
    // [T-189] x en un fichero regular, también para root (algún bit x).
    let r = may_execute(path);
    if r != 0 { return SyscallResult(r as i64 as u64, 0); }
    let Some(mut source) = crate::elf::ElfSource::open(path) else {
        serial::write_str("[EXEC] file not found\n");
        return SyscallResult(-2i64 as u64, 0);
    };

    // [MILESTONE2] Shebang (#!): resolver la cadena de interpretes (max. 4 niveles)
    // y recordar (interprete, arg-opcional) para reescribir argv mas abajo,
    // como hace Linux: [interp_final, optN, ..., interp1, opt1, script, args...]
    // [2.2.0] El guion va en argv tal como lo ve el proceso (sin su raíz).
    let script_path: alloc::vec::Vec<u8> = alloc::vec::Vec::from(root::user_view(path).as_bytes());
    let mut interp_string: alloc::vec::Vec<(alloc::vec::Vec<u8>, Option<alloc::vec::Vec<u8>>)> = alloc::vec::Vec::new();
    loop {
        if !source.header().starts_with(b"#!") { break; }
        if interp_string.len() >= 4 {
            serial::write_str("[EXEC] shebang: cadena demasiado profunda\n");
            return SyscallResult(-8i64 as u64, 0);
        }
        let cab = source.header();
        let end = cab.iter().position(|&b| b == b'\n').unwrap_or(cab.len());
        let line = core::str::from_utf8(&cab[2..end]).unwrap_or("").trim();
        let mut parts = line.splitn(2, |c: char| c.is_whitespace());
        let interp = parts.next().unwrap_or("").trim();
        if interp.is_empty() {
            return SyscallResult(-8i64 as u64, 0); // -ENOEXEC
        }
        let optarg = parts.next().map(|t| t.trim())
            .filter(|t| !t.is_empty())
            .map(|t| alloc::vec::Vec::from(t.as_bytes()));
        interp_string.push((alloc::vec::Vec::from(interp.as_bytes()), optarg));
        // [2.2.0] El intérprete se busca como cualquier ruta del proceso:
        // relativa al cwd y dentro de su raíz (chroot), como open_exec de Linux.
        let mut ib = [0u8; 256];
        let il = resolve_with_cwd(interp, &mut ib);
        let interp_global = alloc::string::String::from(core::str::from_utf8(&ib[..il]).unwrap_or(""));
        let r = may_execute(&interp_global); // [T-189] el intérprete también
        if r != 0 { return SyscallResult(r as i64 as u64, 0); }
        let Some(f) = crate::elf::ElfSource::open(&interp_global) else {
            serial::write_str("[EXEC] shebang: interprete no encontrado\n");
            return SyscallResult(-2i64 as u64, 0);
        };
        source = f;
    }
    exec_profile::add(&exec_profile::BYTES_READ, source.len() as u64);
    marks.mark(1);

    // 3. Validate and parse ELF
    let mut info = match crate::elf::elf_load_raw(source.header()) {
        Ok(i) => i,
        Err(e) => { serial::write_str("[EXEC] "); serial::write_str(e); serial::write_str("\n"); return SyscallResult(-8i64 as u64, 0); }
    };
    // [T-058, RFC-0012 §2.4] Una nota «Portix» más nueva que la ABI del núcleo: ENOEXEC.
    if info.abi_too_new() {
        serial::line(format_args!("[EXEC] la nota Portix pide la ABI {} (el nucleo da {}): ENOEXEC\n",
            info.abi_note.unwrap_or(0), crate::system::self_check::ABI_VERSION));
        return SyscallResult(-8i64 as u64, 0);
    }

    // 4. Create new address space
    marks.mark(2);
    let new_cr3 = match paging::new_address_space() {
        Some(c) => c,
        None => { serial::write_str("[EXEC] OOM: new_address_space\n"); return SyscallResult(-12i64 as u64, 0); }
    };
    marks.mark(3);

    let mut candidate = ExecCandidate { cr3: new_cr3, stack: 0 };

    // 5. Load ELF segments into new CR3
    if let Err(e) = crate::elf::load_segments_source(new_cr3, &mut source, info.load_bias) {
        serial::write_str("[EXEC] segment load failed: ");
        serial::write_str(e);
        serial::write_str("\n");
        return SyscallResult(-12i64 as u64, 0);
    }
    // [CICLO 50 / T1b] PT_INTERP: el RIP inicial es la entrada del cargador
    // dinámico; AT_ENTRY sigue siendo la entrada del programa.
    marks.mark(4);
    let initial_rip = match crate::elf::load_interpreter(new_cr3, &mut info) {
        Some(r) => r,
        None => { // ENOENT: liberar la imagen ya cargada en new_cr3 (ventana baja + tablas)
            return SyscallResult(-2i64 as u64, 0);
        }
    };

    // 6. Copy argv/envp from old userspace (limit to prevent stack overflow)
    // [T-004] 1024 argumentos y 1024 variables (collect2/ld reciben cientos);
    // sus punteros (≤16 KiB) siempre caben en la pila inicial porque las
    // cadenas largas se desvían a la pila extendida (ver Phase 1).
    marks.mark(5);
    const MAX_ARGV: usize = 1024;
    const MAX_ENVP: usize = 1024;
    let mut argv_strs = copy_user_str_array(argv);
    let mut envp_strs = copy_user_str_array(envp);
    // [MILESTONE2] Reescritura de argv para shebang (ver cadena_interp arriba).
    if !interp_string.is_empty() {
        let mut new_value: alloc::vec::Vec<alloc::vec::Vec<u8>> = alloc::vec::Vec::new();
        new_value.push(interp_string[interp_string.len() - 1].0.clone());
        for i in (0..interp_string.len()).rev() {
            if let Some(opt) = &interp_string[i].1 { new_value.push(opt.clone()); }
            if i > 0 { new_value.push(interp_string[i - 1].0.clone()); }
            else { new_value.push(script_path.clone()); }
        }
        for a in argv_strs.iter().skip(1) { new_value.push(a.clone()); }
        argv_strs = new_value;
    }
    argv_strs.truncate(MAX_ARGV);
    envp_strs.truncate(MAX_ENVP);

    let mut busy_stack = false;
    paging::for_each_user_page(new_cr3, process::USER_STACK_TOP - process::USER_STACK_SIZE,
        process::USER_STACK_TOP, &mut |_, _, _| { busy_stack = true; });
    if busy_stack { return SyscallResult(-8i64 as u64, 0); }
    marks.mark(6);

    // 7. Allocate and set up new user stack
    let us_size = crate::process::USER_STACK_SIZE;
    let us_layout = match core::alloc::Layout::from_size_align(us_size, crate::mem::paging::PAGE_SIZE) {
        Ok(layout) => layout,
        Err(_) => {
            serial::write_str("[EXEC] CRITICAL: invalid Layout for user stack\n");
            return SyscallResult(-12i64 as u64, 0);
        }
    };
    let _ = us_layout;
    let us_base = match paging::allocate_user_frames_contiguous(us_size / crate::mem::paging::PAGE_SIZE) { // [Fase B.4]
        Some(b) => b,
        None => {
            serial::write_str("[EXEC] OOM: user stack\n");
            return SyscallResult(-12i64 as u64, 0);
        }
    };
    candidate.stack = us_base;
    let us_vaddr = crate::process::USER_STACK_TOP - us_size;

    // Map user stack in new CR3
    for i in 0..(us_size / crate::mem::paging::PAGE_SIZE) {
        if paging::map_page_user(new_cr3, us_vaddr + i * crate::mem::paging::PAGE_SIZE, us_base + i * crate::mem::paging::PAGE_SIZE).is_err() {
            serial::write_str("[EXEC] stack map failed\n");
            return SyscallResult(-12i64 as u64, 0);
        }
    }

    // Build user stack in kernel heap
    // SAFETY: `us_base` es el alias de núcleo de `us_size` bytes de marcos contiguos recién
    // asignados; solo los ve la tabla nueva (`new_cr3`), que aún no está cargada en ninguna CPU.
    let stack_slice = unsafe { core::slice::from_raw_parts_mut(us_base as *mut u8, us_size) };
    let mut sp = us_size;

    macro_rules! push_u64 {
        ($val:expr) => {{
            let bytes = $val.to_le_bytes();
            sp = sp.wrapping_sub(8);
            stack_slice[sp..sp + 8].copy_from_slice(&bytes);
        }};
    }
    
    // ── Phase 1: Place all strings ──
    // [T-004] Si las cadenas no caben con holgura en los 64 KiB iniciales (Linux
    // admite hasta 2 MiB de argumentos), van a páginas de la pila extendida
    // justo debajo, mapeadas una a una (las libera `free_user_pages_scattered`
    // en exit/execve y las copia `fork` como el resto de la pila extendida).
    const ARG_MAX_TOTAL: usize = 512 * 1024;
    let mut total_strings: usize = 0;
    for s in envp_strs.iter().chain(argv_strs.iter()) { total_strings += s.len() + 1; }
    if total_strings > ARG_MAX_TOTAL {
        return SyscallResult(-7i64 as u64, 0); // E2BIG
    }
    let mut ext_pages: alloc::vec::Vec<usize> = alloc::vec::Vec::new(); // marcos, de arriba abajo
    let mut ext_sp: usize = 0; // bytes ocupados bajo us_vaddr
    let use_ext = total_strings + 24 * 1024 > us_size;
    if use_ext {
        let np = (total_strings + paging::PAGE_SIZE - 1) / paging::PAGE_SIZE;
        for i in 0..np {
            let v = us_vaddr - (i + 1) * paging::PAGE_SIZE;
            let Some(m) = paging::allocate_user_frame() else {
                serial::write_str("[EXEC] OOM: paginas de argumentos\n");
                return SyscallResult(-12i64 as u64, 0);
            };
            // [T-224] Sin borrarlo aquí: `allocate_user_frame` ya lo entrega a cero.
            if paging::map_page(new_cr3, v, m, paging::PRESENT | paging::WRITABLE | paging::USER | paging::NO_EXECUTE).is_err() {
                serial::write_str("[EXEC] mapeo de paginas de argumentos fallo\n");
                paging::free_user_frame(m); // not installed: guard cannot see it
                return SyscallResult(-12i64 as u64, 0);
            }
            ext_pages.push(m);
        }
    }
    // Escribe `s` + NUL y devuelve su dirección virtual (en la pila inicial o en la extendida).
    let mut place = |s: &[u8], sp: &mut usize| -> Option<u64> {
        let total_len = s.len() + 1;
        if use_ext {
            ext_sp += total_len;
            let va = us_vaddr - ext_sp;
            for (i, &b) in s.iter().enumerate() {
                let off = ext_sp - i; // distancia desde us_vaddr del byte i
                let pag = (off - 1) / paging::PAGE_SIZE;
                let inside = paging::PAGE_SIZE - 1 - ((off - 1) % paging::PAGE_SIZE);
                // SAFETY: `ext_pages[pag]` es el alias de núcleo de una página recién asignada que solo
                // mapea `new_cr3` (aún sin cargar); el índice está acotado por el `Vec` y `dentro` < PAGE_SIZE.
                unsafe { *((ext_pages[pag] + inside) as *mut u8) = b; }
            }
            Some(va as u64)
        } else {
            if total_len > *sp { return None; }
            *sp = sp.wrapping_sub(total_len);
            stack_slice[*sp..*sp + s.len()].copy_from_slice(s);
            stack_slice[*sp + s.len()] = 0;
            Some((us_vaddr + *sp) as u64)
        }
    };
    // Envp strings (preserve order)
    let mut envp_str_addrs: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
    for s in &envp_strs {
        match place(s, &mut sp) { Some(va) => envp_str_addrs.push(va), None => break }
    }
    
    // Argv strings (preserve order)
    let mut argv_str_addrs: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
    for s in &argv_strs {
        match place(s, &mut sp) { Some(va) => argv_str_addrs.push(va), None => break }
    }
    
    // [CICLO 49 / T1] 16 bytes para AT_RANDOM (musl/glibc los leen en el arranque)
    // [T-059] Del CSPRNG: antes salían del contador del PIT y el canario se adivinaba.
    sp = sp.wrapping_sub(16);
    stack_slice[sp..sp + 16].copy_from_slice(&crate::util::random::at_random());
    let random_va = (us_vaddr + sp) as u64;

    // [T-004] Base alineada a 16: la paridad de palabras de abajo sólo garantiza
    // RSP % 16 == 0 en la entrada si se parte de 16 (glibc hace `movaps` sobre la pila
    // y un RSP a 8 mod 16 acababa en #GP dentro de ld-linux).
    sp &= !15;

    // ── [CICLO 49 / T1] Vector auxiliar (auxv) ──
    // execve no empujaba NINGÚN auxv: los programas de Portix (crt0 propio) no
    // lo necesitan, pero musl/glibc leen auxv justo después del NULL de envp
    // (AT_PHDR para TLS, AT_RANDOM para el canario, AT_PAGESZ...). Sin él,
    // `busybox sh -c cmd` leía basura hasta el tope de la pila y moría con
    // #PF en 0x7F0000000000. Mismo contenido que la ruta de creación inicial.
    use crate::process::types::{AT_NULL, AT_PHDR, AT_PHENT, AT_PHNUM, AT_PAGESZ, AT_BASE, AT_FLAGS, AT_ENTRY, AT_UID, AT_EUID, AT_GID, AT_EGID, AT_SECURE, AT_RANDOM, AT_EXECFN, AT_CLKTCK, AT_SYSINFO_EHDR};
    let execfn_va = argv_str_addrs.first().copied().unwrap_or(0);
    let auxv_pairs: [(u64, u64); 17] = [
        // [2.2.0] vDSO: clock_gettime/gettimeofday/time sin syscall (0 = sin vDSO).
        (AT_SYSINFO_EHDR, crate::time::vdso::auxv_value()),
        (AT_PHDR, info.auxv.phdr),
        (AT_PHENT, info.auxv.phent),
        (AT_PHNUM, info.auxv.phnum),
        (AT_PAGESZ, 4096),
        (AT_BASE, info.auxv.base),
        (AT_FLAGS, 0),
        (AT_ENTRY, info.entry),
        (AT_UID, 0), (AT_EUID, 0), (AT_GID, 0), (AT_EGID, 0),
        (AT_SECURE, 0),
        (AT_CLKTCK, 100),
        (AT_RANDOM, random_va),
        (AT_EXECFN, execfn_va),
        (AT_NULL, 0),
    ];
    // Alineación a 16 bytes del RSP final: argc + argv + NULL + envp + NULL + auxv*2
    let words = 1 + argv_str_addrs.len() + 1 + envp_str_addrs.len() + 1 + auxv_pairs.len() * 2;
    if words % 2 != 0 { push_u64!(0u64); }
    for &(tag, val) in auxv_pairs.iter().rev() {
        push_u64!(val);
        push_u64!(tag);
    }
    
    // ── Phase 2: Push envp pointers (NULL terminated) ──
    // Push NULL first (highest address), then envp[n-1]..envp[0] so that
    // envp[0] ends up at the lowest address (where crt0.s expects it).
    push_u64!(0u64); // envp NULL terminator
    for addr in envp_str_addrs.iter().rev() {
        push_u64!(*addr);
    }
    
    // ── Phase 3: Push argv pointers (NULL terminated) ──
    push_u64!(0u64); // argv NULL terminator
    for addr in argv_str_addrs.iter().rev() {
        push_u64!(*addr);
    }
    
    // ── Phase 4: Push argc ──
    let argc = argv_strs.len() as u64;
    push_u64!(argc);
    
    let user_rsp = (us_vaddr + sp) as u64;
    marks.mark(7);

    // [T-017] `execve` desde un hilo secundario: el llamador se convierte en
    // el líder (PID del proceso) y los demás hilos mueren antes de tocar nada.
    let was_thread = match process::execve_from_thread(exec_transaction.token()) {
        Ok(h) => h,
        Err(e) => {
            return SyscallResult(e as u64, 0);
        }
    };

    // 8. Free old address space and user stack
    let proc = match process::current_process() {
        Some(p) => p,
        None => { serial::write_str("[EXEC] no current process\n"); return SyscallResult(-3i64 as u64, 0); }
    };
    // [2.2.0] Como `futex_exec_release` de Linux: la lista robusta se recorre con
    // la imagen vieja aún cargada y se olvida.
    robust_list::on_death(proc);
    // [2.2.0] La imagen vieja se va: sus `MAP_SHARED` de fichero se escriben de
    // vuelta y se olvidan (como en `exit`).
    close_shared_mmaps(process::process_memory().map_or(proc.pid, |l| l.pid), proc.cr3);

    let old_cr3 = proc.cr3;
    let old_us_phys = proc.user_stack_phys;
    // [FRENTE C-4] Extension real del monticulo y de la zona mmap de la imagen
    // que se abandona: hay que devolver esos marcos al salir de ella.
    let old_end_break = proc.program_break_end.max(proc.program_break);
    let old_mmap_end = proc.mmap_base;
    let old_image_end = proc.image_end; // [Fase B.4] ventana baja libre de la imagen vieja

    // [T-005b, defecto 33] execve(2), ABI Linux: sólo se cierran los descriptores
    // con FD_CLOEXEC; los demás sobreviven a la nueva imagen. Antes se descartaban
    // TODOS los fd >= 3 sin pasar por `fd_close`: una tubería heredada por el hijo
    // (fork + dup2 + exec, como hace `Command::output()` de la std de Rust) no
    // restaba nunca su escritor, y el `poll` del padre esperando EOF de gcc no
    // veía POLLHUP: rustc se quedaba dormido en `poll` para siempre tras enlazar.
    for i in 0..process::MAX_FDS {
        let close = match process::fd_table(proc)[i] { Some(ref e) => (e.flags & 1) != 0, None => false };
        if close { process::fd_close(proc, i); }
    }

    // [MILESTONE2] POSIX: execve restablece a SIG_DFL los manejadores CAPTURADOS
    // (los ignorados SIG_IGN y la mascara de bloqueo se conservan). Sin esto
    // un hijo heredaba el handler SIGCHLD del padre (p. ej. busybox sh) en
    // una direccion de la imagen vieja y el padre moria con #PF al salir el hijo.
    for i in 0..65 {
        if proc.sig_actions[i] > process::signals::SIG_IGN {
            proc.sig_actions[i] = process::signals::SIG_DFL;
            proc.sig_flags[i] = 0;
            proc.sig_restorers[i] = 0;
        }
    }
    // [2.2.0] POSIX: execve borra los temporizadores de timer_create.
    process::timers::clear_all(proc);
    proc.sleep_end = 0;
    proc.sleep_restart = false;
    proc.sys_rebobinada = false;
    proc.eintr_restart_rip = 0;

    // Update process struct
    candidate.cr3 = 0; // transfer ownership immediately before publication
    proc.cr3 = new_cr3;
    proc.user_rip = initial_rip;
    proc.user_rsp = user_rsp;
    proc.user_stack_phys = us_base;
    proc.program_break = process::PROGRAM_BREAK_BASE;
    proc.program_break_end = process::PROGRAM_BREAK_BASE;
    proc.mmap_base = process::MMAP_BASE;
    proc.image_end = info.total_size as usize;
    // [T-058] La personalidad la da el ELF nuevo; el aviso de cruce vuelve a valer.
    proc.abi = info.auxv.abi;
    proc.abi_warned = false;
    proc.abi_crossings = 0;

    // Update name
    let name_bytes = path_buf[..actual_len.min(31)].to_vec(); // already have path in buffer
    proc.name_len = actual_len.min(31);
    proc.name[..proc.name_len].copy_from_slice(&name_bytes);
    {
        let resolved_path = core::str::from_utf8(&path_buf[..actual_len]).unwrap_or("");
        proc.set_exe_path(resolved_path);
    }

    // [CICLO v6.x] La imagen cambió: se publica la tabla de símbolos del NUEVO
    // ejecutable para este PID, de modo que un depurador enganchado reciba la
    // parada de execve con los símbolos ya disponibles (y el profiler deje de
    // atribuir muestras a la imagen anterior).
    let pid_actual = proc.pid;
    marks.mark(8);
    if let Some(d) = source.image() { crate::system::symbols::register_for_pid_with_fingerprint(pid_actual, d, info.load_bias, source.fingerprint()); }
    marks.mark(9);

    // Conservar todos los recursos antiguos hasta conmutar y confirmar
    // quiescencia remota. La desigualdad con CR3 local no basta.
    let mut old_cr3_pending = old_cr3;

    // The caller's kernel stack survives identity transfer; its entire frame
    // was validated before preparation/retirement. No fallible frame check
    // after publication of proc.cr3 or closure of CLOEXEC descriptors.

    // 10. Modify IRET frame on current kernel stack:
    //     PUSH_REGS guarda 256 B de XMM + 15 GPR = 376 B, y encima vienen los
    //     cinco qwords que empuja el CPU: [RIP][CS][RFLAGS][RSP][SS]. Por eso el
    //     frame vivo está en `kernel_stack_top - KERNEL_FRAME_SIZE` y sus
    //     offsets son los de `process::signals` (+376 … +408).
    //     [BUGFIX v6.x] Antes se escribían offsets de un layout antiguo (+120),
    //     que caían en el área de XMM: el reemplazo de imagen sólo funcionaba
    //     cuando el kernel relanzaba el proceso por otra vía, y un `execve`
    //     dentro de un `fork` reanudaba en el contexto equivocado.
    // SAFETY: `current_rsp` es el marco guardado de este proceso en su pila del núcleo:
    // KERNEL_FRAME_SIZE bytes vivos, validados antes de preparar la imagen (ver arriba); todos
    // los offsets usados son < KERNEL_FRAME_SIZE y múltiplos de 8. `write_unaligned`: el stub
    // no promete alineamiento.
    unsafe {
        use crate::process::signals::{FRAME_RIP, FRAME_RSP, FRAME_CS, FRAME_SS, FRAME_RFLAGS};
        let base = current_rsp as *mut u64;
        core::ptr::write_unaligned(base.add(FRAME_RIP / 8), initial_rip);
        core::ptr::write_unaligned(base.add(FRAME_RSP / 8), user_rsp);
        core::ptr::write_unaligned(base.add(FRAME_CS / 8), 0x23u64);    // USER_CS | 3
        core::ptr::write_unaligned(base.add(FRAME_SS / 8), 0x1Bu64);    // USER_DS | 3
        core::ptr::write_unaligned(base.add(FRAME_RFLAGS / 8), 0x202u64); // IF=1
        // [T-004] ABI de entrada: GPR a cero. RDX en particular es `rtld_fini`
        // para glibc; aquí llevaba el puntero `envp` del execve antiguo y glibc
        // lo registraba con atexit (salto a basura al terminar el programa).
        // RAX lo fija el valor de retorno; RCX/R11 los usa la puerta de retorno.
        use crate::process::signals::{FRAME_RDX, FRAME_RSI, FRAME_RDI, FRAME_R8, FRAME_R9, FRAME_R10};
        for off in [FRAME_RDX, FRAME_RSI, FRAME_RDI, FRAME_R8, FRAME_R9, FRAME_R10, 328, 336, 344, 352, 360, 368] {
            core::ptr::write_unaligned(base.add(off / 8), 0u64); // rbx rbp r12 r13 r14 r15 en +328..+368
        }
    }

    // 10. Switch to new CR3
    let current_cr3 = paging::read_cr3();
    if new_cr3 != current_cr3 {
        paging::write_cr3(new_cr3);
    }
    // [T-017] Los hilos terminados en otras CPUs pueden estar aún saliendo
    // sobre el CR3 antiguo: no se libera mientras alguna lo tenga cargado.
    #[cfg(portix_tlb_fault_test)]
    let forced_retire = T033_RETIRE_TIMEOUT.swap(false, core::sync::atomic::Ordering::SeqCst);
    #[cfg(not(portix_tlb_fault_test))]
    let forced_retire = false;
    if old_cr3_pending != 0 && (forced_retire || crate::arch::percpu::cr3_on_other_cpu(old_cr3_pending)) {
        // Preserve the caller's IF, as in exit and esperar_sin_cgn. The
        // temporary IRQ window must not leak into old-mm reclamation.
        let rf: u64;
        // SAFETY: `pushfq; pop` lee RFLAGS por la pila (equilibrada); no cambia nada.
        unsafe { core::arch::asm!("pushfq; pop {}", out(reg) rf, options(nomem, preserves_flags)); }
        let d_cgn = crate::arch::bkl::release_all();
        let t0 = crate::time::pit::ticks();
        // SAFETY: ring 0 sin cerrojos (`release_all` arriba): abrir IF solo deja entrar
        // interrupciones; abajo se restaura el IF de `rf`.
        unsafe { core::arch::asm!("sti", options(nomem, nostack)); }
        while (forced_retire || crate::arch::percpu::cr3_on_other_cpu(old_cr3_pending)) && crate::time::pit::ticks().wrapping_sub(t0) < 200 {
            core::hint::spin_loop();
        }
        // SAFETY: restaura IF=0, como estaba en `rf`.
        if rf & (1 << 9) == 0 { unsafe { core::arch::asm!("cli", options(nomem, nostack)); } }
        crate::arch::bkl::reacquire(d_cgn);
        #[cfg(portix_tlb_fault_test)]
        if forced_retire {
            let after: u64;
            // SAFETY: `pushfq; pop` lee RFLAGS por la pila (equilibrada); no cambia nada.
            unsafe { core::arch::asm!("pushfq; pop {}", out(reg) after, options(nomem, preserves_flags)); }
            assert_eq!(rf & 0x200, after & 0x200, "exec retirement leaked IF");
            assert!(crate::arch::bkl::is_owner(), "exec retirement lost BKL");
            serial::write_str(if rf & 0x200 == 0 {
                "[T033-RETIRE-IF] before=0 after=0 bkl=1\n"
            } else {
                "[T033-RETIRE-IF] before=1 after=1 bkl=1\n"
            });
        }
        if forced_retire || crate::arch::percpu::cr3_on_other_cpu(old_cr3_pending) {
            #[cfg(portix_tlb_fault_test)]
            if forced_retire { serial::write_str("[T033-RETIRE-TIMEOUT] old_mm_and_stack_retained\n"); }
            serial::write_str("[T-017] execve: otra CPU sigue sobre el CR3 antiguo tras 2 s; tablas huerfanas\n");
            old_cr3_pending = 0;
        }
    }
    // [FRENTE C-4] Ya sobre el espacio nuevo (la pila de kernel y el ELF en
    // memoria viven en el monticulo del nucleo, mapeado en todos los espacios),
    // se devuelve el espacio de direcciones anterior: marcos del monticulo,
    // de mmap, referencias COW de la imagen y tablas privadas.
    marks.mark(10);
    if old_cr3_pending != 0 && old_cr3_pending != new_cr3 {
        // [2.2.0] `ru_maxrss` sobrevive a execve (Linux lo guarda en el grupo):
        // último muestreo de la imagen vieja antes de devolverla.
        process::muestrear_rss_actual(old_cr3_pending);
        if old_us_phys != 0 {
            paging::free_user_frames_contiguous(old_us_phys, us_size / crate::mem::paging::PAGE_SIZE);
        }
        if old_end_break > process::PROGRAM_BREAK_BASE {
            paging::free_user_heap_pages(old_cr3_pending, process::PROGRAM_BREAK_BASE, old_end_break);
        }
        if old_mmap_end > process::MMAP_BASE {
            paging::free_user_heap_pages(old_cr3_pending, process::MMAP_BASE, old_mmap_end);
        }
        { let (lo, hi) = process::low_window_free(old_image_end); paging::free_user_pages_scattered(old_cr3_pending, lo, hi); } // [Fase B.4]
        { let (lo, hi) = process::extended_stack(); paging::free_user_pages_scattered(old_cr3_pending, lo, hi); } // [T-004]
        paging::free_address_space(old_cr3_pending);
    }
    marks.mark(11);
    marks.publish(pid_actual);

    // [CICLO v6.x] Parada de `execve`: un proceso trazado se detiene justo
    // después de cargar la imagen nueva y antes de ejecutar su primera
    // instrucción, para que el trazador pueda inspeccionar el punto de entrada
    // e instalar puntos de parada simbólicos (misma semántica que Linux).
    // Publication and old-mm retirement are complete. Release explicitly before
    // ptrace waits or the AP's noreturn idle handoff (which do not unwind Rust).
    drop(exec_transaction);
    // Imagen nueva: estado x87/SSE/AVX inicial (FCW 0x037F, MXCSR 0x1F80), como Linux.
    // SAFETY: `proc` es el proceso en curso de esta CPU (`current_process`), que es lo que
    // pide `fpu::reset_current`: restaura el estado FPU inicial en los registros de esta CPU.
    unsafe { crate::arch::fpu::reset_current(proc as *mut _); }
    if proc.ptrace_traced {
        crate::process::stop_for_tracer(proc.pid, crate::process::signals::SIGTRAP as u8, initial_rip);
        crate::drivers::serial::write_str("[EXEC-STOP] PID=");
        crate::drivers::serial::write_usize(proc.pid as usize);
        crate::drivers::serial::write_str(" detenido en el punto de entrada tras execve\n");
        // [85ª, defecto 22] En un AP sin nadie listo `switch_away` devolvía 0 y el
        // hijo arrancaba sin esperar al trazador (el breakpoint llegaba tarde).
        let next = crate::process::wait_while_stopped();
        return SyscallResult(0, next);
    }

    if serial::trace_enabled() {
        { let _line = crate::drivers::serial::block(); // [2.2.0] una sola linea en la serie
            serial::write_str("[SYS] EXECVE done: entry=");
            serial::write_hex(initial_rip as usize);
            serial::write_str(" rsp=");
            serial::write_hex(user_rsp as usize);
            serial::write_str(" argc=");
            serial::write_usize(argc as usize);
            serial::write_str("\n");
        }
    }

    // [T-017] Regla E3d: la continuación de consola (`ring3_ret_addr`) nunca
    // vive en un AP. Si el hilo que hizo `execve` corría en un AP y heredó la
    // del líder, este AP abandona el contexto (frame ya preparado, `Ready`,
    // afinidad al BSP) y es el BSP quien lo reanuda con `iretq` al programa nuevo.
    if was_thread && proc.ring3_ret_addr != 0 && !crate::arch::smp::is_bsp() {
        serial::write_str("[T-017] lider nuevo con continuacion de consola en un AP: lo reanuda el BSP\n");
        proc.affinity_mask = 1;
        proc.kernel_rsp = current_rsp;
        proc.ticks_used = 0;
        proc.fs_base = 0;
        proc.state = process::ProcessState::Ready;
        crate::arch::smp::ap_go_idle();
    }

    // Return (0, 0): no context switch, but modified IRET frame redirects to new program
    SyscallResult(0, 0)
}

pub(super) fn sys_execveat(dirfd: i32, pathname_ptr: usize, argv: usize, envp: usize, flags: i32, current_rsp: u64) -> SyscallResult {
    if (flags & !(0x100 | 0x1000)) != 0 {
        return SyscallResult(-22i64 as u64, 0); // -EINVAL
    }
    if pathname_ptr == 0 {
        return SyscallResult(-14i64 as u64, 0); // -EFAULT
    }
    if !verify_user_string(pathname_ptr, 256) {
        return SyscallResult(-14i64 as u64, 0); // -EFAULT
    }
    let mut buf = [0u8; 256];
    let path_str = match read_user_path(pathname_ptr, &mut buf) {
        Some(s) => s,
        None => return SyscallResult(-14i64 as u64, 0),
    };
    if path_str.is_empty() {
        if (flags & 0x1000) != 0 {
            if dirfd != -100 && (dirfd < 0 || dirfd as usize >= process::MAX_FDS) {
                return SyscallResult(-9i64 as u64, 0); // -EBADF
            }
        }
        return SyscallResult(-2i64 as u64, 0); // -ENOENT
    }
    if user_path_is_relative(pathname_ptr) && dirfd != -100 {
        if dirfd < 0 || dirfd as usize >= process::MAX_FDS {
            return SyscallResult(-9i64 as u64, 0); // -EBADF
        }
    }
    if !path_exists_check(path_str) {
        return SyscallResult(-2i64 as u64, 0); // -ENOENT
    }
    sys_execve(pathname_ptr, argv, envp, current_rsp)
}
