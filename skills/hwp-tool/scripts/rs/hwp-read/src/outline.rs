use crate::container::inflate_raw;
use crate::model::{py_strip, Fail, Res};
use roxmltree::{Document, Node, ParsingOptions};
use std::io::{Cursor, Read};
use std::path::Path;

pub const HP: &str = "http://www.hancom.co.kr/hwpml/2011/paragraph";
const OBJ: char = '\u{fffc}';
const PARA_HEADER: u16 = 66;
const PARA_TEXT: u16 = 67;
const CTRL_HEADER: u16 = 71;
const TABLE: u16 = 77;
const WIDE: [u16; 21] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 11, 12, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23];

#[derive(Default, Clone, Copy)]
pub struct OutlineOpts {}

pub struct TableLine {
    pub rows: i64,
    pub cols: i64,
    pub nested: bool,
    pub a1: String,
}

pub struct Outline {
    pub paras: Vec<String>,
    pub tables: Vec<TableLine>,
}

pub fn is_hp(n: Node, name: &str) -> bool {
    n.is_element() && n.tag_name().name() == name && n.tag_name().namespace() == Some(HP)
}

pub fn parse_xml(xml: &str) -> Res<Document<'_>> {
    Document::parse_with_options(xml, ParsingOptions { allow_dtd: true, nodes_limit: u32::MAX, ..Default::default() })
        .map_err(|e| Fail(format!("XML: {e}")))
}

pub fn section_no(name: &str) -> Option<u64> {
    let rest = name.strip_prefix("Contents/section")?.strip_suffix(".xml")?;
    if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    rest.parse().ok()
}

pub fn hwpx_sections(path: &Path) -> Res<Vec<String>> {
    let f = std::fs::File::open(path).map_err(|e| Fail(format!("열기: {e}")))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| Fail(format!("zip: {e}")))?;
    if z.by_name("Contents/header.xml").is_err() {
        return Err(Fail("HWPX가 아닙니다(Contents/header.xml 없음)".into()));
    }
    let mut names: Vec<(u64, String)> = z.file_names().filter_map(|n| section_no(n).map(|k| (k, n.to_string()))).collect();
    names.sort_by_key(|(k, _)| *k);
    let mut out = Vec::with_capacity(names.len());
    for (_, n) in &names {
        let mut b = Vec::new();
        z.by_name(n).map_err(|e| Fail(format!("{n}: {e}")))?.read_to_end(&mut b).map_err(|e| Fail(format!("{n}: {e}")))?;
        out.push(String::from_utf8(b).map_err(|_| Fail(format!("{n}: UTF-8이 아님")))?);
    }
    Ok(out)
}

fn mark_text(local: &str) -> &'static str {
    match local {
        "tab" => "\t",
        "lineBreak" => "\n",
        "nbSpace" => "\u{a0}",
        "fwSpace" => "\u{3000}",
        "hyphen" => "-",
        _ => "",
    }
}

pub enum Unit<'a, 'i> {
    Ch(char),
    Mark(String),
    Obj(Node<'a, 'i>),
}

pub fn explode<'a, 'i>(p: Node<'a, 'i>) -> Vec<Unit<'a, 'i>> {
    let mut out = Vec::new();
    for run in p.children().filter(|c| is_hp(*c, "run")) {
        for ch in run.children() {
            if ch.is_text() {
                continue;
            }
            if is_hp(ch, "t") {
                for sub in ch.children() {
                    if sub.is_text() {
                        out.extend(sub.text().unwrap_or("").chars().map(Unit::Ch));
                    } else if sub.is_element() {
                        out.push(Unit::Mark(mark_text(sub.tag_name().name()).to_string()));
                    } else {
                        out.push(Unit::Mark(String::new()));
                    }
                }
            } else {
                out.push(Unit::Obj(ch));
            }
        }
    }
    out
}

pub fn para_text(p: Node) -> String {
    let mut s = String::new();
    for u in explode(p) {
        match u {
            Unit::Ch(c) => s.push(c),
            Unit::Mark(m) => s.push_str(&m),
            Unit::Obj(_) => s.push(OBJ),
        }
    }
    s
}

fn int_attr(n: Node, name: &str) -> Res<i64> {
    n.attribute(name).and_then(|v| v.trim().parse::<i64>().ok()).ok_or_else(|| Fail(format!("표 속성 {name}를 읽지 못함")))
}

