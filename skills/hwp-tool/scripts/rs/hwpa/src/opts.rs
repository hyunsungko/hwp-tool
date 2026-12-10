use std::collections::HashMap;

#[derive(Clone, Copy)]
pub enum Kind {
    Flag,
    Value(&'static [&'static str]),
    Append,
    Maybe(&'static str, &'static [&'static str]),
}

pub struct Spec {
    pub names: &'static [&'static str],
    pub key: &'static str,
    pub kind: Kind,
}

pub const fn flag(names: &'static [&'static str], key: &'static str) -> Spec {
    Spec { names, key, kind: Kind::Flag }
}

pub const fn val(names: &'static [&'static str], key: &'static str) -> Spec {
    Spec { names, key, kind: Kind::Value(&[]) }
}

pub const fn pick(names: &'static [&'static str], key: &'static str, choices: &'static [&'static str]) -> Spec {
    Spec { names, key, kind: Kind::Value(choices) }
}

pub const fn many(names: &'static [&'static str], key: &'static str) -> Spec {
    Spec { names, key, kind: Kind::Append }
}

pub struct Opts {
    pub pos: Vec<String>,
    vals: HashMap<&'static str, Vec<String>>,
}

impl Opts {
    pub fn get(&self, key: &str) -> Option<&str> {
        self.vals.get(key).and_then(|v| v.last()).map(String::as_str)
    }

    pub fn all(&self, key: &str) -> &[String] {
        self.vals.get(key).map(Vec::as_slice).unwrap_or(&[])
    }

    pub fn on(&self, key: &str) -> bool {
        self.vals.contains_key(key)
    }
}

pub fn parse(argv: &[String], specs: &[Spec], npos: usize) -> Result<Opts, String> {
    let mut o = Opts { pos: vec![], vals: HashMap::new() };
    let mut i = 0;
    while i < argv.len() {
        let a = &argv[i];
        if a.len() > 1 && a.starts_with('-') {
            let (name, inline) = match a.split_once('=') {
                Some((n, v)) if n.starts_with("--") => (n, Some(v.to_string())),
                _ => (a.as_str(), None),
            };
            let s = specs.iter().find(|s| s.names.contains(&name)).ok_or_else(|| format!("모르는 선택 {name}"))?;
            let value = match s.kind {
                Kind::Flag => {
                    if inline.is_some() {
                        return Err(format!("값을 받지 않는 선택 {name}"));
                    }
                    String::new()
                }
                Kind::Value(_) | Kind::Append => match inline {
                    Some(v) => v,
                    None => {
                        i += 1;
                        let v = argv.get(i).ok_or_else(|| format!("{name} 값 없음"))?;
                        if v.starts_with('-') && v.len() > 1 {
                            return Err(format!("{name} 값이 선택처럼 생김"));
                        }
                        v.clone()
                    }
                },
                Kind::Maybe(dflt, _) => match inline {
                    Some(v) => v,
                    None => match argv.get(i + 1) {
                        Some(v) if !v.starts_with('-') => {
                            i += 1;
                            v.clone()
                        }
                        _ => dflt.to_string(),
                    },
                },
            };
            if let Kind::Value(ch) | Kind::Maybe(_, ch) = s.kind {
                if !ch.is_empty() && !ch.contains(&value.as_str()) {
                    return Err(format!("{name} 값 {value}"));
                }
            }
            let slot = o.vals.entry(s.key).or_default();
            if matches!(s.kind, Kind::Append) {
                slot.push(value);
            } else {
                *slot = vec![value];
            }
        } else {
            o.pos.push(a.clone());
        }
        i += 1;
    }
    if o.pos.len() != npos {
        return Err("위치 인자 개수".into());
    }
    Ok(o)
}
