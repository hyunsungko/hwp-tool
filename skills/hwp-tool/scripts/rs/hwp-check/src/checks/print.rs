use super::{found, q, readable, Finding, Opts};
use crate::model::{Doc, Para};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static WEIGHT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)[\s\-_]*(thin|extralight|ultralight|light|regular|medium|semibold|demibold|bold|extrabold|black|heavy|eb|sb|b|l|m|r|가는|중간|굵은|볼드|라이트)$").unwrap()
});

fn family(f: &str) -> String {
    let mut s = f.trim().to_string();
    loop {
        let t = WEIGHT.replace(&s, "").trim().to_string();
        if t == s || t.is_empty() {
            return s;
        }
        s = t;
    }
}

pub fn fonts(d: &Doc, o: &Opts) -> Vec<Finding> {
    let allowed: BTreeSet<String> = o.list("fonts").into_iter().collect();
    let mut by_face: BTreeMap<String, (usize, &Para)> = BTreeMap::new();
    for p in d.paras.iter().filter(|p| readable(p)) {
        for (cp, n) in &p.runs {
            if let Some(f) = d.char_font.get(cp) {
                by_face.entry(f.clone()).or_insert((0, p)).0 += n;
            }
        }
    }
    let mut out = Vec::new();
    if !allowed.is_empty() {
        for (f, (n, p)) in &by_face {
            if !allowed.contains(f) {
                out.push(found("글꼴", p, |w| format!("허용 목록에 없는 글꼴 「{f}」로 쓴 글 {n}자(첫 자리 {w}) — 허용된 글꼴로 바꾸세요")));
            }
        }
    }
    let mut fams: BTreeMap<String, usize> = BTreeMap::new();
    for (f, (n, _)) in &by_face {
        *fams.entry(family(f)).or_default() += n;
    }
    let used: Vec<String> = fams.iter().filter(|(_, n)| **n >= 30).map(|(f, n)| format!("{f} {n}자")).collect();
    if used.len() > 4 {
        out.push(Finding {
            kind: "글꼴".into(),
            text: format!("본문에 글꼴 가족이 {}개 쓰임({}) — 4개 이하로 줄이세요", used.len(), used.join(", ")),
            ..Default::default()
        });
    }
    out
}

fn luma(h: &str) -> f64 {
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
    0.299 * v(1) + 0.587 * v(3) + 0.114 * v(5)
}

fn grayish(h: &str) -> bool {
    let v: Vec<i32> = [1, 3, 5].iter().map(|i| i32::from_str_radix(&h[*i..*i + 2], 16).unwrap_or(0)).collect();
    v.iter().max().unwrap() - v.iter().min().unwrap() <= 16
}

pub fn gray(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    for t in &d.tables {
        let mut cols: BTreeMap<String, (u32, u32)> = BTreeMap::new();
        for c in &t.cells {
            if let Some(h) = d.fill_of(c.fill) {
                if h != "#FFFFFF" {
                    cols.entry(h.clone()).or_insert((c.r, c.c));
                }
            }
        }
        let v: Vec<_> = cols.iter().collect();
        'outer: for i in 0..v.len() {
            for j in i + 1..v.len() {
                let (a, b) = (v[i].0, v[j].0);
                let diff = (luma(a) - luma(b)).abs();
                if diff < 0.08 && !(grayish(a) && grayish(b)) {
                    let (r, c) = *v[j].1;
                    out.push(Finding {
                        kind: "흑백 인쇄 색".into(),
                        table: Some(t.no),
                        row: Some(r),
                        cell: Some(crate::model::cell_name(c, r)),
                        text: format!(
                            "표 {}: 배경색 {}와 {}는 흑백으로 찍으면 밝기 차이가 {:.0}%뿐이라 구분되지 않음 — 밝기가 더 다른 색을 쓰세요",
                            t.no, a, b, diff * 100.0
                        ),
                        ..Default::default()
                    });
                    break 'outer;
                }
            }
        }
    }
    out
}

pub fn fixed(d: &Doc, o: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    let paras: Vec<&Para> = d.paras.iter().collect();
    let all: String = paras.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join("\n");
    let squash = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let all_sq = squash(&all);
    for s in o.list("must_contain") {
        if !all_sq.contains(&squash(&s)) {
            out.push(Finding { kind: "고정 문구".into(), text: format!("꼭 있어야 할 문구 {}가 문서에 없음 — 넣으세요", q(&s)), ..Default::default() });
        }
    }
    for s in o.list("must_not_contain") {
        if let Some(p) = paras.iter().find(|p| p.text.contains(&s)) {
            out.push(found("고정 문구", p, |w| format!("{w}: 쓰면 안 되는 문구 {}가 있음 — 지우거나 바꾸세요", q(&s))));
        }
    }
    if let Some(a) = o.raw.get("frozen").and_then(|v| v.as_array()) {
        for x in a {
            let s = x.get("text").and_then(|v| v.as_str()).or_else(|| x.as_str()).unwrap_or("");
            if !s.is_empty() && !all.contains(s) {
                out.push(Finding { kind: "고정 문구".into(), text: format!("바꾸면 안 되는 문구 {}가 그대로 남아 있지 않음 — 원래 글로 되돌리세요", q(s)), ..Default::default() });
            }
        }
    }
    out
}
