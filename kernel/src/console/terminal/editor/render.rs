//! Dibujo del editor: modo hexadecimal, modo texto y barra de estado.
//!
//! Separado de `console/terminal/editor.rs` sin cambios en el código (T-266).

use super::*;

// ═══════════════════════════════════════════════════════════════════════════════
// RENDERIZADO
// ═══════════════════════════════════════════════════════════════════════════════

/// Renderiza el editor en el framebuffer.
/// Selecciona automáticamente modo hex o texto según `ed.mode`.
pub fn draw_editor_tab(c: &mut Console, lay: &Layout, ed: &EditorState) {
    match ed.mode {
        EditorMode::Hex  => draw_hex(c, lay, ed),
        EditorMode::Text => draw_text(c, lay, ed),
    }
}

// ── Renderizado HEX ───────────────────────────────────────────────────────────

fn draw_hex(c: &mut Console, lay: &Layout, ed: &EditorState) {
    const HEX: &[u8] = b"0123456789ABCDEF";
    let fw  = lay.fw;
    let ch  = lay.font_h;
    let cw  = lay.font_w;
    let x0  = 8usize;
    let y0  = lay.content_y;

    // Cabecera
    c.fill_rect(x0, y0, fw - x0, ch + 4, EdPalette::HEADER);
    {
        let mut hbuf = [0u8; 120]; let mut hp = 0;
        for b in b" EDITOR HEX  LBA: " { if hp < 120 { hbuf[hp] = *b; hp += 1; } }
        let mut tmp = [0u8; 20];
        let ls = kfmt::fmt_u64(ed.lba, &mut tmp);
        for b in ls.bytes() { if hp < 120 { hbuf[hp] = b; hp += 1; } }
        for b in b"  Drive: " { if hp < 120 { hbuf[hp] = *b; hp += 1; } }
        let dl: &[u8] = match ed.drive_info.id {
            DriveId::Primary0   => b"ATA0-Master",
            DriveId::Primary1   => b"ATA0-Slave ",
            DriveId::Secondary0 => b"ATA1-Master",
            DriveId::Secondary1 => b"ATA1-Slave ",
        };
        for b in dl { if hp < 120 { hbuf[hp] = *b; hp += 1; } }
        if ed.dirty {
            for b in b"  [MODIFICADO]" { if hp < 120 { hbuf[hp] = *b; hp += 1; } }
        }
        c.write_at_bg(
            core::str::from_utf8(&hbuf[..hp]).unwrap_or(""),
            x0 + 4, y0 + 2,
            EdPalette::HEADER_TXT, EdPalette::HEADER,
        );
    }

    let y_col = y0 + ch + 6;
    c.fill_rect(x0, y_col, fw - x0, ch + 2, EdPalette::BORDER);
    c.write_at_bg(
        " Offset   00 01 02 03 04 05 06 07  08 09 0A 0B 0C 0D 0E 0F   ASCII",
        x0 + 4, y_col + 1,
        EdPalette::OFFSET_FG, EdPalette::BORDER,
    );

    let y_rows = y_col + ch + 4;
    let row_h  = ch + 2;

    for vis in 0..HEX_VISIBLE_ROWS {
        let row    = ed.scroll + vis;
        let byte0  = row * 16;
        let y_row  = y_rows + vis * row_h;
        let row_bg = if row % 2 == 0 { EdPalette::ROW_EVEN } else { EdPalette::ROW_ODD };

        c.fill_rect(x0, y_row, fw - x0, row_h, row_bg);
        if row >= HEX_TOTAL_ROWS { continue; }

        let mut line = [0u8; 128]; let mut lp = 0;
        line[lp] = b' '; lp += 1;
        let off = byte0 as u16;
        line[lp] = HEX[((off >> 12) & 0xF) as usize]; lp += 1;
        line[lp] = HEX[((off >>  8) & 0xF) as usize]; lp += 1;
        line[lp] = HEX[((off >>  4) & 0xF) as usize]; lp += 1;
        line[lp] = HEX[(off & 0xF)  as usize];         lp += 1;
        line[lp] = b' '; lp += 1; line[lp] = b' '; lp += 1; line[lp] = b' '; lp += 1;

        for col in 0..16usize {
            if col == 8 { line[lp] = b' '; lp += 1; }
            let byte = ed.buf[byte0 + col];
            line[lp] = HEX[(byte >> 4) as usize]; lp += 1;
            line[lp] = HEX[(byte & 0xF) as usize]; lp += 1;
            line[lp] = b' '; lp += 1;
        }

        line[lp] = b' '; lp += 1; line[lp] = b' '; lp += 1;
        for col in 0..16usize {
            let b = ed.buf[byte0 + col];
            line[lp] = if b >= 0x20 && b < 0x7F { b } else { b'.' };
            lp += 1;
        }

        c.write_at_bg(
            core::str::from_utf8(&line[..lp]).unwrap_or(""),
            x0 + 2, y_row + 1,
            EdPalette::WHITE, row_bg,
        );

        // Cursor
        if ed.cursor >= byte0 && ed.cursor < byte0 + 16 {
            let col = ed.cursor - byte0;
            let hex_char_x = 8 + col * 3 + if col >= 8 { 1 } else { 0 };
            let hex_px     = x0 + 2 + hex_char_x * cw;
            let nibble_px  = if ed.hi_nibble { hex_px } else { hex_px + cw };

            c.fill_rect(nibble_px, y_row, cw, row_h, EdPalette::CURSOR_BG);
            let byte = ed.buf[ed.cursor];
            let nib  = if ed.hi_nibble { HEX[(byte >> 4) as usize] } else { HEX[(byte & 0xF) as usize] };
            let ns   = [nib];
            c.write_at_bg(
                core::str::from_utf8(&ns).unwrap_or("."),
                nibble_px, y_row + 1,
                EdPalette::CURSOR_FG, EdPalette::CURSOR_BG,
            );

            let ascii_col_x = 8 + 16 * 3 + 1 + 2 + col;
            let ascii_px    = x0 + 2 + ascii_col_x * cw;
            c.fill_rect(ascii_px, y_row, cw, row_h, EdPalette::CURSOR_BG);
            let ac = { let b = ed.buf[ed.cursor]; if b >= 0x20 && b < 0x7F { b } else { b'.' } };
            let sa = [ac];
            c.write_at_bg(
                core::str::from_utf8(&sa).unwrap_or("."),
                ascii_px, y_row + 1,
                EdPalette::CURSOR_FG, EdPalette::CURSOR_BG,
            );
        }
    }

    // Scrollbar
    {
        let sb_x    = fw - 10;
        let total_h = HEX_VISIBLE_ROWS * row_h;
        c.fill_rect(sb_x, y_rows, 8, total_h, EdPalette::BORDER);
        let thumb_h = (total_h * HEX_VISIBLE_ROWS / HEX_TOTAL_ROWS).max(8);
        let thumb_y = y_rows + (ed.scroll * total_h) / HEX_TOTAL_ROWS;
        let th_clamped = thumb_h.min(y_rows + total_h - thumb_y.max(y_rows));
        c.fill_rect(sb_x + 1, thumb_y.max(y_rows), 6, th_clamped, EdPalette::HEADER);
    }

    draw_status_bar(c, lay, ed, y_rows + HEX_VISIBLE_ROWS * row_h + 6);
}

