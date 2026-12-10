use crate::hancom::{abs, req, Hancom};
use serde_json::{json, Value};

pub struct Rep {
    pub problems: Vec<Value>,
    pub pages: Option<usize>,
    pub folder: Option<String>,
}

fn attr(t: &str, k: &str) -> i64 {
    let pat = format!("{k}=\"");
    match t.find(&pat) {
        Some(i) => {
            let rest = &t[i + pat.len()..];
            let d: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
            if rest[d.len()..].starts_with('"') && !d.is_empty() { d.parse().unwrap_or(0) } else { 0 }
        }
        None => 0,
    }
}

fn first_tag<'a>(s: &'a str, start: &str) -> Option<&'a str> {
    let i = s.find(start)?;
    let j = s[i..].find('>')?;
    Some(&s[i..=i + j])
}

fn many_cols(s: &str) -> bool {
    let pat = "colCount=\"";
    let mut from = 0;
    while let Some(i) = s[from..].find(pat) {
        let rest = &s[from + i + pat.len()..];
        let d: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
        let b = d.as_bytes();
        if (b.len() == 1 && (b'2'..=b'9').contains(&b[0]) && rest[1..].starts_with('"')) || b.len() >= 2 {
            return true;
        }
        from += i + pat.len();
    }
    false
}

fn wide_objects(part: &str, col_w: f64, text_w: f64) -> bool {
    const KINDS: [&str; 6] = ["tbl", "pic", "rect", "container", "ole", "equation"];
    let mut from = 0;
    while let Some(i) = part[from..].find("<hp:") {
        let at = from + i;
        from = at + 4;
        let name: String = part[at + 4..].chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
        if !KINDS.contains(&name.as_str()) {
            continue;
        }
        let Some(end) = part[at..].find('>') else { continue };
        let tag = &part[at..=at + end];
        let after = part[at + end + 1..].trim_start();
        let Some(w) = after.strip_prefix("<hp:sz width=\"") else { continue };
        let d: String = w.chars().take_while(|c| c.is_ascii_digit()).collect();
        if d.is_empty() || !w[d.len()..].starts_with('"') {
            continue;
        }
        let w: f64 = d.parse().unwrap_or(0.0);
        if col_w < text_w && w > col_w + 100.0 && !tag.contains("rowCnt=\"1\"") {
            return true;
        }
    }
    false
}

pub fn multicol(path: &str) -> bool {
    let Ok(d) = hwp_check::model::Doc::open(path) else { return false };
    for s in &d.sec_xml {
        if !many_cols(s) {
            continue;
        }
        let (Some(pp), Some(mg)) = (first_tag(s, "<hp:pagePr "), first_tag(s, "<hp:margin ")) else { continue };
        let w = if pp.contains("landscape=\"NARROWLY\"") { attr(pp, "height") } else { attr(pp, "width") };
        let text_w = (w - attr(mg, "left") - attr(mg, "right") - attr(mg, "gutter")) as f64;
        let mut col_w = text_w;
        let mut rest = s.as_str();
        loop {
            let next = rest.find("<hp:colPr ");
            let head = &rest[..next.unwrap_or(rest.len())];
            if wide_objects(head, col_w, text_w) {
                return true;
            }
            let Some(i) = next else { break };
            let Some(j) = rest[i..].find('>') else { break };
            let tag = &rest[i..=i + j];
            let n = attr(tag, "colCount").max(1) as f64;
            col_w = (text_w - attr(tag, "sameGap") as f64 * (n - 1.0)) / n;
            rest = &rest[i + j + 1..];
        }
    }
    false
}

