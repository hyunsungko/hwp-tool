use super::{cap, q, Finding, Opts};
use crate::model::{cell_name, Cell, Doc, Kind, Table};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static NUM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^([△▲▼\-−–+]?)\(?([\d,]*\d(?:\.\d+)?)\)?(%p|%|원|천원|백만원|억원|조원|명|건|개|점|회|시간|차시|곳|개소)?$").unwrap()
});

pub struct Num {
    pub v: f64,
    pub dec: usize,
    pub unit: String,
}

pub fn norm(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace() && *c != '\u{fffc}').collect()
}

pub fn parse_num(t: &str) -> Option<Num> {
    let s = norm(t);
    let m = NUM.captures(&s)?;
    let raw = m.get(2)?.as_str();
    let mut v: f64 = raw.replace(',', "").parse().ok()?;
    if matches!(m.get(1).map(|x| x.as_str()), Some("△" | "▲" | "▼" | "-" | "−" | "–")) {
        v = -v;
    }
    let dec = raw.split('.').nth(1).map(|x| x.len()).unwrap_or(0);
    Some(Num { v, dec, unit: m.get(3).map(|x| x.as_str().to_string()).unwrap_or_default() })
}

const TOTALS: [&str; 4] = ["합계", "총계", "총합계", "계"];

struct Grid<'a> {
    t: &'a Table,
    at: HashMap<(u32, u32), &'a Cell>,
    first: u32,
    heads: Vec<String>,
    header_rows: HashSet<u32>,
}

