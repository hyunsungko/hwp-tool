use crate::doc::{hp, py_int, Doc};
use crate::dom::{Dom, Id};
use crate::py::strip;
use std::collections::{BTreeMap, HashMap};

pub const CELL_WORD: char = '\u{CE78}';

pub enum Block {
    P(String),
    Table(Vec<Vec<String>>),
}

pub enum Unit {
    Header(String, String),
    Footer(String, String),
    Note(String, String),
    Body(Block),
}

const MAX_CELLS: i64 = 100_000;

struct Heads {
    para: HashMap<String, (String, String, i64)>,
    numbering: HashMap<String, BTreeMap<i64, (i64, String, String)>>,
    bullet: HashMap<String, String>,
    count: HashMap<Option<String>, BTreeMap<i64, i64>>,
    outline: Option<String>,
    foot_n: i64,
    end_n: i64,
    top: Vec<(String, String)>,
    bottom: Vec<(String, String)>,
    foot: Vec<(String, String)>,
    end: Vec<(String, String)>,
}

fn roman(mut n: i64) -> String {
    let mut out = String::new();
    for (v, s) in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

fn cycle(chars: &[char], n: i64) -> String {
    if n < 1 {
        return n.to_string();
    }
    chars[((n - 1) as usize) % chars.len()].to_string()
}

fn run(base: u32, len: u32) -> Vec<char> {
    (0..len).map(|i| char::from_u32(base + i).unwrap()).collect()
}

fn number_text(fmt: &str, n: i64) -> String {
    match fmt {
        "CIRCLED_DIGIT" => match n {
            1..=20 => char::from_u32(0x2460 + (n - 1) as u32).unwrap().to_string(),
            21..=35 => char::from_u32(0x3251 + (n - 21) as u32).unwrap().to_string(),
            36..=50 => char::from_u32(0x32B1 + (n - 36) as u32).unwrap().to_string(),
            _ => n.to_string(),
        },
        "ROMAN_CAPITAL" => roman(n),
        "ROMAN_SMALL" => roman(n).to_lowercase(),
        "LATIN_CAPITAL" => cycle(&run('A' as u32, 26), n),
        "LATIN_SMALL" => cycle(&run('a' as u32, 26), n),
        "CIRCLED_LATIN_CAPITAL" => cycle(&run(0x24B6, 26), n),
        "CIRCLED_LATIN_SMALL" => cycle(&run(0x24D0, 26), n),
        "HANGUL_SYLLABLE" => cycle(&"가나다라마바사아자차카타파하".chars().collect::<Vec<_>>(), n),
        "CIRCLED_HANGUL_SYLLABLE" => cycle(&run(0x326E, 14), n),
        "HANGUL_JAMO" => cycle(&"ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ".chars().collect::<Vec<_>>(), n),
        "CIRCLED_HANGUL_JAMO" => cycle(&run(0x3260, 14), n),
        "HANGUL_PHONETIC" => cycle(&"일이삼사오육칠팔구십".chars().collect::<Vec<_>>(), n),
        "IDEOGRAPH" => cycle(&"一二三四五六七八九十".chars().collect::<Vec<_>>(), n),
        "CIRCLED_IDEOGRAPH" => cycle(&run(0x3280, 10), n),
        _ => n.to_string(),
    }
}

fn bullet_char(s: &str) -> String {
    s.chars()
        .map(|x| match x as u32 {
            0xF06C => '\u{25CF}',
            0xF06E => '\u{25A0}',
            0xF075 => '\u{25C6}',
            0xF0A7 => '\u{25AA}',
            0xF0B7 => '\u{2022}',
            0xF0D8 => '\u{27A2}',
            0xF0FC => '\u{2713}',
            0xE000..=0xF8FF => '\u{2022}',
            _ => x,
        })
        .collect()
}

impl Heads {
    fn new(d: &Dom, header: Option<Id>) -> Result<Heads, String> {
        let mut h = Heads {
            para: HashMap::new(),
            numbering: HashMap::new(),
            bullet: HashMap::new(),
            count: HashMap::new(),
            outline: None,
            foot_n: 0,
            end_n: 0,
            top: vec![],
            bottom: vec![],
            foot: vec![],
            end: vec![],
        };
        let Some(root) = header else { return Ok(h) };
        for el in d.iter(root) {
            match d.local(el) {
                "paraPr" => {
                    if let Some(x) = d.iter(el).into_iter().find(|&x| d.local(x) == "heading") {
                        let ty = d.get(x, "type").unwrap_or("NONE");
                        if ty != "NONE" {
                            let level = match d.get(x, "level") {
                                Some(v) => py_int(v)?,
                                None => 0,
                            };
                            let key = d.get(el, "id").ok_or("미지원: id 없는 문단 모양")?.to_string();
                            h.para.insert(key, (ty.to_string(), d.get(x, "idRef").unwrap_or("0").to_string(), level));
                        }
                    }
                }
                "numbering" => {
                    let mut lv = BTreeMap::new();
                    for &x in d.kids(el) {
                        if d.local(x) != "paraHead" {
                            continue;
                        }
                        let level = match d.get(x, "level") {
                            Some(v) => py_int(v)?,
                            None => 1,
                        };
                        let start = match d.get(x, "start") {
                            Some(v) => py_int(v)?,
                            None => 1,
                        };
                        lv.insert(level, (start, d.get(x, "numFormat").unwrap_or("DIGIT").to_string(), d.text(x).to_string()));
                    }
                    let key = d.get(el, "id").ok_or("미지원: id 없는 번호 모양")?.to_string();
                    h.numbering.insert(key, lv);
                }
                "bullet" => {
                    let key = d.get(el, "id").ok_or("미지원: id 없는 글머리표")?.to_string();
                    h.bullet.insert(key, d.get(el, "char").unwrap_or("").to_string());
                }
                _ => {}
            }
        }
        Ok(h)
    }

    fn prefix(&mut self, d: &Dom, p: Id) -> String {
        let Some((kind, r, level)) = d.get(p, "paraPrIDRef").and_then(|k| self.para.get(k)).cloned() else {
            return String::new();
        };
        let mut rf = Some(r.clone());
        if kind == "BULLET" {
            let c = bullet_char(self.bullet.get(&r).map(String::as_str).unwrap_or(""));
            return if c.is_empty() { c } else { c + " " };
        }
        if kind == "OUTLINE" {
            rf = self.outline.clone();
        }
        let Some(levels) = rf.as_ref().and_then(|k| self.numbering.get(k)) else {
            return String::new();
        };
        let n = level + 1;
        if levels.is_empty() || !levels.contains_key(&n) {
            return String::new();
        }
        let count = self.count.entry(rf.clone()).or_default();
        let v = match count.get(&n) {
            Some(x) => x + 1,
            None => levels[&n].0,
        };
        count.insert(n, v);
        count.retain(|k, _| *k <= n);
        let mut text = levels[&n].2.clone();
        for (k, lv) in levels.iter().rev() {
            let pat = format!("^{k}");
            if text.contains(&pat) {
                let value = count.get(k).copied().unwrap_or(lv.0);
                text = text.replace(&pat, &number_text(&lv.1, value));
            }
        }
        if text.is_empty() {
            text
        } else {
            text + " "
        }
    }

    fn furniture(&mut self, d: &Dom, el: Id, text: &mut Vec<String>) -> Result<bool, String> {
        let mut done = false;
        for &x in d.kids(el) {
            let name = d.local(x);
            if !matches!(name, "header" | "footer" | "footNote" | "endNote") {
                continue;
            }
            done = true;
            let saved = std::mem::take(&mut self.count);
            let mut body = vec![];
            for &sub in d.kids(x) {
                if d.local(sub) != "subList" {
                    continue;
                }
                for q in d.findall(sub, &hp("p")) {
                    body.extend(para(d, q, self)?);
                }
            }
            self.count = saved;
            let parts: Vec<String> = body
                .iter()
                .filter_map(|b| match b {
                    Block::P(v) => (!strip(v).is_empty()).then(|| strip(v).to_string()),
                    Block::Table(g) => Some(strip(&table_text(g)).to_string()),
                })
                .collect();
            let words = parts.join(" ");
            if name == "header" || name == "footer" {
                let label = if name == "header" { "머리말" } else { "꼬리말" };
                let kind = match d.get(x, "applyPageType").unwrap_or("BOTH") {
                    "EVEN" => "(짝수 쪽)",
                    "ODD" => "(홀수 쪽)",
                    _ => "",
                };
                let item = (format!("{label}{kind}"), words.clone());
                let place = if name == "header" { &mut self.top } else { &mut self.bottom };
                if !words.is_empty() && !place.contains(&item) {
                    place.push(item);
                }
            } else {
                let counter = if name == "footNote" { &mut self.foot_n } else { &mut self.end_n };
                *counter += 1;
                let fallback = *counter;
                let n = match d.get(x, "number") {
                    Some(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => py_int(s)?,
                    Some(s) if !s.is_empty() && s.chars().all(|c| c.is_numeric()) => return Err("미지원: 아라비아 숫자가 아닌 각주 번호".into()),
                    _ => fallback,
                };
                let key = if name == "footNote" { n.to_string() } else { format!("미주{n}") };
                text.push(format!("[^{key}]"));
                if name == "footNote" { &mut self.foot } else { &mut self.end }.push((key, words));
            }
        }
        Ok(done)
    }
}

fn table_text(g: &[Vec<String>]) -> String {
    let lines: Vec<String> = g.iter().map(|r| r.iter().map(|c| c.replace('\n', " ")).collect::<Vec<_>>().join("\t")).collect();
    format!("{}\n", strip(&lines.join("\n")))
}

fn hwpx_t(d: &Dom, t: Id) -> String {
    let mut s = d.text(t).to_string();
    for &ch in d.kids(t) {
        s.push_str(match d.local(ch) {
            "tab" => "\t",
            "lineBreak" => "\n",
            "nbSpace" | "fwSpace" => " ",
            _ => "",
        });
        s.push_str(d.tail(ch));
    }
    s
}

fn findtext(d: &Dom, el: Id, local: &str) -> String {
    d.find(el, &hp(local)).map(|x| d.text(x).to_string()).unwrap_or_default()
}

fn para(d: &Dom, p: Id, ctx: &mut Heads) -> Result<Vec<Block>, String> {
    let mut text = vec![ctx.prefix(d, p)];
    let mut extra = vec![];
    for &r in d.kids(p) {
        if d.tag(r) != hp("run") {
            continue;
        }
        for &el in d.kids(r) {
            let tag = d.tag(el);
            if tag == hp("t") {
                text.push(hwpx_t(d, el));
            } else if tag == hp("tbl") {
                extra.extend(table(d, el, ctx)?);
            } else if tag == hp("dutmal") {
                text.push(format!("{}({})", findtext(d, el, "mainText"), findtext(d, el, "subText")));
            } else if tag == hp("compose") {
                text.push(d.get(el, "composeText").unwrap_or("").to_string());
            } else if tag == hp("secPr") {
                ctx.outline = d.get(el, "outlineShapeIDRef").map(String::from);
            } else if tag == hp("ctrl") && ctx.furniture(d, el, &mut text)? {
            } else if let Some(sub) = d.iter_tag(el, &hp("subList")).first().copied() {
                for q in d.findall(sub, &hp("p")) {
                    for b in para(d, q, ctx)? {
                        if let Block::P(v) = &b {
                            if !strip(v).is_empty() {
                                extra.push(b);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut out = vec![Block::P(text.concat())];
    out.extend(extra);
    Ok(out)
}

fn cell_text(blocks: &[Block]) -> String {
    let mut parts = vec![];
    for b in blocks {
        match b {
            Block::P(v) => {
                if !strip(v).is_empty() {
                    parts.push(v.clone());
                }
            }
            Block::Table(g) => {
                for r in g {
                    parts.push(r.iter().filter(|c| !strip(c).is_empty()).cloned().collect::<Vec<_>>().join(" / "));
                }
            }
        }
    }
    parts.join("\n")
}

fn opt_int(d: &Dom, el: Option<Id>, k: &str, def: i64) -> Result<i64, String> {
    match el.and_then(|e| d.get(e, k)) {
        Some(v) => py_int(v),
        None => Ok(def),
    }
}

fn table(d: &Dom, tbl: Id, ctx: &mut Heads) -> Result<Vec<Block>, String> {
    let mut rows = opt_int(d, Some(tbl), "rowCnt", 0)?;
    let mut cols = opt_int(d, Some(tbl), "colCnt", 0)?;
    let mut cells: Vec<(i64, i64, Vec<Block>)> = vec![];
    let tc_t = hp("tc");
    for tc in d.iter_tag(tbl, &tc_t) {
        if d.parent(tc).and_then(|x| d.parent(x)) != Some(tbl) {
            continue;
        }
        let addr = d.find(tc, &hp("cellAddr"));
        let span = d.find(tc, &hp("cellSpan"));
        let r = opt_int(d, addr, "rowAddr", 0)?;
        let c = opt_int(d, addr, "colAddr", 0)?;
        opt_int(d, span, "rowSpan", 1)?;
        opt_int(d, span, "colSpan", 1)?;
        let mut inner = vec![];
        if let Some(sub) = d.find(tc, &hp("subList")) {
            for q in d.findall(sub, &hp("p")) {
                inner.extend(para(d, q, ctx)?);
            }
        }
        cells.push((r, c, inner));
    }
    let mut out: Vec<Block> = if cells.len() == 1 {
        cells.pop().unwrap().2.into_iter().filter(|b| !matches!(b, Block::P(v) if strip(v).is_empty())).collect()
    } else {
        if (rows == 0 || cols == 0) && !cells.is_empty() {
            rows = rows.max(cells.iter().map(|x| x.0 + 1).max().unwrap());
            cols = cols.max(cells.iter().map(|x| x.1 + 1).max().unwrap());
        }
        let g = if rows * cols > MAX_CELLS {
            eprintln!("경고: 표 크기 {rows}×{cols}가 상한 100,000{CELL_WORD}을 넘어 {CELL_WORD} 배치 없이 글만 넣음");
            cells.iter().map(|(_, _, i)| vec![cell_text(i)]).collect()
        } else {
            let mut g = vec![vec![String::new(); cols.max(0) as usize]; rows.max(0) as usize];
            for (r, c, i) in &cells {
                if *r < rows && *c < cols && *r >= 0 && *c >= 0 {
                    g[*r as usize][*c as usize] = cell_text(i);
                }
            }
            g
        };
        vec![Block::Table(g)]
    };
    let Some(cap) = d.find(tbl, &hp("caption")) else { return Ok(out) };
    let mut inner = vec![];
    if let Some(sub) = d.find(cap, &hp("subList")) {
        for q in d.findall(sub, &hp("p")) {
            for b in para(d, q, ctx)? {
                if !matches!(&b, Block::P(v) if strip(v).is_empty()) {
                    inner.push(b);
                }
            }
        }
    }
    if d.get(cap, "side") == Some("BOTTOM") {
        out.extend(inner);
        Ok(out)
    } else {
        inner.extend(out);
        Ok(inner)
    }
}

pub fn read_hwpx(path: &std::path::Path) -> Result<Vec<Unit>, String> {
    let doc = Doc::open(path, false)?;
    let d = &doc.dom;
    let mut ctx = Heads::new(d, doc.header)?;
    let mut blocks = vec![];
    for &s in &doc.sections {
        for p in d.findall(s, &hp("p")) {
            blocks.extend(para(d, p, &mut ctx)?);
        }
    }
    let mut out: Vec<Unit> = ctx.top.drain(..).map(|(a, b)| Unit::Header(a, b)).collect();
    out.extend(blocks.into_iter().map(Unit::Body));
    out.extend(ctx.bottom.drain(..).map(|(a, b)| Unit::Footer(a, b)));
    out.extend(ctx.foot.drain(..).chain(ctx.end.drain(..)).map(|(a, b)| Unit::Note(a, b)));
    Ok(out)
}

pub fn read_hwp5(path: &std::path::Path) -> Result<Vec<Unit>, String> {
    let exe = crate::doc::exe_dir().join(if cfg!(windows) { "hwp-read.exe" } else { "hwp-read" });
    let mut cmd = std::process::Command::new(exe);
    cmd.arg(path).arg("--format").arg("json");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let o = cmd.output().map_err(|_| "미지원: hwp 읽기".to_string())?;
    if !o.status.success() {
        return Err("미지원: hwp 읽기".into());
    }
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).map_err(|_| "미지원: hwp 읽기 결과".to_string())?;
    let bad = || "미지원: hwp 읽기 결과".to_string();
    let mut out = vec![];
    for b in v.get("블록").and_then(|x| x.as_array()).ok_or_else(bad)? {
        let kind = b.get("종류").and_then(|x| x.as_str()).ok_or_else(bad)?;
        let val = b.get("값").ok_or_else(bad)?;
        let pair = || -> Result<(String, String), String> {
            let a = val.as_array().ok_or_else(bad)?;
            Ok((a.first().and_then(|x| x.as_str()).ok_or_else(bad)?.to_string(), a.get(1).and_then(|x| x.as_str()).ok_or_else(bad)?.to_string()))
        };
        out.push(match kind {
            "p" => Unit::Body(Block::P(val.as_str().ok_or_else(bad)?.to_string())),
            "table" => {
                let mut g = vec![];
                for r in val.as_array().ok_or_else(bad)? {
                    g.push(r.as_array().ok_or_else(bad)?.iter().map(|c| c.as_str().map(String::from).ok_or_else(bad)).collect::<Result<Vec<_>, _>>()?);
                }
                Unit::Body(Block::Table(g))
            }
            "header" => {
                let (a, b) = pair()?;
                Unit::Header(a, b)
            }
            "footer" => {
                let (a, b) = pair()?;
                Unit::Footer(a, b)
            }
            "note" => {
                let (a, b) = pair()?;
                Unit::Note(a, b)
            }
            _ => return Err(bad()),
        });
    }
    Ok(out)
}