// ── Renderizado TEXTO (nano-like) ─────────────────────────────────────────────

fn draw_text(c: &mut Console, lay: &Layout, ed: &EditorState) {
    let fw  = lay.fw;
    let ch  = lay.font_h;
    let cw  = lay.font_w;
    let x0  = 0usize;
    let y0  = lay.content_y;
    let row_h = ch + 2;

    // ── Barra de título (estilo nano) ─────────────────────────────────────────
        c.fill_rect(0, lay.content_y, lay.fw, lay.fh - lay.content_y, EdPalette::TEXT_BG);

    c.fill_rect(x0, y0, fw, ch + 4, EdPalette::STATUS_BAR);
    {
        let mut title = [0u8; 120]; let mut tp = 0;
        for b in b"  PORTIX EDITOR  " { if tp < 120 { title[tp] = *b; tp += 1; } }
        let nl = ed.file_path_len.min(60);
        for b in &ed.file_path[..nl] { if tp < 120 { title[tp] = *b; tp += 1; } }
        if ed.dirty {
            for b in b"  [sin guardar]" { if tp < 120 { title[tp] = *b; tp += 1; } }
        }
        c.write_at_bg(
            core::str::from_utf8(&title[..tp]).unwrap_or(""),
            x0 + 4, y0 + 2,
            EdPalette::WHITE, EdPalette::STATUS_BAR,
        );
    }

    // ── Área de texto ─────────────────────────────────────────────────────────
    let y_text = y0 + ch + 6;
    c.fill_rect(x0, y_text, fw, TEXT_VISIBLE_ROWS * row_h, EdPalette::TEXT_BG);

    // Recopilar líneas para renderizar
    let mut lines = vec![[0u8; TEXT_LINE_MAX]; TEXT_VISIBLE_ROWS];
    let mut line_lens = [0usize; TEXT_VISIBLE_ROWS];
    let mut logical_row = 0usize;
    let mut vis_idx = 0usize;
    let mut line_buf = [0u8; TEXT_LINE_MAX]; let mut lb_len = 0usize;
    let total_lines = ed.count_lines();

    let mut i = 0usize;
    loop {
        let at_end = i >= ed.text_len;
        let at_nl  = !at_end && ed.text_buf[i] == b'\n';

        if at_end || at_nl {
            if logical_row >= ed.text_scroll && vis_idx < TEXT_VISIBLE_ROWS {
                let l = lb_len.min(TEXT_LINE_MAX);
                lines[vis_idx][..l].copy_from_slice(&line_buf[..l]);
                line_lens[vis_idx] = l;
                vis_idx += 1;
            }
            logical_row += 1;
            lb_len = 0;
            if at_end { break; }
        } else {
            if lb_len < TEXT_LINE_MAX { line_buf[lb_len] = ed.text_buf[i]; lb_len += 1; }
        }
        i += 1;
    }

    // Si no hay líneas en el buffer, añadir una vacía
    if vis_idx == 0 && ed.text_len == 0 {
        vis_idx = 1; // línea 0 vacía
    }

    for vis in 0..TEXT_VISIBLE_ROWS {
        let log_row  = ed.text_scroll + vis;
        let y_row    = y_text + vis * row_h;
        let is_cur   = log_row == ed.text_row;
        let row_bg   = if is_cur { EdPalette::CUR_LINE } else { EdPalette::TEXT_BG };

        c.fill_rect(x0, y_row, fw, row_h, row_bg);

        // Número de línea (4 caracteres)
        if log_row < total_lines || log_row == 0 {
            let mut num = [0u8; 6]; let mut np = 0;
            let ln = log_row + 1;
            if ln >= 1000 { num[np] = b'0' + (ln / 1000) as u8 % 10; np += 1; }
            if ln >= 100  { num[np] = b'0' + (ln /  100) as u8 % 10; np += 1; }
            if ln >= 10   { num[np] = b'0' + (ln /   10) as u8 % 10; np += 1; }
            num[np] = b'0' + (ln % 10) as u8; np += 1;
            c.write_at_bg(
                core::str::from_utf8(&num[..np]).unwrap_or(""),
                x0 + 2, y_row + 1,
                EdPalette::LINE_NUM, row_bg,
            );
        }

        // Contenido de la línea
        let content_x = x0 + 6 * cw;
        if vis < vis_idx && line_lens[vis] > 0 {
            let view_start = 0; // scroll horizontal no implementado en v1
            let avail = ((fw - content_x) / cw).min(TEXT_LINE_MAX);
            let end   = line_lens[vis].min(view_start + avail);
            let slice = &lines[vis][view_start..end];
            // Limpiar caracteres no imprimibles
            let mut cleaned = [0u8; TEXT_LINE_MAX];
            for (j, &b) in slice.iter().enumerate() {
                cleaned[j] = if b >= 0x20 && b < 0x7F { b } else { b'.' };
            }
            c.write_at_bg(
                core::str::from_utf8(&cleaned[..end - view_start]).unwrap_or(""),
                content_x, y_row + 1,
                EdPalette::TEXT_FG, row_bg,
            );
        }

        // Cursor de texto
        if is_cur {
            let col_x = content_x + ed.text_col * cw;
            c.fill_rect(col_x, y_row, cw.max(2), row_h, EdPalette::CURSOR_BG);
            // Mostrar carácter bajo el cursor
            let cur_char = if vis < vis_idx && ed.text_col < line_lens[vis] {
                let b = lines[vis][ed.text_col];
                if b >= 0x20 && b < 0x7F { b } else { b' ' }
            } else { b' ' };
            let cs = [cur_char];
            c.write_at_bg(
                core::str::from_utf8(&cs).unwrap_or(" "),
                col_x, y_row + 1,
                EdPalette::CURSOR_FG, EdPalette::CURSOR_BG,
            );
        }
    }

    // ── Barra inferior (atajos tipo nano) ─────────────────────────────────────
    let y_bottom = y_text + TEXT_VISIBLE_ROWS * row_h + 2;
    // Barra de estado
    draw_status_bar(c, lay, ed, y_bottom);
    // Barra de atajos (2 líneas como nano)
    let y_keys1 = y_bottom + ch + 6;
    let y_keys2 = y_keys1 + ch + 2;
    c.fill_rect(x0, y_keys1, fw, ch + 2, EdPalette::BORDER);
    c.fill_rect(x0, y_keys2, fw, ch + 2, EdPalette::BORDER);
    c.write_at_bg("  ^S Guardar    ^X Salir    Flechas Mover    Home Inicio linea    End Fin linea",
        x0 + 2, y_keys1 + 1,
        EdPalette::SHORTCUT, EdPalette::BORDER,
    );
    {
        let mut info = [0u8; 80]; let mut ip = 0;
        for b in b"  Linea: " { if ip < 80 { info[ip] = *b; ip += 1; } }
        let ln = ed.text_row + 1;
        if ln >= 100 { info[ip] = b'0' + (ln / 100) as u8 % 10; ip += 1; }
        if ln >= 10  { info[ip] = b'0' + (ln /  10) as u8 % 10; ip += 1; }
        info[ip] = b'0' + (ln % 10) as u8; ip += 1;
        for b in b"  Col: " { if ip < 80 { info[ip] = *b; ip += 1; } }
        let co = ed.text_col + 1;
        if co >= 100 { info[ip] = b'0' + (co / 100) as u8 % 10; ip += 1; }
        if co >= 10  { info[ip] = b'0' + (co /  10) as u8 % 10; ip += 1; }
        info[ip] = b'0' + (co % 10) as u8; ip += 1;
        for b in b"  Total: " { if ip < 80 { info[ip] = *b; ip += 1; } }
        let tl = ed.text_len;
        let ts: [u8; 10] = {
            let mut t = [0u8; 10]; let mut tp = 9;
            let mut n = tl; if n == 0 { t[tp] = b'0'; } else {
                while n > 0 { t[tp] = b'0' + (n % 10) as u8; n /= 10; if tp > 0 { tp -= 1; } else { break; } }
                tp += 1;
            }
            let mut out = [0u8; 10]; let mut op = 0;
            while tp < 10 { out[op] = t[tp]; op += 1; tp += 1; }
            out
        };
        for b in &ts { if *b != 0 && ip < 80 { info[ip] = *b; ip += 1; } }
        for b in b" bytes" { if ip < 80 { info[ip] = *b; ip += 1; } }
        c.write_at_bg(
            core::str::from_utf8(&info[..ip]).unwrap_or(""),
            x0 + 2, y_keys2 + 1,
            EdPalette::SHORTCUT, EdPalette::BORDER,
        );
    }
}

