// console/terminal/mod.rs — PORTIX Kernel v0.7.5
// Struct Terminal + toda la lógica core.
// CAMBIOS v0.7.5:
//   - Añadido campo `cwd` / `cwd_len` para directorio de trabajo actual.
//   - El CWD persiste entre comandos dentro de la sesión.
//   - El CWD inicial es "/home/user" (coincide con mkfs).

#![allow(dead_code)]

pub mod fmt;
pub mod commands;
pub mod editor;

// ── Constantes públicas ───────────────────────────────────────────────────────

use alloc::vec::Vec;

pub const TERM_COLS:   usize = 92;
pub const TERM_ROWS:   usize = 128;
// [T-022] La línea usa almacenamiento dinámico y admite 4 KiB completos.
// El exceso se cuenta y se rechaza al pulsar Intro; nunca se ejecuta recortado.
pub const INPUT_MAX:   usize = 4096;
pub const PROMPT:      &[u8] = b"PORTIX> ";
pub const SCROLL_STEP: usize = 3;
pub const CWD_MAX:     usize = 256;

// ── Tipos públicos ────────────────────────────────────────────────────────────

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineColor { Normal, Success, Warning, Error, Info, Prompt, Header }

#[derive(Clone, Copy)]
pub struct TermLine {
    pub buf:   [u8; TERM_COLS],
    pub len:   usize,
    pub color: LineColor,
}
impl TermLine {
    pub const fn empty() -> Self {
        TermLine { buf: [0; TERM_COLS], len: 0, color: LineColor::Normal }
    }
}

// ── Struct principal ──────────────────────────────────────────────────────────

pub struct Terminal {
    // Render / ring buffer
    pub lines:         [TermLine; TERM_ROWS],
    pub line_count:    usize,
    // Input en curso. `input_rechazados` cuenta caracteres por encima de
    // INPUT_MAX para que retroceso pueda deshacerlos sin ocultar el desbordamiento.
    pub input:           Vec<u8>,
    input_rechazados:    usize,
    pub cursor_vis:      bool,
    // Scroll
    pub scroll_offset: usize,
    // Historial de comandos (ring buffer de 16), sin copias de 4 KiB por ranura.
    pub(crate) hist_cmds:  [Vec<u8>; 16],
    pub(crate) hist_lens:  [usize; 16],
    pub(crate) hist_count: usize,
    // Editor (hex o texto) — Some = editor activo, None = terminal normal
    pub editor: Option<editor::EditorState>,
    // Directorio de trabajo actual (CWD), persiste entre comandos
    pub cwd:     [u8; CWD_MAX],
    pub cwd_len: usize,
}

impl Terminal {
    pub fn new() -> Self {
        // CWD inicial: "/home/user"
        let mut cwd = [0u8; CWD_MAX];
        cwd[0]  = b'/'; cwd[1]  = b'h'; cwd[2]  = b'o';
        cwd[3]  = b'm'; cwd[4]  = b'e'; cwd[5]  = b'/';
        cwd[6]  = b'u'; cwd[7]  = b's'; cwd[8]  = b'e'; cwd[9] = b'r';
        Terminal {
            lines:         [TermLine::empty(); TERM_ROWS],
            line_count:    0,
            input:           Vec::new(),
            input_rechazados: 0,
            cursor_vis:      true,
            scroll_offset:   0,
            hist_cmds:       core::array::from_fn(|_| Vec::new()),
            hist_lens:       [0usize; 16],
            hist_count:    0,
            editor:        None,
            cwd,
            cwd_len:       10, // len("/home/user")
        }
    }

    // ══ Escritura ═════════════════════════════════════════════════════════════

    pub fn write_line(&mut self, s: &str, color: LineColor) {
        self.write_bytes(s.as_bytes(), color);
    }

    pub fn write_bytes(&mut self, s: &[u8], color: LineColor) {
        // [T-045] El puerto serie sólo transporta texto: lo no imprimible se
        // sustituye por '.' como en el hexdump. Antes la cadena iba cruda al
        // UART y una prueba con `\x00` embebido (etiquetas DNS con longitud)
        // metía ceros en la serie y rompía la observabilidad.
        crate::drivers::serial::write_bytes_texto(s);
        crate::drivers::serial::write_str("\r\n");
        a_pantalla(s, color);
        self.guardar_en_anillo(s, color);
    }

    /// La línea en el anillo de la consola (lo que lee `history` y compañía).
    fn guardar_en_anillo(&mut self, s: &[u8], color: LineColor) {
        let mut start = 0;
        loop {
            let end   = (start + TERM_COLS).min(s.len());
            let chunk = &s[start..end];
            let row   = self.line_count % TERM_ROWS;
            let len   = chunk.len();
            self.lines[row].buf[..len].copy_from_slice(chunk);
            for b in &mut self.lines[row].buf[len..] { *b = 0; }
            self.lines[row].len   = len;
            self.lines[row].color = color;
            self.line_count += 1;
            start = end;
            if start >= s.len() { break; }
        }
        self.scroll_offset = 0;
    }

