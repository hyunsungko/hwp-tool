use super::xq::*;
use super::{Finding, Level, Opts};
use crate::model::{mm, Doc};
use regex::Regex;
use std::collections::{HashMap, HashSet};

const DEFAULT_FONTS: [&str; 8] = ["바탕", "바탕체", "함초롬바탕", "HCR Batang", "Batang", "BatangChe", "새바탕", "한컴바탕"];

pub fn lv(o: &Opts) -> Level {
    if o.strict {
        Level::Error
    } else {
        Level::Warn
    }
}

pub fn fnd(kind: &str, level: Level, text: String) -> Finding {
    Finding { kind: kind.into(), text, level: Some(level), ..Default::default() }
}

fn char_props(x: &Hx) -> HashMap<String, (Option<String>, bool)> {
    let mut faces: HashMap<String, String> = HashMap::new();
    for ff in x.reflist("fontfaces") {
        if ff.attribute("lang") == Some("HANGUL") {
            faces = kids(ff, "font").map(|f| (f.attribute("id").unwrap_or("").to_string(), f.attribute("face").unwrap_or("").to_string())).collect();
        }
    }
    x.reflist("charProperties")
        .into_iter()
        .map(|cp| {
            let face = kid(cp, "fontRef").and_then(|r| faces.get(r.attribute("hangul").unwrap_or("\u{0}")).cloned());
            (cp.attribute("id").unwrap_or("").to_string(), (face, kid(cp, "bold").is_some()))
        })
        .collect()
}

pub fn leftover(d: &Doc, _: &Opts) -> Vec<Finding> {
    let Some(x) = Hx::new(d) else { return vec![] };
    let pats: Vec<(&str, Regex)> = vec![
        ("**", r"\*\*[^\s*][^*]{0,80}?[^\s*]\*\*"),
        ("__", r"(^|\s)__[^\s_][^_]{0,80}?[^\s_]__(\s|\z)"),
        ("# 제목 기호", r"^\s*#{1,6}\s"),
        ("| 표 기호", r"^\s*\|.*\|\s*\n?\z|\S\s\|\s\S.*\s\|\s\S"),
        ("` 코드 기호", r"`[^`\d\s][^`]*`"),
        ("[글](주소) 링크", r"\[[^\]]+\]\((https?://|/|\.)[^)]*\)"),
        ("HTML 엔티티", r"&(quot|amp|lt|gt|nbsp|apos|#\d+|#x[0-9a-fA-F]+);"),
        ("& 로 깨진 따옴표", r"&[^\s&=;]{1,20}&"),
    ]
    .into_iter()
    .map(|(n, r)| (n, Regex::new(r).unwrap()))
    .collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for p in x.all_paras() {
        let t = para_text(p).replace(OBJ, "");
        let head = take(&t, 30);
        for (name, rx) in &pats {
            if let Some(m) = rx.find(&t) {
                if seen.insert((name.to_string(), head.clone())) {
                    let s = t[..m.start()].chars().count();
                    let e = t[..m.end()].chars().count();
                    let a = s.saturating_sub(12);
                    let seg: String = t.chars().skip(a).take(e + 12 - a).collect();
                    out.push(fnd("남은 기호", Level::Error, format!("{name}: …{seg}…")));
                }
            }
        }
    }
    out
}

pub fn default_font(d: &Doc, o: &Opts) -> Vec<Finding> {
    let Some(x) = Hx::new(d) else { return vec![] };
    let cps = char_props(&x);
    let mut order: Vec<String> = Vec::new();
    let mut cnt: HashMap<String, usize> = HashMap::new();
    for sec in &x.secs {
        for run in sec.root_element().descendants().filter(|n| is(n, "run")) {
            let n: usize = kids(run, "t").map(|t| t.children().filter(|c| c.is_text()).map(|c| clen(c.text().unwrap_or(""))).sum::<usize>()).sum();
            let face = cps.get(run.attribute("charPrIDRef").unwrap_or("")).and_then(|v| v.0.clone());
            if let Some(f) = face {
                if n > 0 && DEFAULT_FONTS.contains(&f.as_str()) {
                    if !cnt.contains_key(&f) {
                        order.push(f.clone());
                    }
                    *cnt.entry(f).or_default() += n;
                }
            }
        }
    }
    order
        .into_iter()
        .map(|f| {
            let n = cnt[&f];
            fnd("기본 바탕 글꼴", lv(o), format!("'{f}'로 찍힌 글 {n}자 — 글꼴을 지정하지 않은 글"))
        })
        .collect()
}