impl<'a> Grid<'a> {
    fn new(t: &'a Table) -> Option<Grid<'a>> {
        if t.cells.len() < 4 || t.outer.is_some() {
            return None;
        }
        let at: HashMap<_, _> = t.cells.iter().map(|c| ((c.r, c.c), c)).collect();
        let first = t.cells.iter().filter(|c| parse_num(&c.text).is_some()).map(|c| c.r).min()?;
        let heads = (0..t.cols)
            .map(|j| {
                let mut v: Vec<&Cell> = t.cells.iter().filter(|c| c.c <= j && j < c.c + c.cs && c.r < first && !c.text.is_empty()).collect();
                v.sort_by_key(|c| c.r);
                norm(&v.iter().map(|c| c.text.as_str()).collect::<Vec<_>>().join(""))
            })
            .collect();
        let mut rows: HashMap<u32, Vec<bool>> = HashMap::new();
        for c in &t.cells {
            rows.entry(c.r).or_default().push(c.header);
        }
        let header_rows = rows.into_iter().filter(|(_, v)| v.iter().all(|h| *h)).map(|(r, _)| r).collect();
        Some(Grid { t, at, first, heads, header_rows })
    }

    fn num(&self, r: u32, c: u32) -> Option<Num> {
        self.at.get(&(r, c)).and_then(|x| parse_num(&x.text))
    }

    fn data_rows(&self) -> Vec<u32> {
        let mut v: Vec<u32> = self.t.cells.iter().map(|c| c.r).filter(|r| *r >= self.first && !self.header_rows.contains(r)).collect();
        v.sort();
        v.dedup();
        v
    }

    fn label(&self, r: u32) -> String {
        let mut v: Vec<&&Cell> = self.at.iter().filter(|((rr, _), c)| *rr == r && !c.text.is_empty() && parse_num(&c.text).is_none()).map(|(_, c)| c).collect();
        v.sort_by_key(|c| c.c);
        v.first().map(|c| norm(&c.text)).unwrap_or_default()
    }

    fn total_rows(&self) -> Vec<u32> {
        self.data_rows().into_iter().filter(|r| TOTALS.contains(&self.label(*r).as_str())).collect()
    }

    fn has_sub(&self) -> bool {
        self.data_rows().iter().any(|r| self.label(*r) == "소계")
    }
}

fn is_rate_head(h: &str) -> bool {
    h.contains('률') || h.contains('율') || h.contains('%') || h.contains("비율") || h.contains("비중") || h.contains("구성비")
}

fn share_head(h: &str) -> bool {
    let s: String = h.replace("(%)", "").replace("（%）", "").replace('%', "");
    matches!(s.as_str(), "비율" | "구성비" | "비중")
}

fn tol(dec: usize) -> f64 {
    0.5 * 10f64.powi(-(dec as i32)) + 1e-6
}

fn ok_rate(shown: &Num, pct: f64) -> bool {
    (shown.v - pct).abs() <= tol(shown.dec) || (shown.unit != "%" && (shown.v - pct / 100.0).abs() <= tol(shown.dec))
}

fn fmtv(v: f64, dec: usize) -> String {
    format!("{:.*}", dec, v)
}

fn unique(g: &Grid, f: impl Fn(&str) -> bool) -> Option<u32> {
    let v: Vec<u32> = (0..g.t.cols).filter(|j| f(&g.heads[*j as usize])).collect();
    if v.len() == 1 {
        Some(v[0])
    } else {
        None
    }
}

fn tf(t: &Table, r: u32, c: u32, kind: &str, text: String) -> Finding {
    Finding { kind: kind.into(), text, table: Some(t.no), row: Some(r), cell: Some(cell_name(c, r)), ..Default::default() }
}

pub fn rate(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    for t in &d.tables {
        let Some(g) = Grid::new(t) else { continue };
        for (part, whole) in [("합격", "응시"), ("응시", "접수")] {
            let rc = unique(&g, |h| h.contains(&format!("{part}률")) || h.contains(&format!("{part}율")));
            let pc = unique(&g, |h| h.contains(part) && !is_rate_head(h) && !h.contains(whole));
            let wc = unique(&g, |h| h.contains(whole) && !is_rate_head(h) && !h.contains(part));
            let (Some(rc), Some(pc), Some(wc)) = (rc, pc, wc) else { continue };
            for r in g.data_rows() {
                let (Some(s), Some(p), Some(w)) = (g.num(r, rc), g.num(r, pc), g.num(r, wc)) else { continue };
                if w.v <= 0.0 || p.unit == "%" || w.unit == "%" {
                    continue;
                }
                let pct = p.v / w.v * 100.0;
                if !ok_rate(&s, pct) {
                    out.push(tf(t, r, rc, "비율 계산", format!(
                        "표 {} 셀 {}: {}률 {} — {} {} ÷ {} {} = {}% 이어야 함",
                        t.no, cell_name(rc, r), part, s.v, part, p.v, whole, w.v, fmtv(pct, s.dec)
                    )));
                }
            }
        }
        if g.has_sub() {
            continue;
        }
        let totals = g.total_rows();
        if totals.len() != 1 {
            continue;
        }
        let tr = totals[0];
        for rc in 0..t.cols {
            if !share_head(&g.heads[rc as usize]) || rc == 0 {
                continue;
            }
            let Some(vc) = (0..rc).rev().find(|j| !is_rate_head(&g.heads[*j as usize]) && g.num(tr, *j).map(|n| n.unit != "%" && n.v > 0.0).unwrap_or(false)) else { continue };
            if vc + 1 != rc {
                continue;
            }
            let total = g.num(tr, vc).unwrap().v;
            for r in g.data_rows() {
                if r == tr {
                    continue;
                }
                let (Some(s), Some(v)) = (g.num(r, rc), g.num(r, vc)) else { continue };
                let pct = v.v / total * 100.0;
                if !ok_rate(&s, pct) {
                    out.push(tf(t, r, rc, "비율 계산", format!(
                        "표 {} 셀 {}: 비율 {} — {} ÷ 합계 {} = {}% 이어야 함",
                        t.no, cell_name(rc, r), s.v, v.v, total, fmtv(pct, s.dec)
                    )));
                }
            }
        }
    }
    cap(out, 12, "비율 계산")
}

pub fn pct_sum(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    for t in &d.tables {
        let Some(g) = Grid::new(t) else { continue };
        if g.has_sub() {
            continue;
        }
        let totals = g.total_rows();
        if totals.len() != 1 {
            continue;
        }
        let tr = totals[0];
        for rc in 0..t.cols {
            if !share_head(&g.heads[rc as usize]) {
                continue;
            }
            if let Some(tv) = g.num(tr, rc) {
                if (tv.v - 100.0).abs() > tol(tv.dec) {
                    continue;
                }
            }
            let vals: Vec<Num> = g.data_rows().into_iter().filter(|r| *r != tr && *r < tr).filter_map(|r| g.num(r, rc)).collect();
            if vals.len() < 2 {
                continue;
            }
            let dec = vals.iter().map(|n| n.dec).max().unwrap_or(0);
            let s: f64 = vals.iter().map(|n| n.v).sum();
            let allow = 0.5 * 10f64.powi(-(dec as i32)) * vals.len() as f64 + 1e-6;
            if (s - 100.0).abs() > allow {
                out.push(tf(t, tr, rc, "비율 합계", format!(
                    "표 {} {}열 「{}」: 각 줄을 더하면 {}% — 100%가 되어야 함(반올림 허용 ±{})",
                    t.no, crate::model::col_name(rc), g.heads[rc as usize], fmtv(s, dec.max(1)), fmtv(allow, dec.max(1))
                )));
            }
        }
    }
    out
}

static BODY_NUM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(?:은|는|이|가|[:：])?\s*([\d,]*\d(?:\.\d+)?)\s*(%p|%|천원|백만원|억원|조원|원|명|건|개소|개|곳|회|시간|점)").unwrap()
});

