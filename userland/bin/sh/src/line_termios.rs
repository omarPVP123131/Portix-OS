//! [T-248] Estado de la terminal mientras el shell interactivo lee una línea.
//!
//! El shell hace el eco y la edición de la línea él mismo, así que mientras la lee la terminal
//! va sin ICANON ni ECHO (como hace readline) y recupera el estado guardado antes de cada orden.
//! En un pty (la Terminal de portix-wm) la disciplina de línea repetía cada tecla y entregaba la
//! línea solo tras Intro. Solo en primer plano: TCSETS no detiene a un shell en segundo plano
//! (`sh &`) y dejaría la terminal sin ICANON ni ECHO.

use portix_rt::syscall::{sys_getpgrp, sys_ioctl, TCGETS, TCSETS};

const TIOCGPGRP: u64 = 0x540F;
const TERMIOS_LEN: usize = 36;
const LFLAG_OFFSET: usize = 12;
const ICANON: u32 = 0o2;
const ECHO: u32 = 0o10;
/// c_cc empieza en el byte 17; VTIME es c_cc[5] y VMIN, c_cc[6].
const VTIME_OFFSET: usize = 17 + 5;
const VMIN_OFFSET: usize = 17 + 6;

pub type Termios = [u8; TERMIOS_LEN];

/// Grupo de primer plano de la terminal de stdin (-1 si no tiene).
pub fn tcgetpgrp() -> i32 {
    let mut pg: u32 = 0;
    let r = sys_ioctl(0, TIOCGPGRP, &mut pg as *mut u32 as usize);
    if r < 0 { -1 } else { pg as i32 }
}

fn termios_get() -> Option<Termios> {
    let mut t = [0u8; TERMIOS_LEN];
    let r = sys_ioctl(0, TCGETS, t.as_mut_ptr() as usize);
    if r < 0 { None } else { Some(t) }
}

fn termios_set(t: &Termios) {
    let _ = sys_ioctl(0, TCSETS, t.as_ptr() as usize);
}

/// El estado guardado sin ICANON ni ECHO, con VMIN=1 y VTIME=0.
fn line_mode(saved: &Termios) -> Termios {
    let mut t = *saved;
    let mut b = [0u8; 4];
    b.copy_from_slice(&t[LFLAG_OFFSET..LFLAG_OFFSET + 4]);
    let lflag = u32::from_le_bytes(b) & !(ICANON | ECHO);
    t[LFLAG_OFFSET..LFLAG_OFFSET + 4].copy_from_slice(&lflag.to_le_bytes());
    t[VMIN_OFFSET] = 1;
    t[VTIME_OFFSET] = 0;
    t
}

/// Antes del prompt: guarda el estado de la terminal y la pone en modo de lectura de línea. Se lee
/// cada vez, porque una orden (`stty`) puede haberlo cambiado. `None` si stdin no es una terminal o
/// el shell no está en su primer plano.
pub fn begin_line() -> Option<Termios> {
    if tcgetpgrp() != sys_getpgrp() as i32 { return None; }
    let saved = termios_get()?;
    termios_set(&line_mode(&saved));
    Some(saved)
}

/// Tras la línea: la terminal recupera el estado que guardó `begin_line`.
pub fn end_line(saved: Option<Termios>) {
    if let Some(t) = saved.as_ref() { termios_set(t); }
}
