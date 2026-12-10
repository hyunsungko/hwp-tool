use crate::font::text_mm;
use crate::md::{self, caps, clen, is, plain, pystrip, runs, Block, Kind};
use crate::num::{floordiv, pymax, round1};
use crate::plan::{cell, header_groups, plan_table};
use fancy_regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashSet;
use std::sync::LazyLock;

pub const HEADF: &str = "HY헤드라인M";
pub const BODYF: &str = "휴먼명조";
pub const TABLEF: &str = "맑은 고딕";
pub const REPORTF: &str = "맑은 고딕";
pub const PT: f64 = 0.3528;
pub const BODY_W: f64 = 170.0;
const HANG_MM: f64 = 4.5;

static CHAPTER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d{1,2})\s*[.)]\s*(.+)$").unwrap());
static ANNEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^((?:붙임|별첨|부록|첨부)\s*\d*)[.)]?\s*(.*)$").unwrap());
static ANNEX_HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(붙임|별첨|부록|첨부)").unwrap());
static PART_NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{1,2}\s*[.)]\s*").unwrap());
static NUMBER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^[-+±△▲▽]?\s*[\d,]+(\.\d+)?\s*(원|천원|백만원|억원|%|명|개|건|회|시간|일|개월|년)?$").unwrap()
});
static HEX: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^#?[0-9A-Fa-f]{6}$").unwrap());

const GENERIC_HEAD: [&str; 7] = ["항목", "구분", "내용", "값", "설명", "비고", ""];
const TOTAL_WORDS: [&str; 7] = ["합계", "소계", "계", "총계", "총합", "합", "종합"];
const OFF: [&str; 7] = ["0", "no", "false", "off", "아니오", "끔", "없음"];

#[derive(Clone)]
pub struct Theme {
    pub main: String,
    pub tint: String,
    pub hair: String,
    pub text_on_main: String,
    pub panel: String,
    pub divider: String,
    pub figure: String,
    pub chart: Vec<String>,
}

fn rgb(c: &str) -> [f64; 3] {
    [1, 3, 5].map(|i| i64::from_str_radix(&c[i..i + 2], 16).unwrap() as f64)
}

fn mix(a: &str, b: &str, t: f64) -> String {
    let (x, y) = (rgb(a), rgb(b));
    let mut s = String::from("#");
    for i in 0..3 {
        s += &format!("{:02X}", (x[i] + (y[i] - x[i]) * t).round_ties_even() as i64);
    }
    s
}

fn luminance(c: &str) -> f64 {
    let k = rgb(c).map(|v| v / 255.0).map(|v| if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    0.2126 * k[0] + 0.7152 * k[1] + 0.0722 * k[2]
}

fn contrast(a: &str, b: &str) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    let (la, lb) = if x >= y { (x, y) } else { (y, x) };
    (la + 0.05) / (lb + 0.05)
}

fn derive_theme(main: &str) -> Theme {
    let mut main = main.to_uppercase();
    for _ in 0..40 {
        let tint = mix(&main, "#FFFFFF", 0.9);
        if contrast(&main, "#FFFFFF") >= 4.5 && contrast(&main, &tint) >= 4.5 && contrast("#000000", &tint) >= 4.5 {
            break;
        }
        main = mix(&main, "#000000", 0.08);
    }
    Theme {
        tint: mix(&main, "#FFFFFF", 0.9),
        hair: mix(&main, "#FFFFFF", 0.74),
        text_on_main: "#FFFFFF".into(),
        panel: mix(&main, "#FFFFFF", 0.95),
        divider: mix(&main, "#FFFFFF", 0.76),
        figure: main.clone(),
        chart: vec![main.clone(), mix(&main, "#FFFFFF", 0.5), "#8C96A8".into(), mix(&main, "#000000", 0.4), "#B8860B".into(), "#6B6B6B".into()],
        main,
    }
}

fn navy() -> Theme {
    Theme {
        main: "#1F3864".into(),
        tint: "#E8EDF5".into(),
        hair: "#C5CCD8".into(),
        text_on_main: "#FFFFFF".into(),
        panel: "#F3F6FB".into(),
        divider: "#C9D3E3".into(),
        figure: "#C55A11".into(),
        chart: ["#2F4C8F", "#C55A11", "#6B8E23", "#8C96A8", "#B8860B", "#4F81BD"].map(String::from).to_vec(),
    }
}

pub fn theme_of(v: Option<&str>) -> Result<Theme, String> {
    let v = v.filter(|s| !s.is_empty()).unwrap_or("navy");
    let v = pystrip(v).trim_matches(|c| c == '"' || c == '\'');
    let named = match v.to_lowercase().as_str() {
        "navy" => Some(navy()),
        "green" => Some(derive_theme("#1E6B45")),
        "teal" => Some(derive_theme("#0F6470")),
        "burgundy" => Some(derive_theme("#7A1F3D")),
        "gray" => Some(derive_theme("#404A57")),
        "orange" => Some(derive_theme("#B4531A")),
        _ => None,
    };
    if let Some(t) = named {
        return Ok(t);
    }
    if is(&HEX, v) {
        return Ok(derive_theme(&format!("#{}", v.trim_start_matches('#'))));
    }
    Err(format!("색 이름 '{v}'을(를) 모릅니다. 쓸 수 있는 것: navy, green, teal, burgundy, gray, orange 또는 #RRGGBB"))
}

pub fn m(pairs: Vec<(&str, Value)>) -> Map<String, Value> {
    pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect()
}

pub fn op(pre: Vec<(&str, Value)>, style: &Map<String, Value>, post: Vec<(&str, Value)>) -> Value {
    let mut o = m(pre);
    for (k, v) in style {
        o.insert(k.clone(), v.clone());
    }
    for (k, v) in post {
        o.insert(k.to_string(), v);
    }
    Value::Object(o)
}

