//! La calculadora de la ventana 3: estado, operaciones y botones.
//!
//! Separado de `main.rs` sin cambios en el código (T-268).

// ── State for Interactive Calculator ─────────────────────────────────────────
#[derive(Clone, Copy)]
enum CalcOp {
    None,
    Add,
    Sub,
    Mul,
    Div,
}

pub(super) struct Calculator {
    display: [u8; 16],
    disp_len: usize,
    prev_val: i64,
    op: CalcOp,
    clear_on_next: bool,
}

impl Calculator {
    pub(super) fn new() -> Self {
        let mut c = Self {
            display: [0u8; 16],
            disp_len: 1,
            prev_val: 0,
            op: CalcOp::None,
            clear_on_next: false,
        };
        c.display[0] = b'0';
        c
    }

    fn get_val(&self) -> i64 {
        let mut val = 0i64;
        let mut neg = false;
        let mut i = 0;
        if self.disp_len > 0 && self.display[0] == b'-' {
            neg = true;
            i = 1;
        }
        while i < self.disp_len {
            let b = self.display[i];
            if b >= b'0' && b <= b'9' {
                val = val.saturating_mul(10).saturating_add((b - b'0') as i64);
            }
            i += 1;
        }
        if neg { -val } else { val }
    }

    fn set_val(&mut self, mut val: i64) {
        if val == 0 {
            self.display[0] = b'0';
            self.disp_len = 1;
            return;
        }
        let mut buf = [0u8; 16];
        let mut len = 0;
        let neg = val < 0;
        if neg { val = -val; }
        while val > 0 && len < 14 {
            buf[len] = b'0' + (val % 10) as u8;
            val /= 10;
            len += 1;
        }
        let mut idx = 0;
        if neg {
            self.display[idx] = b'-';
            idx += 1;
        }
        while len > 0 {
            len -= 1;
            self.display[idx] = buf[len];
            idx += 1;
        }
        self.disp_len = idx;
    }

    pub(super) fn click_btn(&mut self, label: &str) {
        if label == "C" {
            self.display[0] = b'0';
            self.disp_len = 1;
            self.prev_val = 0;
            self.op = CalcOp::None;
            self.clear_on_next = false;
            return;
        }
        if label >= "0" && label <= "9" {
            let digit = label.as_bytes()[0];
            if self.clear_on_next || (self.disp_len == 1 && self.display[0] == b'0') {
                self.display[0] = digit;
                self.disp_len = 1;
                self.clear_on_next = false;
            } else if self.disp_len < 14 {
                self.display[self.disp_len] = digit;
                self.disp_len += 1;
            }
            return;
        }
        if label == "+" || label == "-" || label == "*" || label == "/" {
            self.prev_val = self.get_val();
            self.op = match label {
                "+" => CalcOp::Add,
                "-" => CalcOp::Sub,
                "*" => CalcOp::Mul,
                "/" => CalcOp::Div,
                _ => CalcOp::None,
            };
            self.clear_on_next = true;
            return;
        }
        if label == "=" {
            let cur = self.get_val();
            let res = match self.op {
                CalcOp::Add => self.prev_val.saturating_add(cur),
                CalcOp::Sub => self.prev_val.saturating_sub(cur),
                CalcOp::Mul => self.prev_val.saturating_mul(cur),
                CalcOp::Div => if cur != 0 { self.prev_val / cur } else { 0 },
                CalcOp::None => cur,
            };
            self.set_val(res);
            self.op = CalcOp::None;
            self.clear_on_next = true;
        }
    }

    pub(super) fn display_str(&self) -> &str {
        core::str::from_utf8(&self.display[..self.disp_len]).unwrap_or("0")
    }
}
