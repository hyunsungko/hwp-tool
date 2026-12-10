use crate::doc::cell_name;
use crate::formmap::{norm, ph_fullmatch, Spots, SECTIONS};
use crate::py::{blank, repr_list, to_str};
use indexmap::IndexMap;
use serde_json::{json, Map, Value};
use std::collections::HashMap;

pub struct Plan {
    pub ops: Option<Vec<Value>>,
    pub problems: Vec<String>,
    pub report: Vec<String>,
}

#[derive(Clone, Copy)]
enum Sec {
    Cells,
    Rows,
    Fields,
    Placeholders,
}

impl Sec {
    fn name(self) -> &'static str {
        match self {
            Sec::Cells => "cells",
            Sec::Rows => "rows",
            Sec::Fields => "fields",
            Sec::Placeholders => "placeholders",
        }
    }
}

fn keys(spots: &Spots, sec: Sec) -> Vec<String> {
    match sec {
        Sec::Cells => spots.cells.keys().cloned().collect(),
        Sec::Rows => spots.rows.keys().cloned().collect(),
        Sec::Fields => spots.fields.keys().cloned().collect(),
        Sec::Placeholders => spots.placeholders.keys().cloned().collect(),
    }
}

fn resolve(spots: &Spots, sec: Sec, key: &str) -> Option<String> {
    let mut names: HashMap<String, String> = HashMap::new();
    for k in keys(spots, sec) {
        names.insert(norm(&k), k);
    }
    let mut k = key.to_string();
    if let Sec::Placeholders = sec {
        if let Some(m) = ph_fullmatch(crate::py::strip(&k)) {
            k = m;
        }
    }
    names.get(&norm(&k)).cloned()
}

fn section<'a>(data: &'a Map<String, Value>, name: &str) -> Result<Vec<(&'a String, &'a Value)>, String> {
    match data.get(name) {
        None | Some(Value::Null) => Ok(vec![]),
        Some(Value::Object(m)) => Ok(m.iter().collect()),
        Some(Value::Array(a)) if a.is_empty() => Ok(vec![]),
        Some(Value::String(s)) if s.is_empty() => Ok(vec![]),
        Some(Value::Bool(false)) => Ok(vec![]),
        Some(Value::Number(n)) if n.as_f64() == Some(0.0) => Ok(vec![]),
        Some(_) => Err(format!("미지원: {name} 묶음이 {{이름: 값}}이 아님")),
    }
}