fn body() -> Map<String, Value> {
    m(vec![("font", json!(REPORTF)), ("size", json!(10.5)), ("align", json!("justify")), ("line_spacing", json!(160)),
           ("before_pt", json!(0)), ("after_pt", json!(4)), ("word_wrap", json!("word")), ("widow_orphan", json!(true))])
}

fn with(mut a: Map<String, Value>, b: Vec<(&str, Value)>) -> Map<String, Value> {
    for (k, v) in b {
        a.insert(k.to_string(), v);
    }
    a
}

fn style(name: &str) -> Map<String, Value> {
    match name {
        "subtitle" => m(vec![("font", json!(REPORTF)), ("size", json!(10)), ("align", json!("right")), ("line_spacing", json!(150)),
                             ("before_pt", json!(3)), ("after_pt", json!(6)), ("color", json!("#555555"))]),
        "gap" => m(vec![("font", json!(REPORTF)), ("size", json!(6)), ("line_spacing", json!(100)), ("before_pt", json!(0)), ("after_pt", json!(0))]),
        "annex" => m(vec![("font", json!(REPORTF)), ("size", json!(15)), ("bold", json!(true)), ("after_pt", json!(8)),
                          ("keep_with_next", json!(true)), ("word_wrap", json!("word"))]),
        "note" => m(vec![("font", json!(REPORTF)), ("size", json!(8.5)), ("align", json!("left")), ("left_mm", json!(0)),
                         ("indent_mm", json!(-2.6)), ("line_spacing", json!(140)), ("before_pt", json!(1)), ("after_pt", json!(1)),
                         ("color", json!("#555555")), ("word_wrap", json!("word"))]),
        "h3" => m(vec![("font", json!(REPORTF)), ("size", json!(11.5)), ("bold", json!(true)), ("color", Value::Null),
                       ("before_pt", json!(6)), ("after_pt", json!(3)), ("keep_with_next", json!(true)), ("word_wrap", json!("word"))]),
        "bullet" => with(body(), vec![("align", json!("left")), ("left_mm", json!(0)), ("indent_mm", json!(-HANG_MM)), ("after_pt", json!(3))]),
        "number" => with(body(), vec![("left_mm", json!(6)), ("indent_mm", json!(-5)), ("after_pt", json!(3))]),
        "caption" => m(vec![("font", json!(TABLEF)), ("size", json!(9.5)), ("bold", json!(true)), ("align", json!("center")),
                            ("line_spacing", json!(140)), ("before_pt", json!(5)), ("after_pt", json!(2)), ("color", json!("#333333")),
                            ("word_wrap", json!("word"))]),
        _ => unreachable!(),
    }
}

fn none_border(t: i64, cells: &str) -> Value {
    json!({"op": "table.border", "table": t, "cells": cells, "line": "none", "sides": "all"})
}

fn margins(l: f64, r: f64, t: f64, b: f64) -> Value {
    json!({"left": l, "right": r, "top": t, "bottom": b})
}

pub fn note_runs(v: &str) -> Vec<Value> {
    let v = md::sub_first(&md::NOTE_HEAD, v, "");
    let v = md::sub_first(&md::NOTE_STAR, &v, "");
    let mut out = vec![json!({"text": "* "})];
    out.extend(runs(&v));
    out
}

fn bullet_runs(v: &str) -> Vec<Value> {
    match caps(&md::LABEL_RUN, v) {
        None => runs(v),
        Some(c) => {
            let mut out = vec![json!({"text": c.get(1).unwrap().as_str(), "bold": true}), json!({"text": " "})];
            out.extend(runs(&v[c.get(0).unwrap().end()..]));
            out
        }
    }
}

pub fn join_path(dir: &str, p: &str) -> Result<String, String> {
    let b = p.as_bytes();
    let drive = b.len() >= 2 && b[1] == b':' && b[0].is_ascii_alphabetic();
    let rooted = p.starts_with('/') || p.starts_with('\\');
    if (drive && b.len() >= 3 && (b[2] == b'/' || b[2] == b'\\')) || p.starts_with("\\\\") || p.starts_with("//") {
        return Ok(p.to_string());
    }
    if drive {
        return Err("미지원: 드라이브만 있는 그림 경로".into());
    }
    if rooted {
        let d = dir.as_bytes();
        let dd = if d.len() >= 2 && d[1] == b':' { &dir[..2] } else { "" };
        return Ok(format!("{dd}{p}"));
    }
    if dir.is_empty() {
        return Ok(p.to_string());
    }
    if dir.ends_with('/') || dir.ends_with('\\') || (dir.len() == 2 && dir.as_bytes()[1] == b':') {
        return Ok(format!("{dir}{p}"));
    }
    Ok(format!("{dir}\\{p}"))
}

pub type Entry = (u8, String, String);

pub struct Ops {
    pub ops: Vec<Value>,
    pub n: i64,
    pub w: f64,
    pub dir: String,
    pub fig: i64,
    pub t: Theme,
    pub entries: Vec<Entry>,
    body_started: bool,
    part: i64,
    sect: i64,
    pending_break: bool,
    pub skip_chart: bool,
}

impl Ops {
    pub fn new(w: f64, dir: &str, t: Theme) -> Ops {
        Ops { ops: vec![], n: 0, w, dir: dir.into(), fig: 0, t, entries: vec![], body_started: false, part: 0, sect: 0,
              pending_break: false, skip_chart: false }
    }

    pub fn add(&mut self, o: Value) {
        self.ops.push(o);
    }

    pub fn table(&mut self, data: Value, widths: Vec<f64>, kw: Vec<(&str, Value)>) -> i64 {
        self.n += 1;
        let mut o = m(vec![("op", json!("table.create")), ("at", json!("end")), ("data", data), ("col_widths_mm", json!(widths)), ("inline", json!(true))]);
        for (k, v) in kw {
            o.insert(k.into(), v);
        }
        self.ops.push(Value::Object(o));
        self.n
    }

