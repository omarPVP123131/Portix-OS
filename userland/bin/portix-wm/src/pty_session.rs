// pty_session.rs — Un programa (bash, nano) en un pty, con su emulador de terminal (T-111 L2).
//
// La Terminal y el Editor de texto de portix-wm son esto: el gestor abre un pty, lanza el
// programa en un hijo que es líder de sesión con el esclavo como terminal de control (setsid +
// TIOCSCTTY + dup2 a 0/1/2) y lee el maestro sin bloquear en cada vuelta del bucle. Lo que el
// programa escribe pasa por `vt::Vt`; lo tecleado se escribe en el maestro (la disciplina de
// línea del núcleo hace el eco, ^C, etc.). El tamaño de la rejilla va al pty con TIOCSWINSZ
// (y el núcleo manda SIGWINCH). Al cerrar, el programa recibe SIGHUP y el gestor lo recoge.
//
// Por la serie (lo que lee la suite) sale, con la etiqueta de la sesión:
//   «[WM-PTY] bash listo», «[WM-PTY] > <línea>» por cada línea terminada en la pantalla normal,
//   «[WM-PTY] rejilla FxC», «[WM-PTY] pantalla alterna activada|desactivada» y
//   «[WM-PTY] bash terminado …».

use alloc::string::String;
use alloc::vec::Vec;
use portix_rt::println;
use portix_rt::syscall as sc;

use crate::vt::Vt;

const O_RDWR: u32 = 2;
const TIOCSCTTY: u64 = 0x540E;
const TIOCSPTLCK: u64 = 0x4004_5431;
const TIOCGPGRP: u64 = 0x540F;
const SIGHUP: i32 = 1;
const SIGKILL: i32 = 9;
const WNOHANG: i32 = 1;

/// Termios de `stty sane` (el de un terminal de Linux recién abierto): ICRNL; OPOST|ONLCR;
/// ISIG|ICANON|ECHO|ECHOE|ECHOK|IEXTEN; ^C ^\ DEL ^U ^D, VMIN=1, ^Z. El pty del núcleo empieza
/// crudo (todo a cero) y bash restaura al salir de readline el termios que encontró: sin esto
/// `uname` dejaría la línea siguiente en la columna donde acabó la anterior.
fn termios_sane() -> [u8; 36] {
    let mut t = [0u8; 36];
    let put = |t: &mut [u8; 36], off: usize, v: u32| t[off..off + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut t, 0, 0o400);                                      // iflag: ICRNL
    put(&mut t, 4, 0o1 | 0o4);                                  // oflag: OPOST|ONLCR
    put(&mut t, 8, 0o277 | 0o2000);                             // cflag: B38400|CS8|CREAD|HUPCL
    put(&mut t, 12, 0o1 | 0o2 | 0o10 | 0o20 | 0o40 | 0o100000); // lflag
    let cc: [u8; 17] = [3, 0x1c, 0x7f, 0x15, 4, 0, 1, 0, 0x11, 0x13, 0x1a, 0, 0x12, 0x0f, 0x17, 0x16, 0];
    t[17..34].copy_from_slice(&cc);
    t
}

fn cstr(b: &[u8]) -> Vec<u8> {
    let mut v = b.to_vec();
    v.push(0);
    v
}

/// Entorno del programa: el del gestor, con TERM=xterm-256color (lo que entiende `vt.rs`) y
/// HOME/PATH por defecto si faltan.
fn collect_env(envp: *const *const u8) -> Vec<Vec<u8>> {
    let mut v: Vec<Vec<u8>> = Vec::new();
    if !envp.is_null() {
        let mut i = 0;
        loop {
            let p = unsafe { *envp.add(i) };
            if p.is_null() || i > 256 { break; }
            let mut n = 0;
            while unsafe { *p.add(n) } != 0 && n < 4096 { n += 1; }
            let s = unsafe { core::slice::from_raw_parts(p, n) };
            if !s.starts_with(b"TERM=") { v.push(cstr(s)); }
            i += 1;
        }
    }
    v.push(cstr(b"TERM=xterm-256color"));
    if !v.iter().any(|e| e.starts_with(b"HOME=")) { v.push(cstr(b"HOME=/root")); }
    if !v.iter().any(|e| e.starts_with(b"PATH=")) { v.push(cstr(b"PATH=/usr/local/bin:/usr/bin:/bin:/usr/sbin:/sbin")); }
    v
}

