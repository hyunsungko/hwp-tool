use super::form::{fnd, lv};
use super::xq::*;
use super::{Finding, Level, Opts};
use crate::model::Doc;
use std::collections::{BTreeSet, HashMap};

#[derive(Clone, PartialEq)]
enum Fill {
    Unknown,
    Colors(Vec<String>),
    Color(String),
}

fn lum(c: &str) -> f64 {
    let ch = |i: usize| u8::from_str_radix(&c[i..i + 2], 16).unwrap_or(0) as f64 / 255.0;
    let k = |v: f64| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * k(ch(1)) + 0.7152 * k(ch(3)) + 0.0722 * k(ch(5))
}

fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (lum(a), lum(b));
    let (hi, lo) = if x >= y { (x, y) } else { (y, x) };
    (hi + 0.05) / (lo + 0.05)
}

fn fill_of(bf: N) -> Option<Fill> {
    if path(bf, &["fillBrush", "imgBrush"]).is_some() {
        return Some(Fill::Unknown);
    }
    if let Some(g) = path(bf, &["fillBrush", "gradation"]) {
        let cols: Vec<String> = kids(g, "color").filter_map(|c| hex(c.attribute("value"))).collect();
        return Some(if cols.is_empty() { Fill::Unknown } else { Fill::Colors(cols) });
    }
    path(bf, &["fillBrush", "winBrush"]).and_then(|wb| hex(wb.attribute("faceColor"))).map(Fill::Color)
}

fn fmt_g(v: f64) -> String {
    let s = format!("{v}");
    s
}

struct Group<'b, 'a> {
    loc: Option<(usize, i64, i64, N<'b, 'a>)>,
    n: usize,
    ex: String,
    ratio: f64,
    h: i64,
    cells: BTreeSet<(i64, i64)>,
    p: N<'b, 'a>,
}

