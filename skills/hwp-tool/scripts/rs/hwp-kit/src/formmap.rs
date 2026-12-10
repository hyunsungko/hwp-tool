use crate::doc::{cell_name, explode, hp, int_attr, para_text, Doc, Item, OBJ};
use crate::dom::{Dom, Id};
use crate::py::{self, collapse};
use indexmap::IndexMap;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, HashMap};

const TOTAL: &[&str] = &["계", "합계", "총계", "소계", "합"];
const UNITS: &[&str] = &["명", "원", "개", "%", "회", "건", "시간", "천원", "만원", "권"];
const SUM_WORDS: &[&str] = &["수량", "금액", "합계", "인원", "건수", "개수", "점수", "비용", "단가", "횟수"];
const SUM_ENDS: &[char] = &['액', '수', '량', '원', '명'];
pub const SECTIONS: &[&str] = &["cells", "rows", "totals", "fields", "placeholders"];

pub fn norm(s: &str) -> String {
    py::squash(s).trim_end_matches([':', '：']).to_string()
}

fn sum_hint(s: &str) -> bool {
    SUM_WORDS.iter().any(|w| s.contains(w)) || s.chars().last().is_some_and(|c| SUM_ENDS.contains(&c))
}

fn digits_only(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || ('０'..='９').contains(&c) || matches!(c, '.' | ',' | '-'))
}

pub struct Ph {
    pub start: usize,
    pub end: usize,
    pub name: String,
}

pub fn placeholders(text: &str) -> Vec<Ph> {
    let cs: Vec<char> = text.chars().collect();
    let mut out = vec![];
    let mut i = 0;
    while i + 1 < cs.len() {
        if let Some(m) = ph_at(&cs, i) {
            i = m.end;
            out.push(m);
        } else {
            i += 1;
        }
    }
    out
}

fn ph_at(cs: &[char], i: usize) -> Option<Ph> {
    if cs.get(i) != Some(&'{') || cs.get(i + 1) != Some(&'{') {
        return None;
    }
    let s = i + 2;
    let k = (s..cs.len()).find(|&j| cs[j] == '{' || cs[j] == '}')?;
    if k == s || cs[k] != '}' || cs.get(k + 1) != Some(&'}') {
        return None;
    }
    let region = &cs[s..k];
    let lead = region.iter().take_while(|&&c| py::ws(c)).count().min(region.len() - 1);
    let last = region.iter().rposition(|&c| !py::ws(c)).map(|x| x + 1).unwrap_or(0);
    let stop = last.max(lead + 1);
    Some(Ph { start: i, end: k + 2, name: region[lead..stop].iter().collect() })
}

pub fn ph_fullmatch(s: &str) -> Option<String> {
    let cs: Vec<char> = s.chars().collect();
    let m = ph_at(&cs, 0)?;
    (m.end == cs.len()).then_some(m.name)
}

#[derive(Clone)]
struct Cell {
    r: i64,
    c: i64,
    rs: i64,
    cs: i64,
    text: String,
    empty: bool,
}

impl Cell {
    fn addr(&self) -> String {
        cell_name(self.c, self.r)
    }
}

struct Table {
    rows: i64,
    cols: i64,
    info: BTreeMap<(i64, i64), Cell>,
}

pub struct Head {
    pub name: String,
    pub col: i64,
    pub cell: String,
}

pub struct Total {
    pub row: i64,
    pub label: String,
    pub cells: IndexMap<String, String>,
    pub sum_columns: Vec<String>,
}

pub struct RowTable {
    pub table: i64,
    pub header: Vec<Head>,
    pub empty_rows: Vec<i64>,
    pub can_grow: bool,
    pub total: Option<Total>,
}

pub struct LabelCell {
    pub table: i64,
    pub label_cell: String,
    pub target: String,
    pub below: bool,
}

pub struct Placeholder {
    pub raw: Vec<String>,
    pub count: i64,
    pub place: String,
}

pub struct Field {
    pub count: i64,
    pub current: String,
    pub place: String,
}

pub struct Spots {
    pub file: String,
    pub cells: IndexMap<String, LabelCell>,
    pub rows: IndexMap<String, RowTable>,
    pub placeholders: IndexMap<String, Placeholder>,
    pub fields: IndexMap<String, Field>,
    pub notes: Vec<String>,
}

