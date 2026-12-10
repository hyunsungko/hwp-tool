use serde_json::Value;

pub type R<T> = Result<T, String>;

pub const K_MM: f64 = 7200.0 / 25.4;

pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|x| x != 0.0).unwrap_or(true),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

pub fn float_repr(x: f64) -> String {
    if x.is_finite() && x.fract() == 0.0 && x.abs() < 1e16 {
        format!("{:.1}", x)
    } else {
        let s = format!("{}", x);
        s
    }
}

pub fn py_str(v: &Value) -> R<String> {
    Ok(match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                i.to_string()
            } else if let Some(u) = n.as_u64() {
                u.to_string()
            } else {
                let f = n.as_f64().unwrap();
                if f.abs() >= 1e16 || (f != 0.0 && f.abs() < 1e-4) {
                    return Err("미지원: 지수 표기 숫자".into());
                }
                float_repr(f)
            }
        }
        Value::Bool(b) => if *b { "True".into() } else { "False".into() },
        Value::Null => "None".into(),
        _ => return Err("미지원: 글 자리에 목록·사전".into()),
    })
}

pub fn py_float(v: &Value) -> R<f64> {
    match v {
        Value::Number(n) => Ok(n.as_f64().unwrap()),
        Value::Bool(b) => Ok(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => s.trim().parse::<f64>().map_err(|_| format!("숫자가 아님: {s}")),
        _ => Err("숫자가 아님".into()),
    }
}

pub fn py_int(v: &Value) -> R<i64> {
    match v {
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Ok(i)
            } else {
                Ok(n.as_f64().unwrap().trunc() as i64)
            }
        }
        Value::Bool(b) => Ok(*b as i64),
        Value::String(s) => s.trim().parse::<i64>().map_err(|_| format!("정수가 아님: {s}")),
        _ => Err("정수가 아님".into()),
    }
}

pub fn mm(v: &Value) -> R<i64> {
    Ok((py_float(v)? * K_MM).round_ties_even() as i64)
}

pub fn mmf(v: f64) -> i64 {
    (v * K_MM).round_ties_even() as i64
}

pub fn hexcolor(v: &Value) -> R<String> {
    match v {
        Value::String(s) => Ok(format!("#{}", s.trim_start_matches('#').to_uppercase())),
        Value::Array(a) if a.len() == 3 => {
            let c: Vec<i64> = a.iter().map(py_int).collect::<R<_>>()?;
            Ok(format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2]))
        }
        _ => Err("색 형식".into()),
    }
}

pub fn py_strip_empty(s: &str) -> bool {
    s.chars().all(|c| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c))
}