fn first_cell_text(tbl: Node) -> Res<String> {
    let mut first = None;
    for tr in tbl.children().filter(|c| is_hp(*c, "tr")) {
        for tc in tr.children().filter(|c| is_hp(*c, "tc")) {
            let kid = |name: &str| tc.children().find(|c| is_hp(*c, name));
            let a = kid("cellAddr").ok_or_else(|| Fail("cellAddr 없음".into()))?;
            let s = kid("cellSpan").ok_or_else(|| Fail("cellSpan 없음".into()))?;
            let z = kid("cellSz").ok_or_else(|| Fail("cellSz 없음".into()))?;
            let (c, r) = (int_attr(a, "colAddr")?, int_attr(a, "rowAddr")?);
            int_attr(s, "colSpan")?;
            int_attr(s, "rowSpan")?;
            int_attr(z, "width")?;
            int_attr(z, "height")?;
            if first.is_none() && c == 0 && r == 0 {
                first = Some(tc);
            }
        }
    }
    Ok(match first {
        Some(tc) => {
            let parts: Vec<String> = tc.descendants().filter(|d| is_hp(*d, "p")).map(para_text).collect();
            py_strip(&parts.join(" ")).to_string()
        }
        None => String::new(),
    })
}

fn hwpx_outline(path: &Path) -> Res<Outline> {
    let secs = hwpx_sections(path)?;
    let docs: Vec<Document> = secs.iter().map(|x| parse_xml(x)).collect::<Res<_>>()?;
    let mut paras = Vec::new();
    let mut tables = Vec::new();
    for doc in &docs {
        for p in doc.root_element().children().filter(|c| is_hp(*c, "p")) {
            paras.push(para_text(p).replace(OBJ, "□"));
        }
    }
    for doc in &docs {
        let root = doc.root_element();
        for t in doc.root().descendants().filter(|d| is_hp(*d, "tbl")) {
            let rows = int_attr(t, "rowCnt")?;
            let cols = int_attr(t, "colCnt")?;
            let a1 = first_cell_text(t)?;
            let owner = t.ancestors().skip(1).find(|a| is_hp(*a, "p"));
            let nested = match owner {
                Some(o) => o.parent() != Some(root),
                None => true,
            };
            tables.push(TableLine { rows, cols, nested, a1: a1.chars().take(30).collect() });
        }
    }
    Ok(Outline { paras, tables })
}

fn records(buf: &[u8]) -> Vec<(u16, u16, &[u8])> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 4 <= buf.len() {
        let h = u32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]);
        i += 4;
        let tag = (h & 0x3ff) as u16;
        let level = ((h >> 10) & 0x3ff) as u16;
        let mut size = (h >> 20) as usize;
        if size == 0xfff {
            if i + 4 > buf.len() {
                break;
            }
            size = u32::from_le_bytes([buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]) as usize;
            i += 4;
        }
        if i + size > buf.len() {
            break;
        }
        out.push((tag, level, &buf[i..i + size]));
        i += size;
    }
    out
}

fn hwp5_text(data: &[u8]) -> String {
    let mut out: Vec<u16> = Vec::new();
    let mut i = 0usize;
    while i + 1 < data.len() {
        let c = u16::from_le_bytes([data[i], data[i + 1]]);
        if c >= 32 {
            out.push(c);
            i += 2;
        } else if WIDE.contains(&c) {
            if c == 9 {
                out.push(9);
            }
            i += 16;
        } else {
            match c {
                10 => out.push(10),
                24 => out.push(b'-' as u16),
                30 | 31 => out.push(b' ' as u16),
                _ => {}
            }
            i += 2;
        }
    }
    String::from_utf16_lossy(&out).trim_end_matches(['\r', '\n']).to_string()
}

