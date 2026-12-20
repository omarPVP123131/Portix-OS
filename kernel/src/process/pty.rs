//! Pseudoterminales: tabla, termios, tamaño de ventana y disciplina de línea.
//!
//! Separado de `process/mod.rs` en T-261, sin cambiar lo que hace.

use super::*;

// ── PTY (Pseudoterminal) subsystem ─────────────────────────────────────
pub const MAX_PTYS: usize = 8;

#[derive(Copy, Clone)]
pub struct PtyEntry {
    pub master_pipe: u32,
    pub slave_pipe: u32,
    pub in_use: bool,
    pub locked: bool,
    pub ref_count: usize,
    pub controlling_sid: u64,
    pub fg_pgid: u64,
    /// Estado termios real (36 bytes: 4 flags + c_line + cc[19]).
    /// Por defecto TODO a cero (crudo, sin disciplina): el comportamiento
    /// histórico se conserva; `stty`/tcsetattr activan ICANON/ECHO/ISIG.
    pub termios: [u8; 36],
    /// Búfer de línea para el modo ICANON (ensamblado hasta VEOF/EOL/NL).
    pub linea: [u8; 256],
    pub linea_len: u16,
    /// VEOF pendiente: la próxima lectura del slave devuelve EOF (0 bytes).
    pub eof_pend: bool,
    /// [T-111] Tamaño de la ventana de ESTE pty (struct winsize: filas, columnas, ancho y alto
    /// en píxeles). Lo pone el emulador con TIOCSWINSZ y lo leen bash y nano con TIOCGWINSZ.
    pub winsize: [u16; 4],
}

/// [T-111] Tamaño de un pty recién abierto: el 25x80 que TIOCGWINSZ daba siempre.
pub const PTY_WINSIZE_INICIAL: [u16; 4] = [25, 80, 640, 400];
/// Termios de un pty recién abierto: solo ISIG con VINTR=^C (ver `PTY_TABLE`).
pub const PTY_TERMIOS_INICIAL: [u8; 36] = [
    0, 0, 0, 0,
    0, 0, 0, 0,
    0xbf, 0x04, 0x00, 0x00,
    0x01, 0x00, 0x00, 0x00,
    0,
    3, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
];

pub struct PtyTable {
    pub ptys: [PtyEntry; MAX_PTYS],
}

pub static PTY_TABLE: Spinlock<PtyTable> = Spinlock::new(PtyTable {
    ptys: [PtyEntry {
        master_pipe: 0,
        slave_pipe: 0,
        in_use: false,
        locked: true,
        ref_count: 0,
        controlling_sid: 0,
        fg_pgid: 0,
        // Termios por defecto: sólo ISIG con VINTR=^C (réplica exacta del
        // manejo histórico de 0x03). El resto a cero = crudo efectivo, como
        // siempre; `stty sane`/tcsetattr activan ICANON/ECHO/etc.
        // Layout: iflag[0..4] oflag[4..8] cflag[8..12]=B38400|CS8|CREAD|HUPCL
        // lflag[12..16]=ISIG c_line[16] cc[17..36] (cc[0]=VINTR=3).
        termios: PTY_TERMIOS_INICIAL,
        linea: [0u8; 256],
        linea_len: 0,
        eof_pend: false,
        winsize: PTY_WINSIZE_INICIAL,
    }; MAX_PTYS],
});

// Bits de c_lflag Linux (los consume la disciplina de entrada del PTY).
pub const TTY_ISIG: u32 = 0o0001;
pub const TTY_ICANON: u32 = 0o0002;
pub const TTY_ECHO: u32 = 0o0010;
pub const TTY_ECHOE: u32 = 0o0020;
pub const TTY_ICRNL: u32 = 0o0400; // c_iflag: CR -> NL en la entrada
pub const TTY_OPOST: u32 = 0o0001; // c_oflag: procesar la salida
pub const TTY_ONLCR: u32 = 0o0004; // c_oflag: NL -> CR NL en la salida

