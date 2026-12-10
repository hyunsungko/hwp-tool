use crate::dom::{Dom, Id};
use crate::val::*;
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::io::{Read, Write};

pub const LANGS: [&str; 7] = ["hangul", "latin", "hanja", "japanese", "other", "symbol", "user"];
pub const FONT_LANGS: [&str; 7] = ["HANGUL", "LATIN", "HANJA", "JAPANESE", "OTHER", "SYMBOL", "USER"];
pub const OBJ: char = '\u{FFFC}';

#[derive(Clone, PartialEq)]
pub enum Kind {
    Ch(char),
    Mark(Id),
    Obj(Id),
    Empty,
}

#[derive(Clone)]
pub struct Item {
    pub kind: Kind,
    pub run: Vec<(String, String)>,
}

impl Item {
    pub fn ch(c: char, run: &[(String, String)]) -> Item {
        Item { kind: Kind::Ch(c), run: run.to_vec() }
    }
    pub fn empty(run: &[(String, String)]) -> Item {
        Item { kind: Kind::Empty, run: run.to_vec() }
    }
    pub fn is_ch(&self) -> bool {
        matches!(self.kind, Kind::Ch(_))
    }
}

pub fn ra0(cp: &str) -> Vec<(String, String)> {
    vec![("charPrIDRef".to_string(), cp.to_string())]
}

pub struct Doc {
    pub dom: Dom,
    pub names: Vec<String>,
    pub files: HashMap<String, Vec<u8>>,
    pub header: Id,
    pub hpf: Id,
    pub sec_names: Vec<String>,
    pub sections: Vec<Id>,
    pub added: Vec<(String, Vec<u8>)>,
    pub relayout_page: bool,
    pub new: bool,
    cache: HashMap<String, String>,
    same_cache: HashMap<String, (usize, HashMap<String, String>)>,

}

const NS_NEED: [(&str, &str); 5] = [
    ("xmlns:hp", "http://www.hancom.co.kr/hwpml/2011/paragraph"),
    ("xmlns:hh", "http://www.hancom.co.kr/hwpml/2011/head"),
    ("xmlns:hc", "http://www.hancom.co.kr/hwpml/2011/core"),
    ("xmlns:hs", "http://www.hancom.co.kr/hwpml/2011/section"),
    ("xmlns:opf", "http://www.idpf.org/2007/opf/"),
];

fn check_ns(dom: &Dom, root: Id, need: &[&str]) -> R<()> {
    for (k, uri) in NS_NEED {
        let have = dom.get(root, k);
        if need.contains(&k) && have != Some(uri) {
            return Err(format!("미지원: 이름공간 {k}"));
        }
        if have.is_some() && have != Some(uri) {
            return Err(format!("미지원: 이름공간 {k}"));
        }
    }
    for (k, v) in &dom.n[root].attrs {
        if k.starts_with("xmlns") && NS_NEED.iter().any(|(nk, u)| u == v && nk != k) {
            return Err(format!("미지원: 이름공간 접두어 {k}"));
        }
    }
    Ok(())
}

pub fn explode(d: &mut Dom, p: Id) -> Vec<Item> {
    let mut items = vec![];
    for run in d.findall(p, "hp:run") {
        let ra = d.n[run].attrs.clone();
        for ch in d.n[run].children.clone() {
            if d.n[ch].name == "hp:t" {
                let text = d.n[ch].text.clone().unwrap_or_default();
                if text.is_empty() && d.n[ch].children.is_empty() {
                    items.push(Item { kind: Kind::Empty, run: ra.clone() });
                }
                for c in text.chars() {
                    items.push(Item { kind: Kind::Ch(c), run: ra.clone() });
                }
                for sub in d.n[ch].children.clone() {
                    let tail = d.n[sub].tail.clone();
                    let cp = d.deepcopy(sub);
                    d.n[cp].tail = None;
                    items.push(Item { kind: Kind::Mark(cp), run: ra.clone() });
                    for c in tail.unwrap_or_default().chars() {
                        items.push(Item { kind: Kind::Ch(c), run: ra.clone() });
                    }
                }
            } else {
                items.push(Item { kind: Kind::Obj(ch), run: ra.clone() });
            }
        }
    }
    items
}

pub fn item_text(d: &Dom, it: &Item) -> Option<char> {
    match it.kind {
        Kind::Ch(c) => Some(c),
        Kind::Mark(m) => match d.local(m) {
            "tab" => Some('\t'),
            "lineBreak" => Some('\n'),
            "nbSpace" => Some('\u{a0}'),
            "fwSpace" => Some('\u{3000}'),
            "hyphen" => Some('-'),
            _ => None,
        },
        Kind::Obj(_) => Some(OBJ),
        Kind::Empty => None,
    }
}

pub fn para_text(d: &mut Dom, p: Id) -> Vec<char> {
    let items = explode(d, p);
    items.iter().filter_map(|i| item_text(d, i)).collect()
}

fn sorted_key(r: &[(String, String)]) -> Vec<(String, String)> {
    let mut k = r.to_vec();
    k.sort();
    k
}