// ── Barra de estado común ─────────────────────────────────────────────────────

fn draw_status_bar(c: &mut Console, lay: &Layout, ed: &EditorState, y: usize) {
    let fw = lay.fw;
    let ch = lay.font_h;
    let cw = lay.font_w;
    let x0 = 8usize;

    let msg_color = match ed.msg_kind {
        MsgKind::Ok     => EdPalette::MSG_OK,
        MsgKind::Warn   => EdPalette::MSG_WARN,
        MsgKind::Error  => EdPalette::MSG_ERR,
        MsgKind::Normal => EdPalette::WHITE,
    };
    c.fill_rect(x0, y, fw - x0, ch + 4, EdPalette::BORDER);
    c.write_at_bg(
        core::str::from_utf8(&ed.msg[..ed.msg_len]).unwrap_or(""),
        x0 + 4, y + 2,
        msg_color, EdPalette::BORDER,
    );

    // Info adicional en el modo hex (posición del byte)
    if ed.mode == EditorMode::Hex {
        const H: &[u8] = b"0123456789ABCDEF";
        let mut info = [0u8; 32]; let mut ip = 0;
        for b in b"Byte:0x" { if ip < 32 { info[ip] = *b; ip += 1; } }
        let mut tmp = [0u8; 16];
        let os = kfmt::fmt_u16(ed.cursor as u16, &mut tmp);
        for b in os.bytes() { if ip < 32 { info[ip] = b; ip += 1; } }
        for b in b" Val:0x" { if ip < 32 { info[ip] = *b; ip += 1; } }
        let byte = ed.buf[ed.cursor];
        if ip + 2 <= 32 {
            info[ip] = H[(byte >> 4) as usize]; ip += 1;
            info[ip] = H[(byte & 0xF) as usize]; ip += 1;
        }
        let info_x = (fw).saturating_sub(ip * cw + 12).max(x0);
        c.write_at_bg(
            core::str::from_utf8(&info[..ip]).unwrap_or(""),
            info_x, y + 2,
            EdPalette::OFFSET_FG, EdPalette::BORDER,
        );
    }
}