fn mono_ms() -> u64 {
    let mut ts = sc::Timespec { tv_sec: 0, tv_nsec: 0 };
    let _ = portix_rt::clock_gettime(1, &mut ts);
    (ts.tv_sec as u64) * 1000 + (ts.tv_nsec as u64) / 1_000_000
}

pub struct PtySession {
    /// Prefijo de las líneas de la serie: «WM-PTY» (Terminal) o «WM-EDITOR».
    pub label: &'static str,
    /// Nombre corto del programa para la serie («bash», «nano»).
    pub name: &'static str,
    master: i32,
    pub pid: i32,
    pub vt: Vt,
    pub alive: bool,
    /// Ya pintó su primer prompt (o pasó un rato desde la primera salida).
    pub ready: bool,
    first_output_ms: u64,
    was_alternate: bool,
    /// Lo tecleado desde el último Intro (para la contabilidad «[WM-ENTRADA]» del gestor).
    pub pending: String,
}

impl PtySession {
    /// Abre un pty de `filas`x`cols` y lanza `argv` en él. `argv[0]` es la ruta del programa.
    pub fn spawn(label: &'static str, name: &'static str, argv: &[&[u8]], envp: *const *const u8,
                  rows: usize, cols: usize) -> Result<PtySession, String> {
        let m = sc::sys_posix_openpt(2) as i32;
        if m < 0 { return Err(alloc::format!("posix_openpt rc={}", m)); }
        let mut zero: i32 = 0;
        let _ = sc::sys_ioctl(m, TIOCSPTLCK, &mut zero as *mut i32 as usize);
        let mut path = [0u8; 32];
        let r = sc::sys_ptsname_r(m, path.as_mut_ptr(), path.len());
        if r != 0 { let _ = sc::sys_close(m); return Err(alloc::format!("ptsname_r rc={}", r)); }
        let vt = Vt::nuevo(rows, cols);
        let ws = sc::WinSize { ws_row: vt.filas as u16, ws_col: vt.cols as u16, ws_xpixel: (vt.cols * crate::font::cell_w()) as u16, ws_ypixel: (vt.filas * crate::CEL_H) as u16 };
        let _ = sc::sys_ioctl(m, sc::TIOCSWINSZ, &ws as *const _ as usize);
        // Todo lo que el hijo necesita se prepara antes del fork.
        let args: Vec<Vec<u8>> = argv.iter().map(|a| cstr(a)).collect();
        let mut pargs: Vec<*const u8> = args.iter().map(|a| a.as_ptr()).collect();
        pargs.push(core::ptr::null());
        let env = collect_env(envp);
        let mut penv: Vec<*const u8> = env.iter().map(|e| e.as_ptr()).collect();
        penv.push(core::ptr::null());
        let sane = termios_sane();
        let pid = sc::sys_fork();
        if pid == 0 {
            let _ = sc::sys_setsid();
            let _ = sc::sys_close(m);
            let fd = sc::sys_open(path.as_ptr(), O_RDWR) as i32;
            if fd < 0 { sc::sys_exit(126); }
            let _ = sc::sys_ioctl(fd, TIOCSCTTY, 0);
            let _ = sc::sys_ioctl(fd, sc::TCSETS, sane.as_ptr() as usize);
            for target_fd in 0..3 { let _ = portix_rt::dup2(fd, target_fd); }
            if fd > 2 { let _ = sc::sys_close(fd); }
            sc::sys_execve(pargs[0], pargs.as_ptr() as *const u8, penv.as_ptr() as *const u8);
            sc::sys_exit(127);
        }
        if pid < 0 { let _ = sc::sys_close(m); return Err(alloc::format!("fork rc={}", pid)); }
        let n = path.iter().position(|&b| b == 0).unwrap_or(0);
        println!("[{}] {} en {} pid={}", label, name, core::str::from_utf8(&path[..n]).unwrap_or("?"), pid);
        println!("[{}] rejilla {}x{}", label, vt.filas, vt.cols);
        Ok(PtySession {
            label, name, master: m, pid: pid as i32, vt, alive: true, ready: false,
            first_output_ms: 0, was_alternate: false, pending: String::new(),
        })
    }

