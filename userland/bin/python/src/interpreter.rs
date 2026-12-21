//! El ejecutor de sentencias y el intérprete.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ── Ejecutor de Sentencias e Intérprete Principal ─────────────────────────────

pub struct PyInterpreter {
    pub env: PyEnv,
}

impl PyInterpreter {
    pub fn new() -> Self {
        PyInterpreter { env: PyEnv::new() }
    }

    pub fn with_env(env: PyEnv) -> Self {
        PyInterpreter { env }
    }

    pub fn execute_code(&mut self, code: &str) -> Result<Option<PyValue>, String> {
        let mut last_val = None;
        let lines: Vec<&str> = code.lines().collect();
        let mut idx = 0;

        while idx < lines.len() {
            let line = lines[idx];
            let trimmed = line.trim();

            if trimmed.is_empty() || trimmed.starts_with('#') {
                idx += 1;
                continue;
            }

            // Bloque def func(params):
            if trimmed.starts_with("def ") && trimmed.ends_with(':') {
                let sig = &trimmed[4..trimmed.len() - 1].trim();
                if let Some(op) = sig.find('(') {
                    let func_name = sig[..op].trim();
                    let params_str = sig[op + 1..sig.len() - 1].trim();
                    let mut params = Vec::new();
                    if !params_str.is_empty() {
                        for p in split_top_level(params_str, ',') {
                            params.push(String::from(p.trim()));
                        }
                    }
                    let mut body = Vec::new();
                    idx += 1;
                    while idx < lines.len() {
                        let bline = lines[idx];
                        if bline.starts_with("    ") || bline.starts_with('\t') {
                            body.push(String::from(bline.trim()));
                            idx += 1;
                        } else if bline.trim().is_empty() {
                            idx += 1;
                        } else {
                            break;
                        }
                    }
                    self.env.set(func_name, PyValue::Func {
                        name: String::from(func_name),
                        params,
                        body,
                    });
                    continue;
                }
            }

            // Bloque for item in iterable:
            if trimmed.starts_with("for ") && trimmed.ends_with(':') {
                let header = &trimmed[4..trimmed.len() - 1].trim();
                let in_parts = split_keyword_binary(header, "in");
                if in_parts.len() == 2 {
                    let var_name = in_parts[0].trim();
                    let iter_expr = in_parts[1].trim();
                    let iter_val = {
                        let mut eval = PyEvaluator::new(&mut self.env);
                        eval.eval_expr(iter_expr)?
                    };

                    let mut body = Vec::new();
                    idx += 1;
                    while idx < lines.len() {
                        let bline = lines[idx];
                        if bline.starts_with("    ") || bline.starts_with('\t') {
                            body.push(String::from(bline.trim()));
                            idx += 1;
                        } else if bline.trim().is_empty() {
                            idx += 1;
                        } else {
                            break;
                        }
                    }

                    if let PyValue::List(items) = iter_val {
                        for item in items {
                            self.env.set(var_name, item);
                            for bline in &body {
                                self.execute_line(bline)?;
                            }
                        }
                    }
                    continue;
                }
            }

            // Bloque if condition:
            if trimmed.starts_with("if ") && trimmed.ends_with(':') {
                let cond_str = &trimmed[3..trimmed.len() - 1].trim();
                let cond_val = {
                    let mut eval = PyEvaluator::new(&mut self.env);
                    eval.eval_expr(cond_str)?
                };

                let mut body = Vec::new();
                idx += 1;
                while idx < lines.len() {
                    let bline = lines[idx];
                    if bline.starts_with("    ") || bline.starts_with('\t') {
                        body.push(String::from(bline.trim()));
                        idx += 1;
                    } else if bline.trim().is_empty() {
                        idx += 1;
                    } else {
                        break;
                    }
                }

                if cond_val.is_truthy() {
                    for bline in &body {
                        self.execute_line(bline)?;
                    }
                }
                continue;
            }

            last_val = self.execute_line(trimmed)?;
            idx += 1;
        }

        Ok(last_val)
    }

    pub fn execute_line(&mut self, line: &str) -> Result<Option<PyValue>, String> {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            return Ok(None);
        }

        // Return statement: return expr
        if trimmed.starts_with("return ") {
            let expr = &trimmed[7..].trim();
            let mut eval = PyEvaluator::new(&mut self.env);
            return Ok(Some(eval.eval_expr(expr)?));
        } else if trimmed == "return" {
            return Ok(Some(PyValue::None));
        }

        // Import statement: import math, sys, os
        if trimmed.starts_with("import ") {
            let mod_name = trimmed[7..].trim();
            self.env.set(mod_name, PyValue::Module(String::from(mod_name)));
            if mod_name == "math" {
                self.env.set("math.pi", PyValue::Float(3.141592653589793));
                self.env.set("math.e", PyValue::Float(2.718281828459045));
            }
            return Ok(None);
        }

        // Asignaciones compuestas: x += expr, x -= expr, etc.
        for op in &["+=", "-=", "*=", "/="] {
            if let Some(pos) = trimmed.find(op) {
                let var_name = trimmed[..pos].trim();
                let expr = trimmed[pos + 2..].trim();
                let current_val = self.env.get(var_name).unwrap_or(PyValue::Int(0));
                let right_val = {
                    let mut eval = PyEvaluator::new(&mut self.env);
                    eval.eval_expr(expr)?
                };
                let new_val = match *op {
                    "+=" => match (current_val, right_val) {
                        (PyValue::Int(a), PyValue::Int(b)) => PyValue::Int(a + b),
                        (PyValue::Float(a), PyValue::Float(b)) => PyValue::Float(a + b),
                        (PyValue::Str(mut a), PyValue::Str(b)) => { a.push_str(&b); PyValue::Str(a) }
                        _ => return Err(String::from("TypeError en +=")),
                    },
                    "-=" => match (current_val, right_val) {
                        (PyValue::Int(a), PyValue::Int(b)) => PyValue::Int(a - b),
                        _ => return Err(String::from("TypeError en -=")),
                    },
                    "*=" => match (current_val, right_val) {
                        (PyValue::Int(a), PyValue::Int(b)) => PyValue::Int(a * b),
                        _ => return Err(String::from("TypeError en *=")),
                    },
                    _ => PyValue::None,
                };
                self.env.set(var_name, new_val);
                return Ok(None);
            }
        }

        // Asignación simple: x = expr
        let assign_parts = split_binary(trimmed, "=");
        if assign_parts.len() == 2 && !assign_parts[0].contains('(') {
            let var_name = assign_parts[0].trim();
            let expr = assign_parts[1].trim();
            let val = {
                let mut eval = PyEvaluator::new(&mut self.env);
                eval.eval_expr(expr)?
            };
            self.env.set(var_name, val);
            return Ok(None);
        }

        // Expresión para evaluar
        let mut eval = PyEvaluator::new(&mut self.env);
        let res = eval.eval_expr(trimmed)?;
        Ok(Some(res))
    }
}