    fn title(&mut self, text: &str, sub: Option<&str>, page_break: bool) {
        let size = [20.0, 19.0, 18.0, 17.0, 16.0, 15.0].into_iter().find(|&z| text_mm(text, z, 100.0, true) <= self.w - 6.0).unwrap_or(16.0);
        let mut kw = vec![("font", json!(REPORTF)), ("size", json!(size)), ("bold", json!(true)), ("color", json!(self.t.main)),
                          ("align", json!("left")), ("pad_pt", json!(0)), ("cell_line_spacing", json!(130)), ("cell_margin_mm", json!(1.0)),
                          ("cell_margin_v_mm", json!(2.5)), ("out_margin_mm", margins(0.0, 0.0, 0.0, 2.0)), ("table_align", json!("left")),
                          ("word_wrap", json!("word"))];
        if page_break {
            kw.push(("page_break", json!(true)));
        }
        let t = self.table(json!([[text]]), vec![self.w], kw);
        let main = self.t.main.clone();
        self.add(none_border(t, "A1"));
        self.add(json!({"op": "table.border", "table": t, "cells": "A1", "line": "solid", "width": "1.0mm", "color": main, "sides": "top"}));
        self.add(json!({"op": "table.border", "table": t, "cells": "A1", "line": "solid", "width": "0.25mm", "color": main, "sides": "bottom"}));
        if let Some(s) = sub {
            self.add(op(vec![("op", json!("p")), ("runs", json!(runs(s)))], &style("subtitle"), vec![]));
        }
    }

    fn banner(&mut self, tag: &str, name: &str, page_break: bool) {
        let th = self.t.clone();
        self.entries.push((0, tag.into(), name.into()));
        let size = [15.0, 14.0, 13.0, 12.0].into_iter().find(|&z| text_mm(name, z, 100.0, true) <= self.w - 30.0).unwrap_or(12.0);
        let tw = pymax(16.0, round1(text_mm(tag, 14.0, 100.0, true) + 8.0));
        let tb = self.table(json!([[tag, name]]), vec![tw, round1(self.w - tw)],
                            vec![("font", json!(REPORTF)), ("size", json!(size)), ("bold", json!(true)), ("align", json!("left")),
                                 ("pad_pt", json!(0)), ("cell_line_spacing", json!(130)), ("cell_margin_mm", json!(3.0)),
                                 ("cell_margin_v_mm", json!(2.4)), ("out_margin_mm", margins(0.0, 0.0, 0.0, 2.0)),
                                 ("table_align", json!("left")), ("word_wrap", json!("word")), ("page_break", json!(page_break)),
                                 ("keep_with_next", json!("chain"))]);
        self.add(none_border(tb, "A1:B1"));
        self.add(json!({"op": "table.fill", "table": tb, "cells": "A1", "color": th.main}));
        self.add(json!({"op": "table.fill", "table": tb, "cells": "B1", "color": th.tint}));
        self.add(json!({"op": "char", "table": tb, "cells": "A1", "color": th.text_on_main, "size": 14}));
        self.add(json!({"op": "char", "table": tb, "cells": "B1", "color": th.main}));
        self.add(json!({"op": "table.border", "table": tb, "cells": "A1:B1", "line": "solid", "width": "0.5mm", "color": th.main, "sides": "top"}));
        self.add(json!({"op": "table.align", "table": tb, "cells": "A1", "h": "center", "v": "middle"}));
        self.add(json!({"op": "table.align", "table": tb, "cells": "B1", "h": "left", "v": "middle"}));
        self.body_started = false;
        self.sect = 0;
    }

    fn chapter(&mut self, text: &str, page_break: bool) -> Result<(), String> {
        let mut t = pystrip(&plain(text)).to_string();
        if let Some(c) = caps(&CHAPTER, &t.clone()) {
            let num: String = c.get(1).unwrap().as_str().chars().map(|ch| ch.to_digit(10).map(|d| char::from(b'0' + d as u8))).collect::<Option<String>>()
                .ok_or("미지원: ASCII가 아닌 장 번호")?;
            self.sect = num.parse().unwrap();
            t = pystrip(c.get(2).unwrap().as_str()).to_string();
        } else {
            self.sect += 1;
        }
        self.entries.push((1, self.sect.to_string(), t.clone()));
        if self.body_started && !page_break {
            self.add(op(vec![("op", json!("p")), ("text", json!(""))], &style("gap"), vec![("keep_with_next", json!(true))]));
        }
        self.body_started = true;
        let main = self.t.main.clone();
        let tom = self.t.text_on_main.clone();
        let tb = self.table(json!([[self.sect.to_string(), t]]), vec![6.5, round1(self.w - 6.5)],
                            vec![("font", json!(REPORTF)), ("size", json!(12.5)), ("bold", json!(true)), ("align", json!("left")),
                                 ("pad_pt", json!(0)), ("cell_line_spacing", json!(120)), ("cell_margin_mm", json!(1.8)),
                                 ("cell_margin_v_mm", json!(0.9)), ("out_margin_mm", margins(0.0, 0.0, 1.5, 1.8)),
                                 ("table_align", json!("left")), ("word_wrap", json!("word")), ("page_break", json!(page_break)),
                                 ("keep_with_next", json!("chain"))]);
        self.add(none_border(tb, "A1:B1"));
        self.add(json!({"op": "table.fill", "table": tb, "cells": "A1", "color": main}));
        self.add(json!({"op": "char", "table": tb, "cells": "A1", "color": tom, "size": 10.5}));
        self.add(json!({"op": "table.border", "table": tb, "cells": "B1", "line": "solid", "width": "0.25mm", "color": main, "sides": "bottom"}));
        self.add(json!({"op": "table.align", "table": tb, "cells": "A1", "h": "center", "v": "middle"}));
        self.add(json!({"op": "table.align", "table": tb, "cells": "B1", "h": "left", "v": "middle"}));
        Ok(())
    }

