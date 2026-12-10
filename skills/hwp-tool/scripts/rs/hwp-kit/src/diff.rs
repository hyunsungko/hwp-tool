use crate::py::{collapse, squash, strip, words};
use crate::read::{Block, Unit, CELL_WORD};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::hash::Hash;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Tag {
    Equal,
    Replace,
    Delete,
    Insert,
}

pub struct Matcher<'a, T: Eq + Hash> {
    a: &'a [T],
    b: &'a [T],
    b2j: HashMap<&'a T, Vec<usize>>,
}

impl<'a, T: Eq + Hash> Matcher<'a, T> {
    pub fn new(a: &'a [T], b: &'a [T]) -> Self {
        let mut b2j: HashMap<&T, Vec<usize>> = HashMap::new();
        for (i, x) in b.iter().enumerate() {
            b2j.entry(x).or_default().push(i);
        }
        Matcher { a, b, b2j }
    }

    fn longest(&self, alo: usize, ahi: usize, blo: usize, bhi: usize) -> (usize, usize, usize) {
        let (mut besti, mut bestj, mut bestsize) = (alo, blo, 0usize);
        let mut j2len: HashMap<usize, usize> = HashMap::new();
        for i in alo..ahi {
            let mut newj2len: HashMap<usize, usize> = HashMap::new();
            if let Some(js) = self.b2j.get(&self.a[i]) {
                for &j in js {
                    if j < blo {
                        continue;
                    }
                    if j >= bhi {
                        break;
                    }
                    let k = j.checked_sub(1).and_then(|p| j2len.get(&p)).copied().unwrap_or(0) + 1;
                    newj2len.insert(j, k);
                    if k > bestsize {
                        besti = i + 1 - k;
                        bestj = j + 1 - k;
                        bestsize = k;
                    }
                }
            }
            j2len = newj2len;
        }
        while besti > alo && bestj > blo && self.a[besti - 1] == self.b[bestj - 1] {
            besti -= 1;
            bestj -= 1;
            bestsize += 1;
        }
        while besti + bestsize < ahi && bestj + bestsize < bhi && self.a[besti + bestsize] == self.b[bestj + bestsize] {
            bestsize += 1;
        }
        (besti, bestj, bestsize)
    }

    fn blocks(&self) -> Vec<(usize, usize, usize)> {
        let (la, lb) = (self.a.len(), self.b.len());
        let mut queue = vec![(0, la, 0, lb)];
        let mut mb = vec![];
        while let Some((alo, ahi, blo, bhi)) = queue.pop() {
            let (i, j, k) = self.longest(alo, ahi, blo, bhi);
            if k > 0 {
                mb.push((i, j, k));
                if alo < i && blo < j {
                    queue.push((alo, i, blo, j));
                }
                if i + k < ahi && j + k < bhi {
                    queue.push((i + k, ahi, j + k, bhi));
                }
            }
        }
        mb.sort();
        let (mut i1, mut j1, mut k1) = (0, 0, 0);
        let mut out = vec![];
        for (i2, j2, k2) in mb {
            if i1 + k1 == i2 && j1 + k1 == j2 {
                k1 += k2;
            } else {
                if k1 > 0 {
                    out.push((i1, j1, k1));
                }
                (i1, j1, k1) = (i2, j2, k2);
            }
        }
        if k1 > 0 {
            out.push((i1, j1, k1));
        }
        out.push((la, lb, 0));
        out
    }

    pub fn opcodes(&self) -> Vec<(Tag, usize, usize, usize, usize)> {
        let (mut i, mut j) = (0, 0);
        let mut out = vec![];
        for (ai, bj, size) in self.blocks() {
            let tag = if i < ai && j < bj {
                Some(Tag::Replace)
            } else if i < ai {
                Some(Tag::Delete)
            } else if j < bj {
                Some(Tag::Insert)
            } else {
                None
            };
            if let Some(t) = tag {
                out.push((t, i, ai, j, bj));
            }
            i = ai + size;
            j = bj + size;
            if size > 0 {
                out.push((Tag::Equal, ai, i, bj, j));
            }
        }
        out
    }
}

