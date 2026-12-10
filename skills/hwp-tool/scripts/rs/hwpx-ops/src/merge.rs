use crate::doc::*;
use crate::dom::{Dom, Id};
use crate::val::R;
use std::collections::HashMap;

const ATTR_MAP: [(&str, &str); 5] = [("charPrIDRef", "charPr"), ("paraPrIDRef", "paraPr"), ("borderFillIDRef", "borderFill"), ("styleIDRef", "style"), ("binaryItemIDRef", "bin")];

type Maps = HashMap<&'static str, HashMap<String, String>>;

fn import(dst: &mut Dom, src: &Dom, id: Id) -> Id {
    let nd = &src.n[id];
    let new = dst.new_el_owned(&nd.name, nd.attrs.clone());
    dst.n[new].text = nd.text.clone();
    dst.n[new].tail = nd.tail.clone();
    for &c in &nd.children {
        let cc = import(dst, src, c);
        dst.append(new, cc);
    }
    new
}

fn int_id(d: &Doc, x: Id) -> R<i64> {
    d.dom.get(x, "id").unwrap_or("").trim().parse::<i64>().map_err(|_| "미지원: 숫자가 아닌 id".to_string())
}

fn remap(d: &mut Doc, el: Id, att: &str, m: &HashMap<String, String>) {
    if let Some(v) = d.dom.get(el, att).map(|x| x.to_string()) {
        if let Some(n) = m.get(&v) {
            let n = n.clone();
            d.dom.set(el, att, &n);
        }
    }
}

fn clone_list(d: &mut Doc, other: &Doc, listname: &str, key: &'static str, el: Id, maps: &mut Maps, fix: &dyn Fn(&mut Doc, Id, &Maps)) -> R<()> {
    let lst = d.reflist(listname)?;
    let new = import(&mut d.dom, &other.dom, el);
    fix(d, new, maps);
    let mut mx: i64 = -1;
    for x in d.dom.n[lst].children.clone() {
        mx = mx.max(int_id(d, x)?);
    }
    let nid = (mx + 1).to_string();
    d.dom.set(new, "id", &nid);
    let same = match d.find_same(listname, new)? {
        Some(s) => s,
        None => {
            d.add(listname, new)?;
            nid
        }
    };
    let oid = other.dom.get(el, "id").ok_or("미지원: id 없는 모양")?.to_string();
    maps.get_mut(key).unwrap().insert(oid, same);
    Ok(())
}