    pub fn write_empty(&mut self) { self.write_bytes(b"", LineColor::Normal); }

    pub fn separador(&mut self, titulo: &str) {
        let tb = titulo.as_bytes();
        let tl = tb.len();
        let mut buf = [0u8; TERM_COLS]; let mut pos = 0;
        use fmt::append_str;
        append_str(&mut buf, &mut pos, b"  +-- ");
        let l = tl.min(60);
        buf[pos..pos + l].copy_from_slice(&tb[..l]); pos += l;
        append_str(&mut buf, &mut pos, b" ");
        let dashes = 58usize.saturating_sub(tl);
        for _ in 0..dashes.min(TERM_COLS.saturating_sub(pos).saturating_sub(2)) {
            buf[pos] = b'-'; pos += 1;
        }
        buf[pos] = b'+'; pos += 1;
        self.write_bytes(&buf[..pos], LineColor::Header);
    }

    // ══ CWD ══════════════════════════════════════════════════════════════════

    /// Retorna el CWD como &str (best-effort, '/' si UTF-8 falla).
    pub fn cwd_str(&self) -> &str {
        core::str::from_utf8(&self.cwd[..self.cwd_len]).unwrap_or("/")
    }

    // ══ Ring buffer ═══════════════════════════════════════════════════════════

    #[inline]
    pub fn line_at(&self, li: usize) -> &TermLine {
        &self.lines[li % TERM_ROWS]
    }

    #[inline]
    fn oldest_logical(&self) -> usize {
        if self.line_count <= TERM_ROWS { 0 } else { self.line_count - TERM_ROWS }
    }

    pub fn max_scroll(&self, max_visible: usize) -> usize {
        let available = self.line_count.saturating_sub(self.oldest_logical());
        available.saturating_sub(max_visible)
    }

    // ══ Scroll ════════════════════════════════════════════════════════════════

    pub fn scroll_up(&mut self, lines: usize, max_visible: usize) {
        let max = self.max_scroll(max_visible);
        self.scroll_offset = (self.scroll_offset + lines).min(max);
    }
    pub fn scroll_down(&mut self, lines: usize) {
        self.scroll_offset = self.scroll_offset.saturating_sub(lines);
    }
    pub fn scroll_to_bottom(&mut self) { self.scroll_offset = 0; }
    pub fn at_bottom(&self)  -> bool   { self.scroll_offset == 0 }

    pub fn visible_range(&self, max_visible: usize) -> (usize, usize) {
        if self.line_count == 0 { return (0, 0); }
        let oldest          = self.oldest_logical();
        let total_available = self.line_count - oldest;
        let count           = total_available.min(max_visible);
        let bottom_start    = self.line_count.saturating_sub(count);
        let start           = bottom_start.saturating_sub(self.scroll_offset).max(oldest);
        let end             = (start + count).min(self.line_count);
        (start, end.saturating_sub(start))
    }

    // ══ Input ═════════════════════════════════════════════════════════════════

    pub fn type_char(&mut self, c: u8) {
        if c < 32 || c >= 127 { return; }
        if self.input_rechazados == 0 && self.input.len() < INPUT_MAX {
            self.input.push(c);
            crate::ui::terminal_r3::escribir(&[c]); // [T-112] eco en la pantalla
        } else {
            self.input_rechazados = self.input_rechazados.saturating_add(1);
        }
    }
    pub fn backspace(&mut self) {
        if self.input_rechazados > 0 {
            self.input_rechazados -= 1;
        } else if self.input.pop().is_some() {
            crate::ui::terminal_r3::escribir(ECO_RETROCESO);
        }
    }

    /// [T-112] El prompt en la pantalla (la serie no lo lleva: allí la orden sale entera en la
    /// línea `root@portix:…$ orden` al pulsar Intro, como siempre).
    pub fn mostrar_prompt(&self) {
        crate::ui::terminal_r3::escribir(&prompt_pantalla(&self.cwd[..self.cwd_len.min(40)]));
    }
    pub fn clear_input(&mut self) {
        self.input.clear();
        self.input_rechazados = 0;
    }
    pub fn clear_history(&mut self) {
        for l in &mut self.lines { l.len = 0; l.buf[0] = 0; }
        self.line_count    = 0;
        self.scroll_offset = 0;
        crate::ui::terminal_r3::escribir(b"\x1b[2J\x1b[H"); // [T-112] `clear` también en la pantalla
    }

    // ══ Enter ════════════════════════════════════════════════════════════════

