//! El evaluador de expresiones.
//!
//! Separado de `main.rs` sin cambios en el código (T-269).

use super::*;

// ── Evaluador de Expresiones de Python ─────────────────────────────────────────

pub struct PyEvaluator<'a> {
    env: &'a mut PyEnv,
}

impl<'a> PyEvaluator<'a> {
    pub fn new(env: &'a mut PyEnv) -> Self {
        PyEvaluator { env }
    }

    pub fn eval_expr(&mut self, expr: &str) -> Result<PyValue, String> {
        let trimmed = expr.trim();
        if trimmed.is_empty() {
            return Ok(PyValue::None);
        }

        // Literales primitivos
        if trimmed == "None" { return Ok(PyValue::None); }
        if trimmed == "True" { return Ok(PyValue::Bool(true)); }
        if trimmed == "False" { return Ok(PyValue::Bool(false)); }

        // Strings con comillas. [T-105] Es un único literal solo si la comilla
        // de apertura no vuelve a salir dentro: `'hola ' + 'portix'` empieza y
        // acaba por comilla pero son dos literales, y antes daba la cadena
        // «hola ' + 'portix» (lo destapó `python --test` al pasar a contar).
        if let Some(quote) = trimmed.chars().next().filter(|c| *c == '"' || *c == '\'') {
            if trimmed.len() >= 2 && trimmed.ends_with(quote) {
                let content = &trimmed[1..trimmed.len() - 1];
                if !content.contains(quote) {
                    return Ok(PyValue::Str(String::from(content)));
                }
            }
        }

        // Expresión entre paréntesis (ej: (15 * 4))
        if trimmed.starts_with('(') && trimmed.ends_with(')') {
            let mut depth = 0;
            let mut enclosed = true;
            let bytes = trimmed.as_bytes();
            for (idx, &b) in bytes.iter().enumerate() {
                if b == b'(' { depth += 1; }
                else if b == b')' {
                    depth -= 1;
                    if depth == 0 && idx < bytes.len() - 1 {
                        enclosed = false;
                        break;
                    }
                }
            }
            if enclosed && depth == 0 {
                return self.eval_expr(&trimmed[1..trimmed.len() - 1]);
            }
        }

        // Listas [1, 2, 3]
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let inner = &trimmed[1..trimmed.len() - 1].trim();
            if inner.is_empty() {
                return Ok(PyValue::List(Vec::new()));
            }
            let mut items = Vec::new();
            for part in split_top_level(inner, ',') {
                items.push(self.eval_expr(&part)?);
            }
            return Ok(PyValue::List(items));
        }

        // Diccionarios {"a": 1, "b": 2}
        if trimmed.starts_with('{') && trimmed.ends_with('}') {
            let inner = &trimmed[1..trimmed.len() - 1].trim();
            if inner.is_empty() {
                return Ok(PyValue::Dict(Vec::new()));
            }
            let mut entries = Vec::new();
            for part in split_top_level(inner, ',') {
                let kv = split_top_level(&part, ':');
                if kv.len() == 2 {
                    let k_val = self.eval_expr(&kv[0])?;
                    let v_val = self.eval_expr(&kv[1])?;
                    entries.push((k_val.to_str(), v_val));
                }
            }
            return Ok(PyValue::Dict(entries));
        }