pub fn wide(d: &Doc, o: &Opts) -> Vec<Finding> {
    let Some(x) = Hx::new(d) else { return vec![] };
    let Some(width) = x.text_width().filter(|w| *w != 0) else { return vec![] };
    let mut out = Vec::new();
    for (i, tbl) in x.tables().into_iter().enumerate() {
        let w = kid(tbl, "sz").map(|s| ai(&s, "width", 0)).unwrap_or(0);
        if w > width + mm(2.0) {
            out.push(fnd("넓은 표", lv(o), format!("표 {}: 폭 {:.0}mm > 본문 {:.0}mm", i + 1, w as f64 / 283.46, width as f64 / 283.46)));
        }
    }
    out
}

pub fn unstyled(d: &Doc, o: &Opts) -> Vec<Finding> {
    if !o.strict {
        return vec![];
    }
    let Some(x) = Hx::new(d) else { return vec![] };
    let cps = char_props(&x);
    let fills: HashSet<String> = x
        .reflist("borderFills")
        .into_iter()
        .filter(|bf| {
            path(*bf, &["fillBrush", "winBrush"])
                .map(|wb| {
                    let f = wb.attribute("faceColor").unwrap_or("none").to_lowercase();
                    f != "none" && f != "#ffffff"
                })
                .unwrap_or(false)
        })
        .filter_map(|bf| bf.attribute("id").map(String::from))
        .collect();
    let styled = |tcs: &[N]| {
        tcs.iter().any(|tc| {
            tc.attribute("borderFillIDRef").map(|b| fills.contains(b)).unwrap_or(false)
                || tc.attribute("header") == Some("1")
                || tc.descendants().filter(|n| is(n, "run")).any(|r| cps.get(r.attribute("charPrIDRef").unwrap_or("")).map(|v| v.1).unwrap_or(false))
        })
    };
    let mut out = Vec::new();
    for (i, tbl) in x.tables().into_iter().enumerate() {
        let rows: Vec<N> = kids(tbl, "tr").collect();
        let ncol = rows.iter().map(|r| kids(*r, "tc").count()).max().unwrap_or(0);
        if rows.len() < 3 || ncol < 3 {
            continue;
        }
        let first_row: Vec<N> = kids(rows[0], "tc").collect();
        let first_col: Vec<N> = rows
            .iter()
            .flat_map(|r| kids(*r, "tc"))
            .filter(|tc| kid(*tc, "cellAddr").map(|a| a.attribute("colAddr") == Some("0")).unwrap_or(false))
            .collect();
        let head_texts: Vec<String> = first_row.iter().map(|tc| cell_text(*tc).trim().to_string()).collect();
        let header_like = head_texts.len() >= 3
            && head_texts.iter().all(|t| {
                let n = t.chars().count();
                n > 0 && n <= 30 && t.chars().any(|c| c.is_alphanumeric())
            });
        if !header_like {
            continue;
        }
        let all_cells: Vec<String> = rows.iter().flat_map(|r| kids(*r, "tc")).map(|tc| cell_text(tc).trim().to_string()).collect();
        let filled = all_cells.iter().filter(|t| !t.is_empty()).count();
        if filled * 2 < all_cells.len() {
            continue;
        }
        if !styled(&first_row) && !styled(&first_col) {
            out.push(fnd("서식 없는 표", lv(o), format!("표 {}({}줄): 머리줄·첫 열 모두 음영·굵게가 없음", i + 1, rows.len())));
        }
    }
    out
}
