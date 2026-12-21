//! Ejecución: orden simple, redirecciones, tuberías y cadenas `&&`/`||`.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

fn execute_simple(cmd_line: &str) -> i32 {
    let mut parts: Vec<String> = Vec::new();
    let last_st = LAST_STATUS.load(Ordering::Relaxed);

    for token in cmd_line.split_ascii_whitespace() {
        if !token.is_empty() {
            if token == "$?" {
                parts.push(last_st.to_string());
            } else {
                parts.push(expandir_variables(token));
            }
        }
    }
    if parts.is_empty() {
        return 0;
    }

    let cmd = &parts[0];

    // Builtins de entorno [CICLO 47-b]
    if cmd == "export" {
        for a in &parts[1..] {
            if let Some(eq) = a.find('=') {
                if es_nombre_variable(&a[..eq]) { entorno_set(&a[..eq], &a[eq + 1..]); }
            } else if es_nombre_variable(a) && entorno_get(a).is_none() {
                entorno_set(a, "");
            }
        }
        if parts.len() == 1 { for kv in entorno().iter() { println!("export {}", kv); } }
        return 0;
    }
    if cmd == "unset" {
        for a in &parts[1..] { entorno_unset(a); }
        return 0;
    }
    if parts.len() == 1 {
        if let Some(eq) = cmd.find('=') {
            if es_nombre_variable(&cmd[..eq]) { entorno_set(&cmd[..eq], &cmd[eq + 1..]); return 0; }
        }
    }

    // [HITO2] Builtins POSIX minimos: ':' y 'true' salen 0, 'false' sale 1.
    // Las lineas de enlace de CMake son ': && gcc ... && :'.
    if cmd == ":" || cmd == "true" { return 0; }
    if cmd == "false" { return 1; }

    // Builtins
    if cmd == "cd" {
        let target = if parts.len() > 1 { &parts[1] } else { "/" };
        if chdir(target) != 0 {
            println!("cd: no se pudo cambiar a '{}'", target);
            return 1;
        }
        return 0;
    } else if cmd == "pwd" {
        let mut cwd_buf = [0u8; 128];
        if let Ok(len) = getcwd(&mut cwd_buf) {
            if let Ok(s) = core::str::from_utf8(&cwd_buf[..len]) {
                println!("{}", s);
                return 0;
            }
        }
        println!("/");
        return 0;
    } else if cmd == "whoami" {
        let u = if getuid() == 0 { "root" } else { "user" };
        println!("{}", u);
        return 0;
    } else if cmd == "id" {
        let u = getuid();
        let g = getgid();
        println!("uid={}(root) gid={}(root) groups={}(root)", u, g, g);
        return 0;
    } else if cmd == "uname" {
        // [2.2.0] Datos reales del núcleo (antes, cadena fija con «GNU/Portix»).
        let mut u = portix_rt::syscall::UtsName { sysname: [0; 65], nodename: [0; 65], release: [0; 65], version: [0; 65], machine: [0; 65], domainname: [0; 65] };
        if portix_rt::syscall::sys_uname(&mut u) < 0 { println!("uname: fallo"); return 1; }
        let c = |b: &[u8; 65]| -> String { let n = b.iter().position(|&x| x == 0).unwrap_or(65); String::from_utf8_lossy(&b[..n]).into_owned() };
        println!("{} {} {}", c(&u.sysname), c(&u.release), c(&u.machine));
        return 0;
    } else if cmd == "uptime" {
        let t = uptime();
        println!("Uptime: {} segundos (ticks: {})", t / 100, t);
        return 0;
    } else if cmd == "hello" {
        println!("Hello from PORTIX ring-3 shell in Rust!");
        return 0;
    } else if cmd == "clear" {
        print!("\x1B[2J\x1B[H");
        return 0;
    } else if cmd == "jobs" {
        return builtin_jobs();
    } else if cmd == "fg" {
        return builtin_fg(parts.get(1));
    } else if cmd == "bg" {
        return builtin_bg(parts.get(1));
    } else if cmd == "wait" {
        return builtin_wait();
    } else if cmd == "kill" {
        if parts.len() < 2 {
            println!("kill: uso: kill [-SIG|-NOMBRE] <pid|%trabajo>");
            return 1;
        }
        let (sig, pid_str) = if parts.len() >= 3 && parts[1].starts_with('-') {
            let s = parse_senal(&parts[1]).unwrap_or(15);
            (s, &parts[2])
        } else {
            (15, &parts[1])
        };
        if pid_str.starts_with('%') {
            refrescar_trabajos();
            let Some(i) = buscar_trabajo(Some(pid_str)) else { println!("kill: {}: no hay tal trabajo", pid_str); return 1; };
            let (id, pid) = (trabajos()[i].id, trabajos()[i].pid);
            // Al grupo completo del trabajo (pid negativo), como hace un shell POSIX.
            let res = portix_rt::syscall::sys_kill(-pid, sig);
            if res < 0 { println!("kill: fallo al enviar {} al trabajo [{}]", nombre_senal(sig), id); return 1; }
            if sig == SIGCONT { trabajos()[i].estado = EstadoTrabajo::Ejecutando; }
            if sig == SIGSTOP || sig == SIGTSTP { trabajos()[i].estado = EstadoTrabajo::Detenido; }
            println!("kill: {} enviada al trabajo [{}] (grupo {})", nombre_senal(sig), id, pid);
            return 0;
        }
        if let Ok(target_pid) = pid_str.parse::<i32>() {
            let res = portix_rt::syscall::sys_kill(target_pid, sig);
            if res < 0 {
                println!("kill: fallo al enviar señal {} al PID {}", sig, target_pid);
                return 1;
            } else {
                println!("kill: señal {} enviada a PID {}", sig, target_pid);
                return 0;
            }
        } else {
            println!("kill: PID invalido: '{}'", pid_str);
            return 1;
        }
    } else if cmd == "exit" {
        let code = if parts.len() > 1 {
            parts[1].parse::<i32>().unwrap_or(0)
        } else {
            0
        };
        exit(code);
    } else if cmd == "help" {
        println!("Comandos integrados:");
        println!("  cd, pwd, whoami, id, uname, uptime, hello, clear, jobs, fg, bg, wait, kill, exit, help");
        println!("Programas: los de /bin, /usr/bin y /portix/bin (bash es la shell completa).");
        println!("Soporte de tuberias y control de flujo:");
        println!("  cmd1 | cmd2 | cmd3   (tuberias multiples)");
        println!("  cmd1 && cmd2         (conector logico Y)");
        println!("  cmd1 || cmd2         (conector logico O)");
        println!("  cmd > file, cmd >> file, cmd < file (redireccion)");
        return 0;
    }

    // External binary execution from /bin or path. La ruta también es dinámica:
    // una ruta absoluta larga no se sustituye silenciosamente por su prefijo.
    let mut resolved_path = Vec::new();
    if cmd.starts_with('/') || cmd.starts_with('.') || cmd.contains('/') {
        resolved_path.extend_from_slice(cmd.as_bytes());
    } else {
        // [HITO2] Buscar en PATH (los compiladores del SDK viven en /usr/bin,
        // no en /bin): primer candidato ejecutable; si ninguno, /bin/<cmd>.
        let path_env = entorno_get("PATH")
            .unwrap_or_else(|| alloc::string::String::from("/bin:/usr/bin"));
        let mut encontrado = false;
        for dir in path_env.split(':') {
            if dir.is_empty() { continue; }
            let mut cand = Vec::new();
            cand.extend_from_slice(dir.as_bytes());
            cand.push(b'/');
            cand.extend_from_slice(cmd.as_bytes());
            cand.push(0);
            if portix_rt::syscall::sys_access(cand.as_ptr(), 1) == 0 {
                cand.pop();
                resolved_path = cand;
                encontrado = true;
                break;
            }
        }
        if !encontrado {
            resolved_path.extend_from_slice(b"/bin/");
            resolved_path.extend_from_slice(cmd.as_bytes());
        }
    }
    resolved_path.push(0);

    let pid = fork();
    if pid < 0 {
        println!("portix-sh: error al crear proceso para '{}'", cmd);
        return 1;
    }

    if pid == 0 {
        // [CONTROL DE TRABAJOS] el hijo de primer plano forma su propio grupo
        // (salvo dentro de un trabajo de segundo plano, donde hereda el del trabajo).
        if !en_segundo_plano() && control_trabajos() {
            let me = portix_rt::syscall::sys_getpid() as u64;
            let _ = portix_rt::syscall::sys_setpgid(0, me);
            // El hijo también toma la terminal (aún con SIGTTOU ignorado, heredado
            // del shell) para no depender de que el padre llegue antes.
            tcsetpgrp(me as i32);
        }
        disposicion_tty(false);
        // Child process: cada argumento conserva todos sus bytes y añade su NUL.
        // Los Vec permanecen inmóviles mientras se construye la tabla de punteros.
        let mut arg_storage: Vec<Vec<u8>> = Vec::with_capacity(parts.len());
        for p in &parts {
            let pb = p.as_bytes();
            let mut arg = Vec::with_capacity(pb.len() + 1);
            arg.extend_from_slice(pb);
            arg.push(0);
            arg_storage.push(arg);
        }

        let mut argv_ptrs: Vec<*const u8> = Vec::new();
        for s in &arg_storage {
            argv_ptrs.push(s.as_ptr());
        }
        argv_ptrs.push(core::ptr::null());

        // [CICLO 47-b] Entorno real: cadenas "CLAVE=VALOR" terminadas en NUL.
        let mut env_storage: Vec<Vec<u8>> = Vec::new();
        for kv in entorno().iter() { let mut v = Vec::from(kv.as_bytes()); v.push(0); env_storage.push(v); }
        let mut envp_ptrs: Vec<*const u8> = env_storage.iter().map(|v| v.as_ptr()).collect();
        envp_ptrs.push(core::ptr::null());
        let ret = portix_rt::syscall::sys_execve(
            resolved_path.as_ptr(),
            argv_ptrs.as_ptr() as *const u8,
            envp_ptrs.as_ptr() as *const u8
        );

        if ret < 0 {
            println!("portix-sh: {}: comando no encontrado", cmd);
        }
        exit(127);
    } else {
        if !en_segundo_plano() && control_trabajos() {
            let _ = portix_rt::syscall::sys_setpgid(pid as u64, pid as u64);
            tcsetpgrp(pid as i32);
        }
        esperar_primer_plano(pid as i32, cmd_line.trim())
    }
}