    /// Lee lo que haya en el maestro (sin bloquear) y lo pasa al emulador. `true` si cambió algo
    /// que haya que repintar.
    pub fn read_output(&mut self) -> bool {
        let mut changed = false;
        let mut buf = [0u8; 512];
        for _ in 0..64 {
            let n = sc::sys_read(self.master, buf.as_mut_ptr(), buf.len());
            if n <= 0 { break; }
            self.vt.alimentar(&buf[..n as usize]);
            changed = true;
        }
        if changed {
            let resp = self.vt.tomar_respuesta();
            if !resp.is_empty() { self.write(&resp); }
            for l in self.vt.tomar_lineas() {
                // [T-227] La rejilla guarda Windows-1252: a la serie, en UTF-8.
                let text: alloc::string::String = l.iter().map(|&b| crate::vt::cp1252_char(b)).collect();
                println!("[{}] > {}", self.label, text);
            }
            let alt = self.vt.en_alterna();
            if alt != self.was_alternate {
                self.was_alternate = alt;
                println!("[{}] pantalla alterna {}", self.label, if alt { "activada" } else { "desactivada" });
            }
            if !self.ready {
                let now = mono_ms();
                if self.first_output_ms == 0 { self.first_output_ms = now; }
                // El prompt (readline ya preparó el terminal): la fila del cursor acaba en «# »/«$ ».
                let row = self.vt.texto_fila(self.vt.y);
                let prompt = self.vt.x >= 2 && self.vt.x <= row.len() + 1
                    && matches!(row.last(), Some(b'#') | Some(b'$') | Some(b'>'));
                if prompt || now.saturating_sub(self.first_output_ms) > 5000 {
                    self.ready = true;
                    println!("[{}] {} listo", self.label, self.name);
                }
            }
        }
        if self.alive {
            let mut st = 0i32;
            if sc::sys_waitpid(self.pid, &mut st as *mut i32, WNOHANG) == self.pid as i64 {
                self.alive = false;
                println!("[{}] {} termino por su cuenta (estado {:#x})", self.label, self.name, st);
                changed = true;
            }
        }
        changed
    }

    /// Escribe en el maestro (lo que se teclea, o las respuestas del emulador).
    pub fn write(&mut self, data: &[u8]) {
        let mut written = 0;
        let mut attempts = 0;
        while written < data.len() && attempts < 200 {
            let n = sc::sys_write(self.master, data[written..].as_ptr(), data.len() - written);
            if n > 0 { written += n as usize; continue; }
            attempts += 1;
            portix_rt::yield_now();
        }
    }

    /// Una tecla (código de `poll_key_code`): bytes xterm al maestro y la cuenta de lo pendiente.
    pub fn send_key(&mut self, code: u32) {
        let mut v = Vec::new();
        crate::vt::tecla(code, self.vt.cursor_aplicacion, &mut v);
        match code {
            0x0A | 0x0D => self.pending.clear(),
            0x08 | 0x7F => { self.pending.pop(); }
            0x20..=0x7E | 0xA0..=0xFF => self.pending.push(code as u8 as char), // [T-229] á, ñ…
            _ => {}
        }
        if !v.is_empty() { self.write(&v); }
    }

    /// Nuevo tamaño de la rejilla: emulador y pty (el núcleo avisa con SIGWINCH).
    pub fn redimensionar(&mut self, rows: usize, cols: usize) {
        self.vt.redimensionar(rows, cols);
        let ws = sc::WinSize { ws_row: self.vt.filas as u16, ws_col: self.vt.cols as u16, ws_xpixel: (self.vt.cols * crate::font::cell_w()) as u16, ws_ypixel: (self.vt.filas * crate::CEL_H) as u16 };
        let _ = sc::sys_ioctl(self.master, sc::TIOCSWINSZ, &ws as *const _ as usize);
        println!("[{}] rejilla {}x{}", self.label, self.vt.filas, self.vt.cols);
    }

    /// Texto escrito por el gestor en la rejilla (no por el programa), p. ej. un aviso.
    pub fn notice(&mut self, text: &str) {
        self.vt.alimentar(b"\r\n\x1b[33m");
        self.vt.alimentar(text.as_bytes());
        self.vt.alimentar(b"\x1b[0m\r\n");
        self.vt.tomar_lineas();
    }