    fn annex(&mut self, text: &str) {
        let t = pystrip(&plain(text)).to_string();
        let (tag, name) = match caps(&ANNEX, &t) {
            Some(c) => (pystrip(c.get(1).unwrap().as_str()).to_string(), pystrip(c.get(2).unwrap().as_str()).to_string()),
            None => (t.clone(), String::new()),
        };
        if name.is_empty() {
            self.entries.push((0, String::new(), t.clone()));
            self.add(op(vec![("op", json!("p")), ("runs", json!([{"text": t, "bold": true}]))], &style("annex"),
                        vec![("page_break_before", json!(true))]));
            return;
        }
        self.banner(&tag, &name, true);
    }

    fn part_head(&mut self, text: &str) {
        self.part += 1;
        let t = md::sub_first(&PART_NUM, pystrip(&plain(text)), "");
        self.banner(&format!("{:02}", self.part), &t, true);
    }

    fn data_table(&mut self, rows: &[Vec<String>], keep_next: bool) -> i64 {
        let mut data: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|c| plain(c)).collect()).collect();
        let head = !(data[0].len() == 2 && data.len() >= 3 && data[0].iter().all(|c| GENERIC_HEAD.contains(&pystrip(c))));
        if !head {
            data.remove(0);
        }
        let nc = data[0].len();
        let hg = if head { header_groups(&data[0]) } else { vec![] };
        let mut hr = 0;
        if !hg.is_empty() {
            let (mut top, mut sub) = (data[0].clone(), data[0].clone());
            let mut grouped = HashSet::new();
            for (c1, c2, name) in &hg {
                for c in *c1..=*c2 {
                    top[c] = if c == *c1 { name.clone() } else { String::new() };
                    sub[c] = pystrip(&data[0][c][name.len() + 1..]).to_string();
                    grouped.insert(c);
                }
            }
            for c in 0..nc {
                if !grouped.contains(&c) {
                    sub[c] = String::new();
                }
            }
            let rest: Vec<Vec<String>> = data[1..].to_vec();
            data = vec![top, sub];
            data.extend(rest);
            hr = 2;
        } else if head {
            hr = 1;
        }
        let nr = data.len();
        let (mut groups, mut vgroups) = (vec![], vec![]);
        for c in 0..nc.min(2) {
            let vals: Vec<String> = (hr..nr).map(|r| pystrip(&data[r][c]).to_string()).collect();
            let uniq: HashSet<&String> = vals.iter().collect();
            if c == 1 && (uniq.len() as f64 > vals.len() as f64 / 2.0 || vals.iter().any(|v| !v.is_empty() && is(&NUMBER, v))) {
                continue;
            }
            let mut r = hr;
            while r < nr {
                let mut k = r + 1;
                while k < nr && (pystrip(&data[k][c]).is_empty() || pystrip(&data[k][c]) == pystrip(&data[r][c])) {
                    k += 1;
                }
                if !pystrip(&data[r][c]).is_empty() && k - 1 > r {
                    if c == 0 { groups.push((r, k - 1)) } else { vgroups.push((r, k - 1)) }
                    for j in r + 1..k {
                        data[j][c] = String::new();
                    }
                }
                r = k;
            }
        }
        let totals: Vec<usize> = (hr..nr).filter(|&r| data[r].iter().take(2).any(|c| TOTAL_WORDS.contains(&c.replace(' ', "").as_str()))).collect();
        let nums: HashSet<usize> = (1..nc).filter(|&c| (hr..nr).any(|r| !pystrip(&data[r][c]).is_empty())
            && (hr..nr).filter(|&r| !pystrip(&data[r][c]).is_empty()).all(|r| is(&NUMBER, pystrip(&data[r][c])))).collect();
        let mut measure = data.clone();
        for (c1, _, _) in &hg {
            measure[0][*c1] = String::new();
        }
        let plan = plan_table(&measure, self.w, hr);
        let (size, margin, widths) = (plan.size, plan.margin, plan.widths);
        let vmargin = if size < 9.0 { 0.7 } else if nr > 12 { 0.9 } else { 1.2 };
        let last = cell(nc - 1, nr - 1);
        let small = nr - hr <= 12 || size < 9.0;
        let mut kw = vec![("font", json!(TABLEF)), ("size", json!(size)), ("spacing", json!(-3)), ("header", json!(hr > 0)),
                          ("header_rows", json!(hr.max(1))), ("header_fill", json!(self.t.tint)), ("align", json!("center")),
                          ("word_wrap", json!("word")), ("pad_pt", json!(0)), ("cell_line_spacing", json!(130)),
                          ("cell_margin_mm", json!(margin)), ("cell_margin_v_mm", json!(vmargin)),
                          ("out_margin_mm", margins(0.0, 0.0, 0.8, 2.0)), ("table_align", json!("left")),
                          ("keep_with_next", if keep_next { json!("chain") } else { json!(false) })];
        if small {
            kw.push(("inline", json!(true)));
        } else {
            kw.push(("inline", json!(false)));
            kw.push(("split", json!("CELL")));
        }
        let t = self.table(json!(data), widths.clone(), kw);
        let th = self.t.clone();
        if !hg.is_empty() {
            let mut done = HashSet::new();
            for (c1, c2, _) in &hg {
                self.add(json!({"op": "table.merge", "table": t, "cells": format!("{}:{}", cell(*c1, 0), cell(*c2, 0))}));
                done.extend(*c1..=*c2);
            }
            for c in 0..nc {
                if !done.contains(&c) {
                    self.add(json!({"op": "table.merge", "table": t, "cells": format!("{}:{}", cell(c, 0), cell(c, 1))}));
                }
            }
        }
        for (r1, r2) in &groups {
            self.add(json!({"op": "table.merge", "table": t, "cells": format!("A{}:A{}", r1 + 1, r2 + 1)}));
        }
        for (r1, r2) in &vgroups {
            self.add(json!({"op": "table.merge", "table": t, "cells": format!("B{}:B{}", r1 + 1, r2 + 1)}));
        }
        let all = format!("A1:{last}");
        self.add(none_border(t, &all));
        self.add(json!({"op": "table.border", "table": t, "cells": all, "line": "solid", "width": "0.12mm", "color": th.hair, "sides": "horz"}));
        self.add(json!({"op": "table.border", "table": t, "cells": all, "line": "solid", "width": "0.4mm", "color": th.main, "sides": "top,bottom"}));
        if hr > 0 {
            self.add(json!({"op": "table.border", "table": t, "cells": format!("A{}:{}", hr, cell(nc - 1, hr - 1)), "line": "solid",
                            "width": "0.25mm", "color": th.main, "sides": "bottom"}));
            self.add(json!({"op": "char", "table": t, "cells": format!("A1:{}", cell(nc - 1, hr - 1)), "bold": true}));
            self.add(json!({"op": "table.align", "table": t, "cells": format!("A1:{}", cell(nc - 1, hr - 1)), "h": "center", "v": "middle"}));
        }
        if nr > hr {
            let first = format!("A{}:{}", hr + 1, cell(0, nr - 1));
            self.add(json!({"op": "table.align", "table": t, "cells": format!("A{}:{}", hr + 1, last), "h": "center", "v": "middle"}));
            if !head {
                self.add(json!({"op": "char", "table": t, "cells": first, "bold": true}));
            }
            for c in 0..nc {
                let body: Vec<&str> = (hr..nr).map(|r| pystrip(&data[r][c])).filter(|x| !x.is_empty()).collect();
                if !body.is_empty() && !nums.contains(&c) {
                    let long = body.iter().map(|x| clen(x)).max().unwrap() >= 16;
                    if long || body.iter().map(|x| text_mm(x, size, 100.0, false)).fold(f64::NEG_INFINITY, pymax) > widths[c] - 2.0 * margin {
                        self.add(json!({"op": "table.align", "table": t, "cells": format!("{}:{}", cell(c, hr), cell(c, nr - 1)), "h": "left", "v": "middle"}));
                    }
                }
            }
            for &r in &totals {
                let c0 = if groups.iter().any(|g| g.0 < r && r <= g.1) { 1 } else { 0 };
                let row = format!("{}:{}", cell(c0, r), cell(nc - 1, r));
                self.add(json!({"op": "char", "table": t, "cells": row, "bold": true}));
                self.add(json!({"op": "table.fill", "table": t, "cells": row, "color": th.tint}));
            }
        }
        t
    }

    fn callout(&mut self, text: &str) {
        let t = self.table(json!([[text]]), vec![self.w],
                           vec![("font", json!(REPORTF)), ("size", json!(10.5)), ("pad_pt", json!(0)), ("word_wrap", json!("word")),
                                ("table_align", json!("left")), ("cell_margin_mm", json!(3.0)), ("cell_margin_v_mm", json!(1.8)),
                                ("out_margin_mm", margins(0.0, 0.0, 1.5, 1.5))]);
        let th = self.t.clone();
        self.add(none_border(t, "A1"));
        self.add(json!({"op": "table.border", "table": t, "cells": "A1", "line": "solid", "width": "1.0mm", "color": th.main, "sides": "left"}));
        self.add(json!({"op": "table.fill", "table": t, "cells": "A1", "color": th.tint}));
        self.add(json!({"op": "char", "table": t, "cells": "A1", "color": "#1A1A1A"}));
    }

    fn kpi(&mut self, rows: &[Vec<String>]) -> Result<(), String> {
        let n = rows.len();
        if n == 0 {
            return Err("미지원: 빈 kpi".into());
        }
        let th = self.t.clone();
        let outer = self.table(json!([["핵심 지표"], [""]]), vec![self.w],
                               vec![("font", json!(HEADF)), ("size", json!(13)), ("color", json!(th.text_on_main)), ("pad_pt", json!(4)),
                                    ("table_align", json!("center"))]);
        self.add(json!({"op": "table.fill", "table": outer, "cells": "A1", "color": th.main}));
        self.add(json!({"op": "table.border", "table": outer, "cells": "A1:A2", "line": "solid", "width": "0.5mm", "color": th.main, "sides": "outside"}));
        self.add(json!({"op": "table.fill", "table": outer, "cells": "A2", "color": th.panel}));
        let col = |i: usize| -> Vec<String> { rows.iter().map(|r| r.get(i).cloned().unwrap_or_default()).collect() };
        let w = round1((self.w - 8.0) / n as f64);
        self.n += 1;
        let inner = self.n;
        self.add(json!({"op": "table.create", "table": outer, "cell": "A2", "data": [col(0), col(1), col(2)], "col_widths_mm": vec![w; n],
                        "inline": true, "font": TABLEF, "size": 10, "align": "center", "pad_pt": 1.5}));
        let all = format!("A1:{}", cell(n - 1, 2));
        self.add(none_border(inner, &all));
        self.add(json!({"op": "table.border", "table": inner, "cells": all, "line": "solid", "width": "0.12mm", "color": th.divider, "sides": "vert"}));
        self.add(json!({"op": "char", "table": inner, "cells": format!("A1:{}", cell(n - 1, 0)), "font": HEADF, "size": 22, "color": th.figure}));
        self.add(json!({"op": "char", "table": inner, "cells": format!("A2:{}", cell(n - 1, 1)), "bold": true, "color": th.main}));
        self.add(json!({"op": "char", "table": inner, "cells": format!("A3:{}", cell(n - 1, 2)), "size": 9, "color": "#595959"}));
        self.add(json!({"op": "p", "text": "", "size": 6}));
        Ok(())
    }

    fn bar(&mut self, widths: Vec<f64>, fills: Vec<Option<String>>, size: f64, top_mm: f64) {
        let k = widths.len();
        let t = self.table(json!([vec![""; k]]), widths,
                           vec![("font", json!(REPORTF)), ("size", json!(size)), ("pad_pt", json!(0)), ("cell_line_spacing", json!(100)),
                                ("cell_margin_mm", json!(0)), ("cell_margin_v_mm", json!(0)), ("out_margin_mm", margins(0.0, 0.0, top_mm, 0.0)),
                                ("table_align", json!("left"))]);
        self.add(none_border(t, &format!("A1:{}", cell(k - 1, 0))));
        for (c, f) in fills.into_iter().enumerate() {
            if let Some(f) = f {
                self.add(json!({"op": "table.fill", "table": t, "cells": cell(c, 0), "color": f}));
            }
        }
    }

    fn spacer(&mut self, mm_: f64) {
        self.add(json!({"op": "p", "text": "", "size": 2, "line_spacing": 100, "before_pt": round1(pymax(0.0, mm_) / PT), "after_pt": 0}));
    }

    fn cover(&mut self, title: &str, label: &str, bottom: &[String]) {
        let th = self.t.clone();
        let w = self.w;
        let room = w - 12.0;
        let size = [30.0, 28.0, 26.0, 24.0].into_iter().find(|&z| text_mm(title, z, 100.0, true) <= room * 2.0).unwrap_or(22.0);
        let tl = text_mm(title, size, 100.0, true);
        let lines = pymax(1.0, -floordiv(-tl, room) + if tl > room { 1.0 } else { 0.0 });
        let (a, b, c) = (round1(w * 0.56), round1(w * 0.2), round1(w * 0.12));
        self.bar(vec![a, b, c, round1(w - a - b - c)], vec![Some(th.main.clone()), Some(th.hair.clone()), Some(th.tint.clone()), None], 14.0, 0.0);
        self.spacer(58.0);
        self.add(json!({"op": "p", "runs": [{"text": label}], "font": REPORTF, "size": 13, "bold": true, "color": th.main,
                        "align": "left", "line_spacing": 150, "before_pt": 0, "after_pt": 6, "word_wrap": "word"}));
        self.add(json!({"op": "p", "runs": [{"text": title}], "font": REPORTF, "size": size, "bold": true, "color": th.main,
                        "align": "left", "line_spacing": 130, "before_pt": 0, "after_pt": 0, "word_wrap": "word", "keep_lines": true}));
        self.bar(vec![28.0, round1(w - 28.0)], vec![Some(th.main.clone()), None], 3.0, 6.0);
        let used = 6.0 + 58.0 + 13.0 * PT * 1.5 + 6.0 * PT + lines * size * PT * 1.3 + 8.0 + bottom.len() as f64 * 8.0 + 4.0;
        self.spacer(212.0 - used);
        let nb = bottom.len();
        for (k, s) in bottom.iter().enumerate() {
            let first = k == 0 && nb > 1;
            self.add(json!({"op": "p", "runs": [{"text": s}], "font": REPORTF, "size": if first { 13 } else { 11 }, "bold": first,
                            "color": if k == 0 { "#333333" } else { "#555555" }, "align": "left", "line_spacing": 150,
                            "before_pt": 0, "after_pt": 2, "word_wrap": "word"}));
        }
        let x = round1(w * 0.78);
        self.bar(vec![x, round1(w - x)], vec![Some(th.main.clone()), Some(th.tint.clone())], 6.0, 3.0);
    }

    fn contents(&mut self, entries: &[Entry], numbers: Option<&[String]>, page_break: bool) {
        let th = self.t.clone();
        let w = self.w;
        self.title("차례", None, page_break);
        self.add(json!({"op": "page_hide", "at": "end", "header": true, "page_number": true}));
        if entries.is_empty() {
            return;
        }
        let parts = entries.iter().any(|e| e.0 == 0);
        let gap = round1(1.3 / PT);
        for (i, (lv, tag, text)) in entries.iter().enumerate() {
            let ind = match lv { 0 => 0.0, 1 => if parts { 6.0 } else { 0.0 }, _ => if parts { 12.0 } else { 6.0 } };
            let label = match lv { 0 => format!("{tag}  {text}"), 1 => format!("{tag}. {text}"), _ => text.clone() };
            let label = pystrip(&label).to_string();
            let (size, bold) = match lv { 0 => (11.0, true), 1 => (10.5, !parts), _ => (10.0, false) };
            if *lv == 0 && i > 0 {
                self.bar(vec![w], vec![None], 1.0, 1.0);
                let n = self.n;
                self.add(json!({"op": "table.border", "table": n, "cells": "A1", "line": "solid", "width": "0.12mm", "color": th.hair, "sides": "top"}));
            }
            let num = numbers.and_then(|ns| ns.get(i)).cloned();
            let mut o = m(vec![("op", json!("p")),
                               ("runs", json!([{"text": match &num { None => label.clone(), Some(n) => format!("{label}\t{n}") }}])),
                               ("font", json!(REPORTF)), ("size", json!(size)), ("bold", json!(bold))]);
            if *lv == 0 {
                o.insert("color".into(), json!(th.main));
            }
            for (k, v) in [("align", json!("left")), ("left_mm", json!(ind)), ("line_spacing", json!(130)),
                           ("before_pt", json!(gap + if i == 0 { round1(4.0 / PT) } else { 0.0 })), ("after_pt", json!(gap)),
                           ("word_wrap", json!("word")), ("keep_lines", json!(true))] {
                o.insert(k.into(), v);
            }
            if num.is_some() {
                o.insert("tab_right".into(), json!("dot"));
            }
            self.add(Value::Object(o));
        }
    }

    fn image(&mut self, cap: &str, path: &str, keep_next: bool) -> Result<(), String> {
        let p = join_path(&self.dir, path)?;
        self.fig += 1;
        self.add(op(vec![("op", json!("p")), ("runs", json!([{"text": format!("[그림 {}] {}", self.fig, cap)}]))], &style("caption"),
                    vec![("keep_with_next", json!(true))]));
        self.add(json!({"op": "p", "text": "", "align": "center", "size": 4, "keep_lines": true, "keep_with_next": keep_next}));
        self.add(json!({"op": "image", "at": "end", "path": p, "width_mm": if self.w < 150.0 { self.w } else { 150.0 }}));
        Ok(())
    }

    fn chart(&mut self, spec: &str, keep_next: bool) -> Result<(), String> {
        let c = crate::chart::render_block(spec, &self.t.chart)?;
        let width = if self.w <= c.width_mm { self.w } else { c.width_mm };
        self.fig += 1;
        self.add(op(vec![("op", json!("p")), ("runs", json!([{"text": format!("[그림 {}] {}", self.fig, c.caption)}]))], &style("caption"),
                    vec![("keep_with_next", json!(true))]));
        self.add(json!({"op": "p", "text": "", "align": "center", "size": 4, "keep_lines": true, "keep_with_next": keep_next}));
        self.add(json!({"op": "image", "at": "end", "path": c.path.to_string_lossy(), "width_mm": width}));
        Ok(())
    }
}

