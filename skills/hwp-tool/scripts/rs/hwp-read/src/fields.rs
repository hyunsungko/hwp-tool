use crate::model::{Fail, Res};
use crate::outline::{explode, hwpx_sections, is_hp, json_str, parse_xml, Unit};
use roxmltree::Node;
use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

pub struct FieldSpot {
    pub name: Option<String>,
    pub text: String,
}

fn local_of<'a>(n: Node<'a, '_>) -> &'a str {
    if n.is_element() {
        n.tag_name().name()
    } else {
        ""
    }
}

fn spots_in(p: Node, out: &mut Vec<FieldSpot>) {
    let units = explode(p);
    let mut begins: HashMap<Option<String>, (Option<String>, usize)> = HashMap::new();
    for (k, u) in units.iter().enumerate() {
        let Unit::Obj(o) = u else { continue };
        if local_of(*o) != "ctrl" {
            continue;
        }
        let Some(c) = o.children().find(|c| !c.is_text()) else { continue };
        let id = c.attribute("id").map(str::to_string);
        match local_of(c) {
            "fieldBegin" if c.attribute("type") == Some("CLICK_HERE") => {
                begins.insert(id, (c.attribute("name").map(str::to_string), k));
            }
            "fieldEnd" => {
                let key = c.attribute("beginIDRef").map(str::to_string);
                if let Some((name, b)) = begins.remove(&key) {
                    let mut text = String::new();
                    for u in &units[b + 1..k] {
                        match u {
                            Unit::Ch(ch) => text.push(*ch),
                            Unit::Mark(m) => text.push_str(m),
                            Unit::Obj(_) => {}
                        }
                    }
                    out.push(FieldSpot { name, text });
                }
            }
            _ => {}
        }
    }
}

pub fn spots(path: &Path) -> Res<Vec<FieldSpot>> {
    let mut head = [0u8; 4];
    std::fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).map_err(|e| Fail(format!("파일 읽기 실패: {e}")))?;
    if !head.starts_with(b"PK") {
        return Err(Fail("--fields는 HWPX만 읽습니다(HWP는 hwp2hwpx로 먼저 바꾸세요)".into()));
    }
    let secs = hwpx_sections(path)?;
    let mut out = Vec::new();
    for xml in &secs {
        let doc = parse_xml(xml)?;
        for p in doc.root_element().descendants().filter(|d| is_hp(*d, "p")) {
            spots_in(p, &mut out);
        }
    }
    Ok(out)
}

pub fn fields(path: &Path) -> Result<String, String> {
    let list = spots(path).map_err(|Fail(m)| m)?;
    let mut names: Vec<Option<String>> = Vec::new();
    let mut texts: HashMap<Option<String>, Vec<String>> = HashMap::new();
    for s in list {
        if !texts.contains_key(&s.name) {
            names.push(s.name.clone());
        }
        texts.entry(s.name).or_default().push(s.text);
    }
    if names.is_empty() {
        return Ok("{}\n".into());
    }
    let mut out = String::from("{\n");
    for (i, n) in names.iter().enumerate() {
        out.push(' ');
        json_str(n.as_deref().unwrap_or("null"), &mut out);
        out.push_str(": ");
        json_str(&texts[n].join("\u{2}"), &mut out);
        out.push_str(if i + 1 < names.len() { ",\n" } else { "\n" });
    }
    out.push_str("}\n");
    Ok(out)
}