pub fn unique<T>(d: &IndexMap<String, T>, key: &str) -> String {
    if !d.contains_key(key) {
        return key.to_string();
    }
    let mut n = 2;
    while d.contains_key(&format!("{key}#{n}")) {
        n += 1;
    }
    format!("{key}#{n}")
}

fn cell_text(d: &Dom, tc: Id) -> (String, bool) {
    let raw = match d.find(tc, &hp("subList")) {
        Some(sub) => d.findall(sub, &hp("p")).iter().map(|&p| para_text(d, p)).collect::<Vec<_>>().join(" "),
        None => String::new(),
    };
    let obj = raw.contains(OBJ);
    (collapse(&raw.replace(OBJ, "")), obj)
}

fn load_table(d: &Dom, tbl: Id) -> Result<Table, String> {
    let rows = int_attr(d, Some(tbl), "rowCnt", None)?;
    let cols = int_attr(d, Some(tbl), "colCnt", None)?;
    let mut info = BTreeMap::new();
    for tr in d.findall(tbl, &hp("tr")) {
        for tc in d.findall(tr, &hp("tc")) {
            let a = d.find(tc, &hp("cellAddr"));
            let s = d.find(tc, &hp("cellSpan"));
            let (text, obj) = cell_text(d, tc);
            let cell = Cell {
                c: int_attr(d, a, "colAddr", None)?,
                r: int_attr(d, a, "rowAddr", None)?,
                cs: int_attr(d, s, "colSpan", None)?,
                rs: int_attr(d, s, "rowSpan", None)?,
                empty: text.is_empty() && !obj,
                text,
            };
            info.insert((cell.r, cell.c), cell);
        }
    }
    Ok(Table { rows, cols, info })
}

fn row_of(t: &Table, r: i64) -> Vec<&Cell> {
    let mut v: Vec<&Cell> = t.info.values().filter(|x| x.r == r).collect();
    v.sort_by_key(|x| x.c);
    v
}

fn rows_spot(n: i64, t: &Table) -> Option<RowTable> {
    let head = row_of(t, 0);
    if head.len() < 2 || head.len() as i64 != t.cols || head.iter().any(|h| h.text.is_empty()) {
        return None;
    }
    if head.iter().enumerate().any(|(i, h)| h.cs > 1 || h.rs > 1 || h.c != i as i64) {
        return None;
    }
    let mut empties = vec![];
    let mut total: Option<(i64, Vec<&Cell>)> = None;
    for r in 1..t.rows {
        let row = row_of(t, r);
        if row.is_empty() {
            continue;
        }
        if TOTAL.contains(&norm(&row[0].text).as_str()) {
            total = Some((r, row));
            continue;
        }
        let regular = row.len() == head.len() && row.iter().all(|v| v.cs == 1 && v.rs == 1);
        if regular && row.iter().all(|v| v.empty) {
            empties.push(r);
        }
    }
    if empties.is_empty() || (empties.len() == 1 && total.is_none()) {
        return None;
    }
    let grow = !t.info.values().any(|v| v.r >= 1 && v.rs > 1);
    let total = total.map(|(r, row)| {
        let mut cells = IndexMap::new();
        for h in &head {
            let c = h.c;
            let cov = row.iter().find(|v| v.c <= c && c < v.c + v.cs);
            if let Some(cov) = cov {
                if cov.empty && cov.cs == 1 {
                    cells.insert(h.text.clone(), cov.addr());
                }
            }
        }
        let sum_columns = cells.keys().filter(|k| sum_hint(k)).cloned().collect();
        Total { row: r + 1, label: row[0].text.clone(), cells, sum_columns }
    });
    Some(RowTable {
        table: n,
        header: head.iter().map(|h| Head { name: h.text.clone(), col: h.c, cell: h.addr() }).collect(),
        empty_rows: empties.iter().map(|r| r + 1).collect(),
        can_grow: grow,
        total,
    })
}

