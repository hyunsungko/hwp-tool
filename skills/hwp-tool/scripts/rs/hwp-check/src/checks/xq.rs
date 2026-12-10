use crate::model::Doc;
use roxmltree::{Document, Node};
use std::collections::HashMap;

pub const OBJ: char = '\u{FFFC}';

pub type N<'b, 'a> = Node<'b, 'a>;

pub fn is(n: &Node, name: &str) -> bool {
    n.is_element() && n.tag_name().name() == name
}

pub fn kids<'b, 'a>(n: Node<'b, 'a>, name: &'static str) -> impl Iterator<Item = Node<'b, 'a>> {
    n.children().filter(move |c| is(c, name))
}

pub fn kid<'b, 'a>(n: Node<'b, 'a>, name: &'static str) -> Option<Node<'b, 'a>> {
    kids(n, name).next()
}

pub fn path<'b, 'a>(n: Node<'b, 'a>, names: &[&'static str]) -> Option<Node<'b, 'a>> {
    if names.is_empty() {
        return Some(n);
    }
    kids(n, names[0]).find_map(|c| path(c, &names[1..]))
}

pub fn ai(n: &Node, k: &str, d: i64) -> i64 {
    n.attribute(k).and_then(|v| v.trim().parse::<i64>().ok()).unwrap_or(d)
}

pub fn key(n: &Node) -> (usize, usize) {
    (n.document() as *const _ as usize, n.id().get_usize())
}

pub fn mark(name: &str) -> &'static str {
    match name {
        "tab" => "\t",
        "lineBreak" => "\n",
        "nbSpace" => "\u{a0}",
        "fwSpace" => "\u{3000}",
        "hyphen" => "-",
        _ => "",
    }
}

pub fn para_text(p: Node) -> String {
    let mut s = String::new();
    for run in kids(p, "run") {
        for ch in run.children().filter(|c| c.is_element()) {
            if is(&ch, "t") {
                for t in ch.children() {
                    if t.is_text() {
                        s.push_str(t.text().unwrap_or(""));
                    } else if t.is_element() {
                        s.push_str(mark(t.tag_name().name()));
                    }
                }
            } else {
                s.push(OBJ);
            }
        }
    }
    s
}

pub fn plain_text(p: Node) -> Option<String> {
    let mut s = String::new();
    for run in kids(p, "run") {
        for ch in run.children().filter(|c| c.is_element()) {
            if !is(&ch, "t") || ch.children().any(|c| c.is_element()) {
                return None;
            }
            for t in ch.children() {
                s.push_str(t.text().unwrap_or(""));
            }
        }
    }
    Some(s)
}

pub fn strip(s: &str) -> &str {
    s.trim()
}

pub fn norm(s: &str) -> String {
    s.chars().filter(|c| !(c.is_whitespace() || *c == '\u{a0}' || *c == OBJ)).collect()
}

pub fn take(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

pub fn clen(s: &str) -> usize {
    s.chars().count()
}

pub fn round_half_even(v: f64) -> i64 {
    v.round_ties_even() as i64
}

pub fn group(v: f64, dec: usize) -> String {
    let s = format!("{:.*}", dec, v);
    let (neg, s) = if let Some(r) = s.strip_prefix('-') { (true, r.to_string()) } else { (false, s) };
    let (ip, fp) = match s.find('.') {
        Some(i) => (s[..i].to_string(), s[i..].to_string()),
        None => (s.clone(), String::new()),
    };
    let b: Vec<char> = ip.chars().collect();
    let mut o = String::new();
    for (i, c) in b.iter().enumerate() {
        if i > 0 && (b.len() - i) % 3 == 0 {
            o.push(',');
        }
        o.push(*c);
    }
    format!("{}{}{}", if neg { "-" } else { "" }, o, fp)
}

pub fn hex(v: Option<&str>) -> Option<String> {
    let v = v?;
    if v.len() == 7 && v.starts_with('#') && v[1..].chars().all(|c| c.is_ascii_hexdigit()) {
        Some(v.to_uppercase())
    } else {
        None
    }
}

pub struct Hx<'a> {
    pub header: Document<'a>,
    pub secs: Vec<Document<'a>>,
}

impl<'a> Hx<'a> {
    pub fn new(d: &'a Doc) -> Option<Hx<'a>> {
        let header = Document::parse(&d.header_xml).ok()?;
        let secs = d.sec_xml.iter().filter_map(|s| Document::parse(s).ok()).collect();
        Some(Hx { header, secs })
    }

    pub fn reflist<'b>(&'b self, name: &'static str) -> Vec<Node<'b, 'a>> {
        let rl = self.header.descendants().find(|n| is(n, "refList"));
        rl.and_then(|r| kid(r, name)).map(|l| l.children().filter(|c| c.is_element()).collect()).unwrap_or_default()
    }

