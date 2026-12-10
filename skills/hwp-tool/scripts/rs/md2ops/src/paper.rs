use crate::md::{self, caps, is, plain, runs, Block};
use crate::plan::{cell, col_widths, fit_widths, PAD_MM};
use crate::report::{join_path, m, BODYF, HEADF, TABLEF};
use fancy_regex::Regex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::LazyLock;

const PAPER_W: f64 = 170.0;
const PAPER_GAP: f64 = 8.0;
const COL_W: f64 = (PAPER_W - PAPER_GAP) / 2.0;

static NOTE_DEF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^\[\^(\w+)\]:\s*(.+)$").unwrap());
static NOTE_REF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\^(\w+)\]").unwrap());
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]+)\]\([^)]+\)").unwrap());
static TAB_CAP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^<표\s*\d+>").unwrap());
static TAB_CAP2: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(<표\s*\d+>)\s*(.*)$").unwrap());
static NUM_LEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d+[.)]\s*").unwrap());

fn body() -> Map<String, Value> {
    m(vec![("font", json!(BODYF)), ("size", json!(10)), ("align", json!("justify")), ("line_spacing", json!(160)),
           ("indent_mm", json!(3.5)), ("word_wrap", json!("word"))])
}

fn with(mut a: Map<String, Value>, b: Vec<(&str, Value)>) -> Map<String, Value> {
    for (k, v) in b {
        a.insert(k.to_string(), v);
    }
    a
}

struct P {
    ops: Vec<Value>,
    n: i64,
    fig: i64,
    dir: String,
    notes: HashMap<String, String>,
}

impl P {
    fn table(&mut self, data: Value, widths: Vec<f64>, kw: Vec<(&str, Value)>) -> i64 {
        self.n += 1;
        let mut o = m(vec![("op", json!("table.create")), ("at", json!("end")), ("data", data), ("col_widths_mm", json!(widths)), ("inline", json!(true))]);
        for (k, v) in kw {
            o.insert(k.into(), v);
        }
        self.ops.push(Value::Object(o));
        self.n
    }

    fn para(&mut self, text: &str, style: Map<String, Value>, columns: Option<Value>) {
        let mut parts: Vec<String> = Vec::new();
        let mut pos = 0;
        for c in NOTE_REF.captures_iter(text) {
            let c = c.unwrap();
            let all = c.get(0).unwrap();
            parts.push(text[pos..all.start()].to_string());
            parts.push(c.get(1).unwrap().as_str().to_string());
            pos = all.end();
        }
        parts.push(text[pos..].to_string());
        let joined: String = parts.iter().step_by(2).cloned().collect();
        let mut o = m(vec![("op", json!("p")), ("runs", json!(runs(&joined)))]);
        o.extend(style);
        if let Some(c) = columns {
            o.insert("columns".into(), c);
        }
        self.ops.push(Value::Object(o));
        let mut done = String::new();
        let mut k = 1;
        while k < parts.len() {
            done += &parts[k - 1];
            let p = plain(&md::sub(&LINK, &done, |c| c.get(1).unwrap().as_str().to_string()));
            let ch: Vec<char> = p.chars().collect();
            let before: String = ch[ch.len().saturating_sub(14)..].iter().collect();
            if let Some(t) = self.notes.get(&parts[k]) {
                if !md::pystrip(&before).is_empty() {
                    self.ops.push(json!({"op": "footnote", "after": before, "nth": -1, "text": t, "font": BODYF, "size": 8.5}));
                }
            }
            k += 2;
        }
    }

    fn abstract_(&mut self, head: &str, text: &str, kw_label: &str, kw: Option<&String>) {
        let mut rows = vec![vec![head.to_string()], vec![text.to_string()]];
        let kw = kw.filter(|s| !s.is_empty());
        if let Some(k) = kw {
            rows.push(vec![format!("{kw_label}: {k}")]);
        }
        let t = self.table(json!(rows), vec![PAPER_W], vec![("font", json!(BODYF)), ("size", json!(9.5)), ("pad_pt", json!(1.5)),
                                                            ("word_wrap", json!("word")), ("table_align", json!("center"))]);
        let last = format!("A{}", rows.len());
        let all = format!("A1:{last}");
        self.ops.push(json!({"op": "table.border", "table": t, "cells": all, "line": "none", "sides": "all"}));
        self.ops.push(json!({"op": "table.border", "table": t, "cells": all, "line": "solid", "width": "0.4mm", "color": "#000000", "sides": "top,bottom"}));
        self.ops.push(json!({"op": "char", "table": t, "cells": "A1", "bold": true, "size": 10.5}));
        self.ops.push(json!({"op": "table.align", "table": t, "cells": "A1", "h": "center"}));
        self.ops.push(json!({"op": "para", "table": t, "cells": "A2", "align": "justify", "line_spacing": 150, "indent_mm": 3.5}));
        if kw.is_some() {
            self.ops.push(json!({"op": "char", "table": t, "cells": last, "font": TABLEF, "size": 9}));
        }
        self.ops.push(json!({"op": "p", "text": "", "size": 6}));
    }

