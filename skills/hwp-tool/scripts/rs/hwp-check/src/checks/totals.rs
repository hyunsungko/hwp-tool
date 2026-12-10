use super::form::{fnd, lv};
use super::xq::*;
use super::{Finding, Opts};
use crate::model::Doc;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::OnceLock;

const TOTALS_ALL: [&str; 3] = ["합계", "총계", "총합계"];
const TOTALS_PART: [&str; 2] = ["소계", "계"];

fn num_rx() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"^([△▲▼\-−–+]?)\(?([\d,]*\d(?:\.\d+)?)\)?(%p|%|원|천원|백만원|억원|조원|명|건|개|점|회|시간|차시|곳|개소)?$").unwrap())
}

fn skip_rx() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    R.get_or_init(|| Regex::new(r"%|률|율|비율|비중|구성비|평균|표준|편차|지수|최고|최저|변별|차이|증감|정답|난이도|해석|순위|연도|년도|번호|순번|연번|등급|단가|점수").unwrap())
}

#[derive(Clone, Copy)]
struct Pn {
    v: f64,
    dec: usize,
    pct: bool,
}

fn parse_num(t: &str) -> Option<Pn> {
    let s = norm(t);
    if s.is_empty() {
        return None;
    }
    let m = num_rx().captures(&s)?;
    let g2 = m.get(2)?.as_str();
    let mut v: f64 = g2.replace(',', "").parse().ok()?;
    if matches!(m.get(1).map(|x| x.as_str()).unwrap_or(""), "△" | "▲" | "▼" | "-" | "−" | "–") {
        v = -v;
    }
    let dec = g2.split_once('.').map(|(_, f)| f.chars().count()).unwrap_or(0);
    let u = m.get(3).map(|x| x.as_str()).unwrap_or("");
    Some(Pn { v, dec, pct: u == "%" || u == "%p" })
}

fn tol(dec: usize, n: usize) -> f64 {
    (if dec > 0 { 0.5 * 10f64.powi(-(dec as i32)) * (n as f64 + 1.0) } else { 0.0 }) + 1e-9
}

