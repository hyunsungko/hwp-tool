use crate::doc::*;
use crate::dom::Id;
use crate::val::*;
use serde_json::{Map, Value};

const K: char = '\u{ce78}';
const CHAR_KEYS: [&str; 12] = ["font", "size", "color", "bold", "italic", "underline", "strike", "shade", "spacing", "ratio", "superscript", "subscript"];
const PARA_KEYS: [&str; 12] = ["align", "left_mm", "right_mm", "indent_mm", "before_pt", "after_pt", "line_spacing", "page_break_before", "keep_with_next", "keep_lines", "widow_orphan", "word_wrap"];
const POINT: [&str; 7] = ["at", "after", "before", "nth", "para_end", "table", "cell"];
const TARGET: [&str; 7] = ["find", "nth", "para", "table", "cells", "cell", "all"];

fn allowed(op: &str) -> Option<Vec<&'static str>> {
    let mut v: Vec<&'static str> = vec!["op"];
    match op {
        "page" => v.extend(["paper", "width_mm", "height_mm", "landscape", "margins_mm", "footnote_place"]),
        "p" => {
            v.extend(["style", "text", "runs", "tabs", "tab_right", "columns"]);
            v.extend(CHAR_KEYS);
            v.extend(PARA_KEYS);
        }
        "table.create" => {
            v.extend(["data", "rows", "cols", "col_widths_mm", "out_margin_mm", "cell_margin_mm", "cell_margin_v_mm", "align", "pad_pt", "cell_line_spacing", "word_wrap", "header", "header_rows", "header_fill", "inline", "table_align", "split", "keep_with_next", "page_break"]);
            v.extend(CHAR_KEYS);
            v.extend(POINT);
        }
        "table.border" => v.extend(["table", "cells", "line", "width", "color", "sides"]),
        "table.fill" => v.extend(["table", "cells", "color"]),
        "table.align" => v.extend(["table", "cells", "h", "v"]),
        "table.merge" => v.extend(["table", "cells"]),
        "table.split" => v.extend(["table", "cell", "rows", "cols"]),
        "merge" => v.extend(["file", "break"]),
        "char" => {
            v.extend(TARGET);
            v.extend(CHAR_KEYS);
            v.push("regex");
        }
        "para" => {
            v.extend(TARGET);
            v.extend(PARA_KEYS);
            v.extend(["regex", "tabs", "tab_right"]);
        }
        "image" => {
            v.extend(["path", "width_mm", "height_mm", "float", "over", "dx_mm", "dy_mm"]);
            v.extend(POINT);
        }
        "page_number" => v.extend(["pos", "format", "side"]),
        "page_hide" => v.extend(["header", "footer", "master", "border", "fill", "page_number", "at", "after", "before", "para_end", "nth"]),
        "page_number_restart" => {
            v.push("number");
            v.extend(POINT);
        }
        "header" | "footer" => v.extend(["text", "page", "align"]),
        "replace" => v.extend(["find", "to", "regex", "scope", "match_case"]),
        "table.cell_text" => v.extend(["table", "cell", "text"]),
        "delete" => {
            v.extend(TARGET);
            v.push("regex");
        }
        "page_break" => v.extend(POINT),
        "fill" => v.push("fields"),
        "list" => {
            v.extend(["type", "regex"]);
            v.extend(TARGET);
        }
        "field" => {
            v.extend(["name", "help", "text"]);
            v.extend(POINT);
        }
        "style" => {
            v.push("name");
            v.extend(TARGET);
            v.push("regex");
        }
        "text" => {
            v.push("text");
            v.extend(POINT);
        }
        "footnote" | "endnote" => {
            v.push("text");
            v.extend(POINT);
            v.extend(CHAR_KEYS);
            v.extend(PARA_KEYS);
        }
        "table.insert_row" | "table.insert_col" => v.extend(["table", "cell", "where", "count"]),
        "table.delete_row" | "table.delete_col" => v.extend(["table", "cell"]),
        _ => return None,
    }
    Some(v)
}

pub fn parse_all(list: &[Value]) -> R<Vec<(String, Map<String, Value>)>> {
    let mut out = vec![];
    for o in list {
        let m = o.as_object().ok_or("op가 사전이 아님")?;
        let name = m.get("op").and_then(|x| x.as_str()).ok_or("op 이름 없음")?.to_string();
        let norm = name.replace('-', "_");
        let keys = allowed(&norm).ok_or_else(|| format!("미지원: {name}"))?;
        for k in m.keys() {
            if !keys.contains(&k.as_str()) {
                return Err(format!("미지원: {name} 의 키 {k}"));
            }
        }
        if norm == "replace" {
            if !m.get("find").map(|x| x.is_string()).unwrap_or(false) || !m.get("to").map(|x| x.is_string()).unwrap_or(true) {
                return Err("미지원: replace find·to 형식".into());
            }
            match m.get("scope") {
                None | Some(Value::Null) => {}
                Some(Value::Object(sc)) => {
                    for (k, v) in sc {
                        let ok = match k.as_str() {
                            "after" | "before" => v.is_string(),
                            "table" | "para" => true,
                            _ => false,
                        };
                        if !ok {
                            return Err(format!("미지원: replace scope {k}"));
                        }
                    }
                }
                Some(_) => return Err("미지원: replace scope 형식".into()),
            }
        }
        if norm.starts_with("table.insert_") || norm.starts_with("table.delete_") {
            if !m.get("cell").map(|x| x.is_string()).unwrap_or(true) {
                return Err(format!("미지원: {name} cell 형식"));
            }
        }
        if norm == "fill" {
            let f = m.get("fields").and_then(|x| x.as_object()).ok_or("미지원: fill fields 형식")?;
            if f.values().any(|v| v.is_array() || v.is_object()) {
                return Err("미지원: fill 값 형식".into());
            }
        }
        if norm == "style" && !m.get("name").map(|x| x.is_string()).unwrap_or(false) {
            return Err("미지원: style name 형식".into());
        }
        if norm == "table.cell_text" && !m.get("cell").map(|x| x.is_string()).unwrap_or(false) {
            return Err("미지원: table.cell_text cell 형식".into());
        }
        if norm == "image" && !m.get("path").map(|x| x.is_string()).unwrap_or(false) {
            return Err("미지원: image path".into());
        }
        if norm == "p" {
            match m.get("columns") {
                Some(Value::Array(_)) | Some(Value::String(_)) => return Err("미지원: p columns 형식".into()),
                Some(Value::Object(c)) if c.values().any(|v| v.is_array() || v.is_object() || v.is_string()) => return Err("미지원: p columns 값 형식".into()),
                _ => {}
            }
            if let Some(Value::Array(rs)) = m.get("runs") {
                for r in rs {
                    let r = r.as_object().ok_or("미지원: runs 항목")?;
                    for k in r.keys() {
                        if k != "text" && !CHAR_KEYS.contains(&k.as_str()) {
                            return Err(format!("미지원: runs 의 키 {k}"));
                        }
                    }
                }
            }
        }
        out.push((name, m.clone()));
    }
    Ok(out)
}

fn pick(o: &Map<String, Value>, keys: &[&str]) -> Map<String, Value> {
    keys.iter().filter_map(|k| o.get(*k).map(|v| (k.to_string(), v.clone()))).collect()
}

fn cell_name(c: i64, r: i64) -> String {
    let mut s = String::new();
    let mut c = c + 1;
    while c > 0 {
        let k = (c - 1) % 26;
        c = (c - 1) / 26;
        s.insert(0, (65 + k as u8) as char);
    }
    format!("{s}{}", r + 1)
}

fn addr(a: &str) -> R<(i64, i64)> {
    let s = a.trim();
    let letters: String = s.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    let digits = &s[letters.len()..];
    if letters.is_empty() || digits.is_empty() || !digits.chars().all(|c| c.is_ascii_digit()) {
        return Err(format!("셀 주소 형식: {a}"));
    }
    let mut col = 0i64;
    for ch in letters.to_uppercase().chars() {
        col = col * 26 + ch as i64 - 64;
    }
    Ok((col - 1, digits.parse::<i64>().map_err(|_| "주소")? - 1))
}

#[derive(Clone)]
struct Cell {
    tc: Id,
    c: i64,
    r: i64,
    cs: i64,
    rs: i64,
    w: i64,
    h: i64,
}

struct Table {
    el: Id,
    rows: i64,
    cols: i64,
    cells: Vec<Cell>,
}

fn gi(d: &Doc, id: Option<Id>, k: &str) -> R<i64> {
    let id = id.ok_or_else(|| format!("{k} 요소 없음"))?;
    d.dom.get(id, k).ok_or_else(|| format!("{k} 없음"))?.parse::<i64>().map_err(|_| format!("{k} 값"))
}

impl Table {
    fn load(d: &Doc, el: Id) -> R<Table> {
        let mut t = Table { el, rows: 0, cols: 0, cells: vec![] };
        t.reload(d)?;
        Ok(t)
    }

    fn reload(&mut self, d: &Doc) -> R<()> {
        self.rows = gi(d, Some(self.el), "rowCnt")?;
        self.cols = gi(d, Some(self.el), "colCnt")?;
        self.cells.clear();
        for tr in d.dom.findall(self.el, "hp:tr") {
            for tc in d.dom.findall(tr, "hp:tc") {
                let a = d.dom.find(tc, "hp:cellAddr");
                let s = d.dom.find(tc, "hp:cellSpan");
                let z = d.dom.find(tc, "hp:cellSz");
                self.cells.push(Cell { tc, c: gi(d, a, "colAddr")?, r: gi(d, a, "rowAddr")?, cs: gi(d, s, "colSpan")?, rs: gi(d, s, "rowSpan")?, w: gi(d, z, "width")?, h: gi(d, z, "height")? });
            }
        }
        Ok(())
    }

    fn block(&self, rng: &str) -> R<(Vec<usize>, (i64, i64, i64, i64))> {
        let up = rng.to_uppercase();
        let (a, b) = match up.split_once(':') {
            Some((a, b)) => (a.to_string(), if b.is_empty() { a.to_string() } else { b.to_string() }),
            None => (up.clone(), up.clone()),
        };
        let (c1, r1) = addr(&a)?;
        let (c2, r2) = addr(&b)?;
        let (c1, c2, r1, r2) = (c1.min(c2), c1.max(c2), r1.min(r2), r1.max(r2));
        let out = (0..self.cells.len()).filter(|&i| {
            let x = &self.cells[i];
            c1 <= x.c && x.c <= c2 && r1 <= x.r && x.r <= r2
        });
        Ok((out.collect(), (c1, r1, c2, r2)))
    }

    fn col_width(&self, d: &Doc, c: i64) -> R<i64> {
        for x in &self.cells {
            if x.c == c && x.cs == 1 {
                return Ok(x.w);
            }
        }
        Ok(gi(d, d.dom.find(self.el, "hp:sz"), "width")?.div_euclid(self.cols.max(1)))
    }

    fn at(&self, name: &str) -> R<usize> {
        let (c, r) = addr(name)?;
        if let Some(i) = self.cells.iter().position(|x| x.c == c && x.r == r) {
            return Ok(i);
        }
        if let Some(x) = self.cells.iter().find(|x| x.c <= c && c < x.c + x.cs && x.r <= r && r < x.r + x.rs) {
            return Err(format!("칸 {name}은 합친 칸 {}에 들어 있습니다. 그 주소를 쓰세요.", cell_name(x.c, x.r)));
        }
        Err(format!("칸 {name}이 없습니다(표 {}열×{}행)", self.cols, self.rows))
    }

    fn new_cell(&self, d: &mut Doc, like: usize, c: i64, r: i64, w: i64, h: i64) -> R<Cell> {
        let tc = d.dom.deepcopy(self.cells[like].tc);
        let sub = d.dom.find(tc, "hp:subList").ok_or("subList")?;
        let ps = d.dom.findall(sub, "hp:p");
        for &extra in ps.iter().skip(1) {
            d.dom.detach(extra);
        }
        let p = *ps.first().ok_or("문단 없음")?;
        let ra = match d.dom.find(p, "hp:run") { Some(run) => d.dom.n[run].attrs.clone(), None => ra0("0") };
        implode(&mut d.dom, p, vec![Item::empty(&ra)]);
        Ok(Cell { tc, c, r, cs: 1, rs: 1, w, h })
    }

    fn match_edge(&self, d: &mut Doc, cell_tc: Id, like: usize, src: &str, sides: &[&str]) -> R<()> {
        let want = d.dom.get(self.cells[like].tc, "borderFillIDRef").map(|x| x.to_string());
        let l = d.reflist("borderFills")?;
        let bf = d.dom.n[l].children.iter().copied().find(|&b| want.is_some() && d.dom.get(b, "id").map(|x| x.to_string()) == want);
        let e = match bf.and_then(|b| d.dom.find(b, &format!("hh:{src}Border"))) {
            Some(e) => e,
            None => return Ok(()),
        };
        let g = |k: &str| d.dom.get(e, k).map(|x| x.to_string()).ok_or_else(|| format!("미지원: 테두리 {k} 없음"));
        let edge = (g("type")?, g("width")?, g("color")?);
        let edges: Vec<(String, (String, String, String))> = sides.iter().map(|s| (s.to_string(), edge.clone())).collect();
        let base = d.dom.get(cell_tc, "borderFillIDRef").ok_or("미지원: borderFillIDRef 없음")?.to_string();
        let nb = d.borderfill(&base, None, &edges)?;
        d.dom.set(cell_tc, "borderFillIDRef", &nb);
        Ok(())
    }

    fn insert_row(&mut self, d: &mut Doc, name: &str, below: bool, count: i64) -> R<()> {
        let x = self.at(name)?;
        let at_row = if below { self.cells[x].r + self.cells[x].rs } else { self.cells[x].r };
        for _ in 0..count {
            let h = self.row_height((at_row - if below { 1 } else { 0 }).min(self.rows - 1));
            for y in self.cells.iter_mut() {
                if y.r >= at_row {
                    y.r += 1;
                }
            }
            let mut newcells: Vec<Cell> = vec![];
            let mut c = 0;
            while c < self.cols {
                if let Some(sp) = self.cells.iter().position(|y| y.c <= c && c < y.c + y.cs && y.r < at_row && at_row < y.r + y.rs) {
                    self.cells[sp].rs += 1;
                    c += self.cells[sp].cs;
                    continue;
                }
                let above: Vec<usize> = (0..self.cells.len()).filter(|&i| { let y = &self.cells[i]; y.c <= c && c < y.c + y.cs && y.r + y.rs == at_row }).collect();
                let under: Vec<usize> = (0..self.cells.len()).filter(|&i| { let y = &self.cells[i]; y.c <= c && c < y.c + y.cs && y.r == at_row + 1 }).collect();
                let pick = if below { if !above.is_empty() { above } else { under } } else if !under.is_empty() { under } else { above };
                let like = pick.first().copied().unwrap_or(0);
                let w = self.col_width(d, c)?;
                let nc = self.new_cell(d, like, c, at_row, w, h)?;
                let tc = nc.tc;
                newcells.push(nc);
                let l = self.cells[like].clone();
                if l.r + l.rs == at_row {
                    self.match_edge(d, tc, like, "bottom", &["top", "bottom"])?;
                } else if l.r == at_row + 1 {
                    self.match_edge(d, tc, like, "top", &["top", "bottom"])?;
                }
                c += 1;
            }
            self.cells.extend(newcells);
            self.rows += 1;
        }
        self.write_back(d)
    }