/// Código de salida convencional a partir del estado POSIX de `waitpid`.
pub(super) fn codigo_de_estado(st: i32) -> i32 {
    if portix_rt::wifexited(st) { portix_rt::wexitstatus(st) } else { 128 + portix_rt::wtermsig(st) }
}

fn execute_redirection(line: &str) -> i32 {
    let mut cur_line = line.trim();

    // Check for stderr redirection: 2>&1 or 2> file
    let mut redirect_err_to_out = false;
    let mut err_file: Option<&str> = None;
    let clean_err_line: String;
    if cur_line.contains("2>&1") {
        clean_err_line = cur_line.replace("2>&1", "");
        cur_line = clean_err_line.trim();
        redirect_err_to_out = true;
    } else if let Some(pos) = cur_line.find("2>") {
        let f = cur_line[pos + 2..].trim();
        clean_err_line = cur_line[..pos].trim().to_string();
        cur_line = clean_err_line.trim();
        err_file = Some(f);
    }

    // Check for input redirection: cmd < file
    let (cmd_without_in, in_file) = if let Some(pos) = cur_line.find('<') {
        let c = cur_line[..pos].trim();
        let f = cur_line[pos + 1..].trim();
        (c, Some(f))
    } else {
        (cur_line, None)
    };

    // Check for output redirection: cmd > file or cmd >> file
    let (final_cmd, out_file, is_append) = if let Some(pos) = cmd_without_in.find(">>") {
        (cmd_without_in[..pos].trim(), Some(cmd_without_in[pos + 2..].trim()), true)
    } else if let Some(pos) = cmd_without_in.find('>') {
        (cmd_without_in[..pos].trim(), Some(cmd_without_in[pos + 1..].trim()), false)
    } else {
        (cmd_without_in, None, false)
    };

    if in_file.is_some() || out_file.is_some() || redirect_err_to_out || err_file.is_some() {
        let pid = fork();
        if pid == 0 {
            if let Some(inf) = in_file {
                match File::open(inf, O_RDONLY) {
                    Ok(f) => {
                        let _ = dup2(f.fd, 0);
                    }
                    Err(_) => {
                        println!("portix-sh: no se pudo abrir archivo de entrada '{}'", inf);
                        exit(1);
                    }
                }
            }
            if let Some(outf) = out_file {
                let flags = if is_append {
                    O_WRONLY | O_CREAT | O_APPEND
                } else {
                    O_WRONLY | O_CREAT | O_TRUNC
                };
                match File::open(outf, flags) {
                    Ok(f) => {
                        let _ = dup2(f.fd, 1);
                    }
                    Err(_) => {
                        println!("portix-sh: no se pudo abrir archivo de salida '{}'", outf);
                        exit(1);
                    }
                }
            }
            if redirect_err_to_out {
                let _ = dup2(1, 2);
            } else if let Some(ef) = err_file {
                match File::open(ef, O_WRONLY | O_CREAT | O_TRUNC) {
                    Ok(f) => {
                        let _ = dup2(f.fd, 2);
                    }
                    Err(_) => {
                        println!("portix-sh: no se pudo abrir archivo de error '{}'", ef);
                        exit(1);
                    }
                }
            }
            let code = execute_simple(final_cmd);
            exit(code);
        } else if pid > 0 {
            let mut st = 0;
            waitpid(pid as i32, &mut st, 0);
            return codigo_de_estado(st);
        } else {
            return 1;
        }
    }

    execute_simple(final_cmd)
}