pub fn mismatch(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut labels: HashMap<String, Vec<(f64, String, usize, u32, u32)>> = HashMap::new();
    for t in &d.tables {
        if t.outer.is_some() {
            continue;
        }
        let at: HashMap<_, _> = t.cells.iter().map(|c| ((c.r, c.c), c)).collect();
        for c in &t.cells {
            let l = c.text.trim();
            let n = l.chars().count();
            if n < 2 || n > 15 || parse_num(l).is_some() || !l.chars().any(|ch| ('가'..='힣').contains(&ch)) {
                continue;
            }
            if let Some(v) = at.get(&(c.r, c.c + c.cs)).and_then(|x| parse_num(&x.text)) {
                if !v.unit.is_empty() {
                    labels.entry(l.to_string()).or_default().push((v.v, v.unit, t.no, c.r, c.c + c.cs));
                }
            }
        }
    }
    let mut out = Vec::new();
    for (l, vs) in &labels {
        let first = &vs[0];
        if vs.iter().any(|x| x.0 != first.0 || x.1 != first.1) {
            continue;
        }
        for p in d.paras.iter().filter(|p| p.kind == Kind::Body) {
            let mut from = 0;
            while let Some(i) = p.text[from..].find(l.as_str()) {
                let s = from + i;
                from = s + l.len();
                if p.text[..s].chars().last().map(|c| ('가'..='힣').contains(&c)).unwrap_or(false) {
                    continue;
                }
                if let Some(m) = BODY_NUM.captures(&p.text[from..]) {
                    let v: f64 = m[1].replace(',', "").parse().unwrap_or(f64::NAN);
                    if &m[2] == first.1 && (v - first.0).abs() > 1e-9 {
                        out.push(Finding {
                            kind: "글과 표 값 다름".into(),
                            para: Some(p.top),
                            table: Some(first.2),
                            row: Some(first.3),
                            cell: Some(cell_name(first.4, first.3)),
                            text: format!(
                                "본문 문단 {}에 적힌 {} 값 {}{}이 표 {} 셀 {}의 값 {}{}와 다름 — 하나로 맞추세요",
                                p.top, q(l), &m[1], &m[2], first.2, cell_name(first.4, first.3), first.0, first.1
                            ),
                            ..Default::default()
                        });
                    }
                }
            }
        }
    }
    cap(out, 10, "글과 표 값 다름")
}
