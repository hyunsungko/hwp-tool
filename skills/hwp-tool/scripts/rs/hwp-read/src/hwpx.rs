use crate::body::{make_grid, words};
use crate::heads::{bullet_char, number_text};
use crate::model::{py_strip, Block, Cell, Fail, Item, Res, Table};
use roxmltree::{Document, Node, ParsingOptions};
use std::collections::{BTreeMap, HashMap};
use std::io::Read;

const HP: &str = "http://www.hancom.co.kr/hwpml/2011/paragraph";

fn is(n: Node, local: &str) -> bool {
    n.is_element() && n.tag_name().name() == local && n.tag_name().namespace() == Some(HP)
}

fn furniture_kind(n: Node) -> &'static str {
    match n.tag_name().name() {
        "header" => "header",
        "footer" => "footer",
        "footNote" => "footNote",
        "endNote" => "endNote",
        _ => "",
    }
}

fn kids<'a, 'i>(n: Node<'a, 'i>, name: &'static str) -> impl Iterator<Item = Node<'a, 'i>> {
    n.children().filter(move |c| is(*c, name))
}

fn kid<'a, 'i>(n: Node<'a, 'i>, name: &'static str) -> Option<Node<'a, 'i>> {
    kids(n, name).next()
}

fn int(s: Option<&str>, dflt: i64) -> Res<i64> {
    match s {
        None => Ok(dflt),
        Some(v) => v.trim().parse().map_err(|_| Fail(format!("정수가 아님: {v}"))),
    }
}

fn format_code(name: &str) -> u8 {
    match name {
        "DIGIT" => 0,
        "CIRCLED_DIGIT" => 1,
        "ROMAN_CAPITAL" => 2,
        "ROMAN_SMALL" => 3,
        "LATIN_CAPITAL" => 4,
        "LATIN_SMALL" => 5,
        "CIRCLED_LATIN_CAPITAL" => 6,
        "CIRCLED_LATIN_SMALL" => 7,
        "HANGUL_SYLLABLE" => 8,
        "CIRCLED_HANGUL_SYLLABLE" => 9,
        "HANGUL_JAMO" => 10,
        "CIRCLED_HANGUL_JAMO" => 11,
        "HANGUL_PHONETIC" => 12,
        "IDEOGRAPH" => 13,
        "CIRCLED_IDEOGRAPH" => 14,
        _ => 255,
    }
}

struct Level {
    start: i64,
    format: u8,
    text: String,
}

#[derive(Default)]
struct Heads {
    para: HashMap<String, (String, String, i64)>,
    numbering: HashMap<String, BTreeMap<i64, Level>>,
    bullet: HashMap<String, String>,
    count: HashMap<String, BTreeMap<i64, i64>>,
    outline: Option<String>,
    notes: [i64; 2],
    top: Vec<(String, String)>,
    bottom: Vec<(String, String)>,
    foot: Vec<(String, String)>,
    end: Vec<(String, String)>,
}

impl Heads {
    fn new(header: Option<Node>) -> Res<Heads> {
        let mut h = Heads::default();
        let Some(header) = header else { return Ok(h) };
        for el in header.descendants().filter(|n| n.is_element()) {
            match el.tag_name().name() {
                "paraPr" => {
                    if let Some(x) = el.descendants().find(|x| x.is_element() && x.tag_name().name() == "heading") {
                        let kind = x.attribute("type").unwrap_or("NONE");
                        if kind != "NONE" {
                            h.para.insert(el.attribute("id").unwrap_or("").into(),
                                          (kind.into(), x.attribute("idRef").unwrap_or("0").into(), int(x.attribute("level"), 0)?));
                        }
                    }
                }
                "numbering" => {
                    let mut levels = BTreeMap::new();
                    for x in el.children().filter(|x| x.is_element() && x.tag_name().name() == "paraHead") {
                        levels.insert(int(x.attribute("level"), 1)?, Level {
                            start: int(x.attribute("start"), 1)?,
                            format: format_code(x.attribute("numFormat").unwrap_or("DIGIT")),
                            text: x.text().unwrap_or("").to_string(),
                        });
                    }
                    h.numbering.insert(el.attribute("id").unwrap_or("").into(), levels);
                }
                "bullet" => {
                    h.bullet.insert(el.attribute("id").unwrap_or("").into(), el.attribute("char").unwrap_or("").into());
                }
                _ => {}
            }
        }
        Ok(h)
    }