fn is_note(b: &Block) -> bool {
    b.kind() == Kind::P && is(&md::NOTE, b.text())
}

pub fn body_ops(o: &mut Ops, bs: &[Block]) -> Result<(), String> {
    let mut lead = HashSet::new();
    for (k, b) in bs.iter().enumerate() {
        if matches!(b.kind(), Kind::H2 | Kind::H3) {
            let mut j = k + 1;
            while j < bs.len() && j - k <= 3 && matches!(bs[j].kind(), Kind::P | Kind::Bullet) && clen(bs[j].text()) < 160
                && !is(&md::NOTE, bs[j].text()) {
                j += 1;
            }
            if j < bs.len() && j > k + 1 {
                let hit = match &bs[j] {
                    Block::Image(..) | Block::Chart(_) => true,
                    Block::Table(rows) => rows.len() <= 7,
                    _ => false,
                };
                if hit {
                    lead.extend(k + 1..j);
                }
            }
        }
    }
    let mut dup = HashSet::new();
    for (k, b) in bs.iter().enumerate() {
        if let (Block::Chart(spec), Some(Block::Table(rows))) = (b, bs.get(k + 1)) {
            let vals = spec.lines().find_map(|l| {
                let r = l.strip_prefix('값')?.trim_start();
                let r = r.strip_prefix(':').or_else(|| r.strip_prefix('：'))?.trim_start();
                (!r.is_empty()).then(|| r.split(',').map(|x| pystrip(x).to_string()).collect::<Vec<_>>())
            });
            if let Some(vals) = vals {
                if rows[0].len() == 2 && rows[1..].iter().map(|r| pystrip(&plain(&r[1])).to_string()).collect::<Vec<_>>() == vals {
                    dup.insert(k + 1);
                }
            }
        }
    }
    for (k, b) in bs.iter().enumerate() {
        if dup.contains(&k) {
            continue;
        }
        let nxt = bs.get(if dup.contains(&(k + 1)) { k + 2 } else { k + 1 });
        let nk = nxt.map_or(Kind::None, |b| b.kind());
        let before_obj = matches!(nk, Kind::Table | Kind::Image | Kind::Chart) || lead.contains(&k);
        let next_note = nxt.map_or(false, is_note);
        let kind = b.kind();
        if kind == Kind::PageBreak {
            o.pending_break = true;
            continue;
        }
        if o.pending_break && !o.ops.is_empty() && matches!(kind, Kind::H1 | Kind::H2 | Kind::H3 | Kind::P | Kind::Bullet | Kind::Number) {
            o.pending_break = false;
            if kind == Kind::H2 {
                o.chapter(b.text(), true)?;
                continue;
            }
            if matches!(kind, Kind::H3 | Kind::P | Kind::Bullet | Kind::Number) {
                o.add(json!({"op": "p", "text": "", "size": 2, "page_break_before": true}));
            }
        }
        match b {
            Block::H1(v) => {
                if is(&ANNEX_HEAD, &plain(v)) { o.annex(v) } else { o.part_head(v) }
            }
            Block::H2(v) => o.chapter(v, false)?,
            Block::H3(v) => {
                let pv = plain(v);
                o.entries.push((2, String::new(), pv.clone()));
                let rs: Vec<Value> = runs(&pv).into_iter().map(|mut r| { r["bold"] = json!(true); r }).collect();
                let main = o.t.main.clone();
                o.add(op(vec![("op", json!("p")), ("runs", json!(rs))], &style("h3"), vec![("color", json!(main))]));
            }
            Block::P(v) if is(&md::NOTE, v) => {
                o.add(op(vec![("op", json!("p")), ("runs", json!(note_runs(v)))], &style("note"), vec![("keep_with_next", json!(false))]));
            }
            Block::P(v) if is(&md::CAPTION, v) && before_obj => {
                o.add(op(vec![("op", json!("p")), ("runs", json!(runs(&plain(v))))], &style("caption"), vec![("keep_with_next", json!(true))]));
            }
            Block::P(v) => {
                o.add(op(vec![("op", json!("p")), ("runs", json!(runs(v)))], &body(),
                         vec![("keep_with_next", json!(before_obj && clen(v) < 160))]));
            }
            Block::Bullet(v) => {
                let main = o.t.main.clone();
                let mut rs = vec![json!({"text": "■", "color": main, "size": 8}), json!({"text": " "})];
                rs.extend(bullet_runs(v));
                let post = if lead.contains(&k) { vec![("keep_with_next", json!(true))] } else { vec![] };
                o.add(op(vec![("op", json!("p")), ("runs", json!(rs))], &style("bullet"), post));
            }
            Block::Number(v) => o.add(op(vec![("op", json!("p")), ("runs", json!(runs(v)))], &style("number"), vec![])),
            Block::Quote(v) => o.callout(&plain(v)),
            Block::Table(rows) => {
                o.data_table(rows, (nk == Kind::P && next_note) || matches!(nk, Kind::Image | Kind::Chart));
            }
            Block::Image(cap, path) => o.image(cap, path, nk == Kind::Table || next_note)?,
            Block::Chart(spec) => {
                if !o.skip_chart {
                    o.chart(spec, nk == Kind::Table || next_note)?;
                }
            }
            Block::Kpi(rows) => o.kpi(rows)?,
            Block::PageBreak => {}
        }
    }
    Ok(())
}