    fn insert_col(&mut self, d: &mut Doc, name: &str, right: bool, count: i64) -> R<()> {
        let x = self.at(name)?;
        let at_col = if right { self.cells[x].c + self.cells[x].cs } else { self.cells[x].c };
        for _ in 0..count {
            let w = self.col_width(d, (at_col - if right { 1 } else { 0 }).min(self.cols - 1))?;
            for y in self.cells.iter_mut() {
                if y.c >= at_col {
                    y.c += 1;
                }
            }
            let mut newcells: Vec<Cell> = vec![];
            let mut r = 0;
            while r < self.rows {
                if let Some(sp) = self.cells.iter().position(|y| y.r <= r && r < y.r + y.rs && y.c < at_col && at_col < y.c + y.cs) {
                    self.cells[sp].cs += 1;
                    self.cells[sp].w += w;
                    r += self.cells[sp].rs;
                    continue;
                }
                let left: Vec<usize> = (0..self.cells.len()).filter(|&i| { let y = &self.cells[i]; y.r <= r && r < y.r + y.rs && y.c + y.cs == at_col }).collect();
                let rt: Vec<usize> = (0..self.cells.len()).filter(|&i| { let y = &self.cells[i]; y.r <= r && r < y.r + y.rs && y.c == at_col + 1 }).collect();
                let pick = if right { if !left.is_empty() { left } else { rt } } else if !rt.is_empty() { rt } else { left };
                let like = pick.first().copied().unwrap_or(0);
                let l = self.cells[like].clone();
                let rs = (if l.r == r { l.rs } else { 1 }).min(self.rows - r);
                let h = if rs > 1 { l.h } else { self.row_height(r) };
                let mut nc = self.new_cell(d, like, at_col, r, w, h)?;
                nc.rs = rs;
                newcells.push(nc);
                if l.c + l.cs == at_col {
                    self.match_edge(d, l.tc, like, "left", &["right"])?;
                } else if l.c == at_col + 1 {
                    self.match_edge(d, l.tc, like, "right", &["left"])?;
                }
                r += rs;
            }
            self.cells.extend(newcells);
            self.cols += 1;
        }
        self.write_back(d)
    }

    fn delete_rc(&mut self, d: &mut Doc, name: &str, row: bool) -> R<()> {
        let x = self.at(name)?;
        let pos = |y: &Cell| if row { (y.r, y.rs, y.c) } else { (y.c, y.cs, y.r) };
        let k = pos(&self.cells[x]).0;
        let size = if row { self.row_height(k) } else { self.col_width(d, k)? };
        let mut first: Option<usize> = None;
        for i in 0..self.cells.len() {
            let (a, _, b) = pos(&self.cells[i]);
            if a == k && first.map(|f| b < pos(&self.cells[f]).2).unwrap_or(true) {
                first = Some(i);
            }
        }
        if let Some(f) = first {
            let (s1, s2) = if row { ("bottom", "top") } else { ("right", "left") };
            let mut nbs: Vec<(usize, &str)> = (0..self.cells.len()).filter(|&i| { let (a, n, _) = pos(&self.cells[i]); a + n == k }).map(|i| (i, s1)).collect();
            if nbs.is_empty() {
                nbs = (0..self.cells.len()).filter(|&i| pos(&self.cells[i]).0 == k + 1).map(|i| (i, s2)).collect();
            }
            let src = if row { "top" } else { "left" };
            for (i, side) in nbs {
                let tc = self.cells[i].tc;
                self.match_edge(d, tc, f, src, &[side])?;
            }
        }
        let floor = if row { 282 } else { 100 };
        let mut keep = vec![];
        for mut y in std::mem::take(&mut self.cells) {
            let (a, n, _) = pos(&y);
            let shrink = |y: &mut Cell| if row { y.rs -= 1; y.h = (y.h - size).max(floor); } else { y.cs -= 1; y.w = (y.w - size).max(floor); };
            if a == k {
                if n > 1 {
                    shrink(&mut y);
                    keep.push(y);
                }
                continue;
            }
            if a < k && k < a + n {
                shrink(&mut y);
            }
            keep.push(y);
        }
        for y in keep.iter_mut() {
            if row && y.r > k {
                y.r -= 1;
            }
            if !row && y.c > k {
                y.c -= 1;
            }
        }
        self.cells = keep;
        if row {
            self.rows -= 1;
            if self.rows < 1 {
                return Err("마지막 줄은 지울 수 없습니다(표를 지우려면 delete)".into());
            }
        } else {
            self.cols -= 1;
            if self.cols < 1 {
                return Err("마지막 칸은 지울 수 없습니다".into());
            }
        }
        self.collapse();
        self.write_back(d)
    }

    fn collapse(&mut self) {
        for r in (1..self.rows).rev() {
            if !self.cells.iter().any(|y| y.r == r) {
                for y in self.cells.iter_mut() {
                    if y.r < r && r < y.r + y.rs {
                        y.rs -= 1;
                    } else if y.r > r {
                        y.r -= 1;
                    }
                }
                self.rows -= 1;
            }
        }
        for c in (1..self.cols).rev() {
            if !self.cells.iter().any(|y| y.c == c) {
                for y in self.cells.iter_mut() {
                    if y.c < c && c < y.c + y.cs {
                        y.cs -= 1;
                    } else if y.c > c {
                        y.c -= 1;
                    }
                }
                self.cols -= 1;
            }
        }
    }

    fn row_height(&self, r: i64) -> i64 {
        for x in &self.cells {
            if x.r == r && x.rs == 1 {
                return x.h;
            }
        }
        282
    }

    fn write_back(&mut self, d: &mut Doc) -> R<()> {
        for tr in d.dom.findall(self.el, "hp:tr") {
            d.dom.detach(tr);
        }
        let mut rows: Vec<Vec<Id>> = vec![vec![]; self.rows.max(0) as usize];
        let mut order: Vec<usize> = (0..self.cells.len()).collect();
        order.sort_by_key(|&i| (self.cells[i].r, self.cells[i].c));
        for i in order {
            let x = self.cells[i].clone();
            let tc = x.tc;
            let a = d.dom.find(tc, "hp:cellAddr").ok_or("cellAddr")?;
            d.dom.set(a, "colAddr", &x.c.to_string());
            d.dom.set(a, "rowAddr", &x.r.to_string());
            let s = d.dom.find(tc, "hp:cellSpan").ok_or("cellSpan")?;
            d.dom.set(s, "colSpan", &x.cs.to_string());
            d.dom.set(s, "rowSpan", &x.rs.to_string());
            let z = d.dom.find(tc, "hp:cellSz").ok_or("cellSz")?;
            d.dom.set(z, "width", &x.w.to_string());
            d.dom.set(z, "height", &x.h.to_string());
            rows.get_mut(x.r as usize).ok_or("행 범위")?.push(tc);
        }
        let pos = match d.dom.find(self.el, "hp:inMargin") {
            Some(im) => d.dom.index_of(self.el, im) + 1,
            None => d.dom.n[self.el].children.len(),
        };
        for (i, tcs) in rows.into_iter().enumerate() {
            let tr = d.dom.new_el("hp:tr", &[]);
            for tc in tcs {
                d.dom.append(tr, tc);
            }
            d.dom.insert(self.el, pos + i, tr);
        }
        d.dom.set(self.el, "rowCnt", &self.rows.to_string());
        d.dom.set(self.el, "colCnt", &self.cols.to_string());
        let sz = d.dom.find(self.el, "hp:sz").ok_or("sz")?;
        let mut w = 0;
        for c in 0..self.cols {
            w += self.col_width(d, c)?;
        }
        let h: i64 = (0..self.rows).map(|r| self.row_height(r)).sum();
        d.dom.set(sz, "width", &w.to_string());
        d.dom.set(sz, "height", &h.to_string());
        for p in d.dom.iter_tag(self.el, "hp:p") {
            for ls in d.dom.findall(p, "hp:linesegarray") {
                d.dom.detach(ls);
            }
        }
        let op = d.owner_para(self.el);
        d.touch(op);
        self.reload(d)
    }

    fn split(&mut self, d: &mut Doc, rf: &str, rows: i64, cols: i64) -> R<()> {
        let xi = self.at(rf)?;
        let (xc, xr) = (self.cells[xi].c, self.cells[xi].r);
        if rows != 1 && cols != 1 {
            self.split(d, rf, 1, cols)?;
            for k in 0..cols {
                self.split(d, &cell_name(xc + k, xr), rows, 1)?;
            }
            return Ok(());
        }
        if cols > 1 {
            let extra = (cols - self.cells[xi].cs).max(0);
            if extra > 0 {
                let at = xc + self.cells[xi].cs;
                for (j, y) in self.cells.iter_mut().enumerate() {
                    if j == xi {
                        continue;
                    }
                    if y.c < at && at <= y.c + y.cs {
                        y.cs += extra;
                    } else if y.c >= at {
                        y.c += extra;
                    }
                }
                self.cols += extra;
            }
            let (total, n) = (self.cells[xi].w, cols);
            let base_cs = self.cells[xi].cs + extra;
            let spans: Vec<i64> = (0..n).map(|k| base_cs.div_euclid(n) + if k < base_cs.rem_euclid(n) { 1 } else { 0 }).collect();
            self.cells[xi].cs = spans[0];
            self.cells[xi].w = total.div_euclid(n);
            let mut c = xc + spans[0];
            for k in 1..n as usize {
                let (h, rs) = (self.cells[xi].h, self.cells[xi].rs);
                let mut y = self.new_cell(d, xi, c, xr, total.div_euclid(n), h)?;
                y.cs = spans[k];
                y.rs = rs;
                self.cells.push(y);
                c += spans[k];
            }
        } else if rows > 1 {
            let extra = (rows - self.cells[xi].rs).max(0);
            if extra > 0 {
                let at = xr + self.cells[xi].rs;
                for (j, y) in self.cells.iter_mut().enumerate() {
                    if j == xi {
                        continue;
                    }
                    if y.r < at && y.r + y.rs >= at {
                        y.rs += extra;
                    } else if y.r >= at {
                        y.r += extra;
                    }
                }
                self.rows += extra;
            }
            let (total, n) = (self.cells[xi].h, rows);
            let base_rs = self.cells[xi].rs + extra;
            let spans: Vec<i64> = (0..n).map(|k| base_rs.div_euclid(n) + if k < base_rs.rem_euclid(n) { 1 } else { 0 }).collect();
            let h = total.div_euclid(n).max(282);
            self.cells[xi].rs = spans[0];
            self.cells[xi].h = h;
            let mut r = xr + spans[0];
            for k in 1..n as usize {
                let (w, cs) = (self.cells[xi].w, self.cells[xi].cs);
                let mut y = self.new_cell(d, xi, xc, r, w, h)?;
                y.rs = spans[k];
                y.cs = cs;
                self.cells.push(y);
                r += spans[k];
            }
        }
        self.write_back(d)
    }

    fn merge(&mut self, d: &mut Doc, rng: &str) -> R<()> {
        let (sel, (c1, r1, c2, r2)) = self.block(rng)?;
        for y in &self.cells {
            let inside = c1 <= y.c && y.c <= c2 && r1 <= y.r && y.r <= r2;
            let ends_out = y.c + y.cs - 1 > c2 || y.r + y.rs - 1 > r2;
            let crosses_in = !inside && y.c <= c2 && y.c + y.cs - 1 >= c1 && y.r <= r2 && y.r + y.rs - 1 >= r1;
            if (inside && ends_out) || crosses_in {
                return Err(format!("{rng} 밖으로 걸친 합친 {K}이 있어 합칠 수 없습니다"));
            }
        }
        let anchor = sel.iter().copied().find(|&i| self.cells[i].c == c1 && self.cells[i].r == r1).ok_or_else(|| format!("{rng}의 왼쪽 위 {K}이 없습니다"))?;
        let atc = self.cells[anchor].tc;
        let sub = d.dom.find(atc, "hp:subList").ok_or("subList")?;
        let mut ord = sel.clone();
        ord.sort_by_key(|&i| (self.cells[i].r, self.cells[i].c));
        let mut remove = vec![];
        for i in ord {
            if i == anchor {
                continue;
            }
            let ysub = d.dom.find(self.cells[i].tc, "hp:subList").ok_or("subList")?;
            for p in d.dom.findall(ysub, "hp:p") {
                let t: String = para_text(&mut d.dom, p).into_iter().collect();
                if !py_strip_empty(&t) {
                    d.dom.append(sub, p);
                }
            }
            remove.push(self.cells[i].tc);
        }
        self.cells.retain(|c| !remove.contains(&c.tc));
        let ai = self.cells.iter().position(|c| c.tc == atc).unwrap();
        let mut w = 0;
        for c in c1..=c2 {
            w += self.col_width(d, c)?;
        }
        let h: i64 = (r1..=r2).map(|r| self.row_height(r)).sum();
        let a = &mut self.cells[ai];
        a.w = w;
        a.h = h;
        a.cs = c2 - c1 + 1;
        a.rs = r2 - r1 + 1;
        self.write_back(d)
    }

    fn fill(&mut self, d: &mut Doc, rng: &str, color: Option<&Value>) -> R<()> {
        let (sel, _) = self.block(rng)?;
        let f = match color {
            Some(v) if truthy(v) => Some(hexcolor(v)?),
            _ => None,
        };
        for i in sel {
            let tc = self.cells[i].tc;
            let b = d.dom.get(tc, "borderFillIDRef").unwrap_or("").to_string();
            let n = d.borderfill(&b, Some(f.clone()), &[])?;
            d.dom.set(tc, "borderFillIDRef", &n);
        }
        let op = d.owner_para(self.el);
        d.touch(op);
        Ok(())
    }