    fn prefix(&mut self, p: Node) -> String {
        let Some((kind, idref, level)) = p.attribute("paraPrIDRef").and_then(|k| self.para.get(k)).cloned() else {
            return String::new();
        };
        if kind == "BULLET" {
            let ch = bullet_char(self.bullet.get(&idref).map(String::as_str).unwrap_or(""));
            return if ch.is_empty() { ch } else { ch + " " };
        }
        let r = if kind == "OUTLINE" { self.outline.clone() } else { Some(idref) };
        let Some(r) = r else { return String::new() };
        let Some(levels) = self.numbering.get(&r) else { return String::new() };
        let n = level + 1;
        if levels.is_empty() || !levels.contains_key(&n) {
            return String::new();
        }
        let count = self.count.entry(r).or_default();
        let v = match count.get(&n) {
            Some(x) => x + 1,
            None => levels[&n].start,
        };
        count.insert(n, v);
        count.split_off(&(n + 1));
        let mut text = levels[&n].text.clone();
        for (k, lv) in levels.iter().rev() {
            let pat = format!("^{k}");
            if text.contains(&pat) {
                let value = count.get(k).copied().unwrap_or(lv.start);
                text = text.replace(&pat, &number_text(lv.format, value));
            }
        }
        if text.is_empty() {
            text
        } else {
            text + " "
        }
    }

    fn furniture(&mut self, el: Node, text: &mut String) -> Res<bool> {
        let mut done = false;
        for x in el.children().filter(|x| x.is_element()) {
            let name = furniture_kind(x);
            if name.is_empty() {
                continue;
            }
            done = true;
            let saved = std::mem::take(&mut self.count);
            let mut body = vec![];
            for sub in x.children().filter(|s| s.is_element() && s.tag_name().name() == "subList") {
                for q in kids(sub, "p") {
                    body.extend(para(q, self)?);
                }
            }
            self.count = saved;
            let w = words(&body);
            if name == "header" || name == "footer" {
                let label = if name == "header" { "머리말" } else { "꼬리말" };
                let label = match x.attribute("applyPageType").unwrap_or("BOTH") {
                    "EVEN" => format!("{label}(짝수 쪽)"),
                    "ODD" => format!("{label}(홀수 쪽)"),
                    _ => label.to_string(),
                };
                let item = (label, w);
                let place = if name == "header" { &mut self.top } else { &mut self.bottom };
                if !item.1.is_empty() && !place.contains(&item) {
                    place.push(item);
                }
            } else {
                let i = usize::from(name == "endNote");
                self.notes[i] += 1;
                let n = match x.attribute("number") {
                    Some(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) => s.parse::<i64>().map_err(|e| Fail(e.to_string()))?,
                    _ => self.notes[i],
                };
                let key = if i == 0 { n.to_string() } else { format!("미주{n}") };
                text.push_str(&format!("[^{key}]"));
                if i == 0 { &mut self.foot } else { &mut self.end }.push((key, w));
            }
        }
        Ok(done)
    }
}

fn t_text(t: Node) -> String {
    let mut s = String::new();
    for ch in t.children() {
        if ch.is_text() {
            s.push_str(ch.text().unwrap_or(""));
        } else if ch.is_element() {
            s.push_str(match ch.tag_name().name() {
                "tab" => "\t",
                "lineBreak" => "\n",
                "nbSpace" | "fwSpace" => " ",
                _ => "",
            });
        }
    }
    s
}

fn nonblank(b: &Block) -> bool {
    match b {
        Block::P(v) => !py_strip(v).is_empty(),
        Block::Table(_) => true,
    }
}

fn para(p: Node, ctx: &mut Heads) -> Res<Vec<Block>> {
    let mut text = ctx.prefix(p);
    let mut extra: Vec<Block> = vec![];
    for run in kids(p, "run") {
        for el in run.children().filter(|e| e.is_element()) {
            if is(el, "t") {
                text.push_str(&t_text(el));
            } else if is(el, "tbl") {
                extra.extend(table(el, ctx)?);
            } else if is(el, "dutmal") {
                let main = kid(el, "mainText").and_then(|x| x.text()).unwrap_or("");
                let sub = kid(el, "subText").and_then(|x| x.text()).unwrap_or("");
                text.push_str(&format!("{main}({sub})"));
            } else if is(el, "compose") {
                text.push_str(el.attribute("composeText").unwrap_or(""));
            } else if is(el, "secPr") {
                ctx.outline = el.attribute("outlineShapeIDRef").map(String::from);
            } else if is(el, "ctrl") && ctx.furniture(el, &mut text)? {
            } else if let Some(sub) = el.descendants().find(|x| is(*x, "subList")) {
                for q in kids(sub, "p") {
                    extra.extend(para(q, ctx)?.into_iter().filter(|b| matches!(b, Block::P(v) if !py_strip(v).is_empty())));
                }
            }
        }
    }
    let mut out = vec![Block::P(text)];
    out.extend(extra);
    Ok(out)
}