#[inline]
fn termios_flags(t: &[u8; 36], off: usize) -> u32 {
    u32::from_le_bytes([t[off], t[off + 1], t[off + 2], t[off + 3]])
}

/// Acceso de solo lectura al estado termios de un PTY.
pub fn pty_termios(id: u32) -> [u8; 36] {
    let tabla = PTY_TABLE.lock();
    tabla.ptys.get(id as usize).map(|p| p.termios).unwrap_or([0u8; 36])
}

/// [T-111] ¿La salida del esclavo (y el eco) convierte NL en CR NL? OPOST|ONLCR en c_oflag,
/// como el `stty sane` de Linux. Sin ello `printf 'a\nb'` deja la «b» en la columna de la «a».
pub fn pty_onlcr(id: u32) -> bool {
    let o = termios_flags(&pty_termios(id), 4);
    o & TTY_OPOST != 0 && o & TTY_ONLCR != 0
}

/// [T-111] Un byte de salida hacia el maestro con ONLCR aplicado. El CR NL entra entero o no
/// entra (tubería llena): así el reintento del escritor no duplica el CR.
pub fn pty_salida_byte(pipe_id: u32, b: u8, onlcr: bool) -> bool {
    if b == b'\n' && onlcr { pipe_write_atomico(pipe_id, b"\r\n") } else { pipe_write_byte(pipe_id, b) }
}

/// [T-111] Tamaño de la ventana del pty `id` (TIOCGWINSZ).
pub fn pty_winsize(id: u32) -> [u16; 4] {
    let tabla = PTY_TABLE.lock();
    tabla.ptys.get(id as usize).map(|p| p.winsize).unwrap_or(PTY_WINSIZE_INICIAL)
}

/// [T-111] TIOCSWINSZ: guarda el tamaño y, si cambió, manda SIGWINCH al grupo en primer plano
/// del pty (como Linux en `tty_do_resize`). bash y nano rehacen la pantalla al recibirla.
pub fn pty_set_winsize(id: u32, ws: [u16; 4]) {
    let pg = {
        let mut tabla = PTY_TABLE.lock();
        match tabla.ptys.get_mut(id as usize) {
            Some(p) if p.in_use => {
                if p.winsize == ws { return; }
                p.winsize = ws;
                p.fg_pgid
            }
            _ => return,
        }
    };
    if pg != 0 {
        let _ = crate::process::signals::kill_matching(-(pg as i64), crate::process::signals::SIGWINCH as i32, pg);
    }
}

/// Actualiza el estado termios de un PTY (TCSETS).
pub fn pty_set_termios(id: u32, datos: &[u8; 36]) {
    let mut tabla = PTY_TABLE.lock();
    if let Some(p) = tabla.ptys.get_mut(id as usize) {
        p.termios = *datos;
    }
}

