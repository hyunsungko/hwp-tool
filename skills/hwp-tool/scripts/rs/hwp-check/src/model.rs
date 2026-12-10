use std::collections::HashMap;
use std::io::Read;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Body,
    Cell,
    Caption,
    Note,
    HeadFoot,
    Other,
}

#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub table: usize,
    pub row: u32,
    pub col: u32,
}

pub struct Para {
    pub kind: Kind,
    pub text: String,
    pub has_obj: bool,
    pub para_pr: u32,
    pub runs: Vec<(u32, usize)>,
    pub cell: Option<Spot>,
    pub top: usize,
}

pub struct Cell {
    pub r: u32,
    pub c: u32,
    pub rs: u32,
    pub cs: u32,
    pub w: i64,
    pub h: i64,
    pub margin: i64,
    pub text: String,
    pub header: bool,
    pub fill: Option<u32>,
}

pub struct Table {
    pub no: usize,
    pub outer: Option<Spot>,
    pub rows: u32,
    pub cols: u32,
    pub width: i64,
    pub cells: Vec<Cell>,
    pub top: usize,
    pub in_body: bool,
}

pub struct Pic {
    pub width: i64,
    pub cell: Option<Spot>,
    pub inline: bool,
    pub top: usize,
}

pub struct Note {
    pub top: usize,
    pub text: String,
    pub endnote: bool,
}

#[derive(Default)]
pub struct Doc {
    pub paras: Vec<Para>,
    pub tables: Vec<Table>,
    pub pics: Vec<Pic>,
    pub notes: Vec<Note>,
    pub char_font: HashMap<u32, String>,
    pub fills: HashMap<u32, String>,
    pub body_width: Option<i64>,
    pub body_count: usize,
    pub header_xml: String,
    pub sec_xml: Vec<String>,
}

pub const MM: f64 = 7200.0 / 25.4;

pub fn mm(v: f64) -> i64 {
    (v * MM).round() as i64
}

pub fn col_name(c: u32) -> String {
    let mut n = c + 1;
    let mut s = Vec::new();
    while n > 0 {
        let m = (n - 1) % 26;
        s.push((b'A' + m as u8) as char);
        n = (n - 1) / 26;
    }
    s.iter().rev().collect()
}

pub fn cell_name(c: u32, r: u32) -> String {
    format!("{}{}", col_name(c), r + 1)
}

fn ln<'a>(n: &roxmltree::Node<'a, 'a>) -> &'a str {
    n.tag_name().name()
}

fn attr_i(n: &roxmltree::Node, k: &str, d: i64) -> i64 {
    n.attribute(k).and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(d)
}

fn child<'a, 'i>(n: &roxmltree::Node<'a, 'i>, name: &str) -> Option<roxmltree::Node<'a, 'i>> {
    n.children().find(|c| c.is_element() && c.tag_name().name() == name)
}

fn hex6(v: &str) -> Option<String> {
    let v = v.trim();
    if v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        Some(v.to_uppercase())
    } else {
        None
    }
}

#[derive(Clone, Copy)]
struct Ctx {
    kind: Kind,
    cell: Option<Spot>,
    top: usize,
    note: Option<usize>,
}

impl Doc {
    pub fn open(path: &str) -> Result<Doc, String> {
        let f = std::fs::File::open(path).map_err(|e| format!("열 수 없음: {e}"))?;
        let mut z = zip::ZipArchive::new(f).map_err(|e| format!("HWPX(zip)가 아님: {e}"))?;
        let mut read = |name: &str| -> Result<String, String> {
            let mut s = String::new();
            z.by_name(name)
                .map_err(|e| format!("{name} 없음: {e}"))?
                .read_to_string(&mut s)
                .map_err(|e| format!("{name} 읽기 실패: {e}"))?;
            Ok(s)
        };
        let header = read("Contents/header.xml")?;
        let mut secs: Vec<(u32, String)> = Vec::new();
        for i in 0..1000u32 {
            match read(&format!("Contents/section{i}.xml")) {
                Ok(s) => secs.push((i, s)),
                Err(_) => {
                    if i > 0 {
                        break;
                    }
                }
            }
        }
        let mut d = Doc::default();
        d.load_header(&header)?;
        for (_, s) in &secs {
            let x = roxmltree::Document::parse(s).map_err(|e| format!("본문 XML 오류: {e}"))?;
            d.load_section(x.root_element());
        }
        d.header_xml = header;
        d.sec_xml = secs.into_iter().map(|(_, s)| s).collect();
        Ok(d)
    }