fn table(tbl: Node, ctx: &mut Heads) -> Res<Vec<Block>> {
    let rows = int(tbl.attribute("rowCnt"), 0)?;
    let cols = int(tbl.attribute("colCnt"), 0)?;
    let mut cells: Vec<Cell> = vec![];
    for tr in tbl.children().filter(|x| x.is_element()) {
        for tc in kids(tr, "tc") {
            let addr = kid(tc, "cellAddr");
            let span = kid(tc, "cellSpan");
            let r = int(addr.and_then(|a| a.attribute("rowAddr")), 0)?;
            let c = int(addr.and_then(|a| a.attribute("colAddr")), 0)?;
            let rs = int(span.and_then(|a| a.attribute("rowSpan")), 1)?;
            let cs = int(span.and_then(|a| a.attribute("colSpan")), 1)?;
            let mut inner = vec![];
            if let Some(sub) = kid(tc, "subList") {
                for q in kids(sub, "p") {
                    inner.extend(para(q, ctx)?);
                }
            }
            let u = |v: i64| u32::try_from(v).map_err(|_| Fail("음수 셀 값".into()));
            cells.push(Cell { row: u(r)?, col: u(c)?, row_span: u(rs)?, col_span: u(cs)?, inner });
        }
    }
    let table = if cells.len() == 1 {
        cells.pop().unwrap().inner.into_iter().filter(nonblank).collect()
    } else {
        if rows < 0 || cols < 0 {
            return Err(Fail("음수 표 크기".into()));
        }
        let grid = make_grid(&cells, rows as usize, cols as usize);
        vec![Block::Table(Table { grid, cells })]
    };
    let Some(cap) = kid(tbl, "caption") else { return Ok(table) };
    let mut inner = vec![];
    if let Some(sub) = kid(cap, "subList") {
        for q in kids(sub, "p") {
            inner.extend(para(q, ctx)?.into_iter().filter(nonblank));
        }
    }
    Ok(if cap.attribute("side") == Some("BOTTOM") {
        table.into_iter().chain(inner).collect()
    } else {
        inner.into_iter().chain(table).collect()
    })
}

fn parse(xml: &str) -> Res<Document<'_>> {
    Document::parse_with_options(xml, ParsingOptions { allow_dtd: true, nodes_limit: u32::MAX, ..Default::default() })
        .map_err(|e| Fail(format!("XML: {e}")))
}

fn section_no(name: &str) -> Option<u64> {
    let rest = name.strip_prefix("Contents/section")?.strip_suffix(".xml")?;
    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

pub fn read(path: &str) -> Res<(Vec<Item>, usize)> {
    let f = std::fs::File::open(path).map_err(|e| Fail(format!("열기: {e}")))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| Fail(format!("zip: {e}")))?;
    let mut names: Vec<(u64, String)> = z.file_names().filter_map(|n| section_no(n).map(|k| (k, n.to_string()))).collect();
    names.sort_by_key(|(k, _)| *k);
    if names.is_empty() {
        return Err(Fail("HWPX 형식이 아님(Contents/section*.xml 없음)".into()));
    }
    let mut take = |n: &str| -> Res<String> {
        let mut s = String::new();
        z.by_name(n).map_err(|e| Fail(format!("{n}: {e}")))?.read_to_string(&mut s).map_err(|e| Fail(format!("{n}: {e}")))?;
        Ok(s)
    };
    let header = take("Contents/header.xml").ok();
    let hdoc = header.as_deref().map(parse).transpose()?;
    let mut ctx = Heads::new(hdoc.as_ref().map(|d| d.root_element()))?;
    let mut blocks = vec![];
    for (_, n) in &names {
        let xml = take(n)?;
        let doc = parse(&xml)?;
        for p in kids(doc.root_element(), "p") {
            blocks.extend(para(p, &mut ctx)?);
        }
    }
    let mut items: Vec<Item> = ctx.top.into_iter().map(|(a, b)| Item::Header(a, b)).collect();
    items.extend(blocks.into_iter().map(Item::Body));
    items.extend(ctx.bottom.into_iter().map(|(a, b)| Item::Footer(a, b)));
    items.extend(ctx.foot.into_iter().chain(ctx.end).map(|(a, b)| Item::Note(a, b)));
    Ok((items, names.len()))
}
