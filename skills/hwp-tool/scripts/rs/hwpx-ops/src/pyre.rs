use crate::val::R;
use regex::{Regex, RegexBuilder};

pub struct PyRe {
    pub re: Regex,
    pub dollar: bool,
    pub space: bool,
}

fn nope(why: &str) -> String {
    format!("미지원: 정규식 {why}")
}

fn hexn(cs: &[char], i: usize, n: usize) -> bool {
    i + n <= cs.len() && cs[i..i + n].iter().all(|c| c.is_ascii_hexdigit())
}

fn lit(c: char, out: &mut String) {
    out.push_str(&regex::escape(&c.to_string()));
}

fn escape(cs: &[char], i: usize, in_class: bool, out: &mut String, space: &mut bool) -> R<usize> {
    let c = *cs.get(i).ok_or_else(|| nope("끝의 \\"))?;
    match c {
        'd' | 'D' => out.push_str(&format!("\\{c}")),
        's' | 'S' => {
            *space = true;
            out.push_str(&format!("\\{c}"));
        }
        'n' | 't' | 'r' | 'f' | 'v' => out.push_str(&format!("\\{c}")),
        'A' if !in_class => out.push_str("\\A"),
        'Z' if !in_class => out.push_str("\\z"),
        'x' if hexn(cs, i + 1, 2) => {
            out.push_str(&format!("\\x{{{}}}", cs[i + 1..i + 3].iter().collect::<String>()));
            return Ok(3);
        }
        'u' if hexn(cs, i + 1, 4) => {
            out.push_str(&format!("\\x{{{}}}", cs[i + 1..i + 5].iter().collect::<String>()));
            return Ok(5);
        }
        'U' if hexn(cs, i + 1, 8) => {
            out.push_str(&format!("\\x{{{}}}", cs[i + 1..i + 9].iter().collect::<String>()));
            return Ok(9);
        }
        _ if c.is_ascii_alphanumeric() => return Err(nope(&format!("\\{c}"))),
        _ => lit(c, out),
    }
    Ok(1)
}

pub fn compile(pat: &str, ignore_case: bool) -> R<PyRe> {
    let cs: Vec<char> = pat.chars().collect();
    let mut out = String::new();
    let (mut dollar, mut space) = (false, false);
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        match c {
            '\\' => i += 1 + escape(&cs, i + 1, false, &mut out, &mut space)?,
            '[' => {
                out.push('[');
                i += 1;
                if cs.get(i) == Some(&'^') {
                    out.push('^');
                    i += 1;
                }
                let start = i;
                loop {
                    let c = *cs.get(i).ok_or_else(|| nope("닫히지 않은 []"))?;
                    if c == ']' && i > start {
                        out.push(']');
                        i += 1;
                        break;
                    }
                    match c {
                        '\\' => i += 1 + escape(&cs, i + 1, true, &mut out, &mut space)?,
                        '[' => return Err(nope("[] 안의 [")),
                        '&' | '~' | '|' if cs.get(i + 1) == Some(&c) => return Err(nope("[] 안의 겹친 기호")),
                        '-' => {
                            if cs.get(i + 1) == Some(&'-') {
                                return Err(nope("[] 안의 --"));
                            }
                            out.push('-');
                            i += 1;
                        }
                        _ => {
                            lit(c, &mut out);
                            i += 1;
                        }
                    }
                }
            }
            '(' => {
                if cs.get(i + 1) == Some(&'?') {
                    if cs.get(i + 2) == Some(&':') {
                        out.push_str("(?:");
                        i += 3;
                    } else if cs.get(i + 2) == Some(&'P') && cs.get(i + 3) == Some(&'<') {
                        let end = (i + 4..cs.len()).find(|&j| cs[j] == '>').ok_or_else(|| nope("그룹 이름"))?;
                        let name: String = cs[i + 4..end].iter().collect();
                        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') || name.starts_with(|c: char| c.is_ascii_digit()) {
                            return Err(nope("그룹 이름"));
                        }
                        out.push_str(&format!("(?P<{name}>"));
                        i = end + 1;
                    } else {
                        return Err(nope("(? 구문"));
                    }
                } else {
                    out.push('(');
                    i += 1;
                }
            }
            '{' => {
                let end = (i + 1..cs.len()).find(|&j| cs[j] == '}');
                let body: Option<String> = end.map(|e| cs[i + 1..e].iter().collect());
                let quant = body.as_deref().map(|b| {
                    let mut it = b.splitn(2, ',');
                    let a = it.next().unwrap_or("");
                    let z = it.next();
                    !a.is_empty() && a.chars().all(|c| c.is_ascii_digit()) && z.map(|z| z.chars().all(|c| c.is_ascii_digit())).unwrap_or(true)
                }).unwrap_or(false);
                if quant {
                    let e = end.unwrap();
                    out.push('{');
                    out.push_str(body.as_deref().unwrap());
                    out.push('}');
                    if cs.get(e + 1) == Some(&'+') {
                        return Err(nope("소유 반복"));
                    }
                    i = e + 1;
                } else if body.as_deref().map(|b| b.starts_with(',') && b.len() > 1 && b[1..].chars().all(|c| c.is_ascii_digit())).unwrap_or(false) {
                    return Err(nope("{,n}"));
                } else {
                    out.push_str("\\{");
                    i += 1;
                }
            }
            '}' => {
                out.push_str("\\}");
                i += 1;
            }
            '$' => {
                dollar = true;
                out.push('$');
                i += 1;
            }
            '*' | '+' | '?' => {
                out.push(c);
                i += 1;
                if cs.get(i) == Some(&'+') {
                    return Err(nope("소유 반복"));
                }
            }
            '.' | '^' | '|' | ')' => {
                out.push(c);
                i += 1;
            }
            _ => {
                lit(c, &mut out);
                i += 1;
            }
        }
    }
    let re = RegexBuilder::new(&out).case_insensitive(ignore_case).build().map_err(|_| nope("Rust에서 컴파일 안 됨"))?;
    Ok(PyRe { re, dollar, space })
}