fn execute_pipeline(line: &str) -> i32 {
    let stages: Vec<&str> = line.split('|').map(|s| s.trim()).filter(|s| !s.is_empty()).collect();
    if stages.is_empty() {
        return 0;
    }
    if stages.len() == 1 {
        return execute_redirection(stages[0]);
    }

    let mut pipes: Vec<(i32, i32)> = Vec::new();
    for _ in 0..stages.len() - 1 {
        match pipe() {
            Ok(p) => pipes.push(p),
            Err(_) => {
                println!("portix-sh: error al crear tuberia");
                for &(r, w) in &pipes {
                    portix_rt::syscall::sys_close(r);
                    portix_rt::syscall::sys_close(w);
                }
                return 1;
            }
        }
    }

    let mut pids: Vec<i64> = Vec::new();
    for (idx, stage) in stages.iter().enumerate() {
        let pid = fork();
        if pid == 0 {
            // Read from previous pipe
            if idx > 0 {
                let _ = dup2(pipes[idx - 1].0, 0);
            }
            // Write to next pipe
            if idx < stages.len() - 1 {
                let _ = dup2(pipes[idx].1, 1);
            }
            // Close all pipe fds in child
            for &(r, w) in &pipes {
                portix_rt::syscall::sys_close(r);
                portix_rt::syscall::sys_close(w);
            }
            let code = execute_redirection(stage);
            exit(code);
        } else if pid > 0 {
            pids.push(pid);
        }
    }

    // Parent closes all pipe ends
    for &(r, w) in &pipes {
        portix_rt::syscall::sys_close(r);
        portix_rt::syscall::sys_close(w);
    }

    let mut last_status = 0;
    for pid in pids {
        let mut st = 0;
        waitpid(pid as i32, &mut st, 0);
        last_status = codigo_de_estado(st);
    }
    last_status
}