    fn booktabs(&mut self, rows: &[Vec<String>], caption: Option<Value>, source: Option<String>) {
        let data: Vec<Vec<String>> = rows.iter().map(|r| r.iter().map(|c| plain(c)).collect()).collect();
        let (nr, nc) = (data.len(), data[0].len());
        let last = cell(nc - 1, nr - 1);
        let head = format!("A1:{}", cell(nc - 1, 0));
        if let Some(c) = caption {
            self.ops.push(json!({"op": "p", "runs": c, "font": TABLEF, "size": 9, "align": "center", "before_pt": 6, "after_pt": 3,
                                 "keep_with_next": true, "keep_lines": true, "word_wrap": "word"}));
        }
        let (low, nat) = col_widths(&data, 8.5, 0, PAD_MM);
        let widths = fit_widths(&low, &nat, COL_W);
        let t = self.table(json!(data), widths, vec![("font", json!(TABLEF)), ("size", json!(8.5)), ("align", json!("left")),
                                                    ("word_wrap", json!("word")), ("pad_pt", json!(1.2)), ("table_align", json!("center")),
                                                    ("inline", json!(false))]);
        let all = format!("A1:{last}");
        self.ops.push(json!({"op": "table.border", "table": t, "cells": all, "line": "none", "sides": "all"}));
        self.ops.push(json!({"op": "table.border", "table": t, "cells": all, "line": "solid", "width": "0.4mm", "color": "#000000", "sides": "top,bottom"}));
        self.ops.push(json!({"op": "table.border", "table": t, "cells": head, "line": "solid", "width": "0.12mm", "color": "#000000", "sides": "bottom"}));
        self.ops.push(json!({"op": "char", "table": t, "cells": head, "bold": true}));
        self.ops.push(json!({"op": "table.align", "table": t, "cells": head, "h": "center", "v": "middle"}));
        match source {
            Some(s) => self.ops.push(json!({"op": "p", "text": s, "font": TABLEF, "size": 8, "after_pt": 8, "word_wrap": "word"})),
            None => self.ops.push(json!({"op": "p", "text": "", "size": 6})),
        }
    }

    fn figure(&mut self, cap: &str, path: &str) -> Result<(), String> {
        let p = join_path(&self.dir, path)?;
        self.fig += 1;
        self.ops.push(json!({"op": "p", "text": "", "align": "center", "size": 4, "keep_with_next": true}));
        self.ops.push(json!({"op": "image", "at": "end", "path": p, "width_mm": COL_W - 1.0}));
        self.ops.push(json!({"op": "p", "runs": [{"text": format!("<그림 {}> ", self.fig), "bold": true}, {"text": cap}], "font": TABLEF,
                             "size": 9, "align": "center", "after_pt": 8, "word_wrap": "word", "keep_lines": true}));
        Ok(())
    }
}

