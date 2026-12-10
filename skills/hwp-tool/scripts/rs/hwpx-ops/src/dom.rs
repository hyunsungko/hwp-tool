use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

pub type Id = usize;

#[derive(Clone)]
pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: Option<String>,
    pub tail: Option<String>,
    pub children: Vec<Id>,
    pub parent: Option<Id>,
    pub auto_ns: bool,
}

#[derive(Default)]
pub struct Dom {
    pub n: Vec<Node>,
}

fn unescape(raw: &str) -> Result<String, String> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let j = after.find(';').ok_or("잘못된 엔티티")?;
        out.push_str(&resolve_ref(&after[..j])?);
        rest = &after[j + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

fn resolve_ref(name: &str) -> Result<String, String> {
    Ok(match name {
        "amp" => "&".into(),
        "lt" => "<".into(),
        "gt" => ">".into(),
        "quot" => "\"".into(),
        "apos" => "'".into(),
        _ => {
            let code = if let Some(h) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                u32::from_str_radix(h, 16).map_err(|_| "엔티티")?
            } else if let Some(d) = name.strip_prefix('#') {
                d.parse::<u32>().map_err(|_| "엔티티")?
            } else {
                return Err(format!("모르는 엔티티 {name}"));
            };
            char::from_u32(code).ok_or("엔티티")?.to_string()
        }
    })
}

fn norm_eol(s: &str) -> String {
    if s.contains('\r') {
        s.replace("\r\n", "\n").replace('\r', "\n")
    } else {
        s.to_string()
    }
}

fn esc_text(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\r' => out.push_str("&#13;"),
            _ => out.push(c),
        }
    }
}

fn esc_attr(s: &str, out: &mut String) {
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' => out.push_str("&#13;"),
            '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#9;"),
            _ => out.push(c),
        }
    }
}

impl Dom {
    pub fn new_el(&mut self, name: &str, attrs: &[(&str, &str)]) -> Id {
        self.n.push(Node {
            name: name.to_string(),
            attrs: attrs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            text: None,
            tail: None,
            children: vec![],
            parent: None,
            auto_ns: false,
        });
        self.n.len() - 1
    }

    pub fn new_el_owned(&mut self, name: &str, attrs: Vec<(String, String)>) -> Id {
        let id = self.new_el(name, &[]);
        self.n[id].attrs = attrs;
        id
    }

    pub fn sub(&mut self, parent: Id, name: &str, attrs: &[(&str, &str)]) -> Id {
        let id = self.new_el(name, attrs);
        self.append(parent, id);
        id
    }

    fn start(&mut self, e: &BytesStart) -> Result<Id, String> {
        let name = e.name().as_ref().to_string();
        let mut attrs = vec![];
        for a in e.attributes() {
            let a = a.map_err(|e| format!("속성: {e}"))?;
            let k = a.key.as_ref().to_string();
            let raw = &*a.value;
            let raw = raw.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
            attrs.push((k, unescape(&raw)?));
        }
        Ok(self.new_el_owned(&name, attrs))
    }

    fn add_text(&mut self, stack: &[Id], last_closed: Option<Id>, s: &str) {
        if s.is_empty() {
            return;
        }
        if let Some(lc) = last_closed {
            self.n[lc].tail.get_or_insert_with(String::new).push_str(s);
        } else if let Some(&top) = stack.last() {
            self.n[top].text.get_or_insert_with(String::new).push_str(s);
        }
    }

    pub fn parse(&mut self, data: &[u8]) -> Result<Id, String> {
        let mut r = Reader::from_reader(data);
        r.config_mut().trim_text(false);
        let mut buf = Vec::new();
        let mut stack: Vec<Id> = vec![];
        let mut last_closed: Option<Id> = None;
        let mut root = None;
        loop {
            let ev = r.read_event_into(&mut buf).map_err(|e| format!("XML: {e}"))?;
            match ev {
                Event::Start(ref e) | Event::Empty(ref e) => {
                    let id = self.start(e)?;
                    if let Some(&p) = stack.last() {
                        self.append(p, id);
                    } else if root.is_none() {
                        root = Some(id);
                    } else {
                        return Err("뿌리가 둘".into());
                    }
                    if matches!(ev, Event::Empty(_)) {
                        last_closed = Some(id);
                    } else {
                        stack.push(id);
                        last_closed = None;
                    }
                }
                Event::End(_) => {
                    last_closed = stack.pop();
                }
                Event::Text(t) => {
                    if !stack.is_empty() {
                        let s = &*t;
                        let s = unescape(&norm_eol(s))?;
                        self.add_text(&stack, last_closed, &s);
                    }
                }
                Event::GeneralRef(g) => {
                    if !stack.is_empty() {
                        let s = &*g;
                        let s = resolve_ref(s)?;
                        self.add_text(&stack, last_closed, &s);
                    }
                }
                Event::CData(t) => {
                    if !stack.is_empty() {
                        let s = (&*t).to_string();
                        self.add_text(&stack, last_closed, &norm_eol(&s));
                    }
                }
                Event::Comment(_) | Event::PI(_) => {
                    if !stack.is_empty() {
                        return Err("주석·처리 지시가 있는 XML".into());
                    }
                }
                Event::DocType(_) => return Err("DOCTYPE".into()),
                Event::Decl(_) => {}
                Event::Eof => break,
            }
            buf.clear();
        }
        root.ok_or_else(|| "빈 XML".to_string())
    }

