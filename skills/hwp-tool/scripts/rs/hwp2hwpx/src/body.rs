use crate::conv::Conv;
use crate::rec::*;
use crate::xml::*;
use std::collections::BTreeMap;

type LP<'n> = (&'n Node, Vec<&'n Node>);

fn py_slice(len: usize, a: i64, b: i64) -> std::ops::Range<usize> {
    let n = len as i64;
    let norm = |x: i64| if x < 0 { (x + n).max(0) } else { x.min(n) };
    let (a, b) = (norm(a), norm(b));
    if a < b {
        a as usize..b as usize
    } else {
        0..0
    }
}

fn lst(n: &Node) -> R<&List> {
    match &n.x {
        X::List(l) => Ok(l),
        _ => Err("LIST_HEADER가 아님".into()),
    }
}

fn list_paras<'n>(kids: &'n [Node], start: usize) -> R<LP<'n>> {
    let lh = &kids[start];
    let n = lst(lh)?.para_count as i64;
    let r = py_slice(kids.len(), start as i64 + 1, start as i64 + 1 + n);
    Ok((lh, kids[r].iter().filter(|k| k.tag == 66).collect()))
}

fn first_list(kids: &[Node]) -> R<LP<'_>> {
    let i = kids.iter().position(|k| k.tag == 72).ok_or("LIST_HEADER 없음")?;
    list_paras(kids, i)
}

fn m32(v: i64) -> i64 {
    v & 0xFFFF_FFFF
}

fn obj_attrs(t: &mut T, x: &ObjCommon) {
    let a = x.attr as i64;
    t.a("id", x.instance_id)
        .a("zOrder", x.z_order)
        .a("numberingType", get(NUMBERING_TYPE, a >> 26 & 3, "NONE"))
        .a("textWrap", get(TEXT_WRAP, a >> 21 & 7, "TOP_AND_BOTTOM"))
        .a("textFlow", get(TEXT_FLOW, a >> 24 & 3, "BOTH_SIDES"))
        .a("lock", a >> 30 & 1)
        .a("dropcapstyle", "None");
}

fn comment(x: &ObjCommon) -> String {
    let d = x.description.clone().unwrap_or_default().replace("\r\n", "\n");
    if d.is_empty() {
        String::new()
    } else {
        format!("<hp:shapeComment>{}</hp:shapeComment>", text(&d))
    }
}

fn matrix(name: &str, m: &[f64; 6]) -> String {
    let mut s = format!("<hc:{name}");
    for (i, v) in m.iter().enumerate() {
        s += &format!(" e{}=\"{}\"", i + 1, num(*v));
    }
    s + "/>"
}

fn line_shape(color_: u32, width_: i32, a: u32, outline: u8, alpha: u8) -> String {
    let a = a as i64;
    let mut s = String::new();
    tag(&mut s, "hp:lineShape")
        .a("color", color(color_, true))
        .a("width", width_)
        .a("style", get(BORDER, a & 0x3F, "SOLID"))
        .a("endCap", if a >> 6 & 1 != 0 { "FLAT" } else { "ROUND" })
        .a("headStyle", get(ARROW, a >> 10 & 0x3F, "NORMAL"))
        .a("tailStyle", get(ARROW, a >> 16 & 0x3F, "NORMAL"))
        .a("headfill", a >> 30 & 1)
        .a("tailfill", a >> 31 & 1)
        .a("headSz", get(ARROW_SZ, a >> 22 & 15, "MEDIUM_MEDIUM"))
        .a("tailSz", get(ARROW_SZ, a >> 26 & 15, "MEDIUM_MEDIUM"))
        .a("outlineStyle", get(OUTLINE_STYLE, outline as i64, "NORMAL"))
        .a("alpha", alpha)
        .end();
    s
}

fn data_name(kids: &[Node]) -> String {
    for k in kids {
        if let (87, X::Data(Some(set))) = (k.tag, &k.x) {
            for (id, t, v) in &set.items {
                if *id == 0x4000 && *t == 1 {
                    if let PVal::Str(s) = v {
                        return s.clone();
                    }
                }
            }
        }
    }
    String::new()
}

fn param_xml(kind: &str, name: &str, val: &str) -> String {
    let sp = if kind == "stringParam" && (val != val.trim() || val.contains("  ")) { " xml:space=\"preserve\"" } else { "" };
    format!("<hp:{kind} name=\"{name}\"{sp}>{}</hp:{kind}>", text(val))
}

fn field_params(typ: &str, cmd: &str, prop: u8) -> R<Vec<(&'static str, String, String)>> {
    let mut out = vec![("integerParam", "Prop".to_string(), prop.to_string())];
    if typ == "BOOKMARK" {
        return Ok(out);
    }
    out.push(("stringParam", "Command".into(), cmd.into()));
    let sp = |n: &str, v: &str| ("stringParam", n.to_string(), v.to_string());
    if typ == "HYPERLINK" {
        let target = cmd.split(';').next().unwrap_or("");
        if target.starts_with('?') {
            out.push(sp("Category", "HWPHYPERLINK_TYPE_HWP"));
        } else {
            out.push(sp("Path", target));
            let cat = if target.to_lowercase().starts_with("mailto:") { "HWPHYPERLINK_TYPE_EMAIL" } else { "HWPHYPERLINK_TYPE_URL" };
            out.push(sp("Category", cat));
        }
        out.push(sp("TargetType", "HWPHYPERLINK_TARGET_BOOKMARK"));
        out.push(sp("DocOpenType", "HWPHYPERLINK_JUMP_CURRENTTAB"));
    } else if typ == "FORMULA" && cmd.contains("??") {
        let (formula, rest) = cmd.split_once("??").unwrap();
        let (fmt, last) = rest.split_once(";;").unwrap_or((rest, ""));
        out.push(sp("Formula", formula));
        out.push(sp("ResultFormat", fmt));
        out.push(sp("LastResult", last));
    } else if typ == "CLICK_HERE" {
        let mut body: String = if cmd.matches(':').count() >= 3 { cmd.splitn(4, ':').nth(3).unwrap_or("").to_string() } else { String::new() };
        while !body.is_empty() {
            let parts: Vec<&str> = body.splitn(4, ':').collect();
            if parts.len() < 4 || parts[2].is_empty() || !parts[2].chars().all(|c| c.is_numeric()) {
                break;
            }
            if !parts[2].bytes().all(|b| b.is_ascii_digit()) {
                return Err("누름틀 길이에 ASCII가 아닌 숫자".into());
            }
            let n: usize = parts[2].parse().map_err(|_| "누름틀 길이가 너무 큼")?;
            let name = parts[0].trim().to_string();
            let rest: Vec<char> = parts[3].chars().collect();
            let val: String = rest[..n.min(rest.len())].iter().collect();
            if !val.is_empty() {
                out.push(("stringParam", name, val));
            }
            let tail: String = rest[n.min(rest.len())..].iter().collect();
            body = tail.trim_start_matches(' ').to_string();
        }
    }
    Ok(out)
}

const FORM_COMMON: &[(&str, &str)] = &[
    ("Name", "name"),
    ("GroupName", "groupName"),
    ("TabStop", "tabStop"),
    ("TabOrder", "tabOrder"),
    ("Command", "command"),
    ("Editable", "editable"),
    ("ForeColor", "foreColor"),
    ("BackColor", "backColor"),
    ("Enabled", "enabled"),
    ("BorderType", "borderTypeIDRef"),
    ("DrawFrame", "drawFrame"),
    ("Printable", "printable"),
];
const FORM_CHAR: &[(&str, &str)] = &[("CharShapeID", "charPrIDRef"), ("FollowContext", "followContext"), ("AutoSize", "autoSz"), ("WordWrap", "wordWrap")];
const FORM_BUTTON: &[(&str, &str)] = &[("Caption", "caption"), ("Value", "value"), ("RadioGroupName", "radioGroupName"), ("TriState", "triState"), ("BackStyle", "backStyle")];
const FORM_EDIT: &[(&str, &str)] = &[
    ("MultiLine", "multiLine"),
    ("PasswordChar", "passwordChar"),
    ("MaxLength", "maxLength"),
    ("ScrollBars", "scrollBars"),
    ("TabKeyBehavior", "tabKeyBehavior"),
    ("Number", "numOnly"),
    ("ReadOnly", "readOnly"),
    ("AlignText", "alignText"),
];

