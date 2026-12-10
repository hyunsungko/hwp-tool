use serde_json::Value;

pub fn ws(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

pub fn strip(s: &str) -> &str {
    s.trim_matches(ws)
}

pub fn collapse(s: &str) -> String {
    s.split(ws).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

pub fn squash(s: &str) -> String {
    s.chars().filter(|&c| !ws(c)).collect()
}

pub fn words(s: &str) -> Vec<&str> {
    s.split(ws).filter(|w| !w.is_empty()).collect()
}

pub fn head(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

fn esc(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\x08' => out.push_str("\\b"),
            '\x0c' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

fn dump_at(v: &Value, lvl: usize, out: &mut String) {
    match v {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => out.push_str(&n.to_string()),
        Value::String(s) => esc(s, out),
        Value::Array(a) => {
            if a.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            for (i, x) in a.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('\n');
                out.push_str(&" ".repeat(lvl + 1));
                dump_at(x, lvl + 1, out);
            }
            out.push('\n');
            out.push_str(&" ".repeat(lvl));
            out.push(']');
        }
        Value::Object(m) => {
            if m.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            for (i, (k, x)) in m.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                out.push('\n');
                out.push_str(&" ".repeat(lvl + 1));
                esc(k, out);
                out.push_str(": ");
                dump_at(x, lvl + 1, out);
            }
            out.push('\n');
            out.push_str(&" ".repeat(lvl));
            out.push('}');
        }
    }
}

pub fn dumps(v: &Value) -> String {
    let mut s = String::new();
    dump_at(v, 0, &mut s);
    s
}

pub fn repr_str(s: &str) -> String {
    let q = if s.contains('\'') && !s.contains('"') { '"' } else { '\'' };
    let mut out = String::new();
    out.push(q);
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c == q => {
                out.push('\\');
                out.push(c);
            }
            c if (c as u32) < 0x20 || c as u32 == 0x7f => out.push_str(&format!("\\x{:02x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push(q);
    out
}

pub fn repr_list(xs: &[String]) -> String {
    format!("[{}]", xs.iter().map(|x| repr_str(x)).collect::<Vec<_>>().join(", "))
}

pub fn to_str(v: &Value) -> Result<String, String> {
    Ok(match v {
        Value::Null => "None".into(),
        Value::Bool(b) => if *b { "True" } else { "False" }.into(),
        Value::String(s) => s.clone(),
        Value::Number(n) => {
            if n.is_i64() || n.is_u64() {
                n.to_string()
            } else {
                let f = n.as_f64().ok_or("수")?;
                let a = f.abs();
                if a != 0.0 && !(1e-4..1e16).contains(&a) {
                    return Err("아주 크거나 작은 소수 값".into());
                }
                format!("{f:?}")
            }
        }
        _ => return Err("목록·묶음 값을 글로 바꾸기".into()),
    })
}

pub fn blank(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::String(s) => strip(s).is_empty(),
        _ => false,
    }
}