/// Disciplina de entrada de un PTY (procesa un byte "escrito" por el master,
/// es decir, tecleado por el emulador de terminal):
///   - ISIG: VINTR/VSUSP/VQUIT generan señal al grupo de primer plano.
///   - ICANON: ensambla línea (VERASE/VKILL/VEOF) y la publica completa.
///   - ECHO: devuelve el eco al master (el terminal lo pinta).
/// El estado por defecto sólo activa ISIG con VINTR=^C (idéntico al manejo
/// histórico de 0x03 en la escritura del master); `stty`/tcsetattr activan
/// ICANON/ECHO y el resto de la disciplina.
pub fn pty_entrada_disiplina(id: u32, b: u8) -> bool {
    // 1. Estado local (sin mantener el cerrojo durante las operaciones de tubería).
    let estado = {
        let tabla = PTY_TABLE.lock();
        match tabla.ptys.get(id as usize) {
            Some(p) => {
                let t = &p.termios;
                (
                    termios_flags(t, 12),           // lflag
                    termios_flags(t, 0),            // iflag
                    t[17], t[18], t[19], t[20],     // vintr vquit verase vkill
                    t[21], t[27], t[28],            // veof vsusp veol
                    p.master_pipe, p.slave_pipe,
                    { let o = termios_flags(t, 4); o & TTY_OPOST != 0 && o & TTY_ONLCR != 0 },
                )
            }
            None => return true,
        }
    };
    let (lflag, iflag, vintr, vquit, verase, vkill, veof, vsusp, veol, mr, sr, onlcr) = estado;

    // ICRNL: CR -> NL en la entrada (sólo si se activó).
    let b = if b == b'\r' && iflag & TTY_ICRNL != 0 { b'\n' } else { b };

    // ISIG: señal al grupo de primer plano del PTY.
    if lflag & TTY_ISIG != 0 {
        let senal = if vintr != 0 && b == vintr { Some(crate::process::signals::SIGINT as i32) }
            else if vsusp != 0 && b == vsusp { Some(20) } // SIGTSTP
            else if vquit != 0 && b == vquit { Some(3) }  // SIGQUIT
            else { None };
        if let Some(sig) = senal {
            let pg = pty_fg_pgid(id).unwrap_or(0);
            if pg != 0 {
                let _ = crate::process::signals::kill_matching(-(pg as i64), sig, pg);
            } else {
                crate::process::signals::raise_current(sig as u32);
            }
            return true;
        }
    }

    // Eco al master (el terminal pinta el carácter tecleado).
    // [T-111] Con OPOST|ONLCR el eco del NL es CR NL, como la salida del programa.
    let eco_byte = |x: u8| { let _ = pty_salida_byte(mr, x, onlcr); };
    let eco = lflag & TTY_ECHO != 0;

    if lflag & TTY_ICANON != 0 {
        // Modo canónico: ensamblar hasta NL/VEOL/VEOF.
        if verase != 0 && b == verase {
            let mut rehacer = false;
            {
                let mut tabla = PTY_TABLE.lock();
                if let Some(p) = tabla.ptys.get_mut(id as usize) {
                    if p.linea_len > 0 {
                        p.linea_len -= 1;
                        rehacer = lflag & TTY_ECHOE != 0;
                    }
                }
            }
            if rehacer {
                eco_byte(8); eco_byte(b' '); eco_byte(8);
            }
            return true;
        }
        if vkill != 0 && b == vkill {
            {
                let mut tabla = PTY_TABLE.lock();
                if let Some(p) = tabla.ptys.get_mut(id as usize) {
                    p.linea_len = 0;
                }
            }
            if eco { eco_byte(b'\n'); }
            return true;
        }
        if veof != 0 && b == veof {
            // VEOF: publica lo acumulado sin NL; sin nada pendiente, marca EOF.
            let mut datos = [0u8; 256];
            let n;
            {
                let mut tabla = PTY_TABLE.lock();
                if let Some(p) = tabla.ptys.get_mut(id as usize) {
                    n = p.linea_len as usize;
                    datos[..n].copy_from_slice(&p.linea[..n]);
                    p.linea_len = 0;
                    p.eof_pend = n == 0;
                } else { return true; }
            }
            for x in &datos[..n] {
                let _ = pipe_write_byte(sr, *x);
            }
            return true;
        }
        if eco { eco_byte(b); }
        let fin_linea = b == b'\n' || (veol != 0 && b == veol);
        let mut publicar: [u8; 257] = [0u8; 257];
        let n;
        {
            let mut tabla = PTY_TABLE.lock();
            if let Some(p) = tabla.ptys.get_mut(id as usize) {
                n = p.linea_len as usize;
                if fin_linea {
                    publicar[..n].copy_from_slice(&p.linea[..n]);
                    publicar[n] = b;
                    p.linea_len = 0;
                } else {
                    if n < p.linea.len() {
                        p.linea[n] = b;
                        p.linea_len += 1;
                    }
                    return true;
                }
            } else { return true; }
        }
        for x in &publicar[..=n] {
            let _ = pipe_write_byte(sr, *x);
        }
        return true;
    }

    // Sin ICANON: paso directo (con eco opcional).
    if eco { eco_byte(b); }
    pipe_write_byte(sr, b)
}