pub struct Settings {
    pub theme: Theme,
    pub cover: bool,
    pub toc: u8,
    pub org: Option<String>,
    pub date: Option<String>,
    pub subtitle: Option<String>,
}

pub struct Cli {
    pub theme: Option<String>,
    pub cover: Option<String>,
    pub toc: Option<String>,
}

fn on(v: Option<&str>) -> bool {
    match v {
        None => false,
        Some(s) => !s.is_empty() && !OFF.contains(&pystrip(s).to_lowercase().as_str()),
    }
}

pub fn settings(md_text: &str, cli: &Cli) -> Result<(String, Settings), String> {
    let (meta, md_text) = md::front_matter(md_text);
    let get = |k: &str, c: &Option<String>| -> Option<String> { c.clone().or_else(|| meta.get(k).cloned()) };
    let (cover, toc) = (get("cover", &cli.cover), get("toc", &cli.toc));
    let theme = theme_of(get("theme", &cli.theme).as_deref())?;
    let toc_n = if on(toc.as_deref()) { if pystrip(toc.as_deref().unwrap()) == "2" { 2 } else { 1 } } else { 0 };
    let nonempty = |k: &str| meta.get(k).cloned().filter(|s| !s.is_empty());
    Ok((md_text, Settings { theme, cover: on(cover.as_deref()), toc: toc_n, org: nonempty("org"), date: nonempty("date"),
                            subtitle: nonempty("subtitle") }))
}