pub fn findings(file: &str, strict: bool, laid: Option<usize>) -> Vec<Value> {
    let mut args = vec![file.to_string()];
    if let Some(n) = laid {
        args.extend(["--relaid".into(), file.to_string(), "--layout-from".into(), "hwpx".into(), "--pages".into(), n.to_string()]);
    }
    if !strict {
        args.push("--lenient".into());
    }
    let o = hwp_check::cli(&args);
    let warn = |m: String| vec![json!({"수준": "경고", "종류": "검수 못 함", "내용": m})];
    if o.code != 0 {
        let e: String = o.err.trim().chars().take(200).collect();
        return warn(format!("검사 실패: {e}"));
    }
    match serde_json::from_slice::<Vec<Value>>(&o.out) {
        Ok(mut v) => {
            for q in v.iter_mut() {
                if let Some(m) = q.as_object_mut() {
                    m.remove("검사");
                }
            }
            v
        }
        Err(e) => warn(format!("검사 실패: {e}")),
    }
}

pub fn default_folder(out: &str) -> String {
    let stem = std::path::Path::new(out).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let t = std::env::temp_dir().to_string_lossy().trim_end_matches('\\').to_string();
    format!("{t}\\hwp-tool-검수\\{stem}")
}

pub fn join(a: &str, b: &str) -> String {
    if a.ends_with('\\') || a.ends_with('/') || a.is_empty() { format!("{a}{b}") } else { format!("{a}\\{b}") }
}

pub fn inspect(h: &mut Hancom, path: &str, pages: Option<usize>, folder: Option<&str>, strict: bool, images: bool) -> Result<Rep, String> {
    if !h.on() {
        let mut p = findings(path, strict, None);
        p.push(json!({"수준": "경고", "종류": "검수 못 함", "내용": "한컴이 없어 쪽 그림 검사(빈 쪽·쪽 끝 제목·넘친 글)를 못 함"}));
        return Ok(Rep { problems: p, pages: None, folder: None });
    }
    if multicol(path) || pages.is_none() {
        let mut r = req("inspect", path, None);
        r["strict"] = json!(strict);
        r["images"] = json!(images);
        if let Some(f) = folder {
            r["folder"] = json!(abs(f));
        }
        let v = h.call(r)?;
        let rep = &v["rep"];
        return Ok(Rep {
            problems: rep["문제"].as_array().cloned().unwrap_or_default(),
            pages: rep["쪽수"].as_u64().map(|n| n as usize),
            folder: rep["쪽 그림 폴더"].as_str().map(|g| match folder {
                Some(f) if abs(f) == g => f.to_string(),
                _ => g.to_string(),
            }),
        });
    }
    let n = pages.unwrap();
    let folder = images.then(|| folder.map(String::from).unwrap_or_else(|| default_folder(path)));
    if let Some(f) = &folder {
        std::fs::create_dir_all(f).map_err(|e| e.to_string())?;
        let mut r = req("qa_images", path, Some(f));
        r["pages"] = json!(n);
        r["dpi"] = json!(70);
        h.call(r)?;
    }
    Ok(Rep { problems: findings(path, strict, Some(n)), pages: Some(n), folder })
}

fn show(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => "None".into(),
        other => other.to_string(),
    }
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(m) => !m.is_empty(),
    }
}

pub fn summary(rep: &Rep) -> Vec<String> {
    let errs = rep.problems.iter().filter(|p| p["수준"] == "오류").count();
    let mut head = format!("검수: 오류 {errs}건 · 경고 {}건", rep.problems.len() - errs);
    if let Some(n) = rep.pages.filter(|n| *n > 0) {
        head.push_str(&format!(" · {n}쪽"));
    }
    let mut lines = vec![head];
    for p in &rep.problems {
        let page = if truthy(&p["쪽"]) { format!(" ({}쪽)", show(&p["쪽"])) } else { String::new() };
        lines.push(format!("  [{}] {}{page}: {}", show(&p["수준"]), show(&p["종류"]), show(&p["내용"])));
    }
    if let Some(f) = rep.folder.as_ref().filter(|f| !f.is_empty()) {
        lines.push(format!("  쪽 그림: {f} — 넘기기 전에 직접 열어 본다"));
    }
    lines
}

pub fn has_error(rep: &Rep) -> bool {
    rep.problems.iter().any(|p| p["수준"] == "오류")
}