        // Operadores de comparación (==, !=, <=, >=, <, >)
        for op in &["==", "!=", "<=", ">=", "<", ">"] {
            let parts = split_binary(trimmed, op);
            if parts.len() == 2 {
                let left = self.eval_expr(&parts[0])?;
                let right = self.eval_expr(&parts[1])?;
                let res = match *op {
                    "==" => left == right,
                    "!=" => left != right,
                    "<"  => match (&left, &right) {
                        (PyValue::Int(a), PyValue::Int(b)) => a < b,
                        (PyValue::Float(a), PyValue::Float(b)) => a < b,
                        (PyValue::Int(a), PyValue::Float(b)) => (*a as f64) < *b,
                        (PyValue::Float(a), PyValue::Int(b)) => *a < (*b as f64),
                        (PyValue::Str(a), PyValue::Str(b)) => a < b,
                        _ => false,
                    },
                    "<=" => match (&left, &right) {
                        (PyValue::Int(a), PyValue::Int(b)) => a <= b,
                        (PyValue::Float(a), PyValue::Float(b)) => a <= b,
                        (PyValue::Int(a), PyValue::Float(b)) => (*a as f64) <= *b,
                        (PyValue::Float(a), PyValue::Int(b)) => *a <= (*b as f64),
                        (PyValue::Str(a), PyValue::Str(b)) => a <= b,
                        _ => false,
                    },
                    ">"  => match (&left, &right) {
                        (PyValue::Int(a), PyValue::Int(b)) => a > b,
                        (PyValue::Float(a), PyValue::Float(b)) => a > b,
                        (PyValue::Int(a), PyValue::Float(b)) => (*a as f64) > *b,
                        (PyValue::Float(a), PyValue::Int(b)) => *a > (*b as f64),
                        (PyValue::Str(a), PyValue::Str(b)) => a > b,
                        _ => false,
                    },
                    ">=" => match (&left, &right) {
                        (PyValue::Int(a), PyValue::Int(b)) => a >= b,
                        (PyValue::Float(a), PyValue::Float(b)) => a >= b,
                        (PyValue::Int(a), PyValue::Float(b)) => (*a as f64) >= *b,
                        (PyValue::Float(a), PyValue::Int(b)) => *a >= (*b as f64),
                        (PyValue::Str(a), PyValue::Str(b)) => a >= b,
                        _ => false,
                    },
                    _ => false,
                };
                return Ok(PyValue::Bool(res));
            }
        }

        // Operadores booleanos 'or' y 'and'
        let or_parts = split_keyword_binary(trimmed, "or");
        if or_parts.len() == 2 {
            let left = self.eval_expr(&or_parts[0])?;
            if left.is_truthy() { return Ok(left); }
            return self.eval_expr(&or_parts[1]);
        }

        let and_parts = split_keyword_binary(trimmed, "and");
        if and_parts.len() == 2 {
            let left = self.eval_expr(&and_parts[0])?;
            if !left.is_truthy() { return Ok(left); }
            return self.eval_expr(&and_parts[1]);
        }

        // Operador 'not'
        if trimmed.starts_with("not ") {
            let inner = self.eval_expr(&trimmed[4..])?;
            return Ok(PyValue::Bool(!inner.is_truthy()));
        }

        // Suma y Resta (+ y -)
        let add_parts = split_additive(trimmed);
        if add_parts.len() == 3 {
            let left = self.eval_expr(&add_parts[0])?;
            let right = self.eval_expr(&add_parts[2])?;
            let op = add_parts[1].as_str();
            return match op {
                "+" => match (left, right) {
                    (PyValue::Int(a), PyValue::Int(b)) => Ok(PyValue::Int(a + b)),
                    (PyValue::Float(a), PyValue::Float(b)) => Ok(PyValue::Float(a + b)),
                    (PyValue::Int(a), PyValue::Float(b)) => Ok(PyValue::Float(a as f64 + b)),
                    (PyValue::Float(a), PyValue::Int(b)) => Ok(PyValue::Float(a + b as f64)),
                    (PyValue::Str(mut a), PyValue::Str(b)) => {
                        a.push_str(&b);
                        Ok(PyValue::Str(a))
                    }
                    (PyValue::List(mut a), PyValue::List(b)) => {
                        a.extend(b);
                        Ok(PyValue::List(a))
                    }
                    _ => Err(String::from("TypeError: operando no soportado para +")),
                },
                "-" => match (left, right) {
                    (PyValue::Int(a), PyValue::Int(b)) => Ok(PyValue::Int(a - b)),
                    (PyValue::Float(a), PyValue::Float(b)) => Ok(PyValue::Float(a - b)),
                    (PyValue::Int(a), PyValue::Float(b)) => Ok(PyValue::Float(a as f64 - b)),
                    (PyValue::Float(a), PyValue::Int(b)) => Ok(PyValue::Float(a - b as f64)),
                    _ => Err(String::from("TypeError: operando no soportado para -")),
                },
                _ => Err(String::from("Error sintáctico")),
            };
        }