pub fn plan(spots: &Spots, data: &Map<String, Value>) -> Result<Plan, String> {
    let mut problems: Vec<String> = vec![];
    let mut report: Vec<String> = vec![];
    for k in data.keys() {
        if !SECTIONS.contains(&k.as_str()) {
            problems.push(format!("알 수 없는 묶음 '{k}'. 쓸 수 있는 것: {}", repr_list(&SECTIONS.iter().map(|s| s.to_string()).collect::<Vec<_>>())));
        }
    }
    let mut ops_ph: Vec<Value> = vec![];
    let mut ops_fields: IndexMap<String, String> = IndexMap::new();
    let mut ops_rows: Vec<Value> = vec![];
    let mut ops_cells: Vec<Value> = vec![];

    let need = |problems: &mut Vec<String>, sec: Sec, key: &str| -> Option<String> {
        let got = resolve(spots, sec, key);
        if got.is_none() {
            problems.push(format!("{}에 '{}'이(가) 없습니다. 있는 것: {}", sec.name(), key, repr_list(&keys(spots, sec))));
        }
        got
    };

    for (key, val) in section(data, "placeholders")? {
        if blank(val) {
            continue;
        }
        if let Some(got) = need(&mut problems, Sec::Placeholders, key) {
            let v = to_str(val)?;
            for raw in &spots.placeholders[&got].raw {
                ops_ph.push(json!({"op": "replace", "find": raw, "to": v}));
            }
            report.push(format!("자리표시 {got} → {v}"));
        }
    }

    for (key, val) in section(data, "fields")? {
        if blank(val) {
            continue;
        }
        if let Some(got) = need(&mut problems, Sec::Fields, key) {
            let v = to_str(val)?;
            ops_fields.insert(got.clone(), v.clone());
            report.push(format!("누름틀 {got} → {v}"));
        }
    }

    let mut extras: HashMap<String, i64> = HashMap::new();
    for (key, val) in section(data, "rows")? {
        let Some(got) = need(&mut problems, Sec::Rows, key) else { continue };
        let rs = &spots.rows[&got];
        let mut names: HashMap<String, usize> = HashMap::new();
        for (i, h) in rs.header.iter().enumerate() {
            names.insert(norm(&h.name), i);
        }
        let Value::Array(list) = val else {
            problems.push(format!("rows '{key}'는 줄 목록이어야 합니다"));
            continue;
        };
        let mut lines: Vec<Vec<(i64, Value)>> = vec![];
        for (i, row) in list.iter().enumerate() {
            let i = i + 1;
            let mut cols: Vec<(i64, Value)> = vec![];
            let put = |cols: &mut Vec<(i64, Value)>, c: i64, v: Value| match cols.iter_mut().find(|x| x.0 == c) {
                Some(x) => x.1 = v,
                None => cols.push((c, v)),
            };
            match row {
                Value::Object(m) => {
                    for (hk, hv) in m {
                        match names.get(&norm(hk)) {
                            None => problems.push(format!(
                                "rows '{got}' {i}번째 줄: 머리 '{hk}'이(가) 없습니다. 있는 것: {}",
                                repr_list(&rs.header.iter().map(|x| x.name.clone()).collect::<Vec<_>>())
                            )),
                            Some(&h) => put(&mut cols, rs.header[h].col, hv.clone()),
                        }
                    }
                }
                Value::Array(a) => {
                    if a.len() > rs.header.len() {
                        problems.push(format!("rows '{got}' {i}번째 줄: 값 {}개인데 열은 {}개입니다", a.len(), rs.header.len()));
                    }
                    for (h, hv) in rs.header.iter().zip(a) {
                        put(&mut cols, h.col, hv.clone());
                    }
                }
                _ => problems.push(format!("rows '{got}' {i}번째 줄은 목록이나 {{머리: 값}}이어야 합니다")),
            }
            lines.push(cols.into_iter().filter(|(_, v)| !blank(v)).collect());
        }
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
        if lines.is_empty() {
            continue;
        }
        let empties = &rs.empty_rows;
        let extra = (lines.len() as i64 - empties.len() as i64).max(0);
        if extra > 0 && !rs.can_grow {
            problems.push(format!("rows '{got}': 빈 줄 {}개뿐인데 {}줄을 주셨고, 이 표는 줄을 늘릴 수 없습니다", empties.len(), lines.len()));
            continue;
        }
        let last = *empties.last().unwrap();
        if extra > 0 {
            ops_rows.push(json!({"op": "table.insert_row", "table": rs.table, "cell": cell_name(0, last - 1), "where": "below", "count": extra}));
        }
        extras.insert(got.clone(), extra);
        let slots: Vec<i64> = empties.iter().copied().chain((0..extra).map(|i| last + 1 + i)).collect();
        for (row_no, cols) in slots.iter().zip(&lines) {
            for (c, v) in cols {
                ops_rows.push(json!({"op": "table.cell_text", "table": rs.table, "cell": cell_name(*c, row_no - 1), "text": to_str(v)?}));
            }
        }
        report.push(format!("줄 목록 '{got}': 표 {}에 {}줄{}", rs.table, lines.len(), if extra > 0 { format!(" (줄 {extra}개 늘림)") } else { String::new() }));
    }

    for (key, val) in section(data, "totals")? {
        let Some(got) = need(&mut problems, Sec::Rows, key) else { continue };
        let rs = &spots.rows[&got];
        let Value::Object(m) = val else {
            problems.push(format!("totals '{key}'는 {{머리: 값}}이어야 합니다"));
            continue;
        };
        let Some(tot) = &rs.total else {
            if m.values().any(|v| !blank(v)) {
                problems.push(format!("totals '{got}': 합계 줄이 없는 표입니다"));
            }
            continue;
        };
        let mut names: HashMap<String, String> = HashMap::new();
        for h in tot.cells.keys() {
            names.insert(norm(h), h.clone());
        }
        let last = *rs.empty_rows.last().unwrap();
        let shift = if tot.row > last { extras.get(&got).copied().unwrap_or(0) } else { 0 };
        for (hk, hv) in m {
            if blank(hv) {
                continue;
            }
            let Some(h) = names.get(&norm(hk)) else {
                problems.push(format!(
                    "totals '{got}': 합계 줄에 '{hk}' 열의 빈 셀이 없습니다. 있는 것: {}",
                    repr_list(&tot.cells.keys().cloned().collect::<Vec<_>>())
                ));
                continue;
            };
            let col = rs.header.iter().find(|x| &x.name == h).map(|x| x.col).unwrap();
            let v = to_str(hv)?;
            ops_rows.push(json!({"op": "table.cell_text", "table": rs.table, "cell": cell_name(col, tot.row - 1 + shift), "text": v}));
            report.push(format!("합계 '{got}' {h} → {v}"));
        }
    }

    for (key, val) in section(data, "cells")? {
        if blank(val) {
            continue;
        }
        if let Some(got) = need(&mut problems, Sec::Cells, key) {
            let sp = &spots.cells[&got];
            let v = to_str(val)?;
            ops_cells.push(json!({"op": "table.cell_text", "table": sp.table, "cell": sp.target, "text": v}));
            report.push(format!("라벨 {got} → 표 {} {}: {v}", sp.table, sp.target));
        }
    }

    if !problems.is_empty() {
        return Ok(Plan { ops: None, problems, report });
    }
    let mut ops = ops_ph;
    if !ops_fields.is_empty() {
        let mut fm = Map::new();
        for (k, v) in ops_fields {
            fm.insert(k, json!(v));
        }
        ops.push(json!({"op": "fill", "fields": Value::Object(fm)}));
    }
    ops.extend(ops_rows);
    ops.extend(ops_cells);
    if ops.is_empty() {
        problems.push("채울 값이 없습니다(빈 값은 건너뜁니다)".into());
        return Ok(Plan { ops: None, problems, report });
    }
    Ok(Plan { ops: Some(ops), problems, report })
}