pub fn merge_docs(d: &mut Doc, other: &mut Doc, brk: &str) -> R<usize> {
    let mut maps: Maps = HashMap::new();
    for k in ["charPr", "paraPr", "borderFill", "style", "numbering", "bullet", "tabPr", "bin"] {
        maps.insert(k, HashMap::new());
    }
    let mut font_map: HashMap<(String, String), String> = HashMap::new();
    let offs = other.reflist("fontfaces")?;
    for ff in other.dom.n[offs].children.clone() {
        let lang = other.dom.get(ff, "lang").ok_or("미지원: lang 없는 글꼴 목록")?.to_string();
        for f in other.dom.findall(ff, "hh:font") {
            let face = other.dom.get(f, "face").ok_or("미지원: face 없는 글꼴")?.to_string();
            let fid = other.dom.get(f, "id").ok_or("미지원: id 없는 글꼴")?.to_string();
            let nid = d.font_id(&face, &lang)?;
            font_map.insert((lang.clone(), fid), nid);
        }
    }
    let none = |_: &mut Doc, _: Id, _: &Maps| {};
    for (ln, key) in [("borderFills", "borderFill"), ("tabProperties", "tabPr"), ("numberings", "numbering"), ("bullets", "bullet")] {
        let l = other.reflist(ln)?;
        for el in other.dom.n[l].children.clone() {
            clone_list(d, other, ln, key, el, &mut maps, &none)?;
        }
    }
    let fix_cp = |d: &mut Doc, e: Id, maps: &Maps| {
        if let Some(fr) = d.dom.find(e, "hh:fontRef") {
            for (lang, big) in LANGS.iter().zip(FONT_LANGS.iter()) {
                if let Some(v) = d.dom.get(fr, lang).map(|x| x.to_string()) {
                    let n = font_map.get(&(big.to_string(), v.clone())).cloned().unwrap_or(v);
                    d.dom.set(fr, lang, &n);
                }
            }
        }
        remap(d, e, "borderFillIDRef", &maps["borderFill"]);
    };
    let l = other.reflist("charProperties")?;
    for el in other.dom.n[l].children.clone() {
        clone_list(d, other, "charProperties", "charPr", el, &mut maps, &fix_cp)?;
    }
    let fix_pp = |d: &mut Doc, e: Id, maps: &Maps| {
        remap(d, e, "tabPrIDRef", &maps["tabPr"]);
        if let Some(h) = d.dom.find(e, "hh:heading") {
            match d.dom.get(h, "type") {
                Some("NUMBER") | Some("OUTLINE") => remap(d, h, "idRef", &maps["numbering"]),
                Some("BULLET") => remap(d, h, "idRef", &maps["bullet"]),
                _ => {}
            }
        }
        for b in d.dom.iter_tag(e, "hh:border") {
            remap(d, b, "borderFillIDRef", &maps["borderFill"]);
        }
    };
    let l = other.reflist("paraProperties")?;
    for el in other.dom.n[l].children.clone() {
        clone_list(d, other, "paraProperties", "paraPr", el, &mut maps, &fix_pp)?;
    }
    let dl = d.reflist("styles")?;
    let mut names: HashMap<String, String> = HashMap::new();
    for s in d.dom.n[dl].children.clone() {
        if let (Some(n), Some(i)) = (d.dom.get(s, "name"), d.dom.get(s, "id")) {
            names.insert(n.to_string(), i.to_string());
        } else {
            return Err("미지원: 이름·id 없는 스타일".into());
        }
    }
    let ol = other.reflist("styles")?;
    for s in other.dom.n[ol].children.clone() {
        let sid = other.dom.get(s, "id").ok_or("미지원: id 없는 스타일")?.to_string();
        let sname = other.dom.get(s, "name").ok_or("미지원: 이름 없는 스타일")?.to_string();
        if let Some(i) = names.get(&sname) {
            maps.get_mut("style").unwrap().insert(sid, i.clone());
            continue;
        }
        let new = import(&mut d.dom, &other.dom, s);
        let pp = other.dom.get(s, "paraPrIDRef").and_then(|v| maps["paraPr"].get(v).cloned()).unwrap_or_else(|| "0".into());
        let cp = other.dom.get(s, "charPrIDRef").and_then(|v| maps["charPr"].get(v).cloned()).unwrap_or_else(|| "0".into());
        d.dom.set(new, "paraPrIDRef", &pp);
        d.dom.set(new, "charPrIDRef", &cp);
        let dl = d.reflist("styles")?;
        let mut mx: Option<i64> = None;
        for x in d.dom.n[dl].children.clone() {
            let v = int_id(d, x)?;
            mx = Some(mx.map_or(v, |m| m.max(v)));
        }
        let nid = (mx.ok_or("미지원: 빈 스타일 목록")? + 1).to_string();
        d.dom.set(new, "id", &nid);
        d.dom.set(new, "nextStyleIDRef", &nid);
        d.add("styles", new)?;
        maps.get_mut("style").unwrap().insert(sid, nid);
    }
    let man_o = other.dom.find(other.hpf, "opf:manifest").ok_or("미지원: manifest 없음")?;
    let man_d = d.dom.find(d.hpf, "opf:manifest").ok_or("미지원: manifest 없음")?;
    let mut used: Vec<Option<String>> = d.dom.n[man_d].children.iter().map(|&i| d.dom.get(i, "id").map(|x| x.to_string())).collect();
    for it in other.dom.n[man_o].children.clone() {
        let href = other.dom.get(it, "href").unwrap_or("").to_string();
        if !href.starts_with("BinData/") {
            continue;
        }
        let ext = href.rsplit('.').next().unwrap_or("").to_string();
        let mut k = 1;
        while used.contains(&Some(format!("image{k}"))) {
            k += 1;
        }
        let nid = format!("image{k}");
        used.push(Some(nid.clone()));
        let data = match other.files.get(&href) {
            Some(b) if !b.is_empty() => b.clone(),
            _ => other.added.iter().find(|x| x.0 == href).map(|x| x.1.clone()).ok_or("미지원: 그림 자료 없음")?,
        };
        let name = format!("BinData/{nid}.{ext}");
        match d.added.iter_mut().find(|x| x.0 == name) {
            Some(x) => x.1 = data,
            None => d.added.push((name.clone(), data)),
        }
        let new = import(&mut d.dom, &other.dom, it);
        d.dom.set(new, "id", &nid);
        d.dom.set(new, "href", &name);
        d.dom.n[new].attrs.retain(|(k, _)| k != "hashkey");
        d.dom.append(man_d, new);
        let oid = other.dom.get(it, "id").ok_or("미지원: id 없는 manifest 항목")?.to_string();
        maps.get_mut("bin").unwrap().insert(oid, nid);
    }
    let fix_all = |d: &mut Doc, q: Id, maps: &Maps| {
        for el in d.dom.iter(q) {
            for (att, key) in ATTR_MAP {
                remap(d, el, att, &maps[key]);
            }
            if d.dom.tag(el) == "hp:secPr" {
                remap(d, el, "outlineShapeIDRef", &maps["numbering"]);
            }
        }
        for ls in d.dom.iter_tag(q, "hp:linesegarray") {
            d.dom.detach(ls);
        }
    };
    let mut count = 0;
    if brk == "page" || brk == "section" {
        let man = man_d;
        let spine = d.dom.find(d.hpf, "opf:spine").ok_or("미지원: spine 없음")?;
        for sec in other.sections.clone() {
            let q = import(&mut d.dom, &other.dom, sec);
            fix_all(d, q, &maps);
            let k = d.sec_names.len();
            let name = format!("Contents/section{k}.xml");
            d.sec_names.push(name.clone());
            d.sections.push(q);
            let sid = format!("section{k}");
            d.dom.sub(man, "opf:item", &[("id", &sid), ("href", &name), ("media-type", "application/xml")]);
            let last_ref = d.dom.n[spine].children.iter().copied().filter(|&r| d.dom.get(r, "idref").unwrap_or("").starts_with("section")).last().ok_or("미지원: spine에 구역 없음")?;
            let r = d.dom.new_el("opf:itemref", &[("idref", &sid), ("linear", "yes")]);
            d.dom.addnext(last_ref, r);
            count += d.dom.findall(q, "hp:p").len();
        }
        let n = d.sections.len().to_string();
        d.dom.set(d.header, "secCnt", &n);
        return Ok(count);
    }
    let last = *d.sections.last().ok_or("미지원: 구역 없음")?;
    for (si, sec) in other.sections.clone().into_iter().enumerate() {
        for (k, p) in other.dom.findall(sec, "hp:p").into_iter().enumerate() {
            let q = import(&mut d.dom, &other.dom, p);
            fix_all(d, q, &maps);
            if k == 0 {
                let sp = d.dom.findall(q, "hp:run").into_iter().find_map(|r| d.dom.find(r, "hp:secPr"));
                if let Some(sp) = sp {
                    let run = d.dom.parent(sp).unwrap();
                    for c in d.dom.n[run].children.clone() {
                        let loc = d.dom.local(c).to_string();
                        let colpr = loc == "ctrl" && d.dom.n[c].children.first().map(|&x| d.dom.local(x) == "colPr").unwrap_or(false);
                        if loc == "secPr" || colpr {
                            d.dom.detach(c);
                        }
                    }
                    if d.dom.n[run].children.is_empty() {
                        d.dom.detach(run);
                    }
                }
                if si == 0 {
                    d.dom.set(q, "pageBreak", "0");
                }
            }
            d.dom.append(last, q);
            count += 1;
        }
    }
    Ok(count)
}