        // Multiplicación, División, Módulo (*, /, //, %)
        let mul_parts = split_multiplicative(trimmed);
        if mul_parts.len() == 3 {
            let left = self.eval_expr(&mul_parts[0])?;
            let right = self.eval_expr(&mul_parts[2])?;
            let op = mul_parts[1].as_str();
            return match op {
                "*" => match (left, right) {
                    (PyValue::Int(a), PyValue::Int(b)) => Ok(PyValue::Int(a * b)),
                    (PyValue::Float(a), PyValue::Float(b)) => Ok(PyValue::Float(a * b)),
                    (PyValue::Int(a), PyValue::Float(b)) => Ok(PyValue::Float(a as f64 * b)),
                    (PyValue::Float(a), PyValue::Int(b)) => Ok(PyValue::Float(a * b as f64)),
                    (PyValue::Str(s), PyValue::Int(n)) => {
                        let mut out = String::new();
                        for _ in 0..n.max(0) { out.push_str(&s); }
                        Ok(PyValue::Str(out))
                    }
                    _ => Err(String::from("TypeError: operando no soportado para *")),
                },
                "/" => match (left, right) {
                    (PyValue::Int(a), PyValue::Int(b)) => {
                        if b == 0 { return Err(String::from("ZeroDivisionError: division by zero")); }
                        Ok(PyValue::Float(a as f64 / b as f64))
                    }
                    (PyValue::Float(a), PyValue::Float(b)) => {
                        if b == 0.0 { return Err(String::from("ZeroDivisionError: division by zero")); }
                        Ok(PyValue::Float(a / b))
                    }
                    _ => Err(String::from("TypeError: operando no soportado para /")),
                },
                "//" => match (left, right) {
                    (PyValue::Int(a), PyValue::Int(b)) => {
                        if b == 0 { return Err(String::from("ZeroDivisionError: integer division by zero")); }
                        Ok(PyValue::Int(a / b))
                    }
                    _ => Err(String::from("TypeError: operando no soportado para //")),
                },
                "%" => match (left, right) {
                    (PyValue::Int(a), PyValue::Int(b)) => {
                        if b == 0 { return Err(String::from("ZeroDivisionError: integer modulo by zero")); }
                        Ok(PyValue::Int(a % b))
                    }
                    _ => Err(String::from("TypeError: operando no soportado para %")),
                },
                _ => Err(String::from("Error sintáctico")),
            };
        }

        // Potencia (**)
        let pow_parts = split_binary(trimmed, "**");
        if pow_parts.len() == 2 {
            let left = self.eval_expr(&pow_parts[0])?;
            let right = self.eval_expr(&pow_parts[1])?;
            match (left, right) {
                (PyValue::Int(base), PyValue::Int(exp)) => {
                    let mut res = 1i64;
                    for _ in 0..exp.max(0) { res *= base; }
                    return Ok(PyValue::Int(res));
                }
                _ => return Err(String::from("TypeError en potencia")),
            }
        }

        // Llamada a función: nombre(arg1, arg2)
        if let Some(open_paren) = trimmed.find('(') {
            if trimmed.ends_with(')') {
                let func_name = trimmed[..open_paren].trim();
                if !func_name.is_empty() && !func_name.contains(' ') && (func_name.chars().next().map_or(false, |c| c.is_alphabetic() || c == '_')) {
                    let args_str = &trimmed[open_paren + 1..trimmed.len() - 1].trim();
                    let mut evaluated_args = Vec::new();
                    if !args_str.is_empty() {
                        for arg in split_top_level(args_str, ',') {
                            evaluated_args.push(self.eval_expr(&arg)?);
                        }
                    }
                    return self.call_function(func_name, evaluated_args);
                }
            }
        }

        // Indexación lista[idx] o dict[key]
        if let Some(open_bracket) = trimmed.find('[') {
            if trimmed.ends_with(']') {
                let obj_name = trimmed[..open_bracket].trim();
                let idx_str = &trimmed[open_bracket + 1..trimmed.len() - 1].trim();
                let obj = self.eval_expr(obj_name)?;
                let idx_val = self.eval_expr(idx_str)?;
                match (obj, idx_val) {
                    (PyValue::List(l), PyValue::Int(i)) => {
                        let actual_idx = if i < 0 { (l.len() as i64 + i) as usize } else { i as usize };
                        if actual_idx < l.len() {
                            return Ok(l[actual_idx].clone());
                        } else {
                            return Err(String::from("IndexError: list index out of range"));
                        }
                    }
                    (PyValue::Dict(d), PyValue::Str(k)) => {
                        for (key, val) in d {
                            if key == k { return Ok(val); }
                        }
                        return Err(format!("KeyError: '{}'", k));
                    }
                    (PyValue::Str(s), PyValue::Int(i)) => {
                        let actual_idx = if i < 0 { (s.len() as i64 + i) as usize } else { i as usize };
                        if actual_idx < s.len() {
                            let ch = s.as_bytes()[actual_idx] as char;
                            return Ok(PyValue::Str(String::from(ch)));
                        } else {
                            return Err(String::from("IndexError: string index out of range"));
                        }
                    }
                    _ => return Err(String::from("TypeError: tipo no indexable")),
                }
            }
        }