    fn border(&mut self, d: &mut Doc, rng: &str, line: &str, width: &str, color: &str, sides: &str) -> R<()> {
        let (sel, _) = self.block(rng)?;
        let w = {
            let s = match width.strip_suffix("mm") {
                Some(x) => x.trim_end(),
                None => width,
            };
            format!("{} mm", s.trim())
        };
        let lt = match line {
            "solid" => "SOLID",
            "dash" => "DASH",
            "dot" => "DOT",
            "double" => "DOUBLE_SLIM",
            "none" => "NONE",
            _ => "SOLID",
        };
        let e = (lt.to_string(), w, color.to_string());
        let pick: Vec<String> = match sides {
            "all" => ["left", "right", "top", "bottom", "horz", "vert"].iter().map(|s| s.to_string()).collect(),
            "outside" => ["left", "right", "top", "bottom"].iter().map(|s| s.to_string()).collect(),
            "inside" => ["horz", "vert"].iter().map(|s| s.to_string()).collect(),
            _ => sides.split(',').map(|s| s.trim().to_string()).collect(),
        };
        let has = |s: &str| pick.iter().any(|x| x == s);
        let mut owner = std::collections::HashMap::new();
        for (i, y) in self.cells.iter().enumerate() {
            for c in y.c..y.c + y.cs {
                for r in y.r..y.r + y.rs {
                    owner.insert((c, r), i);
                }
            }
        }
        let face = |s: &str| match s {
            "left" => "right",
            "right" => "left",
            "top" => "bottom",
            _ => "top",
        };
        let mut edits: Vec<(usize, Vec<String>)> = vec![];
        let mut put = |i: usize, side: &str| {
            if let Some(x) = edits.iter_mut().find(|x| x.0 == i) {
                if !x.1.iter().any(|s| s == side) {
                    x.1.push(side.to_string());
                }
            } else {
                edits.push((i, vec![side.to_string()]));
            }
        };
        for &yi in &sel {
            let y = self.cells[yi].clone();
            let (c2, r2) = (y.c + y.cs - 1, y.r + y.rs - 1);
            let segs: [(&str, Vec<(i64, i64)>); 4] = [
                ("left", (y.r..=r2).map(|r| (y.c - 1, r)).collect()),
                ("right", (y.r..=r2).map(|r| (c2 + 1, r)).collect()),
                ("top", (y.c..=c2).map(|c| (c, y.r - 1)).collect()),
                ("bottom", (y.c..=c2).map(|c| (c, r2 + 1)).collect()),
            ];
            for (side, cs) in segs.iter() {
                let inner_kind = if *side == "left" || *side == "right" { "vert" } else { "horz" };
                let nbs: Vec<Option<usize>> = cs.iter().map(|k| owner.get(k).copied()).collect();
                let inner: Vec<bool> = nbs.iter().map(|n| n.map(|i| sel.contains(&i)).unwrap_or(false)).collect();
                let anyi = inner.iter().any(|&x| x);
                let alli = inner.iter().all(|&x| x);
                let mixed = anyi && !alli;
                if (inner.iter().all(|&x| !x) && has(side)) || (alli && has(inner_kind)) || (mixed && has(side) && has(inner_kind)) {
                    put(yi, side);
                }
                if has(side) {
                    for (n, i) in nbs.iter().zip(inner.iter()) {
                        if let (Some(n), false) = (n, i) {
                            put(*n, face(side));
                        }
                    }
                }
            }
        }
        for (i, sides) in edits {
            let tc = self.cells[i].tc;
            let b = d.dom.get(tc, "borderFillIDRef").unwrap_or("").to_string();
            let edges: Vec<_> = sides.into_iter().map(|s| (s, e.clone())).collect();
            let n = d.borderfill(&b, None, &edges)?;
            d.dom.set(tc, "borderFillIDRef", &n);
        }
        let op = d.owner_para(self.el);
        d.touch(op);
        Ok(())
    }

    fn align(&mut self, d: &mut Doc, rng: &str, h: Option<&str>, v: Option<&str>) -> R<()> {
        let (sel, _) = self.block(rng)?;
        for i in sel {
            let sub = d.dom.find(self.cells[i].tc, "hp:subList").ok_or("subList")?;
            if let Some(v) = v.filter(|x| !x.is_empty()) {
                let va = match v {
                    "top" => "TOP",
                    "middle" => "CENTER",
                    "bottom" => "BOTTOM",
                    _ => return Err(format!("세로 정렬 값 {v}")),
                };
                d.dom.set(sub, "vertAlign", va);
            }
            if let Some(h) = h.filter(|x| !x.is_empty()) {
                for p in d.dom.findall(sub, "hp:p") {
                    let mut m = Map::new();
                    m.insert("align".into(), Value::String(h.to_string()));
                    let base = d.dom.get(p, "paraPrIDRef").unwrap_or("").to_string();
                    let n = d.parapr(&base, &m)?;
                    d.dom.set(p, "paraPrIDRef", &n);
                    d.touch(Some(p));
                }
            }
        }
        let op = d.owner_para(self.el);
        d.touch(op);
        Ok(())
    }
}

fn table_of(d: &Doc, n: &Value) -> R<Table> {
    let tb = d.tables();
    let k = py_int(n)?;
    if k < 1 || k as usize > tb.len() {
        return Err(format!("표 {k}번이 없습니다"));
    }
    Table::load(d, tb[k as usize - 1])
}

fn sval(o: &Map<String, Value>, k: &str) -> R<Option<String>> {
    match o.get(k) {
        None => Ok(None),
        Some(v) => Ok(Some(py_str(v)?)),
    }
}

pub struct Editor {
    used: bool,
    seed: u64,
}

impl Editor {
    pub fn new() -> Editor {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        Editor { used: false, seed: t | 1 }
    }

    fn rid(&mut self) -> String {
        self.seed ^= self.seed << 13;
        self.seed ^= self.seed >> 7;
        self.seed ^= self.seed << 17;
        (1 + self.seed % (2u64.pow(31) - 1)).to_string()
    }

    pub fn apply(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let name = o["op"].as_str().unwrap().replace('-', "_");
        match name.as_str() {
            "page" => self.op_page(d, o),
            "p" => self.op_p(d, o),
            "table.create" => self.op_table_create(d, o),
            "table.border" => {
                let mut t = table_of(d, o.get("table").ok_or("table 없음")?)?;
                let cells = sval(o, "cells")?.ok_or("cells 없음")?;
                let line = sval(o, "line")?.unwrap_or("solid".into());
                let width = sval(o, "width")?.unwrap_or("0.12mm".into());
                let color = hexcolor(o.get("color").unwrap_or(&Value::String("#000000".into())))?;
                let sides = sval(o, "sides")?.unwrap_or("all".into());
                t.border(d, &cells, &line, &width, &color, &sides)?;
                Ok(format!("테두리 {cells}"))
            }
            "table.fill" => {
                let mut t = table_of(d, o.get("table").ok_or("table 없음")?)?;
                let cells = sval(o, "cells")?.ok_or("cells 없음")?;
                t.fill(d, &cells, o.get("color"))?;
                Ok(format!("{K} 배경 {cells}"))
            }
            "table.align" => {
                let mut t = table_of(d, o.get("table").ok_or("table 없음")?)?;
                let cells = sval(o, "cells")?.ok_or("cells 없음")?;
                let h = match o.get("h") {
                    None => Some("center".to_string()),
                    Some(Value::Null) => None,
                    Some(v) => Some(py_str(v)?),
                };
                let v = match o.get("v") {
                    None => Some("middle".to_string()),
                    Some(Value::Null) => None,
                    Some(v) => Some(py_str(v)?),
                };
                t.align(d, &cells, h.as_deref(), v.as_deref())?;
                Ok(format!("{K} 정렬 {cells}"))
            }
            "merge" => {
                let f = py_str(o.get("file").ok_or("'file'")?)?;
                if !f.to_lowercase().ends_with(".hwpx") {
                    return Err("직접 경로의 합치기는 HWPX끼리만 됩니다(HWP는 한컴 경로나 convert 뒤)".into());
                }
                let mut other = Doc::open(&f, false).map_err(|e| format!("미지원: 합칠 문서 {e}"))?;
                let brk = match o.get("break") {
                    None => "page".to_string(),
                    Some(v) => v.as_str().ok_or("미지원: break 형식")?.to_string(),
                };
                let n = crate::merge::merge_docs(d, &mut other, &brk)?;
                let base = f.rsplit(['/', '\\']).next().unwrap_or(&f).to_string();
                Ok(format!("합침 {base} (문단 {n})"))
            }
            "table.split" => {
                let mut t = table_of(d, o.get("table").ok_or("'table'")?)?;
                let cell = o.get("cell").ok_or("'cell'")?.as_str().ok_or("미지원: table.split cell 형식")?.to_string();
                let rows = match o.get("rows") { Some(v) => py_int(v)?, None => 1 };
                let cols = match o.get("cols") { Some(v) => py_int(v)?, None => 2 };
                t.split(d, &cell, rows, cols)?;
                Ok(format!("{K} 나눔"))
            }
            "table.merge" => {
                let mut t = table_of(d, o.get("table").ok_or("table 없음")?)?;
                let cells = sval(o, "cells")?.ok_or("cells 없음")?;
                t.merge(d, &cells)?;
                Ok(format!("{K} 합침 {cells}"))
            }
            "char" => self.op_char(d, o),
            "para" => self.op_para(d, o),
            "image" => self.op_image(d, o),
            "page_number" => self.op_page_number(d, o),
            "page_number_restart" => self.op_page_number_restart(d, o),
            "replace" => self.op_replace(d, o),
            "table.cell_text" => self.op_cell_text(d, o),
            "delete" => self.op_delete(d, o),
            "text" => self.op_text(d, o),
            "fill" => self.op_fill(d, o),
            "list" => self.op_list(d, o),
            "field" => self.op_field(d, o),
            "style" => self.op_style(d, o),
            "footnote" => {
                self.note(d, o, "footNote", "Footnote", "FOOTNOTE")?;
                Ok("각주".into())
            }
            "endnote" => {
                self.note(d, o, "endNote", "Endnote", "ENDNOTE")?;
                Ok("미주".into())
            }
            "table.insert_row" | "table.insert_col" | "table.delete_row" | "table.delete_col" => {
                let mut t = table_of(d, o.get("table").ok_or("'table'")?)?;
                let cell = o.get("cell").and_then(|v| v.as_str()).unwrap_or("A1").to_string();
                let count = match o.get("count") { Some(v) => py_int(v)?, None => 1 };
                let w = o.get("where").and_then(|v| v.as_str());
                match name.as_str() {
                    "table.insert_row" => {
                        t.insert_row(d, &cell, w != Some("above"), count)?;
                        Ok("줄 넣음".into())
                    }
                    "table.insert_col" => {
                        t.insert_col(d, &cell, w != Some("left"), count)?;
                        Ok("칸 넣음".into())
                    }
                    "table.delete_row" => {
                        t.delete_rc(d, &cell, true)?;
                        Ok("줄 지움".into())
                    }
                    _ => {
                        t.delete_rc(d, &cell, false)?;
                        Ok("칸 지움".into())
                    }
                }
            }
            "page_break" => self.op_page_break(d, o),
            "page_hide" => self.op_page_hide(d, o),
            "header" => {
                self.headfoot(d, o, "header")?;
                Ok("머리말".into())
            }
            "footer" => {
                self.headfoot(d, o, "footer")?;
                Ok("꼬리말".into())
            }
            _ => Err(format!("미지원: {name}")),
        }
    }

    fn paras(&self, d: &Doc, spec: &Value) -> R<Vec<Id>> {
        let body = d.body();
        let (a, b) = match spec {
            Value::Array(x) if !x.is_empty() => (py_int(&x[0])?, py_int(&x[x.len() - 1])?),
            Value::Number(_) => (py_int(spec)?, py_int(spec)?),
            _ => return Err("미지원: para 형식".into()),
        };
        if !(0 <= a && a <= b && (b as usize) < body.len()) {
            return Err(format!("문단 {a}이 없습니다"));
        }
        Ok(body[a as usize..=b as usize].to_vec())
    }

    fn target_ranges(&self, d: &mut Doc, o: &Map<String, Value>) -> R<Vec<(Id, usize, usize)>> {
        if let Some(f) = o.get("find") {
            let f = f.as_str().ok_or("미지원: find 형식")?;
            let ms = if o.get("regex").map(truthy).unwrap_or(false) {
                let r = crate::pyre::compile(f, false)?;
                let mut out = vec![];
                for p in d.all_paras() {
                    let s = para_text(&mut d.dom, p);
                    for (a, b, _) in r.find_spans(&s)? {
                        if !s[a..b].contains(&OBJ) {
                            out.push((p, a, b));
                        }
                    }
                }
                out
            } else {
                d.matches(f, None)
            };
            if ms.is_empty() {
                return Err(format!("'{f}'을(를) 찾지 못했습니다"));
            }
            if let Some(n) = o.get("nth") {
                let n = py_int(n)?;
                if n > ms.len() as i64 {
                    return Err(format!("'{f}'은 {}곳뿐입니다", ms.len()));
                }
                let idx = if n >= 1 { n - 1 } else { ms.len() as i64 + n - 1 };
                if idx < 0 {
                    return Err("미지원: nth 범위".into());
                }
                return Ok(vec![ms[idx as usize]]);
            }
            return Ok(ms);
        }
        if let Some(spec) = o.get("para") {
            let ps = self.paras(d, spec)?;
            return Ok(ps.into_iter().map(|p| { let n = para_text(&mut d.dom, p).len(); (p, 0, n) }).collect());
        }
        if let Some(tn) = o.get("table") {
            let t = table_of(d, tn)?;
            let rng = match o.get("cells").filter(|v| truthy(v)).or(o.get("cell").filter(|v| truthy(v))) {
                Some(v) => py_str(v)?,
                None => "A1".into(),
            };
            let (sel, _) = t.block(&rng)?;
            let mut out = vec![];
            for i in sel {
                let sub = d.dom.find(t.cells[i].tc, "hp:subList").ok_or("subList")?;
                for p in d.dom.findall(sub, "hp:p") {
                    let n = para_text(&mut d.dom, p).len();
                    out.push((p, 0, n));
                }
            }
            return Ok(out);
        }
        if o.get("all").map(truthy).unwrap_or(false) {
            let ps = d.all_paras();
            return Ok(ps.into_iter().map(|p| { let n = para_text(&mut d.dom, p).len(); (p, 0, n) }).collect());
        }
        Err("대상이 없습니다".into())
    }

    fn point(&self, d: &mut Doc, o: &Map<String, Value>) -> R<(Id, usize)> {
        if let (Some(tn), Some(cell)) = (o.get("table"), o.get("cell")) {
            let t = table_of(d, tn)?;
            let (c, r) = addr(&py_str(cell)?)?;
            let x = t.cells.iter().find(|x| x.c == c && x.r == r).ok_or("셀 없음")?;
            let sub = d.dom.find(x.tc, "hp:subList").ok_or("subList")?;
            let p = *d.dom.findall(sub, "hp:p").last().ok_or("문단 없음")?;
            let n = para_text(&mut d.dom, p).len();
            return Ok((p, n));
        }
        if o.contains_key("after") || o.contains_key("before") {
            let key = if o.contains_key("after") { "after" } else { "before" };
            let f = o[key].as_str().ok_or("미지원: after·before 형식")?;
            let ms = d.matches(f, None);
            let n = o.get("nth").map(py_int).transpose()?.unwrap_or(1);
            if (ms.len() as i64) < n.abs() || n == 0 {
                return Err(format!("'{f}'을(를) 찾지 못했습니다"));
            }
            let (p, s, e) = if n > 0 { ms[n as usize - 1] } else { ms[(ms.len() as i64 + n) as usize] };
            return Ok((p, if key == "after" { e } else { s }));
        }
        if let Some(pe) = o.get("para_end") {
            let p = self.paras(d, &Value::from(py_int(pe)?))?[0];
            let n = para_text(&mut d.dom, p).len();
            return Ok((p, n));
        }
        let body = d.body();
        if o.get("at").and_then(|x| x.as_str()) == Some("start") {
            let p = body[0];
            let items = explode(&mut d.dom, p);
            let mut k = 0;
            while k < items.len() {
                if let Kind::Obj(x) = items[k].kind {
                    if ["secPr", "ctrl"].contains(&d.dom.local(x)) {
                        k += 1;
                        continue;
                    }
                }
                break;
            }
            return Ok((p, k));
        }
        let p = *body.last().ok_or("본문 없음")?;
        let n = para_text(&mut d.dom, p).len();
        Ok((p, n))
    }