pub fn totals(d: &Doc, o: &Opts) -> Vec<Finding> {
    let Some(x) = Hx::new(d) else { return vec![] };
    let mut out = Vec::new();
    for (ki, tbl) in x.tables().into_iter().enumerate() {
        let k = ki + 1;
        if is_nested(tbl) {
            continue;
        }
        let cells = cells_of(tbl);
        if cells.len() < 4 {
            continue;
        }
        let title = title_of(&cells);
        let mut anchor: HashMap<(i64, i64), usize> = HashMap::new();
        for (i, c) in cells.iter().enumerate() {
            anchor.insert((c.r, c.c), i);
        }
        let mut byrow: HashMap<i64, Vec<usize>> = HashMap::new();
        for (i, c) in cells.iter().enumerate() {
            byrow.entry(c.r).or_default().push(i);
        }
        let header_rows: HashSet<i64> = byrow.iter().filter(|(_, v)| !v.is_empty() && v.iter().all(|i| cells[*i].header)).map(|(r, _)| *r).collect();
        let mut total_rows: BTreeMap<i64, (String, usize)> = BTreeMap::new();
        let mut col_labels: Vec<usize> = Vec::new();
        for (ci, c) in cells.iter().enumerate() {
            let t = norm(&c.t);
            if !TOTALS_ALL.contains(&t.as_str()) && !TOTALS_PART.contains(&t.as_str()) {
                continue;
            }
            let right = byrow[&c.r].iter().any(|i| cells[*i].c >= c.c + c.cs && parse_num(&cells[*i].t).is_some());
            if right && !total_rows.contains_key(&c.r) {
                total_rows.insert(c.r, (t, ci));
            } else if !right {
                let below = cells.iter().filter(|y| y.c == c.c && y.r > c.r && parse_num(&y.t).is_some()).count();
                if below >= 2 {
                    col_labels.push(ci);
                }
            }
        }
        let head_of = |j: i64, limit: i64| -> String {
            cells
                .iter()
                .filter(|y| y.c <= j && j < y.c + y.cs && y.r < limit && !y.t.is_empty() && parse_num(&y.t).is_none())
                .map(|y| y.t.as_str())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let col_ok = |j: i64, first: i64| !skip_rx().is_match(&head_of(j, first));
        let at = |i: i64, j: i64| anchor.get(&(i, j)).map(|n| &cells[*n]);
        for (&r, (lab, lci)) in &total_rows {
            let lc = &cells[*lci];
            let mut right: Vec<&C> = byrow[&r].iter().map(|i| &cells[*i]).filter(|y| y.c >= lc.c + lc.cs).collect();
            right.sort_by_key(|y| y.c);
            for xc in right {
                let Some(pn) = parse_num(&xc.t) else { continue };
                if pn.pct {
                    continue;
                }
                let j = xc.c;
                let prev: Vec<i64> = total_rows.keys().copied().filter(|i| *i < r).collect();
                let start = prev.iter().max().map(|m| m + 1).unwrap_or(0);
                let (mut seg, mut detail, mut prior) = (Vec::new(), Vec::new(), Vec::new());
                let mut span_bad = false;
                for i in 0..r {
                    let Some(y) = at(i, j) else { continue };
                    if header_rows.contains(&i) {
                        continue;
                    }
                    let Some(py) = parse_num(&y.t) else { continue };
                    if py.pct {
                        continue;
                    }
                    if y.rs > 1 {
                        span_bad = true;
                    }
                    if total_rows.contains_key(&i) {
                        prior.push(py);
                    } else {
                        detail.push(py);
                        if i >= start {
                            seg.push(py);
                        }
                    }
                }
                if span_bad {
                    continue;
                }
                let first_row = (0..r).filter(|i| at(*i, j).map(|y| parse_num(&y.t).is_some()).unwrap_or(false) && !total_rows.contains_key(i)).min().unwrap_or(r);
                if !col_ok(j, first_row) {
                    continue;
                }
                let all = TOTALS_ALL.contains(&lab.as_str());
                let pool: Vec<&Vec<Pn>> = if all { vec![&seg, &prior, &detail] } else { vec![&seg] };
                let cands: Vec<&Vec<Pn>> = pool.into_iter().filter(|p| p.len() >= 2).collect();
                if cands.is_empty() {
                    continue;
                }
                let shown = cands[0];
                let shown_is_seg = seg.len() >= 2;
                let dec = shown.iter().map(|p| p.dec).chain([pn.dec]).max().unwrap();
                let near = |c: &Vec<Pn>| {
                    let dc = c.iter().map(|p| p.dec).chain([pn.dec]).max().unwrap();
                    (c.iter().map(|p| p.v).sum::<f64>() - pn.v).abs() <= tol(dc, c.len())
                };
                if cands.iter().any(|c| near(c)) {
                    continue;
                }
                let lo = shown.iter().map(|p| p.v).fold(f64::INFINITY, f64::min);
                let hi = shown.iter().map(|p| p.v).fold(f64::NEG_INFINITY, f64::max);
                if lo <= pn.v && pn.v <= hi {
                    continue;
                }
                let total: f64 = shown.iter().map(|p| p.v).sum();
                let what = if shown_is_seg && !prev.is_empty() { "바로 위 묶음의 줄들" } else { "위 줄들" };
                let mut f = fnd(
                    "표 합계",
                    lv(o),
                    format!(
                        "표 {k}({title}) 줄 {} 열 {}: {lab} 줄에 적힌 값 {} — {what}({}개)을 더하면 {}. 머리글 「{}」",
                        r + 1,
                        j + 1,
                        strip(&xc.t),
                        shown.len(),
                        group(total, dec),
                        take(&head_of(j, first_row), 20)
                    ),
                );
                f.table = Some(k);
                f.row = Some(r as u32);
                out.push(f);
            }
        }
        for lci in col_labels {
            let lc = &cells[lci];
            let c0 = lc.c;
            let mut rows: Vec<i64> = cells.iter().filter(|y| y.c == c0 && y.r > lc.r && parse_num(&y.t).is_some()).map(|y| y.r).collect();
            rows.sort();
            rows.dedup();
            let first_row = rows.first().copied().unwrap_or(lc.r + 1);
            let use_: Vec<i64> = (1..c0).filter(|j| col_ok(*j, first_row)).collect();
            let mut bad = Vec::new();
            let mut tested = 0usize;
            for &i in &rows {
                if header_rows.contains(&i) {
                    continue;
                }
                let Some(w) = at(i, c0).and_then(|y| parse_num(&y.t)) else { continue };
                if w.pct {
                    continue;
                }
                let parts: Vec<Pn> = use_.iter().filter_map(|j| at(i, *j).and_then(|y| parse_num(&y.t))).filter(|p| !p.pct).collect();
                if parts.len() < 2 {
                    continue;
                }
                tested += 1;
                let dec = parts.iter().map(|p| p.dec).chain([w.dec]).max().unwrap();
                let s: f64 = parts.iter().map(|p| p.v).sum();
                if (s - w.v).abs() > tol(dec, parts.len()) {
                    bad.push((i, strip(&at(i, c0).unwrap().t).to_string(), s, dec));
                }
            }
            if tested >= 3 && bad.len() as f64 >= 0.8 * tested as f64 {
                continue;
            }
            for (i, wt, s, dec) in bad.into_iter().take(6) {
                let mut f = fnd(
                    "표 합계",
                    lv(o),
                    format!("표 {k}({title}) 줄 {} 열 {}: {} 열에 적힌 값 {wt} — 왼쪽 숫자 열들을 더하면 {}", i + 1, c0 + 1, norm(&lc.t), group(s, dec)),
                );
                f.table = Some(k);
                f.row = Some(i as u32);
                out.push(f);
            }
        }
    }
    out
}