    fn load_header(&mut self, s: &str) -> Result<(), String> {
        let x = roxmltree::Document::parse(s).map_err(|e| format!("header.xml 오류: {e}"))?;
        let mut faces: HashMap<String, String> = HashMap::new();
        for ff in x.descendants().filter(|n| ln(n) == "fontface") {
            if ff.attribute("lang") == Some("HANGUL") {
                for f in ff.children().filter(|n| ln(n) == "font") {
                    faces.insert(f.attribute("id").unwrap_or("").into(), f.attribute("face").unwrap_or("").into());
                }
            }
        }
        for cp in x.descendants().filter(|n| ln(n) == "charPr") {
            let id = attr_i(&cp, "id", -1);
            if let Some(fr) = child(&cp, "fontRef") {
                if let Some(face) = faces.get(fr.attribute("hangul").unwrap_or("")) {
                    self.char_font.insert(id as u32, face.clone());
                }
            }
        }
        for bf in x.descendants().filter(|n| ln(n) == "borderFill") {
            let id = attr_i(&bf, "id", -1) as u32;
            if let Some(wb) = bf.descendants().find(|n| ln(n) == "winBrush") {
                if let Some(h) = wb.attribute("faceColor").and_then(hex6) {
                    self.fills.insert(id, h);
                }
            }
        }
        Ok(())
    }

    fn load_section(&mut self, root: roxmltree::Node) {
        if self.body_width.is_none() {
            if let Some(pp) = root.descendants().find(|n| ln(n) == "pagePr") {
                let (mut w, mut h) = (attr_i(&pp, "width", 0), attr_i(&pp, "height", 0));
                if pp.attribute("landscape") == Some("NARROWLY") {
                    std::mem::swap(&mut w, &mut h);
                }
                if let Some(m) = child(&pp, "margin") {
                    self.body_width = Some(w - attr_i(&m, "left", 0) - attr_i(&m, "right", 0) - attr_i(&m, "gutter", 0));
                }
            }
        }
        for p in root.children().filter(|n| n.is_element() && ln(n) == "p") {
            let top = self.body_count;
            self.body_count += 1;
            self.para(p, Ctx { kind: Kind::Body, cell: None, top, note: None });
        }
    }

    fn para(&mut self, p: roxmltree::Node, ctx: Ctx) -> usize {
        let idx = self.paras.len();
        self.paras.push(Para {
            kind: ctx.kind,
            text: String::new(),
            has_obj: false,
            para_pr: attr_i(&p, "paraPrIDRef", 0) as u32,
            runs: Vec::new(),
            cell: ctx.cell,
            top: ctx.top,
        });
        let mut text = String::new();
        let mut runs = Vec::new();
        let mut has_obj = false;
        for run in p.children().filter(|n| n.is_element() && ln(n) == "run") {
            let cp = attr_i(&run, "charPrIDRef", 0) as u32;
            let mut n = 0usize;
            for ch in run.children().filter(|n| n.is_element()) {
                if ln(&ch) == "t" {
                    for t in ch.children() {
                        if t.is_text() {
                            let s = t.text().unwrap_or("");
                            n += s.chars().count();
                            text.push_str(s);
                        } else if t.is_element() {
                            let m = match ln(&t) {
                                "tab" => "\t",
                                "lineBreak" => "\n",
                                "nbSpace" => "\u{a0}",
                                "fwSpace" => "\u{3000}",
                                "hyphen" => "-",
                                _ => "",
                            };
                            text.push_str(m);
                            n += m.chars().count();
                        }
                    }
                } else if !matches!(ln(&ch), "secPr" | "ctrl" | "linesegarray") || ch.descendants().any(|d| matches!(ln(&d), "footNote" | "endNote")) {
                    has_obj = true;
                    self.object(ch, ctx);
                } else {
                    self.scan(ch, ctx);
                }
            }
            if n > 0 {
                runs.push((cp, n));
            }
        }
        if let Some(ni) = ctx.note {
            if !self.notes[ni].text.is_empty() {
                self.notes[ni].text.push(' ');
            }
            self.notes[ni].text.push_str(&text);
        }
        let pa = &mut self.paras[idx];
        pa.text = text;
        pa.runs = runs;
        pa.has_obj = has_obj;
        idx
    }

    fn scan(&mut self, el: roxmltree::Node, ctx: Ctx) {
        for ch in el.children().filter(|n| n.is_element()) {
            match ln(&ch) {
                "p" => {
                    self.para(ch, ctx);
                }
                "tbl" | "pic" | "footNote" | "endNote" | "header" | "footer" => self.object(ch, ctx),
                _ => self.scan(ch, ctx),
            }
        }
    }