pub fn units(items: &[Unit]) -> Vec<(String, String)> {
    let mut out = vec![];
    let (mut para, mut tbl) = (0, 0);
    for it in items {
        match it {
            Unit::Header(a, b) | Unit::Footer(a, b) => {
                if !strip(b).is_empty() {
                    out.push((a.clone(), collapse(b)));
                }
            }
            Unit::Note(a, b) => {
                if !strip(b).is_empty() {
                    out.push((format!("각주 {a}"), collapse(b)));
                }
            }
            Unit::Body(Block::P(v)) => {
                for line in v.split('\n') {
                    para += 1;
                    if !strip(line).is_empty() {
                        out.push((format!("문단 {para}"), strip(line).to_string()));
                    }
                }
            }
            Unit::Body(Block::Table(g)) => {
                tbl += 1;
                for (r, row) in g.iter().enumerate() {
                    for (c, cell) in row.iter().enumerate() {
                        if !strip(cell).is_empty() {
                            out.push((format!("표{tbl} {}행 {}{CELL_WORD}", r + 1, c + 1), collapse(cell)));
                        }
                    }
                }
            }
        }
    }
    out
}

struct Words {
    words: Vec<(String, String)>,
    chars: Vec<char>,
    owner: Vec<usize>,
}

fn split_words(us: &[(String, String)]) -> Words {
    let mut w = Words { words: vec![], chars: vec![], owner: vec![] };
    for (place, text) in us {
        for x in words(text) {
            w.words.push((place.clone(), x.to_string()));
            let n = w.words.len() - 1;
            for c in x.chars() {
                w.chars.push(c);
                w.owner.push(n);
            }
        }
    }
    w
}

fn join(w: &Words, ks: &[usize]) -> String {
    ks.iter().map(|&k| w.words[k].1.as_str()).collect::<Vec<_>>().join(" ")
}

pub fn diff(a: &[Unit], b: &[Unit]) -> Value {
    let ua = units(a);
    let ub = units(b);
    let ka: Vec<String> = ua.iter().map(|u| squash(&u.1)).collect();
    let kb: Vec<String> = ub.iter().map(|u| squash(&u.1)).collect();
    let sm = Matcher::new(&ka, &kb);
    let mut changes = vec![];
    let mut spacing = vec![];
    for (tag, i1, i2, j1, j2) in sm.opcodes() {
        if tag == Tag::Equal {
            for ((wa, ta), (wb, tb)) in ua[i1..i2].iter().zip(&ub[j1..j2]) {
                if ta != tb {
                    spacing.push(json!({"앞 자리": wa, "뒤 자리": wb, "앞": ta, "뒤": tb}));
                }
            }
            continue;
        }
        let wa = split_words(&ua[i1..i2]);
        let wb = split_words(&ub[j1..j2]);
        let cm = Matcher::new(&wa.chars, &wb.chars);
        for (t, x1, x2, y1, y2) in cm.opcodes() {
            if t == Tag::Equal {
                continue;
            }
            let mut ga: Vec<usize> = wa.owner[x1..x2].to_vec();
            ga.sort();
            ga.dedup();
            let mut gb: Vec<usize> = wb.owner[y1..y2].to_vec();
            gb.sort();
            gb.dedup();
            let near = |o: &[usize], x: usize| if o.is_empty() { None } else { Some(o[x.min(o.len() - 1)]) };
            let pa = ga.first().copied().or_else(|| near(&wa.owner, x1));
            let pb = gb.first().copied().or_else(|| near(&wb.owner, y1));
            changes.push(json!({
                "앞 자리": pa.map(|p| wa.words[p].0.clone()).unwrap_or_default(),
                "뒤 자리": pb.map(|p| wb.words[p].0.clone()).unwrap_or_default(),
                "앞": join(&wa, &ga),
                "뒤": join(&wb, &gb),
            }));
        }
    }
    json!({
        "요약": {"바뀜": changes.len(), "띄어쓰기만": spacing.len(), "앞 단위": ua.len(), "뒤 단위": ub.len()},
        "바뀜": changes,
        "띄어쓰기만": spacing,
    })
}

pub fn to_text(res: &Value) -> String {
    let s = &res["요약"];
    let mut lines = vec![format!(
        "바뀜 {}곳, 띄어쓰기만 다름 {}곳 (단위 {} → {})",
        s["바뀜"], s["띄어쓰기만"], s["앞 단위"], s["뒤 단위"]
    )];
    for c in res["바뀜"].as_array().unwrap() {
        let wa = c["앞 자리"].as_str().unwrap();
        let wb = c["뒤 자리"].as_str().unwrap();
        let place = if wa == wb { wa.to_string() } else { format!("{} → {}", if wa.is_empty() { "-" } else { wa }, if wb.is_empty() { "-" } else { wb }) };
        let a = c["앞"].as_str().unwrap();
        let b = c["뒤"].as_str().unwrap();
        lines.push(format!("- [{place}] {}  →  {}", if a.is_empty() { "(없음)" } else { a }, if b.is_empty() { "(없음)" } else { b }));
    }
    lines.join("\n")
}
