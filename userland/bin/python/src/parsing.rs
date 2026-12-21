//! Separadores léxicos que respetan el anidamiento de paréntesis.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ── Separadores Léxicos Conscientes del Anidamiento de Paréntesis ──────────────

pub(super) fn split_top_level(s: &str, delim: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut curr = String::new();
    let mut depth_p = 0;
    let mut depth_b = 0;
    let mut depth_c = 0;
    let mut in_str = false;
    let mut str_char = ' ';

    for c in s.chars() {
        if in_str {
            curr.push(c);
            if c == str_char { in_str = false; }
            continue;
        }
        if c == '"' || c == '\'' {
            in_str = true;
            str_char = c;
            curr.push(c);
            continue;
        }
        match c {
            '(' => { depth_p += 1; curr.push(c); }
            ')' => { if depth_p > 0 { depth_p -= 1; } curr.push(c); }
            '[' => { depth_b += 1; curr.push(c); }
            ']' => { if depth_b > 0 { depth_b -= 1; } curr.push(c); }
            '{' => { depth_c += 1; curr.push(c); }
            '}' => { if depth_c > 0 { depth_c -= 1; } curr.push(c); }
            _ => {
                if c == delim && depth_p == 0 && depth_b == 0 && depth_c == 0 {
                    parts.push(curr.trim().into());
                    curr = String::new();
                } else {
                    curr.push(c);
                }
            }
        }
    }
    if !curr.trim().is_empty() || parts.is_empty() {
        parts.push(curr.trim().into());
    }
    parts
}

pub(super) fn split_binary(s: &str, op: &str) -> Vec<String> {
    let mut depth_p = 0;
    let mut in_str = false;
    let bytes = s.as_bytes();
    let op_bytes = op.as_bytes();

    for i in (0..bytes.len()).rev() {
        let b = bytes[i];
        if b == b'"' || b == b'\'' { in_str = !in_str; }
        if in_str { continue; }
        if b == b')' || b == b']' { depth_p += 1; }
        else if b == b'(' || b == b'[' { if depth_p > 0 { depth_p -= 1; } }

        if depth_p == 0 && i + op_bytes.len() <= bytes.len() {
            if &bytes[i..i + op_bytes.len()] == op_bytes {
                // Evitar colisión con operadores más largos como == o +=
                if op == "=" && (i > 0 && (bytes[i-1] == b'=' || bytes[i-1] == b'!' || bytes[i-1] == b'<' || bytes[i-1] == b'>' || bytes[i-1] == b'+' || bytes[i-1] == b'-' || bytes[i-1] == b'*' || bytes[i-1] == b'/')) {
                    continue;
                }
                if op == "=" && (i + 1 < bytes.len() && bytes[i+1] == b'=') {
                    continue;
                }
                let left = &s[..i];
                let right = &s[i + op_bytes.len()..];
                return vec![String::from(left), String::from(right)];
            }
        }
    }
    vec![String::from(s)]
}

pub(super) fn split_keyword_binary(s: &str, kw: &str) -> Vec<String> {
    let target = format!(" {} ", kw);
    if let Some(pos) = s.find(&target) {
        return vec![String::from(&s[..pos]), String::from(&s[pos + target.len()..])];
    }
    vec![String::from(s)]
}

pub(super) fn split_additive(s: &str) -> Vec<String> {
    let mut depth = 0;
    let bytes = s.as_bytes();
    for i in (0..bytes.len()).rev() {
        let b = bytes[i];
        if b == b')' || b == b']' { depth += 1; }
        else if b == b'(' || b == b'[' { if depth > 0 { depth -= 1; } }
        else if depth == 0 && i > 0 {
            if b == b'+' && bytes[i-1] != b'+' {
                return vec![String::from(&s[..i]), String::from("+"), String::from(&s[i+1..])];
            } else if b == b'-' && bytes[i-1] != b'-' && bytes[i-1] != b'=' && bytes[i-1] != b'*' && bytes[i-1] != b'/' {
                return vec![String::from(&s[..i]), String::from("-"), String::from(&s[i+1..])];
            }
        }
    }
    vec![String::from(s)]
}

pub(super) fn split_multiplicative(s: &str) -> Vec<String> {
    let mut depth = 0;
    let bytes = s.as_bytes();
    for i in (0..bytes.len()).rev() {
        let b = bytes[i];
        if b == b')' || b == b']' { depth += 1; }
        else if b == b'(' || b == b'[' { if depth > 0 { depth -= 1; } }
        else if depth == 0 {
            if i + 1 < bytes.len() && bytes[i] == b'/' && bytes[i+1] == b'/' {
                return vec![String::from(&s[..i]), String::from("//"), String::from(&s[i+2..])];
            }
            if b == b'*' && (i == 0 || bytes[i-1] != b'*') && (i + 1 == bytes.len() || bytes[i+1] != b'*') {
                return vec![String::from(&s[..i]), String::from("*"), String::from(&s[i+1..])];
            }
            if b == b'/' && (i == 0 || bytes[i-1] != b'/') && (i + 1 == bytes.len() || bytes[i+1] != b'/') {
                return vec![String::from(&s[..i]), String::from("/"), String::from(&s[i+1..])];
            }
            if b == b'%' {
                return vec![String::from(&s[..i]), String::from("%"), String::from(&s[i+1..])];
            }
        }
    }
    vec![String::from(s)]
}