    pub fn tostring(&self, id: Id, with_tail: bool, skip_id: bool, out: &mut String) {
        let nd = &self.n[id];
        out.push('<');
        out.push_str(&nd.name);
        for (k, v) in &nd.attrs {
            if skip_id && k == "id" {
                continue;
            }
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            esc_attr(v, out);
            out.push('"');
        }
        let txt = nd.text.as_deref().unwrap_or("");
        if nd.children.is_empty() && txt.is_empty() {
            out.push_str("/>");
        } else {
            out.push('>');
            esc_text(txt, out);
            for &c in &nd.children {
                self.tostring(c, true, false, out);
            }
            out.push_str("</");
            out.push_str(&nd.name);
            out.push('>');
        }
        if with_tail {
            if let Some(t) = &nd.tail {
                esc_text(t, out);
            }
        }
    }

    pub fn canon(&self, id: Id, root: bool, out: &mut String) {
        let nd = &self.n[id];
        let name = if nd.auto_ns { format!("ns0:{}", self.local(id)) } else { nd.name.clone() };
        out.push('<');
        out.push_str(&name);
        let mut attrs: Vec<&(String, String)> = nd.attrs.iter().filter(|(k, _)| !(root && k == "id") && !k.starts_with("xmlns")).collect();
        attrs.sort_by(|a, b| a.0.cmp(&b.0));
        for (k, v) in attrs {
            out.push(' ');
            out.push_str(k);
            out.push_str("=\"");
            esc_attr(v, out);
            out.push('"');
        }
        out.push('>');
        esc_text(nd.text.as_deref().unwrap_or(""), out);
        for &c in &nd.children {
            self.canon(c, false, out);
            esc_text(self.n[c].tail.as_deref().unwrap_or(""), out);
        }
        out.push_str("</");
        out.push_str(&name);
        out.push('>');
    }

    pub fn serialize(&self, root: Id) -> Vec<u8> {
        let mut s = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\" ?>");
        self.tostring(root, false, false, &mut s);
        s.into_bytes()
    }

    pub fn tag(&self, id: Id) -> &str {
        &self.n[id].name
    }

    pub fn local(&self, id: Id) -> &str {
        let t = &self.n[id].name;
        t.rsplit(':').next().unwrap_or(t)
    }

    pub fn get(&self, id: Id, k: &str) -> Option<&str> {
        self.n[id].attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }

    pub fn set(&mut self, id: Id, k: &str, v: &str) {
        let attrs = &mut self.n[id].attrs;
        if let Some(x) = attrs.iter_mut().find(|(a, _)| a == k) {
            x.1 = v.to_string();
        } else {
            attrs.push((k.to_string(), v.to_string()));
        }
    }

    pub fn find(&self, id: Id, name: &str) -> Option<Id> {
        self.n[id].children.iter().copied().find(|&c| self.n[c].name == name)
    }

    pub fn findall(&self, id: Id, name: &str) -> Vec<Id> {
        self.n[id].children.iter().copied().filter(|&c| self.n[c].name == name).collect()
    }

    pub fn iter(&self, id: Id) -> Vec<Id> {
        let mut out = vec![];
        let mut st = vec![id];
        while let Some(x) = st.pop() {
            out.push(x);
            for &c in self.n[x].children.iter().rev() {
                st.push(c);
            }
        }
        out
    }

    pub fn iter_tag(&self, id: Id, name: &str) -> Vec<Id> {
        self.iter(id).into_iter().filter(|&x| self.n[x].name == name).collect()
    }

    pub fn parent(&self, id: Id) -> Option<Id> {
        self.n[id].parent
    }

    pub fn detach(&mut self, id: Id) {
        if let Some(p) = self.n[id].parent.take() {
            self.n[p].children.retain(|&c| c != id);
        }
    }

    pub fn append(&mut self, parent: Id, child: Id) {
        self.detach(child);
        self.n[child].parent = Some(parent);
        self.n[parent].children.push(child);
    }

    pub fn insert(&mut self, parent: Id, idx: usize, child: Id) {
        self.detach(child);
        self.n[child].parent = Some(parent);
        let ch = &mut self.n[parent].children;
        let idx = idx.min(ch.len());
        ch.insert(idx, child);
    }

    pub fn index_of(&self, parent: Id, child: Id) -> usize {
        self.n[parent].children.iter().position(|&c| c == child).unwrap()
    }

    pub fn addnext(&mut self, at: Id, new: Id) {
        let p = self.n[at].parent.expect("addnext 부모");
        self.detach(new);
        let i = self.index_of(p, at);
        self.insert(p, i + 1, new);
    }

    pub fn addprevious(&mut self, at: Id, new: Id) {
        let p = self.n[at].parent.expect("addprevious 부모");
        self.detach(new);
        let i = self.index_of(p, at);
        self.insert(p, i, new);
    }

    pub fn getnext(&self, id: Id) -> Option<Id> {
        let p = self.n[id].parent?;
        let i = self.index_of(p, id);
        self.n[p].children.get(i + 1).copied()
    }

    pub fn deepcopy(&mut self, id: Id) -> Id {
        let mut nd = self.n[id].clone();
        nd.parent = None;
        let kids = std::mem::take(&mut nd.children);
        self.n.push(nd);
        let new = self.n.len() - 1;
        for c in kids {
            let cc = self.deepcopy(c);
            self.n[cc].parent = Some(new);
            self.n[new].children.push(cc);
        }
        new
    }
}