pub fn implode(d: &mut Dom, p: Id, items: Vec<Item>) {
    for run in d.findall(p, "hp:run") {
        d.detach(run);
    }
    for ls in d.findall(p, "hp:linesegarray") {
        d.detach(ls);
    }
    let mut runs: Vec<Id> = vec![];
    let mut cur: Option<Id> = None;
    let mut key: Option<Vec<(String, String)>> = None;
    let mut t: Option<Id> = None;
    for it in items {
        let k = sorted_key(&it.run);
        if cur.is_none() || key.as_ref() != Some(&k) {
            let r = d.new_el_owned("hp:run", it.run.clone());
            runs.push(r);
            cur = Some(r);
            key = Some(k);
            t = None;
        }
        let c = cur.unwrap();
        match it.kind {
            Kind::Obj(o) => {
                d.append(c, o);
                t = None;
            }
            Kind::Empty => {
                let e = d.new_el("hp:t", &[]);
                d.append(c, e);
                t = None;
            }
            Kind::Ch(ch) => {
                let tt = match t {
                    Some(x) => x,
                    None => {
                        let x = d.sub(c, "hp:t", &[]);
                        t = Some(x);
                        x
                    }
                };
                if ch == '\t' {
                    d.sub(tt, "hp:tab", &[]);
                } else if let Some(&last) = d.n[tt].children.last() {
                    d.n[last].tail.get_or_insert_with(String::new).push(ch);
                } else {
                    d.n[tt].text.get_or_insert_with(String::new).push(ch);
                }
            }
            Kind::Mark(m) => {
                let tt = match t {
                    Some(x) => x,
                    None => {
                        let x = d.sub(c, "hp:t", &[]);
                        t = Some(x);
                        x
                    }
                };
                let cp = d.deepcopy(m);
                d.append(tt, cp);
            }
        }
    }
    if runs.is_empty() {
        let r = d.new_el("hp:run", &[("charPrIDRef", "0")]);
        d.sub(r, "hp:t", &[]);
        runs.push(r);
    }
    for (i, r) in runs.into_iter().enumerate() {
        d.insert(p, i, r);
    }
}

