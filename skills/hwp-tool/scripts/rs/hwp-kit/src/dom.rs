use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

pub type Id = usize;

pub struct Node {
    pub name: String,
    pub attrs: Vec<(String, String)>,
    pub text: Option<String>,
    pub tail: Option<String>,
    pub children: Vec<Id>,
    pub parent: Option<Id>,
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

impl Dom {
    fn start(&mut self, e: &BytesStart) -> Result<Id, String> {
        let name = e.name().as_ref().to_string();
        let mut attrs = vec![];
        for a in e.attributes() {
            let a = a.map_err(|e| format!("속성: {e}"))?;
            let k = a.key.as_ref().to_string();
            let raw = (&*a.value).to_string();
            let raw = raw.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ");
            attrs.push((k, unescape(&raw)?));
        }
        self.n.push(Node { name, attrs, text: None, tail: None, children: vec![], parent: None });
        Ok(self.n.len() - 1)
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
                        self.n[id].parent = Some(p);
                        self.n[p].children.push(id);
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
                        let s = (&*t).to_string();
                        let s = unescape(&norm_eol(&s))?;
                        self.add_text(&stack, last_closed, &s);
                    }
                }
                Event::GeneralRef(g) => {
                    if !stack.is_empty() {
                        let s = (&*g).to_string();
                        let s = resolve_ref(&s)?;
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
        let root = root.ok_or_else(|| "빈 XML".to_string())?;
        self.resolve(root, &mut vec![]);
        Ok(root)
    }

    fn resolve(&mut self, id: Id, scopes: &mut Vec<(String, String)>) {
        let before = scopes.len();
        for (k, v) in &self.n[id].attrs {
            if k == "xmlns" {
                scopes.push((String::new(), v.clone()));
            } else if let Some(p) = k.strip_prefix("xmlns:") {
                scopes.push((p.to_string(), v.clone()));
            }
        }
        let name = self.n[id].name.clone();
        let (prefix, local) = match name.split_once(':') {
            Some((p, l)) => (p.to_string(), l.to_string()),
            None => (String::new(), name.clone()),
        };
        let uri = scopes.iter().rev().find(|(p, _)| *p == prefix).map(|(_, u)| u.clone());
        self.n[id].name = match uri {
            Some(u) if !u.is_empty() => format!("{{{u}}}{local}"),
            _ => local,
        };
        let kids = self.n[id].children.clone();
        for c in kids {
            self.resolve(c, scopes);
        }
        scopes.truncate(before);
    }

    pub fn tag(&self, id: Id) -> &str {
        &self.n[id].name
    }

    pub fn local(&self, id: Id) -> &str {
        let t = &self.n[id].name;
        t.rsplit('}').next().unwrap_or(t)
    }

    pub fn get(&self, id: Id, k: &str) -> Option<&str> {
        self.n[id].attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
    }

    pub fn kids(&self, id: Id) -> &[Id] {
        &self.n[id].children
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

    pub fn text(&self, id: Id) -> &str {
        self.n[id].text.as_deref().unwrap_or("")
    }

    pub fn tail(&self, id: Id) -> &str {
        self.n[id].tail.as_deref().unwrap_or("")
    }
}