fn execute_logical_chain(line: &str) -> i32 {
    // Parse left-to-right supporting && and ||
    let mut pos = 0;
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut current_segment_start = 0;
    let mut last_status = 0;
    let mut next_op = 0; // 0 = first, 1 = &&, 2 = ||

    while pos < len {
        if pos + 1 < len && bytes[pos] == b'&' && bytes[pos + 1] == b'&' {
            let segment = line[current_segment_start..pos].trim();
            if !segment.is_empty() {
                let should_exec = match next_op {
                    0 => true,
                    1 => last_status == 0,
                    2 => last_status != 0,
                    _ => false,
                };
                if should_exec {
                    last_status = execute_pipeline(segment);
                    LAST_STATUS.store(last_status, Ordering::Relaxed);
                }
            }
            next_op = 1; // next is &&
            pos += 2;
            current_segment_start = pos;
        } else if pos + 1 < len && bytes[pos] == b'|' && bytes[pos + 1] == b'|' {
            let segment = line[current_segment_start..pos].trim();
            if !segment.is_empty() {
                let should_exec = match next_op {
                    0 => true,
                    1 => last_status == 0,
                    2 => last_status != 0,
                    _ => false,
                };
                if should_exec {
                    last_status = execute_pipeline(segment);
                    LAST_STATUS.store(last_status, Ordering::Relaxed);
                }
            }
            next_op = 2; // next is ||
            pos += 2;
            current_segment_start = pos;
        } else {
            pos += 1;
        }
    }

    // Tail segment
    let tail = line[current_segment_start..len].trim();
    if !tail.is_empty() {
        let should_exec = match next_op {
            0 => true,
            1 => last_status == 0,
            2 => last_status != 0,
            _ => false,
        };
        if should_exec {
            last_status = execute_pipeline(tail);
            LAST_STATUS.store(last_status, Ordering::Relaxed);
        }
    }

    last_status
}

pub(super) fn execute_command_line(raw_line: &str) -> i32 {
    let line = raw_line.trim();
    if line.is_empty() || line.starts_with('#') {
        return 0;
    }

    // Sentencias separadas por ';' o por un '&' simple (que además manda la
    // sentencia anterior a segundo plano); '&&' sigue siendo el operador lógico.
    let mut sentencias: Vec<(String, bool)> = Vec::new();
    let b = line.as_bytes();
    let (mut ini, mut i) = (0usize, 0usize);
    while i < b.len() {
        if b[i] == b'&' && i + 1 < b.len() && b[i + 1] == b'&' { i += 2; continue; }
        // `2>&1`: el '&' de una redirección no separa sentencias.
        if b[i] == b'&' && i > 0 && b[i - 1] == b'>' { i += 1; continue; }
        if b[i] == b';' || b[i] == b'&' {
            sentencias.push((String::from(line[ini..i].trim()), b[i] == b'&'));
            i += 1; ini = i; continue;
        }
        i += 1;
    }
    if ini < b.len() { sentencias.push((String::from(line[ini..].trim()), false)); }

    let mut last_code = 0;
    for (stmt, fondo) in sentencias {
        if stmt.is_empty() { continue; }
        last_code = if fondo { lanzar_segundo_plano(&stmt) } else { execute_logical_chain(&stmt) };
    }
    last_code
}