fn label_spots(n: i64, t: &Table, out: &mut IndexMap<String, LabelCell>) {
    for ((r, c), v) in &t.info {
        let nt = norm(&v.text);
        if nt.is_empty() || nt.chars().count() > 14 || UNITS.contains(&nt.as_str()) || !placeholders(&v.text).is_empty() || digits_only(&nt) {
            continue;
        }
        let right = t.info.get(&(*r, c + v.cs));
        let below = t.info.get(&(r + v.rs, *c));
        let (target, is_below) = match (right, below) {
            (Some(rt), _) if rt.empty => (rt, false),
            (_, Some(bl)) if bl.empty && right.is_none_or(|rt| !rt.empty) => (bl, true),
            _ => continue,
        };
        let key = unique(out, &v.text);
        out.insert(key, LabelCell { table: n, label_cell: v.addr(), target: target.addr(), below: is_below });
    }
}

fn locate(d: &Dom, p: Id, tbl_no: &HashMap<Id, i64>) -> Result<String, String> {
    let tc_t = hp("tc");
    let tbl_t = hp("tbl");
    let mut a = d.parent(p);
    while let Some(anc) = a {
        if d.tag(anc) == tc_t {
            let mut b = d.parent(anc);
            while let Some(x) = b {
                if d.tag(x) == tbl_t {
                    break;
                }
                b = d.parent(x);
            }
            let tbl = b.ok_or("표 밖의 셀")?;
            let ad = d.find(anc, &hp("cellAddr"));
            let col = int_attr(d, ad, "colAddr", None)?;
            let row = int_attr(d, ad, "rowAddr", None)?;
            return Ok(format!("표 {} {}", tbl_no[&tbl], cell_name(col, row)));
        }
        a = d.parent(anc);
    }
    Ok("본문".into())
}

fn fields(d: &Dom, paras: &[Id]) -> Vec<(Option<String>, Vec<(Id, usize, usize)>)> {
    let mut out: Vec<(Option<String>, Vec<(Id, usize, usize)>)> = vec![];
    for &p in paras {
        let items = explode(d, p);
        let mut begins: HashMap<Option<String>, (Option<String>, usize)> = HashMap::new();
        for (k, it) in items.iter().enumerate() {
            let Item::Obj(el) = it else { continue };
            if d.local(*el) != "ctrl" || d.kids(*el).is_empty() {
                continue;
            }
            let c = d.kids(*el)[0];
            if d.local(c) == "fieldBegin" && d.get(c, "type") == Some("CLICK_HERE") {
                begins.insert(d.get(c, "id").map(String::from), (d.get(c, "name").map(String::from), k));
            } else if d.local(c) == "fieldEnd" {
                let key = d.get(c, "beginIDRef").map(String::from);
                if let Some((name, b)) = begins.remove(&key) {
                    match out.iter_mut().find(|(n, _)| *n == name) {
                        Some((_, v)) => v.push((p, b, k)),
                        None => out.push((name, vec![(p, b, k)])),
                    }
                }
            }
        }
    }
    out
}

pub fn scan(path: &std::path::Path, doc: &Doc) -> Result<Spots, String> {
    let d = &doc.dom;
    let file = path.to_string_lossy().rsplit(['/', '\\']).next().unwrap_or("").to_string();
    let mut spots = Spots { file, cells: IndexMap::new(), rows: IndexMap::new(), placeholders: IndexMap::new(), fields: IndexMap::new(), notes: vec![] };
    let tables = doc.all("tbl");
    let tbl_no: HashMap<Id, i64> = tables.iter().enumerate().map(|(i, &t)| (t, i as i64 + 1)).collect();
    for (i, &tbl) in tables.iter().enumerate() {
        let n = i as i64 + 1;
        let t = load_table(d, tbl)?;
        if let Some(rs) = rows_spot(n, &t) {
            let key = unique(&spots.rows, &collapse(&rs.header.iter().map(|h| h.name.as_str()).collect::<Vec<_>>().join("|")));
            if rs.total.as_ref().is_some_and(|t| t.cells.is_empty()) {
                spots.notes.push(format!("표 {n} 합계 줄에 채울 빈 셀이 없습니다"));
            }
            spots.rows.insert(key, rs);
        } else {
            label_spots(n, &t, &mut spots.cells);
        }
    }
    let paras = doc.all("p");
    for &p in &paras {
        let text = para_text(d, p).replace(OBJ, "");
        let cs: Vec<char> = text.chars().collect();
        for m in placeholders(&text) {
            let raw: String = cs[m.start..m.end].iter().collect();
            if !spots.placeholders.contains_key(&m.name) {
                let place = format!("{}: {}", locate(d, p, &tbl_no)?, py::head(&collapse(&text), 24));
                spots.placeholders.insert(m.name.clone(), Placeholder { raw: vec![], count: 0, place });
            }
            let sp = spots.placeholders.get_mut(&m.name).unwrap();
            sp.count += 1;
            if !sp.raw.contains(&raw) {
                sp.raw.push(raw);
            }
        }
    }
    for (name, occ) in fields(d, &paras) {
        let name = match name {
            Some(n) if !n.is_empty() => n,
            _ => {
                spots.notes.push("이름 없는 누름틀은 건너뜁니다".into());
                continue;
            }
        };
        let (p, b, k) = occ[0];
        let mut cur = String::new();
        for it in &explode(d, p)[b + 1..k] {
            if let Item::Ch(c) = it {
                cur.push(*c);
            }
        }
        let place = locate(d, p, &tbl_no)?;
        spots.fields.insert(name, Field { count: occ.len() as i64, current: cur, place });
    }
    Ok(spots)
}