pub fn pty_alloc() -> Option<u32> {
    let p0 = pipe_alloc()?;
    let p1 = match pipe_alloc() {
        Some(p) => p,
        None => {
            pipe_close_reader(p0);
            pipe_close_writer(p0);
            return None;
        }
    };
    let mut table = PTY_TABLE.lock();
    for (i, pty) in table.ptys.iter_mut().enumerate() {
        if !pty.in_use {
            pty.master_pipe = p0;
            pty.slave_pipe = p1;
            pty.in_use = true;
            pty.locked = true;
            pty.ref_count = 1;
            pty.controlling_sid = 0;
            pty.fg_pgid = 0;
            // [T-111] Un pty reutilizado empieza como uno nuevo: sin el tamaño, el termios ni la
            // línea a medias de quien lo tuvo antes.
            pty.winsize = PTY_WINSIZE_INICIAL;
            pty.termios = PTY_TERMIOS_INICIAL;
            pty.linea_len = 0;
            pty.eof_pend = false;
            return Some(i as u32);
        }
    }
    pipe_close_reader(p0);
    pipe_close_writer(p0);
    pipe_close_reader(p1);
    pipe_close_writer(p1);
    None
}

pub fn pty_retain(id: u32) {
    let mut table = PTY_TABLE.lock();
    if let Some(pty) = table.ptys.get_mut(id as usize) {
        if pty.in_use {
            pty.ref_count += 1;
        }
    }
}

pub fn pty_close(id: u32) {
    let mut table = PTY_TABLE.lock();
    if let Some(pty) = table.ptys.get_mut(id as usize) {
        if pty.in_use {
            if pty.ref_count > 1 {
                pty.ref_count -= 1;
            } else {
                pty.in_use = false;
                pty.ref_count = 0;
                pty.controlling_sid = 0;
                pty.fg_pgid = 0;
                pipe_close_reader(pty.master_pipe);
                pipe_close_writer(pty.master_pipe);
                pipe_close_reader(pty.slave_pipe);
                pipe_close_writer(pty.slave_pipe);
            }
        }
    }
}

/// [T-006] Asocia un PTY esclavo como terminal de control del líder de sesión.
/// Devuelve 0 o un errno negativo; no es un ioctl simulado.
pub fn tiocsctty(id: u32) -> i64 {
    let guard = PROCESS_TABLE.lock();
    let cur = match guard.current_process_ref() { Some(p) => p, None => return -3 };
    if cur.sid != cur.pid || cur.ctty != 0 { return -1; } // EPERM
    let sid = cur.sid;
    let pgid = cur.pgid;
    let mut table = PTY_TABLE.lock();
    let pty = match table.ptys.get_mut(id as usize) {
        Some(p) if p.in_use => p,
        _ => return -25, // ENOTTY
    };
    if pty.controlling_sid != 0 && pty.controlling_sid != sid { return -1; }
    pty.controlling_sid = sid;
    pty.fg_pgid = pgid;
    cur.ctty = id as i32 + 1;
    0
}

pub fn pty_fg_pgid(id: u32) -> Option<u64> {
    let table = PTY_TABLE.lock();
    table.ptys.get(id as usize).and_then(|p| if p.in_use { Some(p.fg_pgid) } else { None })
}

pub fn pty_set_fg_pgid(id: u32, pgid: u64) -> i64 {
    if pgid == 0 { return -22; }
    let guard = PROCESS_TABLE.lock();
    let cur = match guard.current_process_ref() { Some(p) => p, None => return -3 };
    if cur.ctty != id as i32 + 1 { return -25; }
    let sid = cur.sid;
    let group_found = guard.processes.iter().any(|p| unsafe {
        let proc = p.as_ptr() as *const Process;
        (*proc).state != ProcessState::Dead && (*proc).pgid == pgid && (*proc).sid == sid
    });
    if !group_found { return -1; } // EPERM: el grupo no pertenece a esta sesión
    let mut table = PTY_TABLE.lock();
    let pty = match table.ptys.get_mut(id as usize) {
        Some(p) if p.in_use && p.controlling_sid == sid => p,
        _ => return -25,
    };
    pty.fg_pgid = pgid;
    0
}