    pub fn tables<'b>(&'b self) -> Vec<Node<'b, 'a>> {
        self.secs.iter().flat_map(|s| s.root_element().descendants().filter(|n| is(n, "tbl"))).collect()
    }

    pub fn all_paras<'b>(&'b self) -> Vec<Node<'b, 'a>> {
        self.secs.iter().flat_map(|s| s.root_element().descendants().filter(|n| is(n, "p"))).collect()
    }

    pub fn body<'b>(&'b self) -> Vec<Node<'b, 'a>> {
        self.secs.iter().flat_map(|s| kids(s.root_element(), "p")).collect()
    }

    pub fn tindex(&self) -> HashMap<(usize, usize), usize> {
        self.tables().iter().enumerate().map(|(i, t)| (key(t), i + 1)).collect()
    }

    pub fn page_pr<'b>(&'b self) -> Option<Node<'b, 'a>> {
        let sec = self.secs.first()?.root_element();
        let sp = path(sec, &["p", "run", "secPr"])?;
        kid(sp, "pagePr")
    }

    pub fn text_width(&self) -> Option<i64> {
        let pp = self.page_pr()?;
        let m = kid(pp, "margin")?;
        let (mut w, mut h) = (ai(&pp, "width", 0), ai(&pp, "height", 0));
        if pp.attribute("landscape") == Some("NARROWLY") {
            std::mem::swap(&mut w, &mut h);
        }
        Some(w - ai(&m, "left", 0) - ai(&m, "right", 0) - ai(&m, "gutter", 0))
    }

    pub fn margin(&self, k: &str) -> f64 {
        self.page_pr().and_then(|pp| kid(pp, "margin")).map(|m| ai(&m, k, 0) as f64 / 100.0).unwrap_or(0.0)
    }

    pub fn para_pr<'b>(&'b self, id: Option<&str>) -> Option<Node<'b, 'a>> {
        self.header.descendants().find(|n| is(n, "paraPr") && n.attribute("id") == id)
    }
}

pub fn cell_text(tc: Node) -> String {
    match kid(tc, "subList") {
        None => String::new(),
        Some(sub) => strip(&kids(sub, "p").map(|p| para_text(p).replace(OBJ, "")).collect::<String>()).to_string(),
    }
}

pub struct C {
    pub r: i64,
    pub c: i64,
    pub rs: i64,
    pub cs: i64,
    pub t: String,
    pub header: bool,
}

pub fn cells_of(tbl: Node) -> Vec<C> {
    let mut out = Vec::new();
    for (ri, tr) in kids(tbl, "tr").enumerate() {
        for tc in kids(tr, "tc") {
            let a = kid(tc, "cellAddr");
            let s = kid(tc, "cellSpan");
            out.push(C {
                r: a.map(|n| ai(&n, "rowAddr", ri as i64)).unwrap_or(ri as i64),
                c: a.map(|n| ai(&n, "colAddr", 0)).unwrap_or(0),
                rs: s.map(|n| ai(&n, "rowSpan", 1)).unwrap_or(1),
                cs: s.map(|n| ai(&n, "colSpan", 1)).unwrap_or(1),
                t: cell_text(tc),
                header: tc.attribute("header") == Some("1"),
            });
        }
    }
    out
}

pub fn title_of(cells: &[C]) -> String {
    let Some(first) = cells.iter().map(|c| c.r).min() else { return String::new() };
    let mut row: Vec<&C> = cells.iter().filter(|c| c.r == first).collect();
    row.sort_by_key(|c| c.c);
    let parts: Vec<&str> = row.iter().map(|c| c.t.as_str()).filter(|t| !t.is_empty()).collect();
    let joined = parts.join("·");
    let s = regex::Regex::new(r"\s+").unwrap().replace_all(&joined, " ").to_string();
    if clen(&s) <= 20 {
        s
    } else {
        format!("{}…", take(&s, 20))
    }
}

pub fn is_nested(tbl: Node) -> bool {
    tbl.ancestors().skip(1).any(|a| is(&a, "tc"))
}

pub fn tc_of<'b, 'a>(p: Node<'b, 'a>) -> Option<Node<'b, 'a>> {
    p.ancestors().skip(1).find(|a| is(a, "tc"))
}

pub fn tbl_of_tc<'b, 'a>(tc: Node<'b, 'a>) -> Option<Node<'b, 'a>> {
    tc.parent_element()?.parent_element()
}

pub fn addr(tc: Node) -> (i64, i64) {
    match kid(tc, "cellAddr") {
        Some(a) => (ai(&a, "rowAddr", 0), ai(&a, "colAddr", 0)),
        None => (0, 0),
    }
}