fn strmap(keys: &[String]) -> Value {
    let mut m = Map::new();
    for k in keys {
        m.insert(k.clone(), json!(""));
    }
    Value::Object(m)
}

pub fn to_json(s: &Spots) -> Value {
    let mut cells = Map::new();
    for (k, v) in &s.cells {
        cells.insert(k.clone(), json!({"table": v.table, "label_cell": v.label_cell, "target": v.target, "where": if v.below {"below"} else {"right"}}));
    }
    let mut rows = Map::new();
    for (k, v) in &s.rows {
        let header: Vec<Value> = v.header.iter().map(|h| json!({"name": h.name, "col": h.col, "cell": h.cell})).collect();
        let total = match &v.total {
            None => Value::Null,
            Some(t) => {
                let mut cm = Map::new();
                for (a, b) in &t.cells {
                    cm.insert(a.clone(), json!(b));
                }
                json!({"row": t.row, "label": t.label, "cells": Value::Object(cm), "sum_columns": t.sum_columns})
            }
        };
        rows.insert(k.clone(), json!({"table": v.table, "header": header, "empty_rows": v.empty_rows, "can_grow": v.can_grow, "total": total}));
    }
    let mut phs = Map::new();
    for (k, v) in &s.placeholders {
        phs.insert(k.clone(), json!({"raw": v.raw, "count": v.count, "where": v.place}));
    }
    let mut fs = Map::new();
    for (k, v) in &s.fields {
        fs.insert(k.clone(), json!({"count": v.count, "current": v.current, "where": v.place}));
    }
    let spots = json!({"file": s.file, "cells": Value::Object(cells), "rows": Value::Object(rows), "placeholders": Value::Object(phs), "fields": Value::Object(fs), "notes": s.notes});
    json!({"spots": spots, "skeleton": skeleton(s)})
}

fn skeleton(s: &Spots) -> Value {
    let mut sk = Map::new();
    let mut rows = Map::new();
    let mut totals = Map::new();
    for (key, rs) in &s.rows {
        let names: Vec<String> = rs.header.iter().map(|h| h.name.clone()).collect();
        rows.insert(key.clone(), json!([strmap(&names)]));
        if let Some(t) = &rs.total {
            if !t.cells.is_empty() {
                let heads: Vec<String> = if t.sum_columns.is_empty() { t.cells.keys().cloned().collect() } else { t.sum_columns.clone() };
                totals.insert(key.clone(), strmap(&heads));
            }
        }
    }
    let parts = [
        ("cells", strmap(&s.cells.keys().cloned().collect::<Vec<_>>())),
        ("rows", Value::Object(rows)),
        ("totals", Value::Object(totals)),
        ("fields", strmap(&s.fields.keys().cloned().collect::<Vec<_>>())),
        ("placeholders", strmap(&s.placeholders.keys().cloned().collect::<Vec<_>>())),
    ];
    for (k, v) in parts {
        if v.as_object().is_some_and(|m| !m.is_empty()) {
            sk.insert(k.into(), v);
        }
    }
    Value::Object(sk)
}