    fn object(&mut self, el: roxmltree::Node, ctx: Ctx) {
        match ln(&el) {
            "tbl" => self.table(el, ctx),
            "pic" => {
                let w = child(&el, "curSz").map(|n| attr_i(&n, "width", 0)).filter(|w| *w > 0)
                    .or_else(|| child(&el, "sz").map(|n| attr_i(&n, "width", 0)))
                    .unwrap_or(0);
                let inline = child(&el, "pos").map(|n| n.attribute("treatAsChar") == Some("1")).unwrap_or(false);
                self.pics.push(Pic { width: w, cell: ctx.cell, inline, top: ctx.top });
            }
            "footNote" | "endNote" => {
                self.notes.push(Note { top: ctx.top, text: String::new(), endnote: ln(&el) == "endNote" });
                let ni = self.notes.len() - 1;
                self.scan(el, Ctx { kind: Kind::Note, note: Some(ni), ..ctx });
            }
            "header" | "footer" => self.scan(el, Ctx { kind: Kind::HeadFoot, ..ctx }),
            _ => self.scan(el, Ctx { kind: if ctx.kind == Kind::Body { Kind::Other } else { ctx.kind }, ..ctx }),
        }
    }

    fn table(&mut self, el: roxmltree::Node, ctx: Ctx) {
        let no = self.tables.len() + 1;
        let width = child(&el, "sz").map(|n| attr_i(&n, "width", 0)).unwrap_or(0);
        self.tables.push(Table {
            no,
            outer: ctx.cell,
            rows: attr_i(&el, "rowCnt", 0) as u32,
            cols: attr_i(&el, "colCnt", 0) as u32,
            width,
            cells: Vec::new(),
            top: ctx.top,
            in_body: ctx.kind == Kind::Body && ctx.cell.is_none(),
        });
        let ti = no - 1;
        let mut cells = Vec::new();
        for (ri, tr) in el.children().filter(|n| n.is_element() && ln(n) == "tr").enumerate() {
            for tc in tr.children().filter(|n| n.is_element() && ln(n) == "tc") {
                let a = child(&tc, "cellAddr");
                let s = child(&tc, "cellSpan");
                let z = child(&tc, "cellSz");
                let m = child(&tc, "cellMargin");
                let r = a.map(|n| attr_i(&n, "rowAddr", ri as i64)).unwrap_or(ri as i64) as u32;
                let c = a.map(|n| attr_i(&n, "colAddr", 0)).unwrap_or(0) as u32;
                let spot = Spot { table: no, row: r, col: c };
                let mut texts = Vec::new();
                if let Some(sub) = child(&tc, "subList") {
                    for p in sub.children().filter(|n| n.is_element() && ln(n) == "p") {
                        let pi = self.para(p, Ctx { kind: Kind::Cell, cell: Some(spot), top: ctx.top, note: ctx.note });
                        texts.push(self.paras[pi].text.clone());
                    }
                }
                cells.push(Cell {
                    r,
                    c,
                    rs: s.map(|n| attr_i(&n, "rowSpan", 1)).unwrap_or(1).max(1) as u32,
                    cs: s.map(|n| attr_i(&n, "colSpan", 1)).unwrap_or(1).max(1) as u32,
                    w: z.map(|n| attr_i(&n, "width", 0)).unwrap_or(0),
                    h: z.map(|n| attr_i(&n, "height", 0)).unwrap_or(0),
                    margin: m.map(|n| attr_i(&n, "left", 0) + attr_i(&n, "right", 0)).unwrap_or(0),
                    text: texts.join("").trim().to_string(),
                    header: tc.attribute("header") == Some("1"),
                    fill: tc.attribute("borderFillIDRef").and_then(|v| v.parse().ok()),
                });
            }
        }
        if let Some(cap) = child(&el, "caption") {
            self.scan(cap, Ctx { kind: Kind::Caption, ..ctx });
        }
        let t = &mut self.tables[ti];
        if t.rows == 0 {
            t.rows = cells.iter().map(|c| c.r + c.rs).max().unwrap_or(0);
        }
        if t.cols == 0 {
            t.cols = cells.iter().map(|c| c.c + c.cs).max().unwrap_or(0);
        }
        t.cells = cells;
    }

    pub fn fill_of(&self, id: Option<u32>) -> Option<&String> {
        id.and_then(|i| self.fills.get(&i))
    }
}