    fn run_at(items: &[Item], pos: usize) -> Vec<(String, String)> {
        for k in [pos as i64 - 1, pos as i64] {
            if k >= 0 && (k as usize) < items.len() {
                let it = &items[k as usize];
                if matches!(it.kind, Kind::Ch(_) | Kind::Mark(_) | Kind::Empty) {
                    return it.run.clone();
                }
            }
        }
        for it in items {
            if matches!(it.kind, Kind::Ch(_) | Kind::Empty) {
                return it.run.clone();
            }
        }
        items.first().map(|i| i.run.clone()).unwrap_or_else(|| ra0("0"))
    }

    fn insert_items(&self, d: &mut Doc, p: Id, pos: usize, new: Vec<Item>) {
        let mut items = explode(&mut d.dom, p);
        let pos = pos.min(items.len());
        items.splice(pos..pos, new);
        let n = items.len();
        let anych = items.iter().any(|j| j.is_ch());
        let filtered: Vec<Item> = items.iter().filter(|i| !(i.kind == Kind::Empty && n > 1 && anych)).cloned().collect();
        let items = if filtered.is_empty() { items } else { filtered };
        implode(&mut d.dom, p, items);
        d.touch(Some(p));
    }

    fn new_para_after(&self, d: &mut Doc, p: Id, like: Option<Id>) -> Id {
        let attrs = d.dom.n[like.unwrap_or(p)].attrs.clone();
        let q = d.dom.new_el_owned("hp:p", attrs);
        d.dom.set(q, "id", "0");
        d.dom.set(q, "pageBreak", "0");
        d.dom.set(q, "columnBreak", "0");
        d.dom.addnext(p, q);
        q
    }

    fn op_page(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        for sp in d.secprs() {
            let sp = sp.ok_or("secPr 없음")?;
            let pr = d.dom.find(sp, "hp:pagePr").ok_or("pagePr")?;
            let m = d.dom.find(pr, "hp:margin").ok_or("margin")?;
            if let Some(v) = o.get("paper") {
                let (w, h) = match v.as_str().unwrap_or("").to_uppercase().as_str() {
                    "A4" => (210.0, 297.0),
                    "A3" => (297.0, 420.0),
                    "A5" => (148.0, 210.0),
                    "B4" => (257.0, 364.0),
                    "B5" => (182.0, 257.0),
                    "LETTER" => (215.9, 279.4),
                    "LEGAL" => (215.9, 355.6),
                    x => return Err(format!("용지 {x}")),
                };
                d.dom.set(pr, "width", &mmf(w).to_string());
                d.dom.set(pr, "height", &mmf(h).to_string());
            }
            if let Some(v) = o.get("width_mm") {
                d.dom.set(pr, "width", &mm(v)?.to_string());
            }
            if let Some(v) = o.get("height_mm") {
                d.dom.set(pr, "height", &mm(v)?.to_string());
            }
            if let Some(v) = o.get("landscape") {
                d.dom.set(pr, "landscape", if truthy(v) { "NARROWLY" } else { "WIDELY" });
            }
            if let Some(ms) = o.get("margins_mm") {
                let ms = ms.as_object().ok_or("미지원: margins_mm 형식")?;
                for k in ["left", "right", "top", "bottom", "header", "footer", "gutter"] {
                    if let Some(v) = ms.get(k) {
                        d.dom.set(m, k, &mm(v)?.to_string());
                    }
                }
            }
            if let Some(v) = o.get("footnote_place") {
                let fp = d.dom.find(sp, "hp:footNotePr").ok_or("footNotePr")?;
                let pl = d.dom.find(fp, "hp:placement").ok_or("placement")?;
                let s = match v.as_str().unwrap_or("") {
                    "each" => "EACH_COLUMN",
                    "merged" => "MERGED_COLUMN",
                    "right" => "RIGHT_MOST_COLUMN",
                    x => return Err(format!("footnote_place {x}")),
                };
                d.dom.set(pl, "place", s);
            }
        }
        d.relayout_page = true;
        Ok("쪽 설정".into())
    }

    fn op_p(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let body = d.body();
        let last = *body.last().ok_or("본문 없음")?;
        let st = if let Some(s) = o.get("style") {
            let s = s.as_str().ok_or("미지원: style 형식")?;
            d.style_by(Some(s), None)?.ok_or_else(|| format!("스타일 '{s}'이 없습니다"))?
        } else {
            match d.style_by(Some("바탕글"), None)? {
                Some(x) => x,
                None => d.base_style()?.ok_or("미지원: 바탕 스타일 없음")?,
            }
        };
        let base_pp = d.dom.get(st, "paraPrIDRef").unwrap_or("").to_string();
        let base_cp = d.dom.get(st, "charPrIDRef").unwrap_or("").to_string();
        let lt: String = para_text(&mut d.dom, last).into_iter().filter(|&c| c != OBJ).collect();
        let empty = !self.used && py_strip_empty(&lt) && body.len() == 1;
        self.used = true;
        let (q, keep) = if empty {
            let items = explode(&mut d.dom, last);
            (last, items.into_iter().filter(|i| matches!(i.kind, Kind::Obj(_))).collect::<Vec<_>>())
        } else {
            (self.new_para_after(d, last, None), vec![])
        };
        let sid = d.dom.get(st, "id").unwrap_or("").to_string();
        d.dom.set(q, "styleIDRef", &sid);
        d.dom.set(q, "paraPrIDRef", &base_pp);
        let mut pk = self.para_keys(d, o, q)?;
        pk.insert("heading".into(), serde_json::json!(["NONE", 0, 0]));
        let ppid = d.parapr(&base_pp, &pk)?;
        d.dom.set(q, "paraPrIDRef", &ppid);
        let mut items = keep.clone();
        let base = pick(o, &CHAR_KEYS);
        let mut ra = ra0(&base_cp);
        let default_runs = vec![serde_json::json!({"text": o.get("text").cloned().unwrap_or(Value::String(String::new()))})];
        let runs = match o.get("runs") {
            Some(Value::Array(a)) if !a.is_empty() => a.clone(),
            Some(v) if truthy(v) => return Err("미지원: runs 형식".into()),
            _ => default_runs,
        };
        for r in runs {
            let r = r.as_object().ok_or("미지원: runs 항목")?;
            let mut look = Map::new();
            for k in ["bold", "italic", "underline", "superscript", "subscript"] {
                look.insert(k.into(), Value::Bool(false));
            }
            for (k, v) in &base {
                look.insert(k.clone(), v.clone());
            }
            for (k, v) in pick(r, &CHAR_KEYS) {
                look.insert(k, v);
            }
            ra = ra0(&d.charpr(&base_cp, &look)?);
            let text = match r.get("text") {
                Some(v) => py_str(v)?,
                None => String::new(),
            };
            items.extend(text.chars().map(|c| Item::ch(c, &ra)));
        }
        if empty {
            for it in items.iter_mut() {
                if matches!(it.kind, Kind::Obj(_)) {
                    it.run = ra.clone();
                }
            }
        }
        if !items.iter().any(|i| i.is_ch()) {
            items.push(Item::empty(&ra));
        }
        implode(&mut d.dom, q, items);
        if let Some(cv) = o.get("columns").filter(|v| truthy(v)) {
            let (count, gap, line) = match cv {
                Value::Object(c) => (
                    match c.get("count") { Some(v) => py_int(v)?, None => 2 },
                    match c.get("gap_mm") { Some(v) => mm(v)?, None => mmf(8.0) },
                    c.get("line").map(truthy).unwrap_or(false),
                ),
                _ => (py_int(cv)?, mmf(8.0), false),
            };
            let olds = d.dom.iter_tag(q, "hp:colPr");
            if olds.len() > 1 {
                return Err("미지원: 문단에 colPr 여럿".into());
            }
            for old in olds {
                if let Some(c) = d.dom.parent(old) {
                    d.dom.detach(c);
                }
            }
            let ctrl = d.dom.new_el("hp:ctrl", &[]);
            let (cs, gs) = (count.to_string(), gap.to_string());
            let cp = d.dom.sub(ctrl, "hp:colPr", &[("id", ""), ("type", "NEWSPAPER"), ("layout", "LEFT"), ("colCount", &cs), ("sameSz", "1"), ("sameGap", &gs)]);
            if line {
                d.dom.sub(cp, "hp:colLine", &[("type", "SOLID"), ("width", "0.12 mm"), ("color", "#000000")]);
            }
            let run = d.dom.find(q, "hp:run").ok_or("미지원: run 없는 문단")?;
            let at = match d.dom.find(run, "hp:secPr") { Some(sp) => d.dom.index_of(run, sp) + 1, None => 0 };
            d.dom.insert(run, at, ctrl);
        }
        d.touch(Some(q));
        Ok("문단".into())
    }

    fn op_char(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let keys = pick(o, &CHAR_KEYS);
        let ranges = self.target_ranges(d, o)?;
        let mut groups: Vec<(Id, Vec<(usize, usize)>)> = vec![];
        for (p, s, e) in ranges {
            match groups.iter_mut().find(|g| g.0 == p) {
                Some(g) => g.1.push((s, e)),
                None => groups.push((p, vec![(s, e)])),
            }
        }
        let mut n = 0;
        for (p, spans) in groups {
            let mut items = explode(&mut d.dom, p);
            for (s, e) in spans {
                let e = e.min(items.len());
                for it in items[s.min(e)..e].iter_mut() {
                    if matches!(it.kind, Kind::Ch(_) | Kind::Mark(_)) {
                        let cur = it.run.iter().find(|x| x.0 == "charPrIDRef").map(|x| x.1.clone()).unwrap_or("0".into());
                        let new = d.charpr(&cur, &keys)?;
                        match it.run.iter_mut().find(|x| x.0 == "charPrIDRef") {
                            Some(x) => x.1 = new,
                            None => it.run.push(("charPrIDRef".into(), new)),
                        }
                    }
                }
                n += 1;
            }
            implode(&mut d.dom, p, items);
            d.touch(Some(p));
        }
        Ok(format!("{n}곳 글자 모양"))
    }

    fn op_para(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let mut ps: Vec<Id> = vec![];
        for (p, _, _) in self.target_ranges(d, o)? {
            if !ps.contains(&p) {
                ps.push(p);
            }
        }
        for &p in &ps {
            let b = d.dom.get(p, "paraPrIDRef").unwrap_or("0").to_string();
            let keys = self.para_keys(d, o, p)?;
            let n = d.parapr(&b, &keys)?;
            d.dom.set(p, "paraPrIDRef", &n);
            d.touch(Some(p));
        }
        Ok(format!("{}곳 문단 모양", ps.len()))
    }