fn split_title(mut bs: Vec<Block>) -> (Option<String>, Option<String>, Vec<Block>) {
    if !matches!(bs.first(), Some(Block::H1(_))) {
        return (None, None, bs);
    }
    let title = plain(bs.remove(0).text());
    let sub = match bs.first() {
        Some(Block::P(s)) if clen(s) < 80 => Some(s.clone()),
        _ => None,
    };
    if sub.is_some() {
        bs.remove(0);
    }
    (Some(title), sub, bs)
}

pub fn heads(bs: &[Block], depth: u8, dir: &str, w: f64) -> Result<Vec<Entry>, String> {
    let mut o = Ops::new(w, dir, navy());
    o.skip_chart = true;
    body_ops(&mut o, bs)?;
    Ok(o.entries.into_iter().filter(|e| e.0 <= depth).collect())
}

pub fn to_ops(md_text: &str, header: Option<&str>, dir: &str, cli: &Cli, numbers: Option<&[String]>, tight: bool) -> Result<Vec<Value>, String> {
    let (md_text, opts) = settings(md_text, cli)?;
    let (title, sub, bs) = split_title(md::blocks(&md_text)?);
    let w = BODY_W;
    let mut o = Ops::new(w, dir, opts.theme.clone());
    o.add(json!({"op": "page", "paper": "A4", "margins_mm": {"left": 20, "right": 20, "top": 15, "bottom": 15, "header": 10, "footer": 10}}));
    let front = opts.cover || opts.toc > 0;
    if opts.cover {
        let mut bottom: Vec<String> = [&opts.org, &opts.date].into_iter().flatten().cloned().collect();
        if bottom.is_empty() {
            if let Some(s) = &sub {
                bottom.push(plain(s));
            }
        }
        let label = opts.subtitle.clone().unwrap_or_else(|| "보고서".into());
        o.cover(title.as_deref().unwrap_or(""), &label, &bottom);
    }
    if opts.toc > 0 {
        let entries = heads(&bs, opts.toc, dir, w)?;
        o.contents(&entries, numbers, opts.cover);
    }
    let start = o.ops.len();
    let shown = title.as_deref().map_or(false, |t| !t.is_empty()) && !opts.cover;
    if front && (shown || !matches!(bs.first(), Some(Block::H1(_)))) {
        o.add(json!({"op": "p", "text": "", "size": 2, "page_break_before": true}));
    }
    if shown {
        o.title(title.as_deref().unwrap(), sub.as_deref(), false);
    }
    body_ops(&mut o, &bs)?;
    if front {
        let at = (start + 1).min(o.ops.len());
        o.ops.insert(at, json!({"op": "page_number_restart", "at": "end", "number": 1}));
    }
    if tight {
        tighten(&mut o.ops[start..]);
    }
    if opts.cover {
        o.add(json!({"op": "page_hide"}));
    }
    if let Some(h) = header.filter(|h| !h.is_empty()) {
        o.add(json!({"op": "header", "text": h, "align": "right"}));
    }
    o.add(json!({"op": "page_number", "pos": "bottom-center", "format": "digit", "side": "-"}));
    Ok(o.ops)
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().map_or(false, |x| x != 0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

pub fn tighten(ops: &mut [Value]) {
    for o in ops.iter_mut() {
        if o.get("op").and_then(|v| v.as_str()) != Some("p") {
            continue;
        }
        if let Some(ls) = o.get("line_spacing").and_then(|v| v.as_f64()) {
            if ls >= 150.0 {
                let nv = if o["line_spacing"].is_i64() { json!(o["line_spacing"].as_i64().unwrap() - 10) } else { json!(ls - 10.0) };
                o["line_spacing"] = nv;
            }
        }
        for k in ["before_pt", "after_pt"] {
            if truthy(o.get(k)) {
                let x = o[k].as_f64().unwrap();
                o[k] = json!(round1(x * 0.5));
            }
        }
    }
}