pub fn to_paper_ops(md_text: &str, header: Option<&str>, dir: &str) -> Result<Vec<Value>, String> {
    let (meta, md_text) = md::front_matter(md_text);
    let mut notes = HashMap::new();
    let md_text = md::sub(&NOTE_DEF, &md_text, |c| {
        notes.insert(c.get(1).unwrap().as_str().to_string(), md::pystrip(c.get(2).unwrap().as_str()).to_string());
        String::new()
    });
    let mut o = P { ops: vec![], n: 0, fig: 0, dir: dir.into(), notes: HashMap::new() };
    o.notes = notes;
    o.ops.push(json!({"op": "page", "paper": "A4", "margins_mm": {"left": 20, "right": 20, "top": 20, "bottom": 18, "header": 10, "footer": 8},
                      "footnote_place": "merged"}));
    let mget = |k: &str| meta.get(k).cloned();
    o.ops.push(json!({"op": "p", "runs": [{"text": mget("title").unwrap_or_default()}], "font": HEADF, "size": 18, "align": "center",
                      "line_spacing": 140, "after_pt": 4, "word_wrap": "word"}));
    if let Some(t) = mget("title_en").filter(|s| !s.is_empty()) {
        o.ops.push(json!({"op": "p", "text": t, "font": TABLEF, "size": 10.5, "align": "center", "color": "#404040", "after_pt": 10, "word_wrap": "word"}));
    }
    if let Some(a) = mget("author").filter(|s| !s.is_empty()) {
        o.para(&a, m(vec![("font", json!(BODYF)), ("size", json!(10.5)), ("align", json!("center")), ("after_pt", json!(14))]), None);
    }
    if let Some(a) = mget("abstract").filter(|s| !s.is_empty()) {
        o.abstract_("요     약", &a, "주제어", meta.get("keywords"));
    }
    if let Some(a) = mget("abstract_en").filter(|s| !s.is_empty()) {
        o.abstract_("Abstract", &a, "Keywords", meta.get("keywords_en"));
    }
    let bs = md::blocks(&md_text)?;
    let (mut first, mut refs) = (true, false);
    let mut caption: Option<Value> = None;
    let mut i = 0;
    while i < bs.len() {
        let b = &bs[i];
        let nxt = bs.get(i + 1);
        let cols = if first { Some(json!({"count": 2, "gap_mm": PAPER_GAP})) } else { None };
        match b {
            Block::H1(v) | Block::H2(v) => {
                let pv = plain(v);
                let sq = pv.replace(' ', "");
                refs = sq == "참고문헌" || sq == "References";
                o.para(&pv, m(vec![("font", json!(BODYF)), ("size", json!(11.5)), ("bold", json!(true)),
                                   ("align", json!(if refs { "center" } else { "left" })), ("indent_mm", json!(0)),
                                   ("before_pt", json!(if first { 0 } else { 10 })), ("after_pt", json!(5)),
                                   ("keep_with_next", json!(true)), ("word_wrap", json!("word"))]), cols);
                first = false;
            }
            Block::H3(v) => {
                o.para(&plain(v), m(vec![("font", json!(BODYF)), ("size", json!(10)), ("bold", json!(true)), ("before_pt", json!(6)),
                                         ("after_pt", json!(3)), ("keep_with_next", json!(true)), ("word_wrap", json!("word"))]), cols);
                first = false;
            }
            Block::P(v) if is(&TAB_CAP, v) && matches!(nxt, Some(Block::Table(_))) => {
                let c = caps(&TAB_CAP2, v).ok_or("미지원: 표 제목 꼴")?;
                caption = Some(json!([{"text": format!("{} ", c.get(1).unwrap().as_str()), "bold": true},
                                      {"text": plain(c.get(2).unwrap().as_str())}]));
            }
            Block::Table(rows) => {
                let mut src = None;
                if let Some(Block::P(t)) = nxt {
                    if t.starts_with("자료") {
                        src = Some(plain(t));
                        i += 1;
                    }
                }
                o.booktabs(rows, caption.take(), src);
            }
            Block::Image(cap, path) => o.figure(cap, path)?,
            Block::Bullet(v) | Block::Number(v) if refs => {
                let t = if matches!(b, Block::Bullet(_)) { v.clone() } else { md::sub_first(&NUM_LEAD, v, "") };
                o.para(&t, m(vec![("font", json!(BODYF)), ("size", json!(9)), ("align", json!("left")), ("line_spacing", json!(140)),
                                  ("left_mm", json!(6)), ("indent_mm", json!(-6)), ("after_pt", json!(3)), ("word_wrap", json!("word"))]), cols);
                first = false;
            }
            Block::Bullet(v) => {
                o.para(&format!("· {v}"), with(body(), vec![("left_mm", json!(4)), ("indent_mm", json!(-3))]), cols);
                first = false;
            }
            Block::Number(v) => {
                o.para(v, with(body(), vec![("left_mm", json!(5)), ("indent_mm", json!(-4))]), cols);
                first = false;
            }
            Block::Quote(v) => {
                o.para(v, with(body(), vec![("size", json!(9.5)), ("left_mm", json!(5)), ("right_mm", json!(5)), ("indent_mm", json!(0))]), cols);
                first = false;
            }
            Block::Kpi(_) => return Err("미지원: 논문 꼴의 kpi".into()),
            Block::PageBreak => {
                o.para("", body(), cols);
                first = false;
            }
            Block::P(v) | Block::Chart(v) => {
                o.para(v, body(), cols);
                first = false;
            }
        }
        i += 1;
    }
    o.ops.push(json!({"op": "p", "text": "", "size": 2, "columns": {"count": 1, "gap_mm": 0}}));
    let h = header.filter(|s| !s.is_empty()).map(String::from)
        .or_else(|| mget("running").filter(|s| !s.is_empty()))
        .unwrap_or_else(|| mget("title").unwrap_or_default());
    o.ops.push(json!({"op": "header", "text": h, "align": "right"}));
    o.ops.push(json!({"op": "page_number", "pos": "bottom-center", "format": "digit"}));
    Ok(o.ops)
}