        // Número entero
        if let Ok(i) = trimmed.parse::<i64>() {
            return Ok(PyValue::Int(i));
        }

        // Número flotante
        if let Ok(f) = trimmed.parse::<f64>() {
            return Ok(PyValue::Float(f));
        }

        // Variable o identificador
        if let Some(v) = self.env.get(trimmed) {
            return Ok(v);
        }

        Err(format!("NameError: name '{}' is not defined", trimmed))
    }

    pub fn call_function(&mut self, name: &str, args: Vec<PyValue>) -> Result<PyValue, String> {
        match name {
            "print" => {
                let mut out = String::new();
                for (idx, arg) in args.iter().enumerate() {
                    if idx > 0 { out.push(' '); }
                    out.push_str(&arg.to_str());
                }
                println!("{}", out);
                Ok(PyValue::None)
            }
            "len" => {
                if args.len() != 1 { return Err(String::from("TypeError: len() takes exactly one argument")); }
                match &args[0] {
                    PyValue::Str(s) => Ok(PyValue::Int(s.len() as i64)),
                    PyValue::List(l) => Ok(PyValue::Int(l.len() as i64)),
                    PyValue::Dict(d) => Ok(PyValue::Int(d.len() as i64)),
                    _ => Err(String::from("TypeError: object has no len()")),
                }
            }
            "range" => {
                let (start, stop, step) = match args.len() {
                    1 => (0i64, match args[0] { PyValue::Int(s) => s, _ => 0 }, 1i64),
                    2 => (
                        match args[0] { PyValue::Int(s) => s, _ => 0 },
                        match args[1] { PyValue::Int(s) => s, _ => 0 },
                        1i64
                    ),
                    3 => (
                        match args[0] { PyValue::Int(s) => s, _ => 0 },
                        match args[1] { PyValue::Int(s) => s, _ => 0 },
                        match args[2] { PyValue::Int(s) => s, _ => 1 },
                    ),
                    _ => return Err(String::from("TypeError: range takes 1 to 3 arguments")),
                };
                let mut list = Vec::new();
                let mut curr = start;
                while if step > 0 { curr < stop } else { curr > stop } {
                    list.push(PyValue::Int(curr));
                    curr += step;
                }
                Ok(PyValue::List(list))
            }
            "int" => {
                if args.is_empty() { return Ok(PyValue::Int(0)); }
                match &args[0] {
                    PyValue::Int(i) => Ok(PyValue::Int(*i)),
                    PyValue::Float(f) => Ok(PyValue::Int(*f as i64)),
                    PyValue::Bool(b) => Ok(PyValue::Int(if *b { 1 } else { 0 })),
                    PyValue::Str(s) => s.trim().parse::<i64>().map(PyValue::Int).map_err(|_| format!("ValueError: invalid literal for int(): '{}'", s)),
                    _ => Err(String::from("TypeError: int() argument must be string or number")),
                }
            }
            "float" => {
                if args.is_empty() { return Ok(PyValue::Float(0.0)); }
                match &args[0] {
                    PyValue::Float(f) => Ok(PyValue::Float(*f)),
                    PyValue::Int(i) => Ok(PyValue::Float(*i as f64)),
                    PyValue::Str(s) => s.trim().parse::<f64>().map(PyValue::Float).map_err(|_| format!("ValueError: could not convert string to float: '{}'", s)),
                    _ => Err(String::from("TypeError: float() argument must be string or number")),
                }
            }
            "str" => {
                if args.is_empty() { return Ok(PyValue::Str(String::new())); }
                Ok(PyValue::Str(args[0].to_str()))
            }
            "type" => {
                if args.is_empty() { return Err(String::from("TypeError: type() takes 1 argument")); }
                Ok(PyValue::Str(format!("<class '{}'>", args[0].type_name())))
            }
            "abs" => {
                if args.len() != 1 { return Err(String::from("TypeError: abs() takes exactly one argument")); }
                match args[0] {
                    PyValue::Int(i) => Ok(PyValue::Int(i.abs())),
                    PyValue::Float(f) => Ok(PyValue::Float(if f < 0.0 { -f } else { f })),
                    _ => Err(String::from("TypeError: bad operand type for abs()")),
                }
            }
            "min" | "max" => {
                if args.is_empty() { return Err(String::from("ValueError: min/max expected at least 1 argument")); }
                let is_min = name == "min";
                let items = if args.len() == 1 {
                    match &args[0] {
                        PyValue::List(l) => l.clone(),
                        _ => args,
                    }
                } else {
                    args
                };
                if items.is_empty() { return Err(String::from("ValueError: arg is an empty sequence")); }
                let mut best = items[0].clone();
                for it in &items[1..] {
                    match (&best, it) {
                        (PyValue::Int(a), PyValue::Int(b)) => {
                            if if is_min { b < a } else { b > a } { best = it.clone(); }
                        }
                        _ => {}
                    }
                }
                Ok(best)
            }
            "sum" => {
                if args.is_empty() { return Err(String::from("TypeError: sum() missing required argument")); }
                let items = match &args[0] {
                    PyValue::List(l) => l.clone(),
                    _ => return Err(String::from("TypeError: sum() argument must be iterable")),
                };
                let mut total = 0i64;
                for it in items {
                    match it {
                        PyValue::Int(i) => total += i,
                        _ => return Err(String::from("TypeError: unsupported operand type for sum()")),
                    }
                }
                Ok(PyValue::Int(total))
            }
            "chr" => {
                if args.len() != 1 { return Err(String::from("TypeError: chr() takes 1 argument")); }
                match args[0] {
                    PyValue::Int(i) => Ok(PyValue::Str(String::from(i as u8 as char))),
                    _ => Err(String::from("TypeError: integer expected")),
                }
            }
            "ord" => {
                if args.len() != 1 { return Err(String::from("TypeError: ord() takes 1 argument")); }
                match &args[0] {
                    PyValue::Str(s) if s.len() == 1 => Ok(PyValue::Int(s.as_bytes()[0] as i64)),
                    _ => Err(String::from("TypeError: ord() expected a character")),
                }
            }
            "math.sqrt" => {
                if args.len() != 1 { return Err(String::from("TypeError: math.sqrt() takes 1 argument")); }
                match args[0] {
                    PyValue::Int(i) => {
                        let f = i as f64;
                        let mut x = f / 2.0;
                        if x > 0.0 {
                            for _ in 0..20 { x = (x + f / x) / 2.0; }
                        }
                        Ok(PyValue::Float(x))
                    }
                    PyValue::Float(f) => {
                        let mut x = f / 2.0;
                        if x > 0.0 {
                            for _ in 0..20 { x = (x + f / x) / 2.0; }
                        }
                        Ok(PyValue::Float(x))
                    }
                    _ => Err(String::from("TypeError: must be real number")),
                }
            }
            "math.pow" => {
                if args.len() != 2 { return Err(String::from("TypeError: math.pow() takes 2 arguments")); }
                match (&args[0], &args[1]) {
                    (PyValue::Int(b), PyValue::Int(e)) => {
                        let mut res = 1i64;
                        for _ in 0..(*e).max(0) { res *= b; }
                        Ok(PyValue::Float(res as f64))
                    }
                    _ => Err(String::from("TypeError: must be number")),
                }
            }
            "math.factorial" => {
                if args.len() != 1 { return Err(String::from("TypeError: math.factorial() takes 1 argument")); }
                match args[0] {
                    PyValue::Int(n) if n >= 0 => {
                        let mut res = 1i64;
                        for i in 1..=n { res *= i; }
                        Ok(PyValue::Int(res))
                    }
                    _ => Err(String::from("ValueError: factorial() only accepts non-negative integers")),
                }
            }
            "sys.exit" | "exit" => {
                let code = if !args.is_empty() {
                    match args[0] { PyValue::Int(c) => c as i32, _ => 0 }
                } else { 0 };
                portix_rt::syscall::sys_exit(code);
            }
            // Funciones de usuario
            _ => {
                if let Some(PyValue::Func { params, body, .. }) = self.env.get(name) {
                    let mut local_env = PyEnv::new();
                    for (idx, p) in params.iter().enumerate() {
                        let val = args.get(idx).cloned().unwrap_or(PyValue::None);
                        local_env.set(p, val);
                    }
                    let mut interp = PyInterpreter::with_env(local_env);
                    for line in &body {
                        if let Some(ret_val) = interp.execute_line(line)? {
                            return Ok(ret_val);
                        }
                    }
                    return Ok(PyValue::None);
                }
                Err(format!("NameError: name '{}' is not defined", name))
            }
        }
    }
}