    fn op_table_create(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let empty = vec![];
        let data: &Vec<Value> = match o.get("data") {
            Some(Value::Array(a)) => a,
            Some(v) if truthy(v) => return Err("미지원: data 형식".into()),
            _ => &empty,
        };
        let rows = match o.get("rows").filter(|v| truthy(v)) {
            Some(v) => py_int(v)?,
            None => if !data.is_empty() { data.len() as i64 } else { 2 },
        };
        let cols = match o.get("cols").filter(|v| truthy(v)) {
            Some(v) => py_int(v)?,
            None => {
                let mut m: Option<usize> = None;
                for r in data {
                    let l = r.as_array().map(|a| a.len()).ok_or("미지원: data 줄 형식")?;
                    m = Some(m.map_or(l, |x| x.max(l)));
                }
                let m = m.unwrap_or(2) as i64;
                if m == 0 {
                    return Err("미지원: 빈 열".into());
                }
                m
            }
        };
        let sp0 = d.secprs()[0].ok_or("secPr 없음")?;
        let width = d.text_width(sp0)? - 566;
        let base = d.base_style()?;
        let bpp = base.and_then(|b| d.dom.get(b, "paraPrIDRef")).unwrap_or("0").to_string();
        let bcp = base.and_then(|b| d.dom.get(b, "charPrIDRef")).unwrap_or("0").to_string();
        let cws: Vec<i64> = match o.get("col_widths_mm").filter(|v| truthy(v)) {
            Some(Value::Array(ws)) => {
                let ws: Vec<f64> = ws.iter().map(py_float).collect::<R<_>>()?;
                (0..cols as usize).map(|i| mmf(if i < ws.len() { ws[i] } else { ws[ws.len() - 1] })).collect()
            }
            Some(_) => return Err("미지원: col_widths_mm 형식".into()),
            None => vec![width.div_euclid(cols); cols as usize],
        };
        let bf = d.solid_borderfill()?;
        let tid = self.rid();
        let (rs_, cs_) = (rows.to_string(), cols.to_string());
        let tbl = d.dom.new_el("hp:tbl", &[("id", &tid), ("zOrder", "0"), ("numberingType", "TABLE"), ("textWrap", "TOP_AND_BOTTOM"), ("textFlow", "BOTH_SIDES"), ("lock", "0"), ("dropcapstyle", "None"), ("pageBreak", "CELL"), ("repeatHeader", "1"), ("rowCnt", &rs_), ("colCnt", &cs_), ("cellSpacing", "0"), ("borderFillIDRef", &bf), ("noAdjust", "0")]);
        let sw: i64 = cws.iter().sum();
        d.dom.sub(tbl, "hp:sz", &[("width", &sw.to_string()), ("widthRelTo", "ABSOLUTE"), ("height", &(282 * rows).to_string()), ("heightRelTo", "ABSOLUTE"), ("protect", "0")]);
        d.dom.sub(tbl, "hp:pos", &[("treatAsChar", "1"), ("affectLSpacing", "0"), ("flowWithText", "1"), ("allowOverlap", "0"), ("holdAnchorAndSO", "0"), ("vertRelTo", "PARA"), ("horzRelTo", "COLUMN"), ("vertAlign", "TOP"), ("horzAlign", "LEFT"), ("vertOffset", "0"), ("horzOffset", "0")]);
        let om = match o.get("out_margin_mm") {
            Some(Value::Object(m)) => m.clone(),
            Some(v) if truthy(v) => return Err("미지원: out_margin_mm 형식".into()),
            _ => Map::new(),
        };
        let mut oms = vec![];
        for k in ["left", "right", "top", "bottom"] {
            oms.push((k, match om.get(k) { Some(v) => mm(v)?.to_string(), None => "283".into() }));
        }
        let omr: Vec<(&str, &str)> = oms.iter().map(|(a, b)| (*a, b.as_str())).collect();
        d.dom.sub(tbl, "hp:outMargin", &omr);
        let cm = match o.get("cell_margin_mm").filter(|v| !v.is_null()) { Some(v) => mm(v)?.to_string(), None => "510".into() };
        let cv = match o.get("cell_margin_v_mm").filter(|v| !v.is_null()) { Some(v) => mm(v)?.to_string(), None => "141".into() };
        let has_margin = if o.get("cell_margin_v_mm").map(|v| !v.is_null()).unwrap_or(false) { "1" } else { "0" };
        d.dom.sub(tbl, "hp:inMargin", &[("left", &cm), ("right", &cm), ("top", &cv), ("bottom", &cv)]);
        for r in 0..rows as usize {
            let tr = d.dom.sub(tbl, "hp:tr", &[]);
            for c in 0..cols as usize {
                let tc = d.dom.sub(tr, "hp:tc", &[("name", ""), ("header", "0"), ("hasMargin", has_margin), ("protect", "0"), ("editable", "0"), ("dirty", "0"), ("borderFillIDRef", &bf)]);
                let sub = d.dom.sub(tc, "hp:subList", &[("id", ""), ("textDirection", "HORIZONTAL"), ("lineWrap", "BREAK"), ("vertAlign", "CENTER"), ("linkListIDRef", "0"), ("linkListNextIDRef", "0"), ("textWidth", "0"), ("textHeight", "0"), ("hasTextRef", "0"), ("hasNumRef", "0")]);
                let p = d.dom.sub(sub, "hp:p", &[("id", "0"), ("paraPrIDRef", &bpp), ("styleIDRef", "0"), ("pageBreak", "0"), ("columnBreak", "0"), ("merged", "0")]);
                let row = match data.get(r) {
                    Some(x) => Some(x.as_array().ok_or("미지원: data 줄")?),
                    None => None,
                };
                let v = match row.and_then(|row| row.get(c)) {
                    Some(x) => py_str(x)?,
                    None => String::new(),
                };
                let ra = ra0(&bcp);
                let lines: Vec<&str> = v.split('\n').collect();
                let mk = |s: &str| -> Vec<Item> {
                    let it: Vec<Item> = s.chars().map(|ch| Item::ch(ch, &ra)).collect();
                    if it.is_empty() { vec![Item::empty(&ra)] } else { it }
                };
                implode(&mut d.dom, p, mk(lines[0]));
                let mut cur = p;
                for line in &lines[1..] {
                    let attrs = d.dom.n[p].attrs.clone();
                    let q = d.dom.new_el_owned("hp:p", attrs);
                    d.dom.addnext(cur, q);
                    implode(&mut d.dom, q, mk(line));
                    cur = q;
                }
                d.dom.sub(tc, "hp:cellAddr", &[("colAddr", &c.to_string()), ("rowAddr", &r.to_string())]);
                d.dom.sub(tc, "hp:cellSpan", &[("colSpan", "1"), ("rowSpan", "1")]);
                d.dom.sub(tc, "hp:cellSz", &[("width", &cws[c].to_string()), ("height", "282")]);
                d.dom.sub(tc, "hp:cellMargin", &[("left", &cm), ("right", &cm), ("top", &cv), ("bottom", &cv)]);
            }
        }
        let look = pick(o, &CHAR_KEYS);
        if !look.is_empty() {
            let cp = d.charpr(&bcp, &look)?;
            for r in d.dom.iter_tag(tbl, "hp:run") {
                d.dom.set(r, "charPrIDRef", &cp);
            }
        }
        let mut cell_pp = Map::new();
        if let Some(a) = o.get("align").filter(|v| truthy(v)) {
            cell_pp.insert("align".into(), a.clone());
        }
        if let Some(pp) = o.get("pad_pt").filter(|v| !v.is_null()) {
            cell_pp.insert("before_pt".into(), pp.clone());
            cell_pp.insert("after_pt".into(), pp.clone());
            cell_pp.insert("line_spacing".into(), o.get("cell_line_spacing").cloned().unwrap_or(Value::from(130)));
        }
        if let Some(w) = o.get("word_wrap").filter(|v| truthy(v)) {
            cell_pp.insert("word_wrap".into(), w.clone());
        } else if o.get("align").map(truthy).unwrap_or(false) {
            cell_pp.insert("word_wrap".into(), Value::from("word"));
        }
        if !cell_pp.is_empty() {
            let ppid = d.parapr(&bpp, &cell_pp)?;
            for q in d.dom.iter_tag(tbl, "hp:p") {
                d.dom.set(q, "paraPrIDRef", &ppid);
            }
        }
        if o.get("header").map(truthy).unwrap_or(false) {
            let mut hl = look.clone();
            hl.insert("bold".into(), Value::Bool(true));
            let hcp = d.charpr(&bcp, &hl)?;
            let mut hp = cell_pp.clone();
            hp.insert("align".into(), Value::from("center"));
            let hpp = d.parapr(&bpp, &hp)?;
            let hf = match o.get("header_fill") {
                None => Some("#D9D9D9".to_string()),
                Some(v) if truthy(v) => Some(hexcolor(v)?),
                Some(_) => None,
            };
            let hbf = d.borderfill(&bf, Some(hf), &[])?;
            let hr = match o.get("header_rows") { Some(v) => py_int(v)?, None => 1 }.max(1) as usize;
            let trs = d.dom.findall(tbl, "hp:tr");
            for tr in trs.into_iter().take(hr) {
                for tc in d.dom.findall(tr, "hp:tc") {
                    d.dom.set(tc, "borderFillIDRef", &hbf);
                    d.dom.set(tc, "header", "1");
                    for q in d.dom.iter_tag(tc, "hp:p") {
                        d.dom.set(q, "paraPrIDRef", &hpp);
                    }
                    for r in d.dom.iter_tag(tc, "hp:run") {
                        d.dom.set(r, "charPrIDRef", &hcp);
                    }
                }
            }
        }
        let (p, pos) = self.point(d, o)?;
        let items0 = explode(&mut d.dom, p);
        let anchor = Self::run_at(&items0, pos);
        let mut prev = None;
        'outer: for &sec in &d.sections {
            for el in d.dom.iter(sec) {
                let t = d.dom.tag(el);
                if t != "hp:tbl" && t != "hp:p" {
                    continue;
                }
                if el == p {
                    break 'outer;
                }
                if t == "hp:tbl" {
                    prev = Some(el);
                }
            }
        }
        if let Some(pv) = prev {
            for k in ["textWrap", "textFlow"] {
                if let Some(v) = d.dom.get(pv, k).filter(|v| !v.is_empty()).map(|s| s.to_string()) {
                    d.dom.set(tbl, k, &v);
                }
            }
            let mut names = vec!["hp:pos"];
            if !o.get("out_margin_mm").map(truthy).unwrap_or(false) {
                names.push("hp:outMargin");
            }
            for name in names {
                if let (Some(src), Some(dst)) = (d.dom.find(pv, name), d.dom.find(tbl, name)) {
                    for (k, v) in d.dom.n[src].attrs.clone() {
                        d.dom.set(dst, &k, &v);
                    }
                }
            }
        }
        let pos_el = d.dom.find(tbl, "hp:pos").unwrap();
        match o.get("inline") {
            Some(Value::Bool(false)) => {
                let ha = match o.get("table_align").and_then(|v| v.as_str()) { Some("left") => "LEFT", Some("right") => "RIGHT", _ => "CENTER" };
                for (k, v) in [("treatAsChar", "0"), ("flowWithText", "1"), ("vertRelTo", "PARA"), ("horzRelTo", "COLUMN"), ("vertOffset", "0"), ("horzOffset", "0"), ("horzAlign", ha)] {
                    d.dom.set(pos_el, k, v);
                }
                d.dom.set(tbl, "textWrap", "TOP_AND_BOTTOM");
                let sp = match o.get("split") { Some(v) => py_str(v)?, None => "TABLE".into() };
                d.dom.set(tbl, "pageBreak", &sp);
            }
            Some(Value::Bool(true)) => {
                for (k, v) in [("treatAsChar", "1"), ("vertRelTo", "PARA"), ("horzRelTo", "COLUMN"), ("vertOffset", "0"), ("horzOffset", "0"), ("horzAlign", "LEFT")] {
                    d.dom.set(pos_el, k, v);
                }
            }
            None => {}
            Some(_) => return Err("미지원: inline 형식".into()),
        }
        let q = self.new_para_after(d, p, None);
        let mut qp = Map::new();
        qp.insert("align".into(), o.get("table_align").cloned().unwrap_or(Value::from("center")));
        qp.insert("left_mm".into(), Value::from(0));
        qp.insert("indent_mm".into(), Value::from(0));
        qp.insert("before_pt".into(), Value::from(0));
        qp.insert("after_pt".into(), Value::from(0));
        qp.insert("line_spacing".into(), Value::from(100));
        qp.insert("keep_with_next".into(), Value::Bool(o.get("keep_with_next").map(truthy).unwrap_or(false)));
        qp.insert("page_break_before".into(), Value::Bool(false));
        qp.insert("keep_lines".into(), Value::Bool(false));
        qp.insert("heading".into(), serde_json::json!(["NONE", 0, 0]));
        let pb = d.dom.get(p, "paraPrIDRef").unwrap_or("0").to_string();
        let qid = d.parapr(&pb, &qp)?;
        d.dom.set(q, "paraPrIDRef", &qid);
        implode(&mut d.dom, q, vec![Item { kind: Kind::Obj(tbl), run: anchor.clone() }, Item::empty(&anchor)]);
        if o.get("page_break").map(truthy).unwrap_or(false) {
            d.dom.set(q, "pageBreak", "1");
        }
        let placed = ["after", "before", "para_end"].iter().any(|k| o.contains_key(*k));
        if !(placed || o.contains_key("cell")) {
            let tail = self.new_para_after(d, q, Some(q));
            let kwn = o.get("keep_with_next");
            if kwn.map(truthy).unwrap_or(false) && kwn.and_then(|v| v.as_str()) != Some("chain") {
                let mut m = Map::new();
                m.insert("keep_with_next".into(), Value::Bool(false));
                let b = d.dom.get(q, "paraPrIDRef").unwrap_or("").to_string();
                let n = d.parapr(&b, &m)?;
                d.dom.set(tail, "paraPrIDRef", &n);
            }
            implode(&mut d.dom, tail, vec![Item::empty(&anchor)]);
        }
        if placed {
            let items = explode(&mut d.dom, p);
            if pos < items.len() && items[pos..].iter().any(|i| i.is_ch()) {
                let rest = self.new_para_after(d, q, Some(p));
                implode(&mut d.dom, rest, items[pos..].to_vec());
                let head = if pos > 0 { items[..pos].to_vec() } else { vec![Item::empty(&Self::run_at(&items, pos))] };
                implode(&mut d.dom, p, head);
            }
        }
        d.touch(Some(p));
        Ok(format!("표 {rows}×{cols}"))
    }

    fn over_spot(&mut self, d: &mut Doc, o: &Map<String, Value>, pic: Id, pos_el: Id, ww: i64, hh: i64) -> R<(Id, usize, String)> {
        #[derive(Clone, Copy)]
        struct Ln {
            textpos: i64,
            vertpos: i64,
            vertsize: i64,
            horzpos: i64,
            horzsize: i64,
        }
        fn lines_of(d: &Doc, p: Id) -> R<Vec<Ln>> {
            let Some(ls) = d.dom.find(p, "hp:linesegarray") else { return Ok(vec![]) };
            let mut out = vec![];
            for l in d.dom.findall(ls, "hp:lineseg") {
                let g = |k: &str| -> R<i64> { d.dom.get(l, k).unwrap_or("0").trim().parse::<i64>().map_err(|_| format!("미지원: lineseg {k}")) };
                out.push(Ln { textpos: g("textpos")?, vertpos: g("vertpos")?, vertsize: g("vertsize")?, horzpos: g("horzpos")?, horzsize: g("horzsize")? });
            }
            out.sort_by_key(|x| x.textpos);
            Ok(out)
        }
        fn w1(c: char) -> f64 {
            if c == ' ' { 0.5 } else if (c as u32) < 128 { 0.55 } else { 1.0 }
        }
        fn fmt1(v: f64) -> R<String> {
            let x = v * 10.0;
            if (x - x.trunc()).abs() == 0.5 {
                return Err("미지원: 반올림 경계 값".into());
            }
            Ok(format!("{v:+.1}"))
        }
        let over = o["over"].as_str().ok_or("미지원: over 형식")?.to_string();
        let hits = d.matches(&over, None);
        if hits.is_empty() {
            return Err(format!("'{over}' 글이 없습니다"));
        }
        let nth = match o.get("nth") { Some(v) => py_int(v)?, None => -1 };
        let idx = if nth < 0 { hits.len() as i64 + nth } else { nth };
        if idx < 0 || idx >= hits.len() as i64 {
            return Err("미지원: over nth 범위".into());
        }
        let (p, a, b) = hits[idx as usize];
        let text = para_text(&mut d.dom, p);
        let lines = lines_of(d, p)?;
        let mut line: Option<(Ln, i64)> = None;
        for (i, ln) in lines.iter().enumerate() {
            if ln.textpos <= a as i64 {
                line = Some((*ln, if i + 1 < lines.len() { lines[i + 1].textpos } else { text.len() as i64 }));
            }
        }
        let items = explode(&mut d.dom, p);
        let run = Self::run_at(&items, a);
        let cpid = run.iter().find(|x| x.0 == "charPrIDRef").map(|x| x.1.clone()).unwrap_or_else(|| "0".into());
        let mut size: i64 = 1000;
        let cl = d.reflist("charProperties")?;
        let mut found = None;
        for &cp in &d.dom.n[cl].children {
            if d.dom.get(cp, "id") == Some(cpid.as_str()) {
                found = Some(d.dom.get(cp, "height").unwrap_or("1000").trim().parse::<i64>().map_err(|_| "미지원: height 값")?);
            }
        }
        if let Some(s) = found {
            size = s;
        }
        let (x0, lw, y0, lh, s, end): (i64, i64, i64, i64, i64, i64);
        if let Some((ln, e)) = line {
            x0 = ln.horzpos;
            lw = ln.horzsize;
            y0 = ln.vertpos - lines[0].vertpos;
            lh = ln.vertsize;
            s = ln.textpos;
            end = e;
        } else {
            let mut tc = None;
            let mut cur = d.dom.parent(p);
            while let Some(x) = cur {
                if d.dom.tag(x) == "hp:tc" {
                    tc = Some(x);
                    break;
                }
                cur = d.dom.parent(x);
            }
            lw = match tc {
                Some(tc) => {
                    let gi = |id: Id, k: &str, df: &str| -> R<i64> { d.dom.get(id, k).unwrap_or(df).trim().parse::<i64>().map_err(|_| format!("미지원: {k} 값")) };
                    let sz = d.dom.find(tc, "hp:cellSz").ok_or("미지원: cellSz 없음")?;
                    let w = gi(sz, "width", "")?;
                    match d.dom.find(tc, "hp:cellMargin") {
                        Some(mg) => w - (gi(mg, "left", "510")? + gi(mg, "right", "510")?),
                        None => w - 1020,
                    }
                }
                None => {
                    let sp = d.secprs().first().copied().flatten().ok_or("미지원: secPr 없음")?;
                    d.text_width(sp)?
                }
            };
            x0 = 0;
            y0 = 0;
            lh = size;
            s = 0;
            end = text.len() as i64;
        }
        let sl = |x: i64, y: i64| -> Vec<char> {
            let n = text.len() as i64;
            let x = x.clamp(0, n) as usize;
            let y = y.clamp(0, n) as usize;
            if x < y { text[x..y].to_vec() } else { vec![] }
        };
        let width = |t: &[char]| -> f64 {
            let mut acc = 0.0f64;
            for &c in t {
                if c != OBJ {
                    acc += w1(c);
                }
            }
            acc * size as f64
        };
        let mut seg = sl(s, end);
        while matches!(seg.last(), Some('\r') | Some('\n') | Some(' ')) {
            seg.pop();
        }
        let ppid = d.dom.get(p, "paraPrIDRef").map(|x| x.to_string());
        let pl = d.reflist("paraProperties")?;
        let mut al: Option<Option<String>> = None;
        for &pp in &d.dom.n[pl].children {
            if ppid.is_some() && d.dom.get(pp, "id").map(|x| x.to_string()) == ppid {
                let a = d.dom.find(pp, "hh:align").ok_or("미지원: align 없음")?;
                al = Some(d.dom.get(a, "horizontal").map(|x| x.to_string()));
                break;
            }
        }
        let al = match al { None => Some("LEFT".to_string()), Some(x) => x };
        let start: f64 = match al.as_deref() {
            Some("CENTER") => (lw as f64 - width(&seg)) / 2.0,
            Some("RIGHT") => lw as f64 - width(&seg),
            _ => 0.0,
        };
        let cx = x0 as f64 + start + width(&sl(s, a as i64)) + width(&sl(a as i64, b as i64)) / 2.0;
        let cy = y0 as f64 + lh as f64 / 2.0;
        let dx = match o.get("dx_mm") { Some(v) => mm(v)?, None => 0 };
        let dy = match o.get("dy_mm") { Some(v) => mm(v)?, None => 0 };
        let mut h_off = cx - ww as f64 / 2.0 + dx as f64;
        let mut v_off = cy - hh as f64 / 2.0 + dy as f64;
        let (mut anchor, mut at) = (p, a);
        if v_off < 0.0 && !lines.is_empty() {
            let want = lines[0].vertpos as f64 + v_off;
            let par = d.dom.parent(p).ok_or("미지원: 부모 없음")?;
            let sibs = d.dom.n[par].children.clone();
            let me = d.dom.index_of(par, p);
            for &q in sibs[..me].iter() {
                if d.dom.tag(q) != "hp:p" {
                    continue;
                }
                let ql = lines_of(d, q)?;
                if !ql.is_empty() && ql[0].vertpos as f64 <= want {
                    let mut t = para_text(&mut d.dom, q);
                    while matches!(t.last(), Some('\r') | Some('\n')) {
                        t.pop();
                    }
                    anchor = q;
                    at = t.len();
                    v_off = want - ql[0].vertpos as f64;
                }
            }
            if anchor != p {
                h_off += (lines[0].horzpos - lines_of(d, anchor)?[0].horzpos) as f64;
            }
        }
        let how = match o.get("float") { None => "front".to_string(), Some(v) => v.as_str().ok_or("미지원: float 형식")?.to_string() };
        d.dom.set(pic, "textWrap", if how == "behind" { "BEHIND_TEXT" } else { "IN_FRONT_OF_TEXT" });
        let vo = ((v_off.trunc() as i64) & 0xFFFF_FFFF).to_string();
        let ho = ((h_off.trunc() as i64) & 0xFFFF_FFFF).to_string();
        for (k, v) in [("treatAsChar", "0"), ("allowOverlap", "1"), ("flowWithText", "1"), ("vertRelTo", "PARA"), ("horzRelTo", "PARA"), ("vertAlign", "TOP"), ("horzAlign", "LEFT"), ("vertOffset", vo.as_str()), ("horzOffset", ho.as_str())] {
            d.dom.set(pos_el, k, v);
        }
        let wh = if anchor == p { "" } else { ", 앞 문단에 붙임" };
        let note = format!("('{over}' 위에 겹침, 가로 {}mm·세로 {}mm{wh}, 쪽 그림으로 확인)", fmt1(h_off / 283.46)?, fmt1(v_off / 283.46)?);
        Ok((anchor, at, note))
    }

    fn op_image(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let path0 = o["path"].as_str().unwrap();
        let path = std::path::absolute(path0).map_err(|e| e.to_string())?;
        let bytes = std::fs::read(&path).map_err(|_| format!("그림 파일이 없습니다: {}", path.display()))?;
        let (fmt, pw, ph) = image_info(&bytes).ok_or("미지원: 모르는 그림 형식")?;
        let ext = if fmt == "jpeg" { "jpg" } else { fmt };
        let media = match ext { "jpg" => "image/jpeg", "png" => "image/png", "gif" => "image/gif", _ => "image/bmp" };
        let wv = o.get("width_mm").filter(|v| truthy(v));
        let hv = o.get("height_mm").filter(|v| truthy(v));
        let ratio = ph as f64 / pw as f64;
        let (w_mm, h_mm) = match (wv, hv) {
            (None, None) => {
                let w = pw as f64 * 25.4 / 96.0;
                (w, w * ratio)
            }
            (Some(w), None) => {
                let w = py_float(w)?;
                (w, w * ratio)
            }
            (None, Some(h)) => {
                let h = py_float(h)?;
                (h / ratio, h)
            }
            (Some(w), Some(h)) => (py_float(w)?, py_float(h)?),
        };
        let (ww, hh) = (mmf(w_mm), mmf(h_mm));
        let man = d.dom.find(d.hpf, "opf:manifest").ok_or("manifest 없음")?;
        let used: Vec<String> = d.dom.n[man].children.iter().filter_map(|&i| d.dom.get(i, "id").map(|s| s.to_string())).collect();
        let mut k = 1;
        loop {
            let id = format!("image{k}");
            let href = format!("BinData/{id}.{ext}");
            if used.contains(&id) || d.files.contains_key(&href) || d.added.iter().any(|x| x.0 == href) {
                k += 1;
            } else {
                break;
            }
        }
        let bid = format!("image{k}");
        let href = format!("BinData/{bid}.{ext}");
        d.added.push((href.clone(), bytes));
        d.dom.sub(man, "opf:item", &[("id", &bid), ("href", &href), ("media-type", media), ("isEmbeded", "1")]);
        let (r1, r2) = (self.rid(), self.rid());
        let pic = d.dom.new_el("hp:pic", &[("id", &r1), ("zOrder", "0"), ("numberingType", "PICTURE"), ("textWrap", "TOP_AND_BOTTOM"), ("textFlow", "BOTH_SIDES"), ("lock", "0"), ("dropcapstyle", "None"), ("href", ""), ("groupLevel", "0"), ("instid", &r2), ("reverse", "0")]);
        let (ws, hs) = (ww.to_string(), hh.to_string());
        d.dom.sub(pic, "hp:offset", &[("x", "0"), ("y", "0")]);
        d.dom.sub(pic, "hp:orgSz", &[("width", &ws), ("height", &hs)]);
        d.dom.sub(pic, "hp:curSz", &[("width", "0"), ("height", "0")]);
        d.dom.sub(pic, "hp:flip", &[("horizontal", "0"), ("vertical", "0")]);
        d.dom.sub(pic, "hp:rotationInfo", &[("angle", "0"), ("centerX", &ww.div_euclid(2).to_string()), ("centerY", &hh.div_euclid(2).to_string()), ("rotateimage", "1")]);
        let ri = d.dom.sub(pic, "hp:renderingInfo", &[]);
        for m in ["transMatrix", "scaMatrix", "rotMatrix"] {
            d.dom.sub(ri, &format!("hc:{m}"), &[("e1", "1"), ("e2", "0"), ("e3", "0"), ("e4", "0"), ("e5", "1"), ("e6", "0")]);
        }
        d.dom.sub(pic, "hc:img", &[("binaryItemIDRef", &bid), ("bright", "0"), ("contrast", "0"), ("effect", "REAL_PIC"), ("alpha", "0")]);
        let ir = d.dom.sub(pic, "hp:imgRect", &[]);
        for (i, (x, y)) in [(0, 0), (ww, 0), (ww, hh), (0, hh)].iter().enumerate() {
            d.dom.sub(ir, &format!("hc:pt{i}"), &[("x", &x.to_string()), ("y", &y.to_string())]);
        }
        d.dom.sub(pic, "hp:imgClip", &[("left", "0"), ("right", "0"), ("top", "0"), ("bottom", "0")]);
        d.dom.sub(pic, "hp:inMargin", &[("left", "0"), ("right", "0"), ("top", "0"), ("bottom", "0")]);
        d.dom.sub(pic, "hp:imgDim", &[("dimwidth", "0"), ("dimheight", "0")]);
        d.dom.sub(pic, "hp:effects", &[]);
        d.dom.sub(pic, "hp:sz", &[("width", &ws), ("widthRelTo", "ABSOLUTE"), ("height", &hs), ("heightRelTo", "ABSOLUTE"), ("protect", "0")]);
        let pos_el = d.dom.sub(pic, "hp:pos", &[("treatAsChar", "1"), ("affectLSpacing", "0"), ("flowWithText", "1"), ("allowOverlap", "0"), ("holdAnchorAndSO", "0"), ("vertRelTo", "PARA"), ("horzRelTo", "COLUMN"), ("vertAlign", "TOP"), ("horzAlign", "LEFT"), ("vertOffset", "0"), ("horzOffset", "0")]);
        d.dom.sub(pic, "hp:outMargin", &[("left", "0"), ("right", "0"), ("top", "0"), ("bottom", "0")]);
        let sc = d.dom.sub(pic, "hp:shapeComment", &[]);
        let base = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        d.dom.n[sc].text = Some(format!("그림입니다.\n원본 그림의 이름: {base}\n원본 그림의 크기: 가로 {pw}pixel, 세로 {ph}pixel"));
        if o.get("over").map(truthy).unwrap_or(false) {
            let (p, at, note) = self.over_spot(d, o, pic, pos_el, ww, hh)?;
            let items = explode(&mut d.dom, p);
            let ra = Self::run_at(&items, at);
            self.insert_items(d, p, at, vec![Item { kind: Kind::Obj(pic), run: ra }]);
            return Ok(format!("그림 넣음{note}"));
        }
        let (p, pos) = self.point(d, o)?;
        let fl = o.get("float").filter(|v| truthy(v));
        if let Some(f) = fl {
            let wrap = match f.as_str() { Some("behind") => "BEHIND_TEXT", _ => "IN_FRONT_OF_TEXT" };
            d.dom.set(pic, "textWrap", wrap);
            for (k, v) in [("treatAsChar", "0"), ("allowOverlap", "1"), ("flowWithText", "1"), ("vertRelTo", "PARA"), ("horzRelTo", "PARA"), ("vertAlign", "TOP"), ("horzAlign", "LEFT"), ("vertOffset", "0"), ("horzOffset", "0")] {
                d.dom.set(pos_el, k, v);
            }
        }
        let items = explode(&mut d.dom, p);
        let ra = Self::run_at(&items, pos);
        let mut new = vec![Item { kind: Kind::Obj(pic), run: ra.clone() }];
        if fl.is_none() {
            new.push(Item::empty(&ra));
        }
        self.insert_items(d, p, pos, new);
        Ok("그림 넣음".into())
    }

    fn op_page_number(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let pos = sval(o, "pos")?.unwrap_or("bottom-center".into());
        let p = match pos.as_str() {
            "none" => "NONE", "top-left" => "TOP_LEFT", "top-center" => "TOP_CENTER", "top-right" => "TOP_RIGHT",
            "bottom-left" => "BOTTOM_LEFT", "bottom-center" => "BOTTOM_CENTER", "bottom-right" => "BOTTOM_RIGHT",
            "outside-top" => "OUTSIDE_TOP", "outside-bottom" => "OUTSIDE_BOTTOM", "inside-top" => "INSIDE_TOP", "inside-bottom" => "INSIDE_BOTTOM",
            x => return Err(format!("pos {x}")),
        };
        let f = match sval(o, "format")?.unwrap_or("digit".into()).as_str() {
            "digit" => "DIGIT", "circle" => "CIRCLED_DIGIT", "roman" => "ROMAN_CAPITAL", "roman-small" => "ROMAN_SMALL",
            "latin" => "LATIN_CAPITAL", "latin-small" => "LATIN_SMALL", "hangul" => "HANGUL_SYLLABLE", "hanja" => "IDEOGRAPH",
            x => return Err(format!("format {x}")),
        };
        let side = match o.get("side") { Some(v) if truthy(v) => py_str(v)?, _ => String::new() };
        for sec in d.sections.clone() {
            if let Some(old) = d.dom.iter_tag(sec, "hp:pageNum").first().copied() {
                d.dom.set(old, "pos", p);
                d.dom.set(old, "formatType", f);
                d.dom.set(old, "sideChar", &side);
            } else {
                let ctrl = d.dom.new_el("hp:ctrl", &[]);
                d.dom.sub(ctrl, "hp:pageNum", &[("pos", p), ("formatType", f), ("sideChar", &side)]);
                d.put_head_ctrl(sec, ctrl)?;
            }
        }
        Ok(format!("쪽 번호 {pos}"))
    }

    fn right_margin(&self, d: &mut Doc, p: Id, o: &Map<String, Value>) -> R<i64> {
        if let Some(v) = o.get("right_mm") {
            return mm(v);
        }
        let pl = d.reflist("paraProperties")?;
        let ppid = d.dom.get(p, "paraPrIDRef").unwrap_or("0").to_string();
        let pp = d.dom.n[pl].children.iter().copied().find(|&x| d.dom.get(x, "id") == Some(ppid.as_str()));
        let m = pp.and_then(|pp| d.dom.find(pp, "hp:switch")).and_then(|x| d.dom.find(x, "hp:case")).and_then(|x| d.dom.find(x, "hh:margin")).and_then(|x| d.dom.find(x, "hc:right"));
        match m {
            Some(m) => d.dom.get(m, "value").unwrap_or("").trim().parse::<i64>().map_err(|_| "미지원: 오른쪽 여백 값".into()),
            None => Ok(0),
        }
    }

    fn area_width(&self, d: &mut Doc, p: Id) -> R<i64> {
        let mut a = d.dom.parent(p);
        while let Some(x) = a {
            if d.dom.tag(x) == "hp:tc" {
                break;
            }
            a = d.dom.parent(x);
        }
        let num = |d: &Doc, id: Id, k: &str| -> R<i64> { d.dom.get(id, k).unwrap_or("0").trim().parse::<i64>().map_err(|_| format!("미지원: {k} 값")) };
        match a {
            None => {
                let sp = d.secprs()[0].ok_or("secPr 없음")?;
                d.text_width(sp)
            }
            Some(tc) => {
                let pad = match d.dom.find(tc, "hp:cellMargin") {
                    Some(cm) => num(d, cm, "left")? + num(d, cm, "right")?,
                    None => 0,
                };
                let sz = d.dom.find(tc, "hp:cellSz").ok_or("cellSz 없음")?;
                Ok(d.dom.get(sz, "width").ok_or("width 없음")?.trim().parse::<i64>().map_err(|_| "미지원: 셀 너비")? - pad)
            }
        }
    }

    fn para_keys(&self, d: &mut Doc, o: &Map<String, Value>, p: Id) -> R<Map<String, Value>> {
        let mut pk = pick(o, &PARA_KEYS);
        let mut tabs: Vec<Value> = vec![];
        let ty = |v: Option<&Value>, dflt: &str| -> R<String> {
            let s = match v { None => dflt.to_string(), Some(x) => x.as_str().ok_or("미지원: 탭 값 형식")?.to_string() };
            Ok(s)
        };
        let ttype = |s: &str| -> R<&'static str> { Ok(match s { "left" => "LEFT", "right" => "RIGHT", "center" => "CENTER", "decimal" => "DECIMAL", x => return Err(format!("미지원: 탭 정렬 {x}")) }) };
        let tlead = |s: &str| -> R<&'static str> { Ok(match s { "none" => "NONE", "line" => "SOLID", "dot" => "DOT", "dash" => "DASH", x => return Err(format!("미지원: 탭 채움 {x}")) }) };
        if let Some(v) = o.get("tabs") {
            if truthy(v) {
                for t in v.as_array().ok_or("미지원: tabs 형식")? {
                    let t = t.as_object().ok_or("미지원: tabs 항목")?;
                    if t.keys().any(|k| !["pos_mm", "align", "leader"].contains(&k.as_str())) {
                        return Err("미지원: tabs 항목 키".into());
                    }
                    let pos = mm(t.get("pos_mm").ok_or("미지원: tabs pos_mm 없음")?)?;
                    tabs.push(serde_json::json!([pos, ttype(&ty(t.get("align"), "left")?)?, tlead(&ty(t.get("leader"), "none")?)?]));
                }
            }
        }
        if let Some(v) = o.get("tab_right") {
            if truthy(v) {
                let lead = if *v == Value::Bool(true) { "dot".to_string() } else { v.as_str().ok_or("미지원: tab_right 형식")?.to_string() };
                let w = self.area_width(d, p)? - self.right_margin(d, p, o)?;
                tabs.push(serde_json::json!([w, "RIGHT", tlead(&lead)?]));
            }
        }
        if !tabs.is_empty() {
            pk.insert("tabs".into(), Value::Array(tabs));
        }
        Ok(pk)
    }

    fn op_replace(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let find: Vec<char> = o["find"].as_str().unwrap().chars().collect();
        let to: Vec<char> = o.get("to").and_then(|v| v.as_str()).unwrap_or("").chars().collect();
        let empty = Map::new();
        let scope = o.get("scope").and_then(|v| v.as_object()).unwrap_or(&empty);
        let mut paras: Option<Vec<Id>> = None;
        if let Some(tn) = scope.get("table") {
            let t = table_of(d, tn)?;
            paras = Some(t.cells.iter().flat_map(|y| d.dom.iter_tag(y.tc, "hp:p")).collect());
        } else if let Some(sp) = scope.get("para") {
            paras = Some(self.paras(d, sp)?);
        }
        let body = d.body();
        let (mut lo, mut hi): (Option<(usize, usize)>, Option<(usize, usize)>) = (None, None);
        if scope.contains_key("after") || scope.contains_key("before") {
            if let Some(a) = scope.get("after").and_then(|v| v.as_str()) {
                let ms = d.matches(a, Some(body.clone()));
                let m = ms.first().ok_or_else(|| format!("범위 시작 '{a}'을 찾지 못했습니다"))?;
                lo = Some((body.iter().position(|&x| x == m.0).unwrap(), m.2));
            }
            if let Some(b) = scope.get("before").and_then(|v| v.as_str()) {
                let ms = d.matches(b, Some(body.clone()));
                let m = ms.first().ok_or_else(|| format!("범위 끝 '{b}'을 찾지 못했습니다"))?;
                hi = Some((body.iter().position(|&x| x == m.0).unwrap(), m.1));
            }
            let a = lo.map(|x| x.0).unwrap_or(0);
            let b = hi.map(|x| x.0).unwrap_or(body.len().saturating_sub(1));
            paras = Some(if a <= b && !body.is_empty() { body[a..=b].to_vec() } else { vec![] });
        }
        let regex = o.get("regex").map(truthy).unwrap_or(false);
        let case = o.get("match_case").map(truthy).unwrap_or(true);
        let to_s: String = to.iter().collect();
        let rx = if regex {
            Some(crate::pyre::compile(o["find"].as_str().unwrap(), false)?)
        } else if !case && !find.is_empty() {
            Some(crate::pyre::literal(o["find"].as_str().unwrap(), true)?)
        } else {
            None
        };
        let mut n = 0;
        let ps = match paras { Some(x) => x, None => d.all_paras() };
        for p in ps {
            let s = para_text(&mut d.dom, p);
            let mut spans: Vec<(usize, usize, Vec<char>)> = vec![];
            let mut found: Vec<(usize, usize, Vec<Option<(usize, usize)>>)> = vec![];
            if let Some(r) = &rx {
                found = r.find_spans(&s)?;
            } else {
                let mut i = 0;
                while !find.is_empty() && i + find.len() <= s.len() {
                    if s[i..i + find.len()] != find[..] {
                        i += 1;
                        continue;
                    }
                    found.push((i, i + find.len(), vec![]));
                    i += find.len();
                }
            }
            for (st, en, groups) in found {
                if s[st..en].contains(&OBJ) {
                    continue;
                }
                if let Some((k, off)) = lo {
                    if p == body[k] && st < off {
                        continue;
                    }
                }
                if let Some((k, off)) = hi {
                    if p == body[k] && en > off {
                        continue;
                    }
                }
                let new = if regex { rx.as_ref().unwrap().expand(&to_s, &s, &groups)?.chars().collect() } else { to.clone() };
                spans.push((st, en, new));
            }
            if spans.is_empty() {
                continue;
            }
            let mut items = explode(&mut d.dom, p);
            for (st, en, to) in spans.iter().rev() {
                let (st, en) = (*st, *en);
                let en2 = en.min(items.len());
                let st2 = st.min(en2);
                let ra = items[st2..en2].iter().find(|i| i.is_ch()).map(|i| i.run.clone()).unwrap_or_else(|| items[st].run.clone());
                let keep: Vec<Item> = items[st2..en2].iter().filter(|i| matches!(i.kind, Kind::Obj(_))).cloned().collect();
                let mut new: Vec<Item> = to.iter().map(|&c| Item::ch(c, &ra)).collect();
                new.extend(keep);
                items.splice(st2..en2, new);
                n += 1;
            }
            if items.is_empty() {
                items.push(Item::empty(&ra0("0")));
            }
            implode(&mut d.dom, p, items);
            d.touch(Some(p));
        }
        Ok(format!("{n}곳 바꿈"))
    }

    fn op_cell_text(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let t = table_of(d, o.get("table").ok_or("table 없음")?)?;
        let name = o["cell"].as_str().unwrap().to_string();
        let text = py_str(o.get("text").ok_or("'text'")?)?;
        let y = t.cells[t.at(&name)?].clone();
        let sub = d.dom.find(y.tc, "hp:subList").ok_or("subList")?;
        let ps = d.dom.findall(sub, "hp:p");
        let first = *ps.first().ok_or("문단 없음")?;
        let ra = match d.dom.find(first, "hp:run") { Some(run) => d.dom.n[run].attrs.clone(), None => ra0("0") };
        let fattrs = d.dom.n[first].attrs.clone();
        for p in ps {
            d.dom.detach(p);
        }
        for line in text.split('\n') {
            let p = d.dom.new_el_owned("hp:p", fattrs.clone());
            d.dom.append(sub, p);
            let mut items: Vec<Item> = line.chars().map(|ch| Item::ch(ch, &ra)).collect();
            if items.is_empty() {
                items.push(Item::empty(&ra));
            }
            implode(&mut d.dom, p, items);
        }
        let op = d.owner_para(t.el);
        d.touch(op);
        Ok(format!("칸 글 {name}"))
    }

    fn op_delete(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let ranges = self.target_ranges(d, o)?;
        let mut groups: Vec<(Id, Vec<(usize, usize)>)> = vec![];
        for (p, s, e) in ranges {
            match groups.iter_mut().find(|g| g.0 == p) {
                Some(g) => g.1.push((s, e)),
                None => groups.push((p, vec![(s, e)])),
            }
        }
        let mut n = 0;
        for (p, mut spans) in groups {
            let mut items = explode(&mut d.dom, p);
            spans.sort();
            for &(s, e) in spans.iter().rev() {
                let e = e.min(items.len());
                let s = s.min(e);
                let keep: Vec<Item> = items[s..e].iter().filter(|i| matches!(i.kind, Kind::Obj(_))).cloned().collect();
                items.splice(s..e, keep);
                n += 1;
            }
            if items.is_empty() {
                items.push(Item::empty(&ra0("0")));
            }
            implode(&mut d.dom, p, items);
            d.touch(Some(p));
        }
        Ok(format!("{n}곳 지움"))
    }

    fn op_page_break(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let (p, pos) = self.point(d, o)?;
        let items = explode(&mut d.dom, p);
        if 0 < pos && pos < items.len() {
            let q = self.new_para_after(d, p, None);
            implode(&mut d.dom, q, items[pos..].to_vec());
            implode(&mut d.dom, p, items[..pos].to_vec());
            d.dom.set(q, "pageBreak", "1");
        } else {
            let cand = if pos >= items.len() { d.dom.getnext(p) } else { Some(p) };
            let q = match cand {
                Some(q) if d.dom.tag(q) == "hp:p" => q,
                _ => {
                    let q = self.new_para_after(d, p, None);
                    let ra = Self::run_at(&items, pos);
                    implode(&mut d.dom, q, vec![Item::empty(&ra)]);
                    q
                }
            };
            d.dom.set(q, "pageBreak", "1");
        }
        d.touch(Some(p));
        Ok("쪽 나눔".into())
    }

    fn fields(&self, d: &mut Doc) -> Vec<(Option<String>, Id, usize, usize)> {
        let mut out = vec![];
        for p in d.all_paras() {
            let items = explode(&mut d.dom, p);
            let mut begins: Vec<(Option<String>, Option<String>, usize)> = vec![];
            for (k, it) in items.iter().enumerate() {
                let v = match it.kind {
                    Kind::Obj(v) => v,
                    _ => continue,
                };
                if d.dom.local(v) != "ctrl" || d.dom.n[v].children.is_empty() {
                    continue;
                }
                let c = d.dom.n[v].children[0];
                let id = d.dom.get(c, "id").map(|x| x.to_string());
                if d.dom.local(c) == "fieldBegin" && d.dom.get(c, "type") == Some("CLICK_HERE") {
                    let name = d.dom.get(c, "name").map(|x| x.to_string());
                    match begins.iter_mut().find(|b| b.0 == id) {
                        Some(b) => {
                            b.1 = name;
                            b.2 = k;
                        }
                        None => begins.push((id, name, k)),
                    }
                } else if d.dom.local(c) == "fieldEnd" {
                    let r = d.dom.get(c, "beginIDRef").map(|x| x.to_string());
                    if let Some(i) = begins.iter().position(|b| b.0 == r) {
                        let (_, name, b) = begins.remove(i);
                        out.push((name, p, b, k));
                    }
                }
            }
        }
        out
    }

    fn op_list(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let kind = match o.get("type") {
            None => "bullet".to_string(),
            Some(v) => v.as_str().ok_or("미지원: list type 형식")?.to_string(),
        };
        let head = match kind.as_str() {
            "bullet" => serde_json::json!(["BULLET", d.ensure_list("bullet")?, 0]),
            "number" => serde_json::json!(["NUMBER", d.ensure_list("number")?, 0]),
            _ => serde_json::json!(["NONE", 0, 0]),
        };
        let mut ps: Vec<Id> = vec![];
        for (p, _, _) in self.target_ranges(d, o)? {
            if !ps.contains(&p) {
                ps.push(p);
            }
        }
        let mut m = Map::new();
        m.insert("heading".into(), head);
        for &p in &ps {
            let cur = d.dom.get(p, "paraPrIDRef").unwrap_or("0").to_string();
            let new = d.parapr(&cur, &m)?;
            d.dom.set(p, "paraPrIDRef", &new);
            d.touch(Some(p));
        }
        Ok(format!("{}곳 목록({kind})", ps.len()))
    }

    fn op_field(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let name = o.get("name").ok_or("'name'")?.as_str().ok_or("미지원: field name 형식")?.to_string();
        let help = match o.get("help") {
            None => name.clone(),
            Some(v) => v.as_str().ok_or("미지원: field help 형식")?.to_string(),
        };
        let text = match o.get("text") {
            None => String::new(),
            Some(v) => py_str(v)?,
        };
        let (p, pos) = self.point(d, o)?;
        let items = explode(&mut d.dom, p);
        let ra = Self::run_at(&items, pos);
        let rest = format!("Direction:wstring:{}:{help} HelpState:wstring:0: ", help.chars().count());
        let (fid, fieldid) = (self.rid(), self.rid());
        let c1 = d.dom.new_el("hp:ctrl", &[]);
        let fb = d.dom.sub(c1, "hp:fieldBegin", &[("id", &fid), ("type", "CLICK_HERE"), ("name", &name), ("editable", "1"), ("dirty", "1"), ("zorder", "-1"), ("fieldid", &fieldid)]);
        let ps = d.dom.sub(fb, "hp:parameters", &[("cnt", "3"), ("name", "")]);
        let ip = d.dom.sub(ps, "hp:integerParam", &[("name", "Prop")]);
        d.dom.n[ip].text = Some("9".into());
        let cmd = d.dom.sub(ps, "hp:stringParam", &[("name", "Command"), ("xml:space", "preserve")]);
        d.dom.n[cmd].text = Some(format!("Clickhere:set:{}:{rest} ", rest.chars().count() + 1));
        let dp = d.dom.sub(ps, "hp:stringParam", &[("name", "Direction")]);
        d.dom.n[dp].text = Some(help);
        let c2 = d.dom.new_el("hp:ctrl", &[]);
        d.dom.sub(c2, "hp:fieldEnd", &[("beginIDRef", &fid), ("fieldid", &fieldid)]);
        let mut new = vec![Item { kind: Kind::Obj(c1), run: ra.clone() }];
        new.extend(text.chars().map(|c| Item::ch(c, &ra)));
        new.push(Item { kind: Kind::Obj(c2), run: ra.clone() });
        new.push(Item::empty(&ra));
        self.insert_items(d, p, pos, new);
        Ok(format!("누름틀 {name}"))
    }

    fn op_fill(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let f = o["fields"].as_object().ok_or("fields")?;
        let mut have = self.fields(d);
        let miss: Vec<&String> = f.keys().filter(|k| !have.iter().any(|h| h.0.as_deref() == Some(k.as_str()))).collect();
        if !miss.is_empty() {
            let mut names: Vec<String> = vec![];
            for h in &have {
                let n = h.0.clone().ok_or("미지원: 이름 없는 누름틀")?;
                if !names.contains(&n) {
                    names.push(n);
                }
            }
            names.sort();
            let rep = |v: Vec<&String>| -> R<String> {
                let mut parts = vec![];
                for x in v {
                    if x.chars().any(|c| c == '\'' || c == '"' || c == '\\' || (c as u32) < 0x20 || c == '\u{7f}') {
                        return Err("미지원: 누름틀 이름 표기".into());
                    }
                    parts.push(format!("'{x}'"));
                }
                Ok(format!("[{}]", parts.join(", ")))
            };
            return Err(format!("없는 누름틀: {}. 있는 누름틀: {}", rep(miss)?, rep(names.iter().collect())?));
        }
        for (name, val) in f {
            let spots: Vec<(Id, usize, usize)> = have.iter().filter(|h| h.0.as_deref() == Some(name.as_str())).map(|h| (h.1, h.2, h.3)).collect();
            let text = py_str(val)?;
            for &(p, b, e) in spots.iter().rev() {
                let mut items = explode(&mut d.dom, p);
                let mut ra = items[b].run.clone();
                if let Some(i) = items[b + 1..e].iter().find(|i| matches!(i.kind, Kind::Ch(_) | Kind::Mark(_))) {
                    ra = i.run.clone();
                }
                let new: Vec<Item> = text.chars().map(|c| Item::ch(c, &ra)).collect();
                items.splice(b + 1..e, new);
                implode(&mut d.dom, p, items);
                d.touch(Some(p));
            }
            have = self.fields(d);
        }
        Ok(format!("누름틀 {}개 채움", f.len()))
    }

    fn op_style(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let name = o["name"].as_str().ok_or("name")?.to_string();
        let st = match d.style_by(Some(&name), None)? {
            Some(s) => s,
            None => {
                let l = d.reflist("styles")?;
                let mut names: Vec<String> = vec![];
                for &s in &d.dom.n[l].children {
                    let n = d.dom.get(s, "name").ok_or("미지원: 이름 없는 스타일")?.to_string();
                    if !names.contains(&n) {
                        names.push(n);
                    }
                }
                return Err(format!("스타일 '{name}'이 없습니다. 있는 스타일: {}", names.join(", ")));
            }
        };
        let sid = d.dom.get(st, "id").ok_or("미지원: 스타일 id")?.to_string();
        let spp = d.dom.get(st, "paraPrIDRef").ok_or("미지원: 스타일 paraPrIDRef")?.to_string();
        let scp = d.dom.get(st, "charPrIDRef").ok_or("미지원: 스타일 charPrIDRef")?.to_string();
        let mut ps: Vec<Id> = vec![];
        for (p, _, _) in self.target_ranges(d, o)? {
            if !ps.contains(&p) {
                ps.push(p);
            }
        }
        for &p in &ps {
            d.dom.set(p, "styleIDRef", &sid);
            d.dom.set(p, "paraPrIDRef", &spp);
            let mut items = explode(&mut d.dom, p);
            for it in items.iter_mut() {
                if matches!(it.kind, Kind::Ch(_) | Kind::Mark(_) | Kind::Empty) {
                    match it.run.iter_mut().find(|x| x.0 == "charPrIDRef") {
                        Some(x) => x.1 = scp.clone(),
                        None => it.run.push(("charPrIDRef".into(), scp.clone())),
                    }
                }
            }
            implode(&mut d.dom, p, items);
            d.touch(Some(p));
        }
        Ok(format!("{}곳 스타일 '{name}'", ps.len()))
    }

    fn op_text(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let (p, pos) = self.point(d, o)?;
        let text = py_str(o.get("text").ok_or("'text'")?)?;
        let lines: Vec<&str> = text.split('\n').collect();
        let items = explode(&mut d.dom, p);
        let ra = Self::run_at(&items, pos);
        let pos = pos.min(items.len());
        let tail = items[pos..].to_vec();
        let mut head = items[..pos].to_vec();
        head.extend(lines[0].chars().map(|c| Item::ch(c, &ra)));
        if lines.len() == 1 {
            head.extend(tail);
            if head.is_empty() {
                head.push(Item::empty(&ra));
            }
            implode(&mut d.dom, p, head);
            d.touch(Some(p));
            return Ok("글 넣음".into());
        }
        if head.is_empty() {
            head.push(Item::empty(&ra));
        }
        implode(&mut d.dom, p, head);
        d.touch(Some(p));
        let mut cur = p;
        for (k, line) in lines.iter().enumerate().skip(1) {
            let q = self.new_para_after(d, cur, None);
            let mut body: Vec<Item> = line.chars().map(|c| Item::ch(c, &ra)).collect();
            if k == lines.len() - 1 {
                body.extend(tail.clone());
            }
            if body.is_empty() {
                body.push(Item::empty(&ra));
            }
            implode(&mut d.dom, q, body);
            cur = q;
        }
        Ok(format!("글 넣음({}문단)", lines.len()))
    }

    fn note(&mut self, d: &mut Doc, o: &Map<String, Value>, tag: &str, eng: &str, numtype: &str) -> R<()> {
        let (p, pos) = self.point(d, o)?;
        let st = match d.style_by(None, Some(eng))? { Some(s) => Some(s), None => d.base_style()? };
        let g = |d: &Doc, k: &str| st.and_then(|s| d.dom.get(s, k)).unwrap_or("0").to_string();
        let full = format!("hp:{tag}");
        let n = d.dom.iter_tag(d.sections[0], &full).len() + 1;
        let text = py_str(o.get("text").ok_or("'text'")?)?;
        let c = d.dom.new_el("hp:ctrl", &[]);
        let iid = self.rid();
        let note = d.dom.sub(c, &full, &[("number", &n.to_string()), ("suffixChar", "41"), ("instId", &iid)]);
        let sub = d.dom.sub(note, "hp:subList", &[("id", ""), ("textDirection", "HORIZONTAL"), ("lineWrap", "BREAK"), ("vertAlign", "TOP"), ("linkListIDRef", "0"), ("linkListNextIDRef", "0"), ("textWidth", "0"), ("textHeight", "0"), ("hasTextRef", "0"), ("hasNumRef", "0")]);
        let (pp, sid, cp) = (g(d, "paraPrIDRef"), if st.is_some() { g(d, "id") } else { "0".into() }, g(d, "charPrIDRef"));
        let q = d.dom.sub(sub, "hp:p", &[("id", "0"), ("paraPrIDRef", &pp), ("styleIDRef", &sid), ("pageBreak", "0"), ("columnBreak", "0"), ("merged", "0")]);
        let look = pick(o, &CHAR_KEYS);
        let qcp = if look.is_empty() { cp } else { d.charpr(&cp, &look)? };
        let qa = ra0(&qcp);
        let pk = pick(o, &PARA_KEYS);
        if !pk.is_empty() {
            let np = d.parapr(&pp, &pk)?;
            d.dom.set(q, "paraPrIDRef", &np);
        }
        let an = d.dom.new_el("hp:ctrl", &[]);
        let a = d.dom.sub(an, "hp:autoNum", &[("num", &n.to_string()), ("numType", numtype)]);
        d.dom.sub(a, "hp:autoNumFormat", &[("type", "DIGIT"), ("userChar", ""), ("prefixChar", ""), ("suffixChar", ")"), ("supscript", "0")]);
        let mut items = vec![Item { kind: Kind::Obj(an), run: qa.clone() }];
        items.extend(format!(" {text}").chars().map(|ch| Item::ch(ch, &qa)));
        implode(&mut d.dom, q, items);
        let its = explode(&mut d.dom, p);
        let ra = Self::run_at(&its, pos);
        self.insert_items(d, p, pos, vec![Item { kind: Kind::Obj(c), run: ra }]);
        Ok(())
    }

    fn op_page_number_restart(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let (p, pos) = self.point(d, o)?;
        let n = match o.get("number") { Some(v) => py_int(v)?, None => 1 };
        let ctrl = d.dom.new_el("hp:ctrl", &[]);
        d.dom.sub(ctrl, "hp:newNum", &[("num", &n.to_string()), ("numType", "PAGE")]);
        let items = explode(&mut d.dom, p);
        let ra = Self::run_at(&items, pos);
        self.insert_items(d, p, pos, vec![Item { kind: Kind::Obj(ctrl), run: ra }]);
        Ok(format!("쪽 번호 {n}부터 다시"))
    }

    fn op_page_hide(&mut self, d: &mut Doc, o: &Map<String, Value>) -> R<String> {
        let b = |k: &str, dflt: bool| if o.get(k).map(truthy).unwrap_or(dflt) { "1" } else { "0" };
        let ctrl = d.dom.new_el("hp:ctrl", &[]);
        d.dom.sub(ctrl, "hp:pageHiding", &[("hideHeader", b("header", true)), ("hideFooter", b("footer", false)), ("hideMasterPage", b("master", false)), ("hideBorder", b("border", false)), ("hideFill", b("fill", false)), ("hidePageNum", b("page_number", true))]);
        if ["after", "before", "para_end", "at"].iter().any(|k| o.contains_key(*k)) {
            let (p, pos) = self.point(d, o)?;
            let items = explode(&mut d.dom, p);
            let ra = Self::run_at(&items, pos);
            self.insert_items(d, p, pos, vec![Item { kind: Kind::Obj(ctrl), run: ra }]);
        } else {
            let s0 = d.sections[0];
            d.put_head_ctrl(s0, ctrl)?;
        }
        Ok("감추기".into())
    }

    fn headfoot(&mut self, d: &mut Doc, o: &Map<String, Value>, tag: &str) -> R<()> {
        let page = match sval(o, "page")?.unwrap_or("both".into()).as_str() {
            "both" => "BOTH", "even" => "EVEN", "odd" => "ODD", x => return Err(format!("page {x}")),
        };
        let st = match d.style_by(None, Some("Header"))? {
            Some(s) => Some(s),
            None => match d.style_by(Some("머리말"), None)? { Some(s) => Some(s), None => d.base_style()? },
        };
        let g = |d: &Doc, k: &str| st.and_then(|s| d.dom.get(s, k)).unwrap_or("0").to_string();
        let mut pp = g(d, "paraPrIDRef");
        if let Some(a) = o.get("align") {
            let mut m = Map::new();
            m.insert("align".into(), a.clone());
            pp = d.parapr(&pp, &m)?;
        }
        let sid = g(d, "id");
        let cp = g(d, "charPrIDRef");
        let full = format!("hp:{tag}");
        let secprs = d.secprs();
        for (sec, sp) in d.sections.clone().into_iter().zip(secprs) {
            let old = d.dom.iter_tag(sec, &full).into_iter().find(|&h| d.dom.get(h, "applyPageType") == Some(page));
            let ra = ra0(&cp);
            let sub = match old {
                Some(old) => {
                    let sub = d.dom.find(old, "hp:subList").ok_or("subList")?;
                    for p in d.dom.findall(sub, "hp:p") {
                        d.dom.detach(p);
                    }
                    sub
                }
                None => {
                    let sp = sp.ok_or("secPr 없음")?;
                    let mut mx = 0i64;
                    for x in d.dom.iter(sec) {
                        let l = d.dom.local(x);
                        if l == "header" || l == "footer" {
                            if let Some(v) = d.dom.get(x, "id").filter(|v| !v.is_empty() && v.chars().all(|c| c.is_ascii_digit())) {
                                mx = mx.max(v.parse().unwrap_or(0));
                            }
                        }
                    }
                    let el = d.dom.new_el(&full, &[("id", &(mx + 1).to_string()), ("applyPageType", page)]);
                    let pr = d.dom.find(sp, "hp:pagePr").ok_or("pagePr")?;
                    let m = d.dom.find(pr, "hp:margin").ok_or("margin")?;
                    let tw = d.text_width(sp)?.to_string();
                    let th = d.dom.get(m, if tag == "header" { "header" } else { "footer" }).ok_or("머리말 여백 없음")?.to_string();
                    let sub = d.dom.sub(el, "hp:subList", &[("id", ""), ("textDirection", "HORIZONTAL"), ("lineWrap", "BREAK"), ("vertAlign", if tag == "header" { "TOP" } else { "BOTTOM" }), ("linkListIDRef", "0"), ("linkListNextIDRef", "0"), ("textWidth", &tw), ("textHeight", &th), ("hasTextRef", "0"), ("hasNumRef", "0")]);
                    let ctrl = d.dom.new_el("hp:ctrl", &[]);
                    d.dom.append(ctrl, el);
                    d.put_head_ctrl(sec, ctrl)?;
                    sub
                }
            };
            let text = sval(o, "text")?.unwrap_or_default();
            for line in text.split('\n') {
                let p = d.dom.sub(sub, "hp:p", &[("id", "0"), ("paraPrIDRef", &pp), ("styleIDRef", &sid), ("pageBreak", "0"), ("columnBreak", "0"), ("merged", "0")]);
                let mut it: Vec<Item> = line.chars().map(|c| Item::ch(c, &ra)).collect();
                if it.is_empty() {
                    it.push(Item::empty(&ra));
                }
                implode(&mut d.dom, p, it);
            }
        }
        Ok(())
    }
}