fn hwp5_outline(path: &Path) -> Res<Outline> {
    let bytes = std::fs::read(path).map_err(|e| Fail(format!("파일 읽기 실패: {e}")))?;
    let mut comp = cfb::CompoundFile::open(Cursor::new(bytes)).map_err(|e| Fail(format!("CFB 열기 실패: {e}")))?;
    let mut fh = Vec::new();
    comp.open_stream("/FileHeader")
        .map_err(|e| Fail(format!("FileHeader: {e}")))?
        .read_to_end(&mut fh)
        .map_err(|e| Fail(format!("FileHeader: {e}")))?;
    if fh.len() < 40 {
        return Err(Fail("FileHeader가 짧음".into()));
    }
    let flags = u32::from_le_bytes([fh[36], fh[37], fh[38], fh[39]]);
    if flags & 6 != 0 {
        return Err(Fail("암호·배포용 문서".into()));
    }
    let mut secs: Vec<(u64, std::path::PathBuf)> = Vec::new();
    for e in comp.walk().filter(|e| e.is_stream()) {
        let comps: Vec<String> = e
            .path()
            .components()
            .filter_map(|c| match c {
                std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();
        if comps.len() == 2 && comps[0] == "BodyText" {
            let tail: String = comps[1].chars().skip(7).collect();
            let n = if tail.is_empty() { 0 } else { tail.parse::<u64>().map_err(|_| Fail(format!("구역 이름이 이상함: {}", comps[1])))? };
            secs.push((n, e.path().to_path_buf()));
        }
    }
    secs.sort_by_key(|(n, _)| *n);
    let mut paras: Vec<String> = Vec::new();
    let mut tables: Vec<TableLine> = Vec::new();
    for (_, p) in &secs {
        let mut raw = Vec::new();
        comp.open_stream(p).map_err(|e| Fail(format!("스트림: {e}")))?.read_to_end(&mut raw).map_err(|e| Fail(format!("스트림: {e}")))?;
        let body = if flags & 1 != 0 { inflate_raw(&raw)? } else { raw };
        let recs = records(&body);
        let mut cur: Option<usize> = None;
        for (i, (tag, lv, data)) in recs.iter().enumerate() {
            if *tag == PARA_HEADER && *lv == 0 {
                paras.push(String::new());
                cur = Some(paras.len() - 1);
            } else if *tag == PARA_TEXT && *lv == 1 && cur.is_some() {
                paras[cur.unwrap()] = hwp5_text(data);
            } else if *tag == CTRL_HEADER && data.len() >= 4 && &data[..4] == b" lbt" {
                let (mut rows, mut cols) = (0i64, 0i64);
                let mut first = String::new();
                for (tag2, _, d2) in recs.iter().skip(i + 1).take(39) {
                    if *tag2 == TABLE && d2.len() >= 8 {
                        rows = u16::from_le_bytes([d2[4], d2[5]]) as i64;
                        cols = u16::from_le_bytes([d2[6], d2[7]]) as i64;
                    }
                    if *tag2 == PARA_TEXT && first.is_empty() && rows != 0 {
                        first = hwp5_text(d2);
                    }
                    if rows != 0 && !first.is_empty() {
                        break;
                    }
                }
                tables.push(TableLine { rows, cols, nested: *lv > 1, a1: first.chars().take(30).collect() });
            }
        }
    }
    Ok(Outline { paras, tables })
}

pub fn json_str(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{8}' => out.push_str("\\b"),
            '\u{c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
}

pub fn render(o: &Outline) -> String {
    let mut s = String::from("{\n \"본문 문단\": ");
    if o.paras.is_empty() {
        s.push_str("[]");
    } else {
        s.push_str("[\n");
        for (i, t) in o.paras.iter().enumerate() {
            s.push_str(&format!("  {{\n   \"번호\": {i},\n   \"글\": "));
            json_str(&t.chars().take(60).collect::<String>(), &mut s);
            s.push_str("\n  }");
            s.push_str(if i + 1 < o.paras.len() { ",\n" } else { "\n" });
        }
        s.push_str(" ]");
    }
    s.push_str(",\n \"표\": ");
    if o.tables.is_empty() {
        s.push_str("[]");
    } else {
        s.push_str("[\n");
        for (i, t) in o.tables.iter().enumerate() {
            s.push_str(&format!(
                "  {{\n   \"표\": {},\n   \"행\": {},\n   \"열\": {},\n   \"\u{ce78} 안 표\": {},\n   \"A1\": ",
                i + 1,
                t.rows,
                t.cols,
                t.nested
            ));
            json_str(&t.a1, &mut s);
            s.push_str("\n  }");
            s.push_str(if i + 1 < o.tables.len() { ",\n" } else { "\n" });
        }
        s.push_str(" ]");
    }
    s.push_str("\n}\n");
    s
}

pub fn outline(path: &Path, _opts: &OutlineOpts) -> Result<String, String> {
    let mut head = [0u8; 8];
    let n = std::fs::File::open(path).and_then(|mut f| f.read(&mut head)).map_err(|e| format!("파일 읽기 실패: {e}"))?;
    let head = &head[..n];
    let o = if head.starts_with(b"PK") {
        hwpx_outline(path)
    } else if head.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        hwp5_outline(path)
    } else {
        Err(Fail("HWP·HWPX가 아닙니다".into()))
    };
    o.map(|o| render(&o)).map_err(|Fail(m)| m)
}