    /// Ejecuta la línea escrita y vuelve a mostrar el prompt en la pantalla.
    pub fn enter(
        &mut self,
        hw:  &crate::arch::hardware::HardwareInfo,
        pci: &crate::drivers::bus::pci::PciBus,
    ) {
        self.ejecutar_linea(hw, pci);
        self.mostrar_prompt();
    }

    fn ejecutar_linea(
        &mut self,
        hw:  &crate::arch::hardware::HardwareInfo,
        pci: &crate::drivers::bus::pci::PciBus,
    ) {
        // Echo con CWD en el prompt. Se compone en el montículo: una línea de
        // 4 KiB no debe crear varios búferes de 4 KiB en la pila del núcleo.
        let mut echo = Vec::with_capacity(self.input.len() + 60);
        echo.extend_from_slice(b"root@portix:");
        let cl = self.cwd_len.min(40);
        echo.extend_from_slice(&self.cwd[..cl]);
        echo.extend_from_slice(b"$ ");
        echo.extend_from_slice(&self.input);
        // [T-112] En la pantalla el prompt y lo tecleado ya están: sólo baja de línea.
        crate::drivers::serial::write_bytes_texto(&echo);
        crate::drivers::serial::write_str("\r\n");
        self.guardar_en_anillo(&echo, LineColor::Prompt);
        crate::ui::terminal_r3::escribir(b"\r\n");

        // [T-022] Nunca despachar el prefijo que cupo como si fuera la orden.
        if self.input_rechazados > 0 {
            self.write_line("  [ERROR] Linea demasiado larga (maximo 4096 bytes); orden descartada", LineColor::Error);
            self.clear_input();
            return;
        }

        // Historial: cada ranura conserva exactamente la longitud de su orden.
        if !self.input.is_empty() {
            let slot = self.hist_count % 16;
            self.hist_cmds[slot].clear();
            self.hist_cmds[slot].extend_from_slice(&self.input);
            self.hist_lens[slot] = self.input.len();
            self.hist_count += 1;
        }

        // Clonar los dos préstamos antes de `dispatch`, que necesita &mut self.
        let (cmd_buf, args_buf) = {
            let raw = self.input.as_slice();
            let start = raw.iter().position(|&b| b != b' ').unwrap_or(0);
            let trimmed = &raw[start..];
            let end = trimmed.iter().rposition(|&b| b != b' ').map(|i| i + 1).unwrap_or(0);
            let cmd_bytes = &trimmed[..end];
            let split = cmd_bytes.iter().position(|&b| b == b' ');
            let (cmd_tok, args) = if let Some(sp) = split {
                (&cmd_bytes[..sp], &cmd_bytes[sp + 1..])
            } else {
                (cmd_bytes, &b""[..])
            };
            (cmd_tok.to_vec(), args.to_vec())
        };

        if cmd_buf.is_empty() { self.clear_input(); return; }

        commands::dispatch(self, &cmd_buf, &args_buf, hw, pci);
        self.clear_input();
    }
}

// ══ Pantalla (T-112) ═════════════════════════════════════════════════════════

/// Retroceso en la pantalla: atrás, espacio, atrás.
pub const ECO_RETROCESO: &[u8] = b"\x08 \x08";

/// SGR de cada color de línea (paleta xterm de `ui/vt.rs`).
pub fn sgr_de(color: LineColor) -> &'static [u8] {
    match color {
        LineColor::Normal  => b"\x1b[0m",
        LineColor::Success => b"\x1b[92m",
        LineColor::Warning => b"\x1b[93m",
        LineColor::Error   => b"\x1b[91m",
        LineColor::Info    => b"\x1b[96m",
        LineColor::Prompt  => b"\x1b[1;33m",
        LineColor::Header  => b"\x1b[1;94m",
    }
}

/// Bytes que una línea de la consola manda a la pantalla: su color, el texto (lo no imprimible
/// como '.', igual que en la serie: un ESC suelto no puede mover el cursor) y el salto.
pub fn linea_pantalla(s: &[u8], color: LineColor) -> Vec<u8> {
    let mut v = Vec::with_capacity(s.len() + 16);
    v.extend_from_slice(sgr_de(color));
    v.extend(s.iter().map(|&b| if b < 0x20 || b == 0x7F { b'.' } else { b }));
    v.extend_from_slice(b"\x1b[0m\r\n");
    v
}

/// El prompt de la pantalla con la carpeta actual.
pub fn prompt_pantalla(cwd: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(cwd.len() + 32);
    v.extend_from_slice(sgr_de(LineColor::Prompt));
    v.extend_from_slice(b"root@portix:");
    v.extend_from_slice(cwd);
    v.extend_from_slice(b"$ \x1b[0m");
    v
}

fn a_pantalla(s: &[u8], color: LineColor) {
    crate::ui::terminal_r3::escribir(&linea_pantalla(s, color));
}