pub fn literal(find: &str, ignore_case: bool) -> R<PyRe> {
    let re = RegexBuilder::new(&regex::escape(find)).case_insensitive(ignore_case).build().map_err(|e| e.to_string())?;
    Ok(PyRe { re, dollar: false, space: false })
}

impl PyRe {
    pub fn find_spans(&self, s: &[char]) -> R<Vec<(usize, usize, Vec<Option<(usize, usize)>>)>> {
        let text: String = s.iter().collect();
        if self.dollar && text.ends_with('\n') {
            return Err(nope("$ 와 줄 끝 줄바꿈"));
        }
        if self.space && text.chars().any(|c| ('\u{1c}'..='\u{1f}').contains(&c)) {
            return Err(nope("\\s 와 정보 구분 문자"));
        }
        let mut b2c = vec![0usize; text.len() + 1];
        let mut k = 0;
        for (bi, ch) in text.char_indices() {
            for x in bi..bi + ch.len_utf8() {
                b2c[x] = k;
            }
            k += 1;
        }
        b2c[text.len()] = k;
        let mut out = vec![];
        for caps in self.re.captures_iter(&text) {
            let m = caps.get(0).unwrap();
            if m.start() == m.end() {
                return Err(nope("빈 일치"));
            }
            let groups = (0..caps.len()).map(|g| caps.get(g).map(|x| (b2c[x.start()], b2c[x.end()]))).collect();
            out.push((b2c[m.start()], b2c[m.end()], groups));
        }
        Ok(out)
    }

    pub fn expand(&self, to: &str, s: &[char], groups: &[Option<(usize, usize)>]) -> R<String> {
        let cs: Vec<char> = to.chars().collect();
        let mut out = String::new();
        let mut i = 0;
        let names: Vec<Option<&str>> = self.re.capture_names().collect();
        let put = |g: usize, out: &mut String| -> R<()> {
            let x = groups.get(g).ok_or_else(|| nope("바꿀 글의 없는 그룹"))?;
            if let Some((a, b)) = x {
                out.extend(&s[*a..*b]);
            }
            Ok(())
        };
        while i < cs.len() {
            let c = cs[i];
            if c != '\\' {
                out.push(c);
                i += 1;
                continue;
            }
            let n = *cs.get(i + 1).ok_or_else(|| nope("바꿀 글 끝의 \\"))?;
            match n {
                '1'..='9' => {
                    if cs.get(i + 2).map(|c| c.is_ascii_digit()).unwrap_or(false) {
                        return Err(nope("바꿀 글의 두 자리 그룹 번호"));
                    }
                    put(n as usize - '0' as usize, &mut out)?;
                    i += 2;
                }
                'g' => {
                    if cs.get(i + 2) != Some(&'<') {
                        return Err(nope("바꿀 글의 \\g"));
                    }
                    let end = (i + 3..cs.len()).find(|&j| cs[j] == '>').ok_or_else(|| nope("바꿀 글의 \\g<"))?;
                    let name: String = cs[i + 3..end].iter().collect();
                    let g = if !name.is_empty() && name.chars().all(|c| c.is_ascii_digit()) {
                        name.parse::<usize>().map_err(|_| nope("그룹 번호"))?
                    } else {
                        names.iter().position(|x| *x == Some(name.as_str())).ok_or_else(|| nope("바꿀 글의 없는 그룹 이름"))?
                    };
                    put(g, &mut out)?;
                    i = end + 1;
                }
                'n' => { out.push('\n'); i += 2; }
                't' => { out.push('\t'); i += 2; }
                'r' => { out.push('\r'); i += 2; }
                'f' => { out.push('\u{c}'); i += 2; }
                'v' => { out.push('\u{b}'); i += 2; }
                'a' => { out.push('\u{7}'); i += 2; }
                'b' => { out.push('\u{8}'); i += 2; }
                '\\' => { out.push('\\'); i += 2; }
                _ if n.is_ascii_alphanumeric() => return Err(nope(&format!("바꿀 글의 \\{n}"))),
                _ => {
                    out.push('\\');
                    out.push(n);
                    i += 2;
                }
            }
        }
        Ok(out)
    }
}