fn form_enum(a: &str) -> Option<&'static [&'static str]> {
    Some(match a {
        "value" => &["UNCHECKED", "CHECKED", "INDETERMINATE"],
        "backStyle" => &["TRANSPARENT", "OPAQUE"],
        "scrollBars" => &["NONE", "VERTICAL", "HORIZONTAL", "BOTH"],
        "tabKeyBehavior" => &["NEXT_OBJECT", "INSERT_TAB"],
        "alignText" => &["LEFT", "CENTER", "RIGHT"],
        _ => return None,
    })
}

fn is_w(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn word_colon(s: &[char], j: usize) -> Option<(String, usize)> {
    let mut k = j;
    while k < s.len() && is_w(s[k]) {
        k += 1;
    }
    if k == j || k >= s.len() || s[k] != ':' {
        return None;
    }
    Some((s[j..k].iter().collect(), k + 1))
}

fn py_int(s: &str) -> R<i64> {
    let t = s.trim();
    let ok = !t.is_empty() && t.trim_start_matches(['-', '+']).bytes().all(|b| b.is_ascii_digit()) && t.trim_start_matches(['-', '+']).len() + 1 >= t.len();
    if !ok {
        return Err(format!("양식 값이 정수가 아님: {s}"));
    }
    t.parse::<i64>().map_err(|_| format!("양식 값이 정수가 아님: {s}"))
}

type Sets = Vec<(String, Vec<(String, String, String)>)>;

fn form_props_parse(s: &str) -> R<Sets> {
    let s: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < s.len() {
        let Some((name, k)) = word_colon(&s, i) else { break };
        let set: String = s[k..(k + 4).min(s.len())].iter().collect();
        if set != "set:" {
            break;
        }
        let mut d = k + 4;
        while d < s.len() && s[d].is_ascii_digit() {
            d += 1;
        }
        if d < s.len() && s[d].is_numeric() {
            return Err("양식 길이에 ASCII가 아닌 숫자".into());
        }
        if d == k + 4 || d >= s.len() || s[d] != ':' {
            break;
        }
        let n: usize = s[k + 4..d].iter().collect::<String>().parse().map_err(|_| "양식 길이가 너무 큼")?;
        let end = d + 1;
        let body: Vec<char> = s[end.min(s.len())..(end + n).min(s.len())].to_vec();
        i = end + n + 1;
        let mut items = Vec::new();
        let mut j = 0;
        while j < body.len() {
            let Some((nm, k1)) = word_colon(&body, j) else { break };
            let Some((typ, k2)) = word_colon(&body, k1) else { break };
            j = k2;
            let val: String;
            if typ == "wstring" {
                let k = body[j..].iter().position(|&c| c == ':').map(|p| p + j).ok_or("양식 wstring에 : 없음")?;
                let ln = py_int(&body[j..k].iter().collect::<String>())?;
                if ln < 0 {
                    return Err("양식 wstring 길이가 음수".into());
                }
                let ln = ln as usize;
                val = body[(k + 1).min(body.len())..(k + 1 + ln).min(body.len())].iter().collect();
                j = k + 1 + ln + 1;
            } else {
                let k = body[j..].iter().position(|&c| c == ' ').map(|p| p + j).unwrap_or(body.len());
                val = body[j..k].iter().collect();
                j = k + 1;
            }
            items.push((nm, typ, val));
        }
        out.push((name, items));
    }
    Ok(out)
}

pub struct Sec<'n, 's> {
    pub c: &'s mut Conv,
    para_masters: Vec<LP<'n>>,
}

#[derive(Clone, Copy, PartialEq)]
enum Last {
    Text,
    Ctrl,
}

struct Runs {
    s: Vec<String>,
    cur: String,
    buf: String,
    t: bool,
    last: Option<Last>,
}

impl Runs {
    fn flush_text(&mut self) {
        if !self.buf.is_empty() {
            if !self.t {
                self.cur += "<hp:t>";
                self.t = true;
            }
            esc_into(&mut self.cur, &self.buf, false);
            self.buf.clear();
            self.last = Some(Last::Text);
        }
    }
    fn in_t(&mut self, xml: &str) {
        self.flush_text();
        if !self.t {
            self.cur += "<hp:t>";
            self.t = true;
        }
        self.cur += xml;
        self.last = Some(Last::Text);
    }
    fn close_t(&mut self) {
        self.flush_text();
        if self.t {
            self.cur += "</hp:t>";
            self.t = false;
        }
    }
    fn new_run(&mut self, cp: u32) {
        self.close_t();
        self.cur += "</hp:run>";
        let done = std::mem::replace(&mut self.cur, format!("<hp:run charPrIDRef=\"{cp}\">"));
        self.s.push(done);
        self.last = None;
    }
}

impl<'n, 's> Sec<'n, 's> {
    pub fn section(c: &'s mut Conv, nodes: &'n [Node]) -> R<String> {
        let mut sec = Sec { c, para_masters: vec![] };
        if let Some(lastn) = nodes.last() {
            let kids = &lastn.kids;
            for (j, k) in kids.iter().enumerate() {
                if k.tag == 72 && lst(k)?.kind == ListKind::Plain && (j == 0 || kids[j - 1].tag != 93) && k.raw.len() >= 26 {
                    sec.para_masters.push(list_paras(kids, j)?);
                }
            }
        }
        let mut out = String::from(XMLHEAD);
        out += &format!("<hs:sec {NSDECL}>");
        for p in nodes.iter().filter(|p| p.tag == 66) {
            out += &sec.para(p)?;
        }
        Ok(out + "</hs:sec>")
    }

    fn para_list(&mut self, paras: &[&'n Node]) -> R<String> {
        let mut s = String::new();
        for p in paras.iter().filter(|p| p.tag == 66) {
            s += &self.para(p)?;
        }
        Ok(s)
    }

    fn sublist(&mut self, x: &List, paras: &[&'n Node]) -> R<String> {
        let a = x.attr as i64;
        let h = if x.kind == ListKind::Header { x.header.unwrap_or((0, 0, 0, 0)) } else { (0, 0, 0, 0) };
        let mut s = String::new();
        tag(&mut s, "hp:subList")
            .a("id", "")
            .a("textDirection", get(LIST_DIR, a & 7, "HORIZONTAL"))
            .a("lineWrap", get(LINE_WRAP, a >> 3 & 3, "BREAK"))
            .a("vertAlign", get(LIST_VALIGN, a >> 5 & 3, "TOP"))
            .a("linkListIDRef", 0)
            .a("linkListNextIDRef", 0)
            .a("textWidth", h.0)
            .a("textHeight", h.1)
            .a("hasTextRef", h.2)
            .a("hasNumRef", h.3)
            .gt();
        Ok(s + &self.para_list(paras)? + "</hp:subList>")
    }

    fn sub(&mut self, lp: &LP<'n>) -> R<String> {
        let l = lst(lp.0)?.clone();
        self.sublist(&l, &lp.1)
    }

    fn para(&mut self, p: &'n Node) -> R<String> {
        let X::ParaHead(h) = &p.x else { return Err("PARA_HEADER가 아님".into()) };
        let kids = &p.kids;
        let text: &[u8] = kids.iter().find(|k| k.tag == 67).map(|k| k.raw.as_slice()).unwrap_or(b"\r\x00");
        let runs: Vec<(u32, u32)> = kids.iter().find(|k| k.tag == 68).map(|k| if let X::Runs(r) = &k.x { r.clone() } else { vec![] }).unwrap_or(vec![(0, 0)]);
        let segs: Vec<[i32; 9]> = kids.iter().find(|k| k.tag == 69).map(|k| if let X::Segs(r) = &k.x { r.clone() } else { vec![] }).unwrap_or_default();
        let tags: Vec<(u32, u32, u32)> = kids.iter().find(|k| k.tag == 70).map(|k| if let X::Tags(r) = &k.x { r.clone() } else { vec![] }).unwrap_or_default();
        let ctrls: Vec<&'n Node> = kids.iter().filter(|k| k.tag == 71).collect();
        if text.len() % 2 != 0 {
            return Err("PARA_TEXT 길이가 홀수".into());
        }
        if runs.is_empty() {
            return Err("PARA_CHAR_SHAPE가 비었음".into());
        }
        let w: Vec<u16> = text.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        let mut head = String::new();
        tag(&mut head, "hp:p")
            .a("id", h.instance_id)
            .a("paraPrIDRef", h.para_shape_id)
            .a("styleIDRef", h.style_id)
            .a("pageBreak", h.break_type >> 2 & 1)
            .a("columnBreak", h.break_type >> 3 & 1)
            .a("merged", h.track_merge.unwrap_or(0))
            .gt();
        let mut marks: BTreeMap<usize, Vec<String>> = BTreeMap::new();
        for &(st, en, tg) in &tags {
            let (kind, val) = (tg >> 24, tg & 0xFF_FFFF);
            if kind == 2 {
                marks.entry(st as usize).or_default().push(format!("<hp:markpenBegin color=\"{}\"/>", color(val, false)));
                marks.entry(en as usize).or_default().insert(0, "<hp:markpenEnd/>".into());
            } else if kind == 0x10 || kind == 0x11 {
                let nm = if kind == 0x10 { "insert" } else { "delete" };
                marks.entry(st as usize).or_default().push(format!("<hp:{nm}Begin Id=\"{val}\" TcId=\"{val}\"/>"));
                marks.entry(en as usize).or_default().insert(0, format!("<hp:{nm}End Id=\"{val}\" TcId=\"{val}\" paraend=\"0\"/>"));
            }
        }
        let bounds: Vec<u32> = runs[1..].iter().map(|r| r.0).collect();
        let mut j = 0usize;
        while j < w.len() {
            let c = w[j];
            let step = if c < 32 && !matches!(c, 0 | 10 | 13 | 24..=31) { 8 } else { 1 };
            if step == 8 {
                if let Some(v) = marks.remove(&j) {
                    let e = marks.entry(j + 8).or_default();
                    let mut nv = v;
                    nv.append(e);
                    *e = nv;
                }
            }
            j += step;
        }
        let mut r = Runs { s: vec![head], cur: format!("<hp:run charPrIDRef=\"{}\">", runs[0].1), buf: String::new(), t: false, last: None };
        let (mut ci, mut ri, mut split) = (0usize, 0usize, false);
        let mut prev_last: Option<Last> = None;
        let mut after_split = false;
        let mut i = 0usize;
        while i < w.len() {
            if ri < bounds.len() && i >= bounds[ri] as usize {
                ri += 1;
                r.flush_text();
                prev_last = r.last;
                r.new_run(runs[ri].1);
                after_split = split;
                split = false;
                continue;
            }
            if split && w[i] != 2 {
                r.new_run(runs[ri].1);
                split = false;
            }
            if let Some(ms) = marks.remove(&i) {
                for m in ms {
                    r.in_t(&m);
                }
            }
            let c = w[i];
            if c == 13 {
                i += 1;
                continue;
            }
            if c >= 32 {
                if (0xD800..0xDC00).contains(&c) && i + 1 < w.len() {
                    r.buf += &u16s_to_string(&w[i..i + 2]);
                    i += 2;
                } else {
                    r.buf += &u16s_to_string(&w[i..i + 1]);
                    i += 1;
                }
                continue;
            }
            if matches!(c, 0 | 10 | 24..=31) {
                let t = match c {
                    10 => Some("<hp:lineBreak/>"),
                    24 => Some("<hp:hyphen/>"),
                    30 => Some("<hp:nbSpace/>"),
                    31 => Some("<hp:fwSpace/>"),
                    _ => None,
                };
                if let Some(t) = t {
                    r.in_t(t);
                }
                i += 1;
                continue;
            }
            let unit: Vec<u16> = w[i..(i + 8).min(w.len())].to_vec();
            i += 8;
            if c == 9 {
                if unit.len() < 4 {
                    return Err("탭 문자가 잘림".into());
                }
                let mut t = String::new();
                tag(&mut t, "hp:tab").a("width", unit[1] as u32 | (unit[2] as u32) << 16).a("leader", unit[3] & 0xFF).a("type", unit[3] >> 8).end();
                r.in_t(&t);
                continue;
            }
            if c == 8 {
                r.in_t("<hp:titleMark ignore=\"1\"/>");
                continue;
            }
            if c == 4 {
                r.close_t();
                let fid = self.c.open_fields.pop().unwrap_or((0, 0));
                let mut t = String::new();
                tag(&mut t, "hp:ctrl><hp:fieldEnd").a("beginIDRef", fid.0).a("fieldid", fid.1).end();
                r.cur += &t;
                r.cur += "</hp:ctrl>";
                r.last = Some(Last::Ctrl);
                continue;
            }
            if matches!(c, 5 | 6 | 7 | 19 | 20) {
                self.c.warn(&format!("인라인 컨트롤 {c}는 아직 옮기지 않음"));
                continue;
            }
            if ci >= ctrls.len() {
                self.c.warn("컨트롤 문자보다 CTRL_HEADER가 적음");
                continue;
            }
            let node = ctrls[ci];
            ci += 1;
            r.close_t();
            let x = self.control(node)?;
            r.cur += &x;
            r.last = Some(Last::Ctrl);
            if let X::Ctrl(cc) = &node.x {
                if &cc.id == b"secd" || &cc.id == b"cold" {
                    split = true;
                }
            }
        }
        let rest: Vec<String> = std::mem::take(&mut marks).into_values().flatten().collect();
        for m in rest {
            r.in_t(&m);
        }
        r.flush_text();
        if split {
            r.new_run(runs[ri].1);
            r.cur += "<hp:t/>";
        } else if r.last == Some(Last::Ctrl) {
            r.close_t();
            r.cur += "<hp:t/>";
        } else if r.last.is_none() && (after_split || r.s.len() > 1 && prev_last == Some(Last::Ctrl)) {
            r.cur += "<hp:t/>";
        }
        r.close_t();
        r.cur += "</hp:run>";
        let cur = std::mem::take(&mut r.cur);
        r.s.push(cur);
        if !segs.is_empty() {
            let mut t = String::from("<hp:linesegarray>");
            for g in &segs {
                tag(&mut t, "hp:lineseg")
                    .a("textpos", g[0])
                    .a("vertpos", g[1])
                    .a("vertsize", g[2])
                    .a("textheight", g[3])
                    .a("baseline", g[4])
                    .a("spacing", g[5])
                    .a("horzpos", g[6])
                    .a("horzsize", g[7])
                    .a("flags", g[8])
                    .end();
            }
            r.s.push(t + "</hp:linesegarray>");
        }
        Ok(r.s.concat() + "</hp:p>")
    }

    fn control(&mut self, n: &'n Node) -> R<String> {
        let X::Ctrl(x) = &n.x else { return Err("CTRL_HEADER가 아님".into()) };
        let kids = &n.kids;
        let id = &x.id;
        let mut s = String::new();
        match (id, &x.body) {
            (b"secd", CtrlBody::Secd { .. }) => return self.sec_pr(x, kids),
            (b"cold", CtrlBody::Cold { .. }) => return Ok(format!("<hp:ctrl>{}</hp:ctrl>", col_pr(x))),
            (b"head" | b"foot", CtrlBody::Attr(a)) => {
                let lp = first_list(kids)?;
                let tg = if id == b"head" { "header" } else { "footer" };
                let mut b4 = [0u8; 4];
                for (i, v) in x.rest.iter().take(4).enumerate() {
                    b4[i] = *v;
                }
                s += "<hp:ctrl>";
                tag(&mut s, &format!("hp:{tg}")).a("id", u32::from_le_bytes(b4)).a("applyPageType", get(APPLY_PAGE, (a & 3) as i64, "BOTH")).gt();
                s += &self.sub(&lp)?;
                return Ok(s + &format!("</hp:{tg}></hp:ctrl>"));
            }
            (b"fn  " | b"en  ", CtrlBody::Note { number, suffix, instance_id, .. }) => {
                let lp = first_list(kids)?;
                let tg = if id == b"fn  " { "footNote" } else { "endNote" };
                s += "<hp:ctrl>";
                tag(&mut s, &format!("hp:{tg}")).a("number", number).a("suffixChar", suffix).a("instId", instance_id.unwrap_or(0)).gt();
                s += &self.sub(&lp)?;
                return Ok(s + &format!("</hp:{tg}></hp:ctrl>"));
            }
            (b"atno", CtrlBody::Atno { attr, number, user, prefix, suffix }) => {
                let a = *attr as i64;
                s += "<hp:ctrl>";
                tag(&mut s, "hp:autoNum").a("num", number).a("numType", get(NUM_TYPE, a & 15, "PAGE")).gt();
                tag(&mut s, "hp:autoNumFormat")
                    .a("type", get(NUMFMT, a >> 4 & 0xFF, "DIGIT"))
                    .a("userChar", ch(*user))
                    .a("prefixChar", ch(*prefix))
                    .a("suffixChar", ch(*suffix))
                    .a("supscript", a >> 12 & 1)
                    .end();
                return Ok(s + "</hp:autoNum></hp:ctrl>");
            }
            (b"nwno", CtrlBody::Nwno { attr, number }) => {
                s += "<hp:ctrl>";
                tag(&mut s, "hp:newNum").a("num", number).a("numType", get(NUM_TYPE, (attr & 15) as i64, "PAGE")).end();
                return Ok(s + "</hp:ctrl>");
            }
            (b"pgnp", CtrlBody::Pgnp { attr, dash }) => {
                let a = *attr as i64;
                s += "<hp:ctrl>";
                tag(&mut s, "hp:pageNum").a("pos", get(PAGENUM_POS, a >> 8 & 15, "NONE")).a("formatType", get(NUMFMT, a & 0xFF, "DIGIT")).a("sideChar", ch(*dash)).end();
                return Ok(s + "</hp:ctrl>");
            }
            (b"pghd", CtrlBody::Attr(a)) => {
                s += "<hp:ctrl><hp:pageHiding";
                for (i, k) in ["hideHeader", "hideFooter", "hideMasterPage", "hideBorder", "hideFill", "hidePageNum"].iter().enumerate() {
                    s += &format!(" {k}=\"{}\"", a >> i & 1);
                }
                return Ok(s + "/></hp:ctrl>");
            }
            (b"pgct", CtrlBody::Attr(a)) => {
                return Ok(format!("<hp:ctrl><hp:pageNumCtrl pageStartsOn=\"{}\"/></hp:ctrl>", get(APPLY_PAGE, (a & 3) as i64, "BOTH")));
            }
            (b"bokm", _) => {
                s += "<hp:ctrl>";
                tag(&mut s, "hp:bookmark").a("name", data_name(kids)).end();
                return Ok(s + "</hp:ctrl>");
            }
            (b"idxm", CtrlBody::Idxm { k1, k2 }) => {
                s += &format!("<hp:ctrl><hp:indexmark><hp:firstKey>{}</hp:firstKey>", text(k1));
                if !k2.is_empty() {
                    s += &format!("<hp:secondKey>{}</hp:secondKey>", text(k2));
                }
                return Ok(s + "</hp:indexmark></hp:ctrl>");
            }
            (b"tcmt", _) => {
                let lp = first_list(kids)?;
                return Ok(format!("<hp:ctrl><hp:hiddenComment>{}</hp:hiddenComment></hp:ctrl>", self.sub(&lp)?));
            }
            (_, CtrlBody::Field { .. }) => return self.field(x, kids),
            (b"tbl ", CtrlBody::Obj(o)) => return self.table(o, kids),
            (b"gso ", CtrlBody::Obj(o)) => return self.gso(o, kids),
            (b"eqed", CtrlBody::Obj(o)) => return self.equation(o, kids),
            (b"form", CtrlBody::Obj(o)) => return self.form(o, kids),
            (b"tcps", CtrlBody::Tcps { text: t, border_type, inner_size, expand, ids }) => {
                tag(&mut s, "hp:compose")
                    .a("circleType", get(COMPOSE_CIRCLE, *border_type as i64, "CHAR"))
                    .a("charSz", inner_size)
                    .a("composeType", if *expand != 0 { "OVERLAP" } else { "SPREAD" })
                    .a("charPrCnt", ids.len())
                    .a("composeText", t)
                    .gt();
                for i in ids {
                    s += &format!("<hp:charPr prIDRef=\"{i}\"/>");
                }
                return Ok(s + "</hp:compose>");
            }
            (b"tdut", CtrlBody::Tdut { main, sub, position, size_ratio, option, style_id, align }) => {
                let pos = match position {
                    1 => "BOTTOM",
                    2 => "CENTER",
                    _ => "TOP",
                };
                tag(&mut s, "hp:dutmal")
                    .a("posType", pos)
                    .a("szRatio", size_ratio)
                    .a("option", option)
                    .a("styleIDRef", style_id)
                    .a("align", get(ALIGN_H, *align as i64, "CENTER"))
                    .gt();
                return Ok(s + &format!("<hp:mainText>{}</hp:mainText><hp:subText>{}</hp:subText></hp:dutmal>", text(main), text(sub)));
            }
            _ => {}
        }
        if matches!(id, b"secd" | b"cold" | b"head" | b"foot" | b"fn  " | b"en  " | b"atno" | b"nwno" | b"pgnp" | b"pghd" | b"pgct" | b"idxm" | b"tbl " | b"gso " | b"eqed" | b"form" | b"tcps" | b"tdut") {
            return Err("컨트롤 본문 모양이 예상과 다름".into());
        }
        self.c.warn(&format!("컨트롤 {}는 아직 옮기지 않음(빠짐)", py_repr_str(id)));
        Ok(String::new())
    }

    fn field(&mut self, x: &Ctrl, kids: &'n [Node]) -> R<String> {
        let CtrlBody::Field { attr, extra_attr, command, field_id, memo_index } = &x.body else { return Err("필드 아님".into()) };
        let memo = if &x.id == b"%unk" && command.starts_with("MEMO") { memo_index.unwrap_or(0) } else { 0 };
        if memo != 0 {
            return Err("메모 필드는 Python 변환기로 넘김(만든 시각을 이 PC 시간대로 바꾸는 부분)".into());
        }
        let typ = field_type(&x.id);
        let fid = u32::from_be_bytes(x.id);
        self.c.open_fields.push((*field_id, fid));
        let plist = field_params(typ, command, *extra_attr)?;
        let mut s = String::from("<hp:ctrl>");
        tag(&mut s, "hp:fieldBegin")
            .a("id", field_id)
            .a("type", typ)
            .a("name", data_name(kids))
            .a("editable", attr & 1)
            .a("dirty", attr >> 15 & 1)
            .a("zorder", -1)
            .a("fieldid", fid)
            .gt();
        s += &format!("<hp:parameters cnt=\"{}\" name=\"\">", plist.len());
        for (k, n, v) in &plist {
            s += &param_xml(k, n, v);
        }
        Ok(s + "</hp:parameters></hp:fieldBegin></hp:ctrl>")
    }

    fn sec_pr(&mut self, x: &Ctrl, kids: &'n [Node]) -> R<String> {
        let CtrlBody::Secd { attr, column_gap, vert_grid, horz_grid, default_tab, num_para_shape, starts } = &x.body else { return Err("secd 아님".into()) };
        let a = *attr as i64;
        let mut rest = x.rest.clone();
        rest.extend_from_slice(&[0u8; 8]);
        let memo_shape = u32::from_le_bytes([rest[4], rest[5], rest[6], rest[7]]);
        let pd = kids.iter().find(|k| k.tag == 73);
        let notes: Vec<&NoteShape> = kids.iter().filter_map(|k| if let X::NoteShape(n) = &k.x { Some(n) } else { None }).collect();
        let borders: Vec<&Node> = kids.iter().filter(|k| k.tag == 75).collect();
        let mut found = Vec::new();
        for (j, k) in kids.iter().enumerate() {
            if k.tag == 72 {
                found.push(list_paras(kids, j)?);
            }
        }
        found.extend(std::mem::take(&mut self.para_masters));
        let mut masters = Vec::new();
        for (lhn, paras) in found {
            let mut lh = lst(lhn)?.clone();
            if lh.kind != ListKind::Header {
                lh = list(&lhn.raw, ListKind::Header)?;
            }
            let name = format!("masterpage{}", self.c.masters.len());
            let body = self.sublist(&lh, &paras)?;
            let xml = format!(
                "{XMLHEAD}<masterPage {NSDECL} id=\"{name}\" type=\"BOTH\" pageNumber=\"0\" pageDuplicate=\"0\" pageFront=\"0\">{body}</masterPage>"
            );
            self.c.masters.push((name.clone(), xml));
            masters.push(name);
        }
        let border = if a >> 3 & 1 != 0 { "HIDE_FIRST" } else if a >> 8 & 1 != 0 { "SHOW_FIRST" } else { "SHOW_ALL" };
        let fill = if a >> 4 & 1 != 0 { "HIDE_FIRST" } else if a >> 9 & 1 != 0 { "SHOW_FIRST" } else { "SHOW_ALL" };
        let mut s = String::new();
        tag(&mut s, "hp:secPr")
            .a("id", "")
            .a("textDirection", get(LIST_DIR, a >> 16 & 7, "HORIZONTAL"))
            .a("spaceColumns", column_gap)
            .a("tabStop", default_tab)
            .a("tabStopVal", (*default_tab as i64).div_euclid(2))
            .a("tabStopUnit", "HWPUNIT")
            .a("outlineShapeIDRef", num_para_shape)
            .a("memoShapeIDRef", memo_shape)
            .a("textVerticalWidthHead", 0)
            .a("masterPageCnt", masters.len())
            .gt();
        tag(&mut s, "hp:grid").a("lineGrid", vert_grid).a("charGrid", horz_grid).a("wonggojiFormat", a >> 22 & 1).end();
        tag(&mut s, "hp:startNum")
            .a("pageStartsOn", get(APPLY_PAGE, a >> 20 & 3, "BOTH"))
            .a("page", starts[0])
            .a("pic", starts[1])
            .a("tbl", starts[2])
            .a("equation", starts[3])
            .end();
        tag(&mut s, "hp:visibility")
            .a("hideFirstHeader", a & 1)
            .a("hideFirstFooter", a >> 1 & 1)
            .a("hideFirstMasterPage", a >> 2 & 1)
            .a("border", border)
            .a("fill", fill)
            .a("hideFirstPageNum", a >> 5 & 1)
            .a("hideFirstEmptyLine", a >> 19 & 1)
            .a("showLineNumber", 0)
            .end();
        s += r#"<hp:lineNumberShape restartType="0" countBy="0" distance="0" startNumber="0"/>"#;
        if let Some(X::PageDef(p, pa)) = pd.map(|k| &k.x) {
            tag(&mut s, "hp:pagePr")
                .a("landscape", if pa & 1 != 0 { "NARROWLY" } else { "WIDELY" })
                .a("width", p[0])
                .a("height", p[1])
                .a("gutterType", get(GUTTER, (pa >> 1 & 3) as i64, "LEFT_ONLY"))
                .gt();
            tag(&mut s, "hp:margin").a("header", p[6]).a("footer", p[7]).a("gutter", p[8]).a("left", p[2]).a("right", p[3]).a("top", p[4]).a("bottom", p[5]).end();
            s += "</hp:pagePr>";
        }
        let places: [&[&str]; 2] = [&["EACH_COLUMN", "MERGED_COLUMN", "RIGHT_MOST_COLUMN"], &["END_OF_DOCUMENT", "END_OF_SECTION"]];
        for ((tg, nx), pl) in ["footNotePr", "endNotePr"].iter().zip(notes.iter().take(2)).zip(places) {
            let na = nx.attr as i64;
            let pi = (na >> 8 & 3) as usize;
            s += &format!("<hp:{tg}>");
            tag(&mut s, "hp:autoNumFormat")
                .a("type", get(NUMFMT, na & 0xFF, "DIGIT"))
                .a("userChar", ch(nx.user))
                .a("prefixChar", ch(nx.prefix))
                .a("suffixChar", ch(nx.suffix))
                .a("supscript", na >> 12 & 1)
                .end();
            tag(&mut s, "hp:noteLine")
                .a("length", nx.line_length)
                .a("type", get(BORDER, nx.line_type as i64, "SOLID"))
                .a("width", width(nx.line_width as i64))
                .a("color", color(nx.line_color, true))
                .end();
            tag(&mut s, "hp:noteSpacing").a("betweenNotes", nx.between).a("belowLine", nx.below).a("aboveLine", nx.above).end();
            tag(&mut s, "hp:numbering").a("type", get(NOTE_NUMBERING, na >> 10 & 3, "CONTINUOUS")).a("newNum", nx.start).end();
            tag(&mut s, "hp:placement").a("place", *pl.get(pi).unwrap_or(&pl[0])).a("beneathText", na >> 13 & 1).end();
            s += &format!("</hp:{tg}>");
        }
        for (typ, b) in ["BOTH", "EVEN", "ODD"].iter().zip(borders) {
            let X::PageBorder { attr: ba, off, border_fill_id } = &b.x else { continue };
            let ba = *ba as i64;
            let fa = match ba >> 3 & 3 {
                1 => "PAGE",
                2 => "BORDER",
                _ => "PAPER",
            };
            tag(&mut s, "hp:pageBorderFill")
                .a("type", typ)
                .a("borderFillIDRef", border_fill_id)
                .a("textBorder", if ba & 1 != 0 { "PAPER" } else { "CONTENT" })
                .a("headerInside", ba >> 1 & 1)
                .a("footerInside", ba >> 2 & 1)
                .a("fillArea", fa)
                .gt();
            tag(&mut s, "hp:offset").a("left", off[0]).a("right", off[1]).a("top", off[2]).a("bottom", off[3]).end();
            s += "</hp:pageBorderFill>";
        }
        for m in &masters {
            s += &format!("<hp:masterPage idRef=\"{m}\"/>");
        }
        Ok(s + "</hp:secPr>")
    }

    fn obj_tail(&mut self, x: &ObjCommon, kids: &'n [Node]) -> R<String> {
        let a = x.attr as i64;
        let m = &x.margins;
        let mut s = String::new();
        tag(&mut s, "hp:sz")
            .a("width", x.width)
            .a("widthRelTo", get(WIDTH_REL, a >> 15 & 7, "ABSOLUTE"))
            .a("height", x.height)
            .a("heightRelTo", get(HEIGHT_REL, a >> 18 & 3, "ABSOLUTE"))
            .a("protect", a >> 20 & 1)
            .end();
        tag(&mut s, "hp:pos")
            .a("treatAsChar", a & 1)
            .a("affectLSpacing", a >> 2 & 1)
            .a("flowWithText", a >> 13 & 1)
            .a("allowOverlap", a >> 14 & 1)
            .a("holdAnchorAndSO", 0)
            .a("vertRelTo", get(VERT_REL, a >> 3 & 3, "PARA"))
            .a("horzRelTo", get(HORZ_REL, a >> 8 & 3, "PARA"))
            .a("vertAlign", get(VALIGN, a >> 5 & 7, "TOP"))
            .a("horzAlign", get(HALIGN, a >> 10 & 7, "LEFT"))
            .a("vertOffset", m32(x.v_offset as i64))
            .a("horzOffset", m32(x.h_offset as i64))
            .end();
        tag(&mut s, "hp:outMargin").a("left", m32(m[0])).a("right", m32(m[1])).a("top", m32(m[2])).a("bottom", m32(m[3])).end();
        let cap = kids.iter().position(|k| k.tag == 72 && matches!(&k.x, X::List(l) if l.kind == ListKind::Caption));
        if let Some(ci) = cap {
            let lp = list_paras(kids, ci)?;
            let cx = lst(lp.0)?.caption.ok_or("캡션 값 없음")?;
            tag(&mut s, "hp:caption")
                .a("side", get(CAPTION_SIDE, (cx.0 & 3) as i64, "BOTTOM"))
                .a("fullSz", cx.0 >> 2 & 1)
                .a("width", cx.1)
                .a("gap", cx.2)
                .a("lastWidth", cx.3)
                .gt();
            s += &self.sub(&lp)?;
            s += "</hp:caption>";
        }
        Ok(s)
    }

    fn table(&mut self, x: &ObjCommon, kids: &'n [Node]) -> R<String> {
        let ti = kids.iter().position(|k| k.tag == 77).ok_or("표 레코드 없음")?;
        let X::Table(tb) = &kids[ti].x else { return Err("표 아님".into()) };
        let a = tb.attr as i64;
        let im = tb.margins;
        let mut s = String::new();
        {
            let mut t = tag(&mut s, "hp:tbl");
            obj_attrs(&mut t, x);
            t.a("pageBreak", get(TBL_BREAK, a & 3, "CELL"))
                .a("repeatHeader", a >> 2 & 1)
                .a("rowCnt", tb.rows.len())
                .a("colCnt", tb.cols)
                .a("cellSpacing", tb.spacing)
                .a("borderFillIDRef", tb.border_fill_id)
                .a("noAdjust", a >> 3 & 1)
                .gt();
        }
        s += &self.obj_tail(x, kids)?;
        tag(&mut s, "hp:inMargin").a("left", im[0]).a("right", im[1]).a("top", im[2]).a("bottom", im[3]).end();
        if !tb.zones.is_empty() {
            s += "<hp:cellzoneList>";
            for z in &tb.zones {
                tag(&mut s, "hp:cellzone").a("startRowAddr", z[0]).a("startColAddr", z[1]).a("endRowAddr", z[2]).a("endColAddr", z[3]).a("borderFillIDRef", z[4]).end();
            }
            s += "</hp:cellzoneList>";
        }
        let mut cells = Vec::new();
        let mut j = ti + 1;
        while j < kids.len() {
            if kids[j].tag == 72 {
                let lp = list_paras(kids, j)?;
                j += 1 + lp.1.len();
                cells.push(lp);
            } else {
                j += 1;
            }
        }
        let mut k = 0usize;
        for &n in &tb.rows {
            s += "<hp:tr>";
            let end = (k + n as usize).min(cells.len());
            for lp in &cells[k.min(cells.len())..end] {
                let cx = lst(lp.0)?.clone();
                let ca = cx.attr as i64;
                let cell = cx.cell.ok_or("셀 값 없음")?;
                let mut name = String::new();
                if cx.name_flag == Some(0xFF) {
                    if let Some(set) = &cx.name_set {
                        if let Some((_, _, PVal::Str(v))) = set.items.iter().find(|it| it.1 == 1) {
                            name = v.clone();
                        } else if set.items.iter().any(|it| it.1 == 1) {
                            return Err("셀 이름 값이 문자열이 아님".into());
                        }
                    }
                }
                tag(&mut s, "hp:tc")
                    .a("name", name)
                    .a("header", ca >> 18 & 1)
                    .a("hasMargin", ca >> 16 & 1)
                    .a("protect", ca >> 17 & 1)
                    .a("editable", ca >> 19 & 1)
                    .a("dirty", ca >> 20 & 1)
                    .a("borderFillIDRef", cell.7)
                    .gt();
                s += &self.sublist(&cx, &lp.1)?;
                tag(&mut s, "hp:cellAddr").a("colAddr", cell.0).a("rowAddr", cell.1).end();
                tag(&mut s, "hp:cellSpan").a("colSpan", cell.2).a("rowSpan", cell.3).end();
                tag(&mut s, "hp:cellSz").a("width", cell.4).a("height", cell.5).end();
                let cm = cell.6;
                tag(&mut s, "hp:cellMargin").a("left", m32(cm[0])).a("right", m32(cm[1])).a("top", m32(cm[2])).a("bottom", m32(cm[3])).end();
                s += "</hp:tc>";
            }
            k += n as usize;
            s += "</hp:tr>";
        }
        Ok(s + &comment(x) + "</hp:tbl>")
    }

    fn form(&mut self, x: &ObjCommon, kids: &'n [Node]) -> R<String> {
        let fo = kids.iter().find_map(|k| if let X::Form { type_id, props } = &k.x { Some((*type_id, props.clone())) } else { None });
        let tg = fo.as_ref().and_then(|(t, _)| match &ctrl_name(*t) {
            b"+cbt" => Some("checkBtn"),
            b"+edt" => Some("edit"),
            b"+rbt" => Some("radioBtn"),
            b"+pbt" => Some("btn"),
            b"+cmb" => Some("comboBox"),
            b"+lbx" => Some("listBox"),
            b"+sbr" => Some("scrollBar"),
            _ => None,
        });
        let Some(tg) = tg else {
            let r = fo.map(|(t, _)| py_repr_str(&ctrl_name(t))).unwrap_or("None".into());
            self.c.warn(&format!("양식 개체 종류 {r}는 아직 옮기지 않음(빠짐)"));
            return Ok(String::new());
        };
        let (_, props) = fo.unwrap();
        let parsed = form_props_parse(&props)?;
        let mut sets: Vec<(String, Vec<(String, String, String)>)> = Vec::new();
        for (n, items) in parsed {
            if let Some(e) = sets.iter_mut().find(|e| e.0 == n) {
                e.1 = items;
            } else {
                sets.push((n, items));
            }
        }
        let set = |name: &str| sets.iter().find(|e| e.0 == name).map(|e| e.1.clone()).unwrap_or_default();
        let vals = |name: &str, table: &[(&str, &'static str)]| -> R<Vec<(&'static str, String)>> {
            let items = set(name);
            let mut out = Vec::new();
            for (n, a) in table {
                let Some(v) = items.iter().rev().find(|it| it.0 == *n).map(|it| it.2.clone()) else { continue };
                let v = if *a == "foreColor" || *a == "backColor" {
                    color((py_int(&v)? & 0xFFFF_FFFF) as u32, false)
                } else if let Some(l) = form_enum(a) {
                    let i = py_int(&v)?;
                    if (0..l.len() as i64).contains(&i) { l[i as usize].to_string() } else { l[0].to_string() }
                } else {
                    v
                };
                out.push((*a, v));
            }
            Ok(out)
        };
        let mut own = match tg {
            "checkBtn" | "radioBtn" | "btn" => vals("ButtonSet", FORM_BUTTON)?,
            "edit" => vals("EditSet", FORM_EDIT)?,
            _ => vec![],
        };
        if tg == "checkBtn" && !own.iter().any(|e| e.0 == "radioGroupName") {
            own.push(("radioGroupName", String::new()));
        }
        let mut s = String::new();
        {
            let mut t = tag(&mut s, &format!("hp:{tg}"));
            for (k, v) in own.iter().chain(vals("CommonSet", FORM_COMMON)?.iter()) {
                t.a(k, v);
            }
            t.gt();
        }
        {
            let mut t = tag(&mut s, "hp:formCharPr");
            for (k, v) in vals("CharShapeSet", FORM_CHAR)? {
                t.a(k, v);
            }
            t.end();
        }
        if tg == "edit" {
            let txt = set("EditSet").into_iter().find(|it| it.0 == "Text").map(|it| it.2).unwrap_or_default();
            s += &if txt.is_empty() { "<hp:text/>".to_string() } else { format!("<hp:text>{}</hp:text>", text(&txt)) };
        }
        Ok(s + &self.obj_tail(x, kids)? + &comment(x) + &format!("</hp:{tg}>"))
    }

    fn equation(&mut self, x: &ObjCommon, kids: &'n [Node]) -> R<String> {
        let e = kids.iter().find_map(|k| if let X::Eq(e) = &k.x { Some(e) } else { None }).ok_or("수식 레코드 없음")?;
        let mut s = String::new();
        {
            let mut t = tag(&mut s, "hp:equation");
            obj_attrs(&mut t, x);
            t.a("version", e.version.clone().unwrap_or_default())
                .a("baseLine", e.baseline)
                .a("textColor", color(e.color, true))
                .a("baseUnit", e.size)
                .a("lineMode", if e.attr & 1 != 0 { "LINE" } else { "CHAR" })
                .a("font", e.font.clone().unwrap_or_default())
                .gt();
        }
        s += &self.obj_tail(x, kids)?;
        s += &comment(x);
        Ok(s + &format!("<hp:script>{}</hp:script></hp:equation>", text(&e.script.replace("\r\n", "\n"))))
    }

    fn gso(&mut self, x: &ObjCommon, kids: &'n [Node]) -> R<String> {
        let Some(sc) = kids.iter().find(|k| k.tag == 76) else {
            self.c.warn("그리기 개체에 SHAPE_COMPONENT가 없음");
            return Ok(String::new());
        };
        let X::Shape(scx) = &sc.x else { return Err("개체 요소가 아님".into()) };
        let sh = scx.draw.as_ref().and_then(|d| d.shadow);
        let kind = sh.map(|s| s.0).unwrap_or(0);
        let mut x = x.clone();
        if (1..=4).contains(&kind) {
            let (h, v) = match kind {
                1 => (0, 2),
                2 => (1, 2),
                3 => (0, 3),
                _ => (1, 3),
            };
            let (ox, oy) = sh.map(|s| (s.2 as i64, s.3 as i64)).unwrap_or((0, 0));
            let mut m = x.margins.map(|v| if v >= 1 << 31 { v - (1 << 32) } else { v });
            m[h] -= 600 + ox;
            m[v] -= 600 + oy;
            x.margins = m;
        } else if kind != 0 {
            self.c.warn("기울어진 그림자 개체의 바깥 여백 규칙은 아직 모름 — 값 그대로");
        }
        self.shape(sc, Some(&x), kids)
    }

    fn shape(&mut self, scn: &'n Node, x: Option<&ObjCommon>, ctrl_kids: &'n [Node]) -> R<String> {
        let X::Shape(sc) = &scn.x else { return Err("개체 요소가 아님".into()) };
        let tg = match sc_tag(&sc.ctrl_id) {
            Some(t) if t != "ole" => t,
            _ => {
                let id: String = sc.ctrl_id.iter().map(|&c| c as char).collect();
                self.c.warn(&format!("개체 {id}는 아직 옮기지 않음(빠짐)"));
                return Ok(String::new());
            }
        };
        let a = sc.attr as i64;
        let kids = &scn.kids;
        let body: Option<&Body> = kids.iter().find(|k| matches!(k.tag, 78..=83 | 85)).and_then(|k| if let X::Body(b) = &k.x { Some(b) } else { None });
        let inst: Option<u32> = if tg == "pic" {
            match body {
                Some(Body::Pic(p)) => Some(p.instance_id),
                _ => None,
            }
        } else {
            sc.draw.as_ref().and_then(|d| d.instance_id).or(sc.con_instance)
        };
        let inst = inst.unwrap_or(x.map(|x| x.instance_id).unwrap_or(0));
        let mut s = String::new();
        {
            let mut t = tag(&mut s, &format!("hp:{tg}"));
            match x {
                Some(x) => obj_attrs(&mut t, x),
                None => {
                    t.a("id", 0).a("zOrder", 0).a("numberingType", "NONE").a("textWrap", "TOP_AND_BOTTOM").a("textFlow", "BOTH_SIDES").a("lock", 0).a("dropcapstyle", "None");
                }
            }
            t.a("href", "").a("groupLevel", sc.group_level).a("instid", inst);
            match tg {
                "rect" => {
                    t.a("ratio", if let Some(Body::Rect { round, .. }) = body { *round as i64 } else { 0 });
                }
                "line" => {
                    t.a("isReverseHV", body_attr(body));
                }
                "ellipse" => {
                    let ea = body_attr(body);
                    t.a("intervalDirty", ea & 1).a("hasArcPr", ea >> 1 & 1).a("arcType", get(ARC_TYPE, ea >> 2 & 0xFF, "NORMAL"));
                }
                "arc" => {
                    t.a("type", get(ARC_TYPE, if let Some(Body::Arc { arc_type, .. }) = body { *arc_type as i64 } else { 0 }, "NORMAL"));
                }
                "pic" => {
                    t.a("reverse", 0);
                }
                _ => {}
            }
            t.gt();
        }
        let (cw, chh) = if (sc.width, sc.height) == (sc.init_width, sc.init_height) { (0, 0) } else { (sc.width, sc.height) };
        tag(&mut s, "hp:offset").a("x", m32(sc.x as i64)).a("y", m32(sc.y as i64)).end();
        tag(&mut s, "hp:orgSz").a("width", sc.init_width).a("height", sc.init_height).end();
        tag(&mut s, "hp:curSz").a("width", cw).a("height", chh).end();
        tag(&mut s, "hp:flip").a("horizontal", a & 1).a("vertical", a >> 1 & 1).end();
        tag(&mut s, "hp:rotationInfo").a("angle", sc.rotation).a("centerX", sc.rot_cx).a("centerY", sc.rot_cy).a("rotateimage", a >> 19 & 1).end();
        s += "<hp:renderingInfo>";
        s += &matrix("transMatrix", &sc.translation);
        for (m0, m1) in &sc.matrices {
            s += &matrix("scaMatrix", m0);
            s += &matrix("rotMatrix", m1);
        }
        s += "</hp:renderingInfo>";
        match tg {
            "rect" | "line" | "ellipse" | "arc" | "polygon" | "curve" => {
                let d = sc.draw.as_ref().ok_or("그리기 값 없음")?;
                s += &line_shape(d.line_color, d.line_width, d.line_attr, d.outline_style, 0);
                s += &self.c.fill(&d.fill)?;
                let sh = d.shadow.unwrap_or((0, 0xB2B2B2, 0, 0));
                tag(&mut s, "hp:shadow")
                    .a("type", get(SHAPE_SHADOW, sh.0 as i64, "NONE"))
                    .a("color", color(sh.1, true))
                    .a("offsetX", sh.2)
                    .a("offsetY", sh.3)
                    .a("alpha", 0)
                    .end();
                if let Some(ti) = kids.iter().position(|k| k.tag == 72) {
                    let lp = list_paras(kids, ti)?;
                    let lx = lst(lp.0)?.clone();
                    let (tm, mw) = lx.textbox.unwrap_or(([0; 4], 0));
                    tag(&mut s, "hp:drawText").a("lastWidth", mw).a("name", "").a("editable", 0).gt();
                    s += &self.sublist(&lx, &lp.1)?;
                    tag(&mut s, "hp:textMargin").a("left", tm[0]).a("right", tm[1]).a("top", tm[2]).a("bottom", tm[3]).end();
                    s += "</hp:drawText>";
                }
                s += &shape_points(tg, body)?;
            }
            "container" => {
                for k in kids.iter().filter(|k| k.tag == 76) {
                    s += &self.shape(k, None, &[])?;
                }
            }
            "pic" => {
                let p = match body {
                    Some(Body::Pic(p)) => Some(p),
                    None => None,
                    _ => return Err("그림 본문이 그림 레코드가 아님".into()),
                };
                if let Some(p) = p {
                    if p.border_width != 0 || p.border_attr != 0 {
                        s += &line_shape(p.border_color, p.border_width, p.border_attr, 0, p.border_alpha);
                    }
                }
                let pts = p.map(|p| p.points).unwrap_or([0; 8]);
                let cr = p.map(|p| p.crop).unwrap_or([0; 4]);
                let im = p.map(|p| p.margins).unwrap_or([0; 4]);
                tag(&mut s, "hc:img")
                    .a("binaryItemIDRef", format!("image{}", p.map(|p| p.bin_id).unwrap_or(0)))
                    .a("bright", p.map(|p| p.brightness).unwrap_or(0))
                    .a("contrast", p.map(|p| p.contrast).unwrap_or(0))
                    .a("effect", get(IMG_EFFECT, p.map(|p| p.effect).unwrap_or(0) as i64, "REAL_PIC"))
                    .a("alpha", p.and_then(|p| p.alpha).unwrap_or(0))
                    .end();
                s += "<hp:imgRect>";
                for i in 0..4 {
                    tag(&mut s, &format!("hc:pt{i}")).a("x", pts[2 * i]).a("y", pts[2 * i + 1]).end();
                }
                s += "</hp:imgRect>";
                tag(&mut s, "hp:imgClip").a("left", cr[0]).a("right", cr[2]).a("top", cr[1]).a("bottom", cr[3]).end();
                tag(&mut s, "hp:inMargin").a("left", im[0]).a("right", im[1]).a("top", im[2]).a("bottom", im[3]).end();
                let (ow, oh) = p.and_then(|p| p.orig).unwrap_or((0, 0));
                tag(&mut s, "hp:imgDim").a("dimwidth", ow).a("dimheight", oh).end();
                s += "<hp:effects/>";
            }
            _ => {}
        }
        if let Some(x) = x {
            s += &self.obj_tail(x, ctrl_kids)?;
            s += &comment(x);
        }
        Ok(s + &format!("</hp:{tg}>"))
    }
}

fn body_attr(b: Option<&Body>) -> i64 {
    match b {
        Some(Body::Line { attr: Some(a), .. }) => *a as i64,
        Some(Body::Ellipse { attr, .. }) => *attr as i64,
        _ => 0,
    }
}

fn pts(s: &mut String, list: &[(&str, i32, i32)]) {
    for (n, x, y) in list {
        tag(s, &format!("hc:{n}")).a("x", x).a("y", y).end();
    }
}

fn shape_points(tg: &str, b: Option<&Body>) -> R<String> {
    let Some(b) = b else { return Ok(String::new()) };
    let mut s = String::new();
    let bad = || Err::<String, String>("개체 본문 종류가 개체 종류와 다름".into());
    match (tg, b) {
        ("rect", Body::Rect { points: p, .. }) | ("rect", Body::Pic(Pic { points: p, .. })) => {
            for i in 0..4 {
                tag(&mut s, &format!("hc:pt{i}")).a("x", p[2 * i]).a("y", p[2 * i + 1]).end();
            }
        }
        ("rect", _) => return bad(),
        ("line", Body::Line { p, .. }) => pts(&mut s, &[("startPt", p[0], p[1]), ("endPt", p[2], p[3])]),
        ("line", _) => return bad(),
        ("ellipse", Body::Ellipse { p, .. }) => pts(
            &mut s,
            &[("center", p[0], p[1]), ("ax1", p[2], p[3]), ("ax2", p[4], p[5]), ("start1", p[6], p[7]), ("end1", p[8], p[9]), ("start2", p[10], p[11]), ("end2", p[12], p[13])],
        ),
        ("ellipse", _) => return bad(),
        ("arc", Body::Arc { p, .. }) => pts(&mut s, &[("center", p[0], p[1]), ("ax1", p[2], p[3]), ("ax2", p[4], p[5])]),
        ("arc", Body::Ellipse { p, .. }) => pts(&mut s, &[("center", p[0], p[1]), ("ax1", p[2], p[3]), ("ax2", p[4], p[5])]),
        ("arc", _) => return bad(),
        ("polygon", Body::Poly { points, .. }) => {
            for (x, y) in points {
                tag(&mut s, "hc:pt").a("x", x).a("y", y).end();
            }
        }
        ("polygon", Body::Rect { .. } | Body::Pic(_)) => return bad(),
        ("polygon", _) => {}
        ("curve", Body::Poly { points, segments }) => {
            let segs = segments.clone().unwrap_or_default();
            for i in 0..points.len().saturating_sub(1) {
                tag(&mut s, "hp:seg")
                    .a("type", if i < segs.len() && segs[i] != 0 { "CURVE" } else { "LINE" })
                    .a("x1", points[i].0)
                    .a("y1", points[i].1)
                    .a("x2", points[i + 1].0)
                    .a("y2", points[i + 1].1)
                    .end();
            }
        }
        ("curve", Body::Rect { .. } | Body::Pic(_)) => return bad(),
        _ => {}
    }
    Ok(s)
}

fn col_pr(x: &Ctrl) -> String {
    let CtrlBody::Cold { attr, gap, widths, line_type, line_width, line_color } = &x.body else { return String::new() };
    let a = *attr as i64;
    let same = a >> 12 & 1;
    let mut s = String::new();
    tag(&mut s, "hp:colPr")
        .a("id", "")
        .a("type", get(COL_TYPE, a & 3, "NEWSPAPER"))
        .a("layout", get(COL_LAYOUT, a >> 10 & 3, "LEFT"))
        .a("colCount", a >> 2 & 0xFF)
        .a("sameSz", same)
        .a("sameGap", if same != 0 { *gap as i64 } else { 0 });
    let mut inner = String::new();
    if *line_type != 0 {
        tag(&mut inner, "hp:colLine").a("type", get(BORDER, *line_type as i64, "SOLID")).a("width", width(*line_width as i64)).a("color", color(*line_color, true)).end();
    }
    if same == 0 {
        for wd in widths {
            tag(&mut inner, "hp:colSz").a("width", wd).a("gap", gap).end();
        }
    }
    if inner.is_empty() {
        s + "/>"
    } else {
        s + ">" + &inner + "</hp:colPr>"
    }
}