pub fn contrast_checks(d: &Doc, o: &Opts) -> Vec<Finding> {
    let Some(x) = Hx::new(d) else { return vec![] };
    let cps: HashMap<String, (i64, Option<String>, Option<String>)> = x
        .reflist("charProperties")
        .into_iter()
        .map(|cp| (cp.attribute("id").unwrap_or("").to_string(), (ai(&cp, "height", 1000), hex(cp.attribute("textColor")), hex(cp.attribute("shadeColor")))))
        .collect();
    let bfs: HashMap<String, Option<Fill>> = x.reflist("borderFills").into_iter().map(|bf| (bf.attribute("id").unwrap_or("").to_string(), fill_of(bf))).collect();
    let pps: HashMap<String, Option<Fill>> = x
        .reflist("paraProperties")
        .into_iter()
        .map(|pp| {
            let f = kid(pp, "border").and_then(|b| bfs.get(b.attribute("borderFillIDRef").unwrap_or("")).cloned().flatten());
            (pp.attribute("id").unwrap_or("").to_string(), f)
        })
        .collect();
    let tindex = x.tindex();
    let back_of = |p: N| -> Option<Fill> {
        for a in p.ancestors().skip(1).filter(|a| a.is_element()) {
            if is(&a, "tc") {
                if let Some(Some(f)) = a.attribute("borderFillIDRef").and_then(|b| bfs.get(b)) {
                    return Some(f.clone());
                }
            } else if !is(&a, "p") {
                if let Some(bf) = kid(a, "fillBrush") {
                    if let Some(f) = kid(bf, "winBrush").and_then(|wb| hex(wb.attribute("faceColor"))) {
                        return Some(Fill::Color(f));
                    }
                }
            }
        }
        pps.get(p.attribute("paraPrIDRef").unwrap_or("")).cloned().flatten()
    };
    let mut groups: Vec<((Option<usize>, String, Vec<String>), Group)> = Vec::new();
    let mut smalls: Vec<(Option<usize>, Group)> = Vec::new();
    for sec in &x.secs {
        for p in sec.root_element().descendants().filter(|n| is(n, "p")) {
            let mut back: Option<Fill> = None;
            let mut back_done = false;
            let mut loc = None;
            for run in kids(p, "run") {
                let raw: String = kids(run, "t").map(|t| t.descendants().filter(|c| c.is_text()).map(|c| c.text().unwrap_or("")).collect::<String>()).collect();
                let txt = strip(&raw).to_string();
                if txt.is_empty() {
                    continue;
                }
                let (h, col, shade) = cps.get(run.attribute("charPrIDRef").unwrap_or("")).cloned().unwrap_or((1000, Some("#000000".into()), None));
                if !back_done {
                    back = back_of(p);
                    back_done = true;
                    if let Some(tc) = tc_of(p) {
                        if let Some(tbl) = tbl_of_tc(tc) {
                            let (r, c) = addr(tc);
                            loc = tindex.get(&key(&tbl)).map(|k| (*k, r, c, tbl));
                        }
                    }
                }
                let bg: Option<Fill> = match &shade {
                    Some(s) if s != "#FFFFFF" => Some(Fill::Color(s.clone())),
                    _ => back.clone(),
                };
                let unknown = bg == Some(Fill::Unknown);
                let bg = if bg == Some(Fill::Unknown) { None } else { bg };
                let bgs: Vec<String> = match bg {
                    Some(Fill::Colors(v)) => v,
                    Some(Fill::Color(c)) => vec![c],
                    _ => vec!["#FFFFFF".into()],
                };
                if let Some(col) = col.as_ref().filter(|c| !(unknown && lum(c) > 0.6)) {
                    let ratio = bgs.iter().map(|b| contrast(col, b)).fold(f64::INFINITY, f64::min);
                    if ratio < 3.0 {
                        let k = (loc.map(|l| l.0), col.clone(), bgs.clone());
                        let i = match groups.iter().position(|(kk, _)| *kk == k) {
                            Some(i) => i,
                            None => {
                                groups.push((k, Group { loc, n: 0, ex: txt.clone(), ratio, h: 0, cells: BTreeSet::new(), p }));
                                groups.len() - 1
                            }
                        };
                        let g = &mut groups[i].1;
                        g.n += clen(&txt);
                        if let Some(l) = loc {
                            g.cells.insert((l.1, l.2));
                        }
                    }
                }
                if h < 800 {
                    let k = loc.map(|l| l.0);
                    let i = match smalls.iter().position(|(kk, _)| *kk == k) {
                        Some(i) => i,
                        None => {
                            smalls.push((k, Group { loc, n: 0, ex: txt.clone(), ratio: 0.0, h, cells: BTreeSet::new(), p }));
                            smalls.len() - 1
                        }
                    };
                    smalls[i].1.n += clen(&txt);
                }
            }
        }
    }
    let body_no: HashMap<(usize, usize), usize> = x.body().iter().enumerate().map(|(i, p)| (key(p), i)).collect();
    let top_no = |p: N| -> Option<usize> {
        let mut top = p;
        for a in p.ancestors().skip(1) {
            if is(&a, "p") {
                top = a;
            }
        }
        body_no.get(&key(&top)).copied()
    };
    let where_ = |g: &Group, with_cells: bool| -> (String, Option<usize>, Option<i64>) {
        if let Some((k, r, c, tbl)) = g.loc {
            let extra = if with_cells && g.cells.len() > 1 { format!(" 외 {}곳", g.cells.len() - 1) } else { String::new() };
            return (format!("표 {k}({}) 줄 {} 열 {}{extra}", title_of(&cells_of(tbl)), r + 1, c + 1), Some(k), Some(r));
        }
        let n = top_no(g.p).map(|n| n.to_string()).unwrap_or("?".into());
        let snippet = take(strip(&para_text(g.p).replace(OBJ, "")), 10);
        (format!("본문 문단 {n}(0부터, 「{snippet}…」)"), None, None)
    };
    let mut out = Vec::new();
    for (k, g) in groups.iter().take(8) {
        let (w, t, r) = where_(g, true);
        let bgtxt = k.2.join("/");
        let mut f = fnd(
            "인쇄 대비",
            lv(o),
            format!("{w}: 글자색 {}이 바탕 {bgtxt}과 대비 {:.1}:1로 낮아 인쇄하면 읽기 어려움(3 이상 필요) — 「{}」 등 {}자", k.1, g.ratio, take(&g.ex, 12), g.n),
        );
        if t.is_some() {
            f.table = t;
            f.row = r.map(|r| r as u32);
        }
        out.push(f);
    }
    if groups.len() > 8 {
        out.push(fnd("인쇄 대비", lv(o), format!("그 밖에도 대비가 낮은 곳이 {}군데 더 있음", groups.len() - 8)));
    }
    for (_, g) in smalls.iter().take(6) {
        let (w, t, r) = where_(g, false);
        let mut f = fnd("작은 글자", Level::Warn, format!("{w}: {}pt 글자(8pt 미만) {}자 — 「{}」", fmt_g(g.h as f64 / 100.0), g.n, take(&g.ex, 12)));
        if t.is_some() {
            f.table = t;
            f.row = r.map(|r| r as u32);
        }
        out.push(f);
    }
    out
}