fn image_info(b: &[u8]) -> Option<(&'static str, u32, u32)> {
    if b.len() > 24 && b.starts_with(b"\x89PNG\r\n\x1a\n") {
        let w = u32::from_be_bytes(b[16..20].try_into().ok()?);
        let h = u32::from_be_bytes(b[20..24].try_into().ok()?);
        return Some(("png", w, h));
    }
    if b.len() > 10 && b.starts_with(b"GIF8") {
        return Some(("gif", u16::from_le_bytes([b[6], b[7]]) as u32, u16::from_le_bytes([b[8], b[9]]) as u32));
    }
    if b.len() > 26 && b.starts_with(b"BM") {
        let w = i32::from_le_bytes(b[18..22].try_into().ok()?);
        let h = i32::from_le_bytes(b[22..26].try_into().ok()?);
        return Some(("bmp", w.unsigned_abs(), h.unsigned_abs()));
    }
    if b.len() > 4 && b[0] == 0xFF && b[1] == 0xD8 {
        let mut i = 2;
        while i + 9 < b.len() {
            if b[i] != 0xFF {
                return None;
            }
            let m = b[i + 1];
            if m == 0xFF {
                i += 1;
                continue;
            }
            let len = u16::from_be_bytes([b[i + 2], b[i + 3]]) as usize;
            if (0xC0..=0xCF).contains(&m) && m != 0xC4 && m != 0xC8 && m != 0xCC {
                let h = u16::from_be_bytes([b[i + 5], b[i + 6]]) as u32;
                let w = u16::from_be_bytes([b[i + 7], b[i + 8]]) as u32;
                return Some(("jpeg", w, h));
            }
            i += 2 + len;
        }
    }
    None
}