impl Doc {
    pub fn open(path: &str, new: bool) -> R<Doc> {
        let f = std::fs::File::open(path).map_err(|e| format!("열기 {path}: {e}"))?;
        let mut z = zip::ZipArchive::new(f).map_err(|e| format!("zip: {e}"))?;
        let mut names = vec![];
        let mut files = HashMap::new();
        for i in 0..z.len() {
            let mut e = z.by_index(i).map_err(|e| format!("zip: {e}"))?;
            let n = e.name().to_string();
            let mut buf = vec![];
            e.read_to_end(&mut buf).map_err(|e| format!("zip: {e}"))?;
            if files.insert(n.clone(), buf).is_some() {
                return Err("미지원: zip 안 같은 이름".into());
            }
            names.push(n);
        }
        if !files.contains_key("Contents/header.xml") {
            return Err("HWPX가 아닙니다".into());
        }
        let mut dom = Dom::default();
        let header = dom.parse(&files["Contents/header.xml"])?;
        check_ns(&dom, header, &["xmlns:hh", "xmlns:hc"])?;
        let hpf = dom.parse(files.get("Contents/content.hpf").ok_or("content.hpf 없음")?)?;
        check_ns(&dom, hpf, &["xmlns:opf"])?;
        let mut sec_names: Vec<(i64, String)> = files
            .keys()
            .filter_map(|n| {
                let s = n.strip_prefix("Contents/section")?.strip_suffix(".xml")?;
                if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
                    Some((s.parse().ok()?, n.clone()))
                } else {
                    None
                }
            })
            .collect();
        sec_names.sort();
        let sec_names: Vec<String> = sec_names.into_iter().map(|x| x.1).collect();
        let mut sections = vec![];
        for n in &sec_names {
            let s = dom.parse(&files[n])?;
            check_ns(&dom, s, &["xmlns:hp", "xmlns:hc"])?;
            sections.push(s);
        }
        Ok(Doc { dom, names, files, header, hpf, sec_names, sections, added: vec![], relayout_page: false, new, cache: HashMap::new(), same_cache: HashMap::new() })
    }

    pub fn body(&self) -> Vec<Id> {
        self.sections.iter().flat_map(|&s| self.dom.findall(s, "hp:p")).collect()
    }

    pub fn all_paras(&self) -> Vec<Id> {
        self.sections.iter().flat_map(|&s| self.dom.iter_tag(s, "hp:p")).collect()
    }

    pub fn tables(&self) -> Vec<Id> {
        self.sections.iter().flat_map(|&s| self.dom.iter_tag(s, "hp:tbl")).collect()
    }

    pub fn owner_para(&self, el: Id) -> Option<Id> {
        let mut a = self.dom.parent(el);
        while let Some(x) = a {
            if self.dom.tag(x) == "hp:p" {
                return Some(x);
            }
            a = self.dom.parent(x);
        }
        None
    }

    pub fn touch(&mut self, p: Option<Id>) {
        let mut p = p;
        while let Some(x) = p {
            for ls in self.dom.findall(x, "hp:linesegarray") {
                self.dom.detach(ls);
            }
            p = self.owner_para(x);
        }
    }

    pub fn matches(&mut self, text: &str, paras: Option<Vec<Id>>) -> Vec<(Id, usize, usize)> {
        let pat: Vec<char> = text.chars().collect();
        let mut out = vec![];
        let ps = paras.unwrap_or_else(|| self.all_paras());
        if pat.is_empty() {
            return out;
        }
        for p in ps {
            let s = para_text(&mut self.dom, p);
            let mut i = 0;
            while i + pat.len() <= s.len() {
                if s[i..i + pat.len()] == pat[..] {
                    if !pat.contains(&OBJ) {
                        out.push((p, i, i + pat.len()));
                    }
                    i += pat.len();
                } else {
                    i += 1;
                }
            }
        }
        out
    }

    pub fn reflist(&mut self, name: &str) -> R<Id> {
        let rl = self.dom.find(self.header, "hh:refList").ok_or("refList 없음")?;
        let full = format!("hh:{name}");
        if let Some(x) = self.dom.find(rl, &full) {
            return Ok(x);
        }
        let order = ["fontfaces", "borderFills", "charProperties", "tabProperties", "numberings", "bullets", "paraProperties", "styles", "memoProperties", "trackChanges", "trackChangeAuthors"];
        let me = order.iter().position(|x| *x == name).ok_or("목록 이름")?;
        let el = self.dom.new_el(&full, &[("itemCnt", "0")]);
        let mut pos = 0;
        for (i, &ch) in self.dom.n[rl].children.iter().enumerate() {
            if let Some(k) = order.iter().position(|x| *x == self.dom.local(ch)) {
                if k < me {
                    pos = i + 1;
                }
            }
        }
        self.dom.insert(rl, pos, el);
        Ok(el)
    }

    pub fn add(&mut self, listname: &str, el: Id) -> R<()> {
        let lst = self.reflist(listname)?;
        self.dom.append(lst, el);
        let n = self.dom.n[lst].children.len().to_string();
        self.dom.set(lst, "itemCnt", &n);
        Ok(())
    }

    pub fn same_key(&self, el: Id) -> String {
        let mut s = String::new();
        self.dom.canon(el, true, &mut s);
        s
    }

    pub fn find_same(&mut self, listname: &str, el: Id) -> R<Option<String>> {
        let lst = self.reflist(listname)?;
        let kids = self.dom.n[lst].children.clone();
        let (mut n, mut seen) = self.same_cache.remove(listname).unwrap_or_default();
        if n > kids.len() {
            n = 0;
            seen = HashMap::new();
        }
        for &x in &kids[n..] {
            let k = self.same_key(x);
            let id = self.dom.get(x, "id").unwrap_or("").to_string();
            seen.entry(k).or_insert(id);
        }
        let got = seen.get(&self.same_key(el)).cloned();
        self.same_cache.insert(listname.to_string(), (kids.len(), seen));
        Ok(got)
    }

    fn derive(&mut self, listname: &str, base_id: &str, change: &mut dyn FnMut(&mut Doc, Id) -> R<()>) -> R<String> {
        let lst = self.reflist(listname)?;
        let kids = self.dom.n[lst].children.clone();
        let base = kids.iter().copied().find(|&x| self.dom.get(x, "id") == Some(base_id)).or(kids.first().copied()).ok_or("빈 목록")?;
        let el = self.dom.deepcopy(base);
        change(self, el)?;
        let lst = self.reflist(listname)?;
        let mut mx: i64 = -1;
        for &x in &self.dom.n[lst].children {
            let v: i64 = self.dom.get(x, "id").unwrap_or("").parse().map_err(|_| "id가 숫자가 아님")?;
            mx = mx.max(v);
        }
        let new_id = (mx + 1).to_string();
        self.dom.set(el, "id", &new_id);
        if let Some(s) = self.find_same(listname, el)? {
            return Ok(s);
        }
        self.add(listname, el)?;
        Ok(new_id)
    }

    pub fn font_id(&mut self, face: &str, lang: &str) -> R<String> {
        let ffs = self.reflist("fontfaces")?;
        let ff = self.dom.n[ffs].children.iter().copied().find(|&f| self.dom.get(f, "lang") == Some(lang)).ok_or("글꼴 목록 없음")?;
        for &f in &self.dom.n[ff].children {
            if self.dom.get(f, "face") == Some(face) {
                return Ok(self.dom.get(f, "id").unwrap_or("").to_string());
            }
        }
        let nid = self.dom.findall(ff, "hh:font").len().to_string();
        self.dom.sub(ff, "hh:font", &[("id", &nid), ("face", face), ("type", "TTF"), ("isEmbedded", "0")]);
        let c = self.dom.findall(ff, "hh:font").len().to_string();
        self.dom.set(ff, "fontCnt", &c);
        Ok(nid)
    }

    pub fn charpr(&mut self, base_id: &str, o: &Map<String, Value>) -> R<String> {
        let key = format!("cp|{base_id}|{}", opt_key(o));
        if let Some(v) = self.cache.get(&key) {
            return Ok(v.clone());
        }
        let o2 = o.clone();
        let mut change = move |d: &mut Doc, el: Id| -> R<()> {
            let o = &o2;
            if let Some(v) = o.get("size") {
                let h = (py_float(v)? * 100.0).round_ties_even() as i64;
                d.dom.set(el, "height", &h.to_string());
            }
            if let Some(v) = o.get("color") {
                let c = hexcolor(v)?;
                d.dom.set(el, "textColor", &c);
            }
            if let Some(v) = o.get("shade") {
                let c = if truthy(v) { hexcolor(v)? } else { "none".into() };
                d.dom.set(el, "shadeColor", &c);
            }
            if let Some(v) = o.get("font") {
                let face = v.as_str().ok_or("미지원: 글꼴 이름이 글이 아님")?.to_string();
                let fr = d.dom.find(el, "hh:fontRef").ok_or("fontRef 없음")?;
                for (lang, big) in LANGS.iter().zip(FONT_LANGS.iter()) {
                    let id = d.font_id(&face, big)?;
                    d.dom.set(fr, lang, &id);
                }
            }
            for k in ["ratio", "spacing"] {
                if let Some(v) = o.get(k) {
                    let c = d.dom.find(el, &format!("hh:{k}")).ok_or("ratio·spacing 없음")?;
                    let n = py_int(v)?.to_string();
                    for lang in LANGS {
                        d.dom.set(c, lang, &n);
                    }
                }
            }
            let order = ["fontRef", "ratio", "spacing", "relSz", "offset", "italic", "bold", "underline", "strikeout", "outline", "shadow", "emboss", "engrave", "supscript", "subscript"];
            for (k, name) in [("bold", "bold"), ("italic", "italic"), ("superscript", "supscript"), ("subscript", "subscript")] {
                if let Some(v) = o.get(k) {
                    let on = truthy(v);
                    let full = format!("hh:{name}");
                    let cur = d.dom.find(el, &full);
                    if on && cur.is_none() {
                        let new = d.dom.new_el(&full, &[]);
                        let idx = order.iter().position(|x| *x == name).unwrap();
                        let kids = d.dom.n[el].children.clone();
                        let mut pos = kids.len();
                        for (i, &ch) in kids.iter().enumerate() {
                            if let Some(j) = order.iter().position(|x| *x == d.dom.local(ch)) {
                                if j > idx {
                                    pos = i;
                                    break;
                                }
                            }
                        }
                        d.dom.insert(el, pos, new);
                    } else if !on {
                        if let Some(c) = cur {
                            d.dom.detach(c);
                        }
                    }
                }
            }
            if let Some(v) = o.get("underline") {
                if let Some(u) = d.dom.find(el, "hh:underline") {
                    d.dom.set(u, "type", if truthy(v) { "BOTTOM" } else { "NONE" });
                }
            }
            if let Some(v) = o.get("strike") {
                if let Some(s) = d.dom.find(el, "hh:strikeout") {
                    d.dom.set(s, "shape", if truthy(v) { "SOLID" } else { "NONE" });
                }
            }
            Ok(())
        };
        let new = self.derive("charProperties", base_id, &mut change)?;
        self.cache.insert(key, new.clone());
        Ok(new)
    }

    pub fn parapr(&mut self, base_id: &str, o: &Map<String, Value>) -> R<String> {
        let key = format!("pp|{base_id}|{}", opt_key(o));
        if let Some(v) = self.cache.get(&key) {
            return Ok(v.clone());
        }
        let tab_id = match o.get("tabs") {
            Some(v) => Some(self.tabpr(&tabs_of(v)?)?),
            None => None,
        };
        let o2 = o.clone();
        let mut change = move |d: &mut Doc, el: Id| -> R<()> {
            let o = &o2;
            if let Some(t) = &tab_id {
                d.dom.set(el, "tabPrIDRef", t);
            }
            if let Some(v) = o.get("align") {
                let a = match v.as_str().unwrap_or("") {
                    "justify" => "JUSTIFY",
                    "left" => "LEFT",
                    "right" => "RIGHT",
                    "center" => "CENTER",
                    "distribute" => "DISTRIBUTE",
                    "divide" => "DISTRIBUTE_SPACE",
                    x => return Err(format!("정렬 값: {x}")),
                };
                let al = d.dom.find(el, "hh:align").ok_or("align 없음")?;
                d.dom.set(al, "horizontal", a);
            }
            let mut vals: Vec<(&str, i64)> = vec![];
            for (k, tag) in [("indent_mm", "intent"), ("left_mm", "left"), ("right_mm", "right")] {
                if let Some(v) = o.get(k) {
                    vals.push((tag, mm(v)?));
                }
            }
            for (k, tag) in [("before_pt", "prev"), ("after_pt", "next")] {
                if let Some(v) = o.get(k) {
                    vals.push((tag, (py_float(v)? * 100.0).round_ties_even() as i64));
                }
            }
            for m in d.dom.iter_tag(el, "hh:margin") {
                let factor = if d.dom.parent(m).map(|x| d.dom.tag(x) == "hp:default").unwrap_or(false) { 2 } else { 1 };
                for (tag, v) in &vals {
                    if let Some(c) = d.dom.find(m, &format!("hc:{tag}")) {
                        d.dom.set(c, "value", &(v * factor).to_string());
                    }
                }
            }
            if let Some(v) = o.get("line_spacing") {
                let n = py_int(v)?.to_string();
                for ls in d.dom.iter_tag(el, "hh:lineSpacing") {
                    d.dom.set(ls, "type", "PERCENT");
                    d.dom.set(ls, "value", &n);
                }
            }
            let bs = d.dom.find(el, "hh:breakSetting");
            for (k, att) in [("page_break_before", "pageBreakBefore"), ("keep_with_next", "keepWithNext"), ("keep_lines", "keepLines"), ("widow_orphan", "widowOrphan")] {
                if let (Some(v), Some(b)) = (o.get(k), bs) {
                    d.dom.set(b, att, if truthy(v) { "1" } else { "0" });
                }
            }
            if let (Some(v), Some(b)) = (o.get("word_wrap"), bs) {
                d.dom.set(b, "breakNonLatinWord", if v.as_str() == Some("word") { "BREAK_WORD" } else { "KEEP_WORD" });
            }
            if let Some(v) = o.get("heading") {
                let a = v.as_array().ok_or("heading")?;
                let h = d.dom.find(el, "hh:heading").ok_or("heading 없음")?;
                let s: Vec<String> = a.iter().map(py_str).collect::<R<_>>()?;
                d.dom.set(h, "type", &s[0]);
                d.dom.set(h, "idRef", &s[1]);
                d.dom.set(h, "level", &s[2]);
            }
            Ok(())
        };
        let new = self.derive("paraProperties", base_id, &mut change)?;
        self.cache.insert(key, new.clone());
        Ok(new)
    }

    pub fn borderfill(&mut self, base_id: &str, fill: Option<Option<String>>, edges: &[(String, (String, String, String))]) -> R<String> {
        let edges = edges.to_vec();
        let mut change = move |d: &mut Doc, el: Id| -> R<()> {
            if let Some(f) = &fill {
                if let Some(fb) = d.dom.find(el, "hc:fillBrush") {
                    d.dom.detach(fb);
                }
                if let Some(c) = f {
                    let fb = d.dom.sub(el, "hc:fillBrush", &[]);
                    d.dom.sub(fb, "hc:winBrush", &[("faceColor", c), ("hatchColor", "#999999"), ("alpha", "0")]);
                }
            }
            for (side, (t, w, c)) in &edges {
                let b = d.dom.find(el, &format!("hh:{side}Border")).ok_or("테두리 요소 없음")?;
                d.dom.set(b, "type", t);
                d.dom.set(b, "width", w);
                d.dom.set(b, "color", c);
            }
            Ok(())
        };
        self.derive("borderFills", base_id, &mut change)
    }

    pub fn ensure_list(&mut self, kind: &str) -> R<String> {
        if kind == "bullet" {
            let lst = self.reflist("bullets")?;
            if let Some(&b) = self.dom.n[lst].children.first() {
                return Ok(self.dom.get(b, "id").ok_or("미지원: id 없는 bullet")?.to_string());
            }
            let b = self.dom.sub(lst, "hh:bullet", &[("id", "1"), ("char", "\u{f06c}"), ("useImage", "0")]);
            self.dom.sub(b, "hh:paraHead", &[("level", "0"), ("align", "LEFT"), ("useInstWidth", "0"), ("autoIndent", "1"), ("widthAdjust", "0"), ("textOffsetType", "PERCENT"), ("textOffset", "50"), ("numFormat", "DIGIT"), ("charPrIDRef", "4294967295"), ("checkable", "0")]);
            let n = self.dom.n[lst].children.len().to_string();
            self.dom.set(lst, "itemCnt", &n);
            return Ok("1".into());
        }
        let lst = self.reflist("numberings")?;
        let kids = self.dom.n[lst].children.clone();
        let mut mx: i64 = 0;
        for &n in &kids {
            let heads = self.dom.findall(n, "hh:paraHead");
            if let Some(&h) = heads.first() {
                if self.dom.n[h].text.as_deref().unwrap_or("") == "^1." {
                    return Ok(self.dom.get(n, "id").ok_or("미지원: id 없는 numbering")?.to_string());
                }
            }
            mx = mx.max(self.dom.get(n, "id").unwrap_or("").trim().parse::<i64>().map_err(|_| "미지원: numbering id")?);
        }
        let nid = (mx + 1).to_string();
        let n = self.dom.sub(lst, "hh:numbering", &[("id", &nid), ("start", "0")]);
        let fmts: [(&str, Option<&str>); 10] = [("DIGIT", Some("^1.")), ("HANGUL_SYLLABLE", Some("^2.")), ("DIGIT", Some("^3)")), ("HANGUL_SYLLABLE", Some("^4)")), ("DIGIT", Some("(^5)")), ("HANGUL_SYLLABLE", Some("(^6)")), ("CIRCLED_DIGIT", Some("^7")), ("CIRCLED_HANGUL_SYLLABLE", Some("^8")), ("DIGIT", None), ("DIGIT", None)];
        for (i, (fmt, txt)) in fmts.iter().enumerate() {
            let lv = i + 1;
            let lvs = lv.to_string();
            let h = self.dom.sub(n, "hh:paraHead", &[("start", "1"), ("level", &lvs), ("align", "LEFT"), ("useInstWidth", "1"), ("autoIndent", "1"), ("widthAdjust", "0"), ("textOffsetType", "PERCENT"), ("textOffset", "50"), ("numFormat", fmt), ("charPrIDRef", "4294967295"), ("checkable", if lv == 7 || lv == 8 { "1" } else { "0" })]);
            self.dom.n[h].text = txt.map(|x| x.to_string());
        }
        let c = self.dom.n[lst].children.len().to_string();
        self.dom.set(lst, "itemCnt", &c);
        Ok(nid)
    }

    pub fn style_by(&mut self, name: Option<&str>, eng: Option<&str>) -> R<Option<Id>> {
        let l = self.reflist("styles")?;
        for &s in &self.dom.n[l].children {
            if (name.is_some() && self.dom.get(s, "name") == name) || (eng.is_some() && self.dom.get(s, "engName") == eng) {
                return Ok(Some(s));
            }
        }
        Ok(None)
    }

    pub fn base_style(&mut self) -> R<Option<Id>> {
        let l = self.reflist("styles")?;
        Ok(self.dom.n[l].children.iter().copied().find(|&s| self.dom.get(s, "id") == Some("0")))
    }

    pub fn solid_borderfill(&mut self) -> R<String> {
        let l = self.reflist("borderFills")?;
        for &b in &self.dom.n[l].children {
            let ok = ["left", "right", "top", "bottom"].iter().all(|s| self.dom.find(b, &format!("hh:{s}Border")).map(|x| self.dom.get(x, "type") == Some("SOLID")).unwrap_or(false));
            if ok && self.dom.find(b, "hc:fillBrush").is_none() {
                return Ok(self.dom.get(b, "id").unwrap_or("").to_string());
            }
        }
        let first = self.dom.n[l].children.first().copied().ok_or("테두리 목록 빔")?;
        let fid = self.dom.get(first, "id").unwrap_or("").to_string();
        let e = ("SOLID".to_string(), "0.12 mm".to_string(), "#000000".to_string());
        let edges: Vec<_> = ["left", "right", "top", "bottom"].iter().map(|s| (s.to_string(), e.clone())).collect();
        self.borderfill(&fid, Some(None), &edges)
    }

    pub fn secprs(&self) -> Vec<Option<Id>> {
        self.sections
            .iter()
            .map(|&s| {
                for p in self.dom.findall(s, "hp:p") {
                    for r in self.dom.findall(p, "hp:run") {
                        if let Some(x) = self.dom.find(r, "hp:secPr") {
                            return Some(x);
                        }
                    }
                }
                None
            })
            .collect()
    }

    pub fn put_head_ctrl(&mut self, sec: Id, ctrl: Id) -> R<Id> {
        let p = self.dom.find(sec, "hp:p").ok_or("문단 없음")?;
        let runs = self.dom.findall(p, "hp:run");
        let mut run = runs.iter().copied().find(|&r| self.dom.find(r, "hp:secPr").is_none());
        if run.is_none() {
            run = runs.first().copied();
        }
        let run = match run {
            Some(r) => r,
            None => self.dom.sub(p, "hp:run", &[("charPrIDRef", "0")]),
        };
        match self.dom.find(run, "hp:t") {
            None => {
                self.dom.append(run, ctrl);
                self.dom.sub(run, "hp:t", &[]);
            }
            Some(t) => self.dom.addprevious(t, ctrl),
        }
        self.touch(Some(p));
        Ok(p)
    }

    pub fn tabpr(&mut self, tabs: &[(i64, String, String)]) -> R<String> {
        let lst = self.reflist("tabProperties")?;
        let mut want = tabs.to_vec();
        want.sort();
        for x in self.dom.n[lst].children.clone() {
            if self.dom.get(x, "autoTabLeft").unwrap_or("0") == "0" && self.dom.get(x, "autoTabRight").unwrap_or("0") == "0" && self.tab_items_of(Some(x))? == want {
                return Ok(self.dom.get(x, "id").unwrap_or("").to_string());
            }
        }
        let el = self.dom.new_el("hh:tabPr", &[("id", "0"), ("autoTabLeft", "0"), ("autoTabRight", "0")]);
        for (pos, typ, lead) in &want {
            let sw = self.dom.sub(el, "hp:switch", &[]);
            let case = self.dom.sub(sw, "hp:case", &[("hp:required-namespace", "http://www.hancom.co.kr/hwpml/2016/HwpUnitChar")]);
            self.dom.sub(case, "hh:tabItem", &[("pos", &pos.to_string()), ("type", typ), ("leader", lead), ("unit", "HWPUNIT")]);
            let df = self.dom.sub(sw, "hp:default", &[]);
            self.dom.sub(df, "hh:tabItem", &[("pos", &(pos * 2).to_string()), ("type", typ), ("leader", lead)]);
        }
        let mut mx: i64 = -1;
        for &x in &self.dom.n[lst].children {
            mx = mx.max(self.dom.get(x, "id").unwrap_or("").parse().map_err(|_| "id가 숫자가 아님")?);
        }
        let id = (mx + 1).to_string();
        self.dom.set(el, "id", &id);
        self.add("tabProperties", el)?;
        Ok(id)
    }

    fn tab_items_of(&self, tab_pr: Option<Id>) -> R<Vec<(i64, String, String)>> {
        let mut out = vec![];
        if let Some(t) = tab_pr {
            for it in self.dom.iter_tag(t, "hh:tabItem") {
                if self.dom.parent(it).map(|p| self.dom.tag(p) == "hp:case").unwrap_or(false) {
                    let pos = self.dom.get(it, "pos").unwrap_or("").trim().parse::<i64>().map_err(|_| "미지원: tabItem pos")?;
                    out.push((pos, self.dom.get(it, "type").unwrap_or("").to_string(), self.dom.get(it, "leader").unwrap_or("").to_string()));
                }
            }
        }
        out.sort();
        Ok(out)
    }

    fn tab_items(&mut self, para_pr_id: &str) -> R<Vec<(i64, String, String)>> {
        let pl = self.reflist("paraProperties")?;
        let pp = self.dom.n[pl].children.iter().copied().find(|&x| self.dom.get(x, "id") == Some(para_pr_id));
        let tl = self.reflist("tabProperties")?;
        let tp = pp.and_then(|pp| self.dom.n[tl].children.iter().copied().find(|&x| self.dom.get(x, "id").is_some() && self.dom.get(x, "id") == self.dom.get(pp, "tabPrIDRef")));
        self.tab_items_of(tp)
    }

    fn fill_tabs(&mut self) -> R<()> {
        for sec in self.sections.clone() {
            for p in self.dom.iter_tag(sec, "hp:p") {
                let marks: Vec<Id> = self.dom.iter_tag(p, "hp:tab").into_iter().filter(|&t| self.dom.get(t, "type").is_none() && self.dom.parent(t).map(|x| self.dom.tag(x) == "hp:t").unwrap_or(false)).collect();
                if marks.is_empty() {
                    continue;
                }
                let ppid = self.dom.get(p, "paraPrIDRef").unwrap_or("0").to_string();
                let its = self.tab_items(&ppid)?;
                for (k, t) in marks.into_iter().enumerate() {
                    let (pos, typ, lead) = if its.is_empty() { (4000, "LEFT".to_string(), "NONE".to_string()) } else { its[k.min(its.len() - 1)].clone() };
                    let ln = match lead.as_str() { "SOLID" => 1, "DOT" => 2, "DASH" => 3, _ => 0 };
                    let tn = match typ.as_str() { "RIGHT" => 2, "CENTER" => 3, "DECIMAL" => 4, _ => 1 };
                    self.dom.set(t, "width", &pos.to_string());
                    self.dom.set(t, "leader", &ln.to_string());
                    self.dom.set(t, "type", &tn.to_string());
                }
            }
        }
        Ok(())
    }

    pub fn text_width(&self, secpr: Id) -> R<i64> {
        let pp = self.dom.find(secpr, "hp:pagePr").ok_or("pagePr 없음")?;
        let m = self.dom.find(pp, "hp:margin").ok_or("margin 없음")?;
        let g = |id: Id, k: &str, dflt: Option<i64>| -> R<i64> {
            match self.dom.get(id, k) {
                Some(v) => v.parse::<i64>().map_err(|_| format!("{k} 값")),
                None => dflt.ok_or_else(|| format!("{k} 없음")),
            }
        };
        let (mut w, mut h) = (g(pp, "width", None)?, g(pp, "height", None)?);
        if self.dom.get(pp, "landscape") == Some("NARROWLY") {
            std::mem::swap(&mut w, &mut h);
        }
        let _ = h;
        Ok(w - g(m, "left", None)? - g(m, "right", None)? - g(m, "gutter", Some(0))?)
    }

    fn fixed_width(&self, p: Id) -> bool {
        let mut a = self.dom.parent(p);
        while let Some(x) = a {
            let t = self.dom.local(x);
            if ["footNote", "endNote", "header", "footer"].contains(&t) {
                return false;
            }
            if ["tbl", "rect", "ellipse", "arc", "polygon", "curve", "connectLine", "line", "container", "textart"].contains(&t) {
                return match self.dom.find(x, "hp:sz") {
                    Some(sz) => self.dom.get(sz, "widthRelTo").unwrap_or("ABSOLUTE") == "ABSOLUTE",
                    None => false,
                };
            }
            a = self.dom.parent(x);
        }
        false
    }

    pub fn plain_text(&mut self) -> Vec<char> {
        let mut out: Vec<char> = vec![];
        for (i, p) in self.body().into_iter().enumerate() {
            if i > 0 {
                out.push('\r');
                out.push('\n');
            }
            out.extend(para_text(&mut self.dom, p).into_iter().filter(|&c| c != OBJ));
        }
        out
    }

    pub fn save(&mut self, out: &str) -> R<()> {
        self.fill_tabs()?;
        if self.relayout_page {
            for &sec in &self.sections.clone() {
                for ls in self.dom.iter_tag(sec, "hp:linesegarray") {
                    let par = self.dom.parent(ls).unwrap();
                    if self.fixed_width(par) {
                        continue;
                    }
                    self.dom.detach(ls);
                }
            }
        }
        for &sec in &self.sections.clone() {
            for t in self.dom.iter_tag(sec, "hp:tbl") {
                let trs = self.dom.findall(t, "hp:tr");
                if self.dom.get(t, "rowCnt").map(|x| x.is_empty()).unwrap_or(true) {
                    let n = trs.len().to_string();
                    self.dom.set(t, "rowCnt", &n);
                }
                if self.dom.get(t, "colCnt").map(|x| x.is_empty()).unwrap_or(true) {
                    return Err("미지원: colCnt 없는 표".into());
                }
            }
        }
        let mut files = self.files.clone();
        files.insert("Contents/header.xml".into(), self.dom.serialize(self.header));
        for (n, &root) in self.sec_names.iter().zip(self.sections.iter()) {
            files.insert(n.clone(), self.dom.serialize(root));
        }
        let now = now_utc();
        for m in self.dom.iter_tag(self.hpf, "opf:meta") {
            let name = self.dom.get(m, "name").unwrap_or("").to_string();
            if name == "ModifiedDate" {
                self.dom.n[m].text = Some(now.clone());
            }
            if self.new && (name == "creator" || name == "lastsaveby") {
                self.dom.n[m].text = Some(String::new());
            }
            if self.new && name == "CreatedDate" {
                self.dom.n[m].text = Some(now.clone());
            }
        }
        files.insert("Contents/content.hpf".into(), self.dom.serialize(self.hpf));
        let has_prv = files.contains_key("Preview/PrvText.txt");
        if has_prv {
            let pt = self.plain_text();
            let s: String = pt.into_iter().take(1024).collect();
            let b: Vec<u8> = s.encode_utf16().flat_map(|u| u.to_le_bytes()).collect();
            files.insert("Preview/PrvText.txt".into(), b);
        }
        for (k, v) in &self.added {
            files.insert(k.clone(), v.clone());
        }
        let mut order: Vec<String> = self.names.clone();
        for n in &self.sec_names {
            if !self.files.contains_key(n) {
                order.push(n.clone());
            }
        }
        for (n, _) in &self.added {
            if !self.files.contains_key(n) {
                order.push(n.clone());
            }
        }
        let tmp = format!("{out}.part{}", std::process::id());
        let res = (|| -> R<()> {
            let f = std::fs::File::create(&tmp).map_err(|e| format!("쓰기: {e}"))?;
            let mut z = zip::ZipWriter::new(f);
            for n in &order {
                let Some(data) = files.get(n) else { continue };
                let lower = n.to_lowercase();
                let stored = n == "mimetype" || n == "version.xml" || [".png", ".jpg", ".jpeg", ".gif", ".bmp"].iter().any(|e| lower.ends_with(e) && n.ends_with(e));
                let opt = zip::write::SimpleFileOptions::default().compression_method(if stored { zip::CompressionMethod::Stored } else { zip::CompressionMethod::Deflated });
                z.start_file(n.as_str(), opt).map_err(|e| format!("zip: {e}"))?;
                z.write_all(data).map_err(|e| format!("zip: {e}"))?;
            }
            z.finish().map_err(|e| format!("zip: {e}"))?;
            Ok(())
        })();
        if let Err(e) = res {
            let _ = std::fs::remove_file(&tmp);
            return Err(e);
        }
        if let Some(dir) = std::path::Path::new(out).parent() {
            if !dir.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(dir);
            }
        }
        let _ = std::fs::remove_file(out);
        std::fs::rename(&tmp, out).map_err(|e| format!("저장: {e}"))?;
        Ok(())
    }
}

fn now_utc() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let (h, mi, s) = (rem / 3600, rem % 3600 / 60, rem % 60);
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z")
}

fn tabs_of(v: &Value) -> R<Vec<(i64, String, String)>> {
    let mut out = vec![];
    for t in v.as_array().ok_or("tabs")? {
        let a = t.as_array().ok_or("tabs")?;
        out.push((a[0].as_i64().ok_or("tabs")?, a[1].as_str().ok_or("tabs")?.to_string(), a[2].as_str().ok_or("tabs")?.to_string()));
    }
    Ok(out)
}

fn opt_key(o: &Map<String, Value>) -> String {
    o.iter()
        .map(|(k, v)| format!("{k}={}", py_str(v).unwrap_or_else(|_| v.to_string())))
        .collect::<Vec<_>>()
        .join("\u{1}")
}