    /// Cierra la sesión como al cerrar la ventana de un terminal: SIGHUP al programa y a su grupo
    /// en primer plano, espera (1 s) y SIGKILL si sigue; se recoge y se cierra el maestro.
    pub fn terminate(&mut self) {
        if self.alive {
            let mut pg: i32 = 0;
            let _ = sc::sys_ioctl(self.master, TIOCGPGRP, &mut pg as *mut i32 as usize);
            let _ = sc::sys_kill(self.pid, SIGHUP);
            if pg > 0 && pg != self.pid { let _ = sc::sys_kill(-pg, SIGHUP); }
            let mut st = 0i32;
            let limit = mono_ms() + 1000;
            let mut reaped = false;
            while mono_ms() < limit {
                if sc::sys_waitpid(self.pid, &mut st as *mut i32, WNOHANG) == self.pid as i64 { reaped = true; break; }
                // Que el programa pueda escribir mientras se va (la tubería no se llena).
                let mut buf = [0u8; 256];
                let _ = sc::sys_read(self.master, buf.as_mut_ptr(), buf.len());
                portix_rt::yield_now();
            }
            let signal_name = if reaped { "SIGHUP" } else {
                let _ = sc::sys_kill(self.pid, SIGKILL);
                let _ = sc::sys_waitpid(self.pid, &mut st as *mut i32, 0);
                "SIGKILL tras SIGHUP"
            };
            self.alive = false;
            println!("[{}] {} terminado ({}, estado {:#x})", self.label, self.name, signal_name, st);
        }
        if self.master >= 0 {
            let _ = sc::sys_close(self.master);
            self.master = -1;
        }
    }
}

// ── [T-248] Imágenes sin bash ni nano (`build.py --sin-base`) ────────────────────
/// Lo que dice portix-wm donde faltan bash o nano: una orden que funciona en la Terminal, que
/// entonces es la /bin/sh de Portix (`pkg` es /bin/pkg, en su PATH).
pub const INSTALL_BASE: &str = "pkg deb-add bash nano";
const BASH_PATHS: [&[u8]; 2] = [b"/bin/bash\0", b"/usr/bin/bash\0"];
const NANO_PATHS: [&[u8]; 2] = [b"/usr/bin/nano\0", b"/bin/nano\0"];

fn first_present(paths: &[&'static [u8]]) -> Option<&'static [u8]> {
    paths.iter().copied().find(|r| {
        let fd = sc::sys_open(r.as_ptr(), 0);
        if fd >= 0 { let _ = sc::sys_close(fd as i32); }
        fd >= 0
    })
}

/// El programa de la Terminal: bash (`-i`) o, sin él, la /bin/sh de Portix. Ruta y argumento sin
/// el NUL, el nombre corto para la serie y si es la alternativa.
pub fn terminal_program() -> (&'static [u8], &'static [u8], &'static str, bool) {
    match first_present(&BASH_PATHS) {
        Some(r) => (&r[..r.len() - 1], b"-i", "bash", false),
        None => (b"/bin/sh", b"", "sh", true),
    }
}

/// La ruta de nano sin el NUL, si la imagen lo trae.
pub fn nano_path() -> Option<&'static [u8]> { first_present(&NANO_PATHS).map(|r| &r[..r.len() - 1]) }

/// La línea `l` de la Ayuda, reescrita si la imagen no trae bash (las de la Terminal y nano).
pub fn help_line(l: &'static str, without_bash: bool) -> &'static str {
    if !without_bash { return l; }
    if l.contains("GNU bash") { return "  Botón PORTIX OS > Terminal: /bin/sh de Portix (sin bash)."; }
    if l.contains("abre nano") { return "  Para bash y nano, en la terminal con red: pkg deb-add bash nano"; }
    l
}

/// Aviso que se escribe en la Terminal (y en la serie) cuando abre /bin/sh en vez de bash.
pub fn announce_without_bash(s: &mut PtySession) {
    let notice = alloc::format!("Esta imagen no trae bash: esta es la /bin/sh de Portix. Para bash y nano (con red): {}", INSTALL_BASE);
    println!("[{}] aviso: {}", s.label, notice);
    s.notice(&notice);
}
