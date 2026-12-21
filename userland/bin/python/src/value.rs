//! Los valores de Python y el entorno de ejecución (ámbito).
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ── Tipos de Datos de Python ──────────────────────────────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum PyValue {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Str(String),
    List(Vec<PyValue>),
    Dict(Vec<(String, PyValue)>),
    Func {
        name: String,
        params: Vec<String>,
        body: Vec<String>,
    },
    Module(String),
}

impl PyValue {
    pub fn is_truthy(&self) -> bool {
        match self {
            PyValue::None => false,
            PyValue::Bool(b) => *b,
            PyValue::Int(i) => *i != 0,
            PyValue::Float(f) => *f != 0.0,
            PyValue::Str(s) => !s.is_empty(),
            PyValue::List(l) => !l.is_empty(),
            PyValue::Dict(d) => !d.is_empty(),
            PyValue::Func { .. } | PyValue::Module(_) => true,
        }
    }

    pub fn to_str(&self) -> String {
        match self {
            PyValue::None => String::from("None"),
            PyValue::Bool(b) => String::from(if *b { "True" } else { "False" }),
            PyValue::Int(i) => format!("{}", i),
            PyValue::Float(f) => {
                if (*f - (*f as i64 as f64)).abs() < 1e-9 {
                    format!("{:.1}", f)
                } else {
                    format!("{}", f)
                }
            }
            PyValue::Str(s) => s.clone(),
            PyValue::List(items) => {
                let mut out = String::from("[");
                for (idx, item) in items.iter().enumerate() {
                    if idx > 0 { out.push_str(", "); }
                    match item {
                        PyValue::Str(s) => {
                            out.push('\'');
                            out.push_str(s);
                            out.push('\'');
                        }
                        _ => out.push_str(&item.to_str()),
                    }
                }
                out.push(']');
                out
            }
            PyValue::Dict(entries) => {
                let mut out = String::from("{");
                for (idx, (k, v)) in entries.iter().enumerate() {
                    if idx > 0 { out.push_str(", "); }
                    out.push('\'');
                    out.push_str(k);
                    out.push_str("': ");
                    match v {
                        PyValue::Str(s) => {
                            out.push('\'');
                            out.push_str(s);
                            out.push('\'');
                        }
                        _ => out.push_str(&v.to_str()),
                    }
                }
                out.push('}');
                out
            }
            PyValue::Func { name, .. } => format!("<function {} at portix>", name),
            PyValue::Module(m) => format!("<module '{}' (built-in)>", m),
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            PyValue::None => "NoneType",
            PyValue::Bool(_) => "bool",
            PyValue::Int(_) => "int",
            PyValue::Float(_) => "float",
            PyValue::Str(_) => "str",
            PyValue::List(_) => "list",
            PyValue::Dict(_) => "dict",
            PyValue::Func { .. } => "function",
            PyValue::Module(_) => "module",
        }
    }
}

// ── Entorno de Ejecución (Scope) ──────────────────────────────────────────────

pub struct PyEnv {
    vars: Vec<(String, PyValue)>,
    parent: Option<Box<PyEnv>>,
}

impl PyEnv {
    pub fn new() -> Self {
        let mut env = PyEnv {
            vars: Vec::new(),
            parent: None,
        };
        // Inicializar módulos estándar
        env.set("__name__", PyValue::Str(String::from("__main__")));
        env.set("True", PyValue::Bool(true));
        env.set("False", PyValue::Bool(false));
        env.set("None", PyValue::None);
        env
    }

    pub fn get(&self, name: &str) -> Option<PyValue> {
        for (k, v) in self.vars.iter().rev() {
            if k == name {
                return Some(v.clone());
            }
        }
        if let Some(ref p) = self.parent {
            p.get(name)
        } else {
            None
        }
    }

    pub fn set(&mut self, name: &str, val: PyValue) {
        for (k, v) in self.vars.iter_mut() {
            if k == name {
                *v = val;
                return;
            }
        }
        self.vars.push((String::from(name), val));
    }
}
