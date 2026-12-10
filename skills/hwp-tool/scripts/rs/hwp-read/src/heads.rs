use crate::model::{fail, le16, le32, xml_bad, Block, Item, Rd, Res};
use crate::records::Rec;
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, PartialEq, Eq)]
enum HeadKind {
    Outline,
    Number,
    Bullet,
}

#[derive(Clone, Copy)]
struct Heading {
    kind: HeadKind,
    id: u32,
    level: u64,
}

struct Level {
    start: i64,
    format: u8,
    text: String,
}

pub struct Heads {
    para: Vec<Option<Heading>>,
    numbering: Vec<Vec<Level>>,
    bullet: Vec<String>,
    pub count: HashMap<u32, BTreeMap<u64, i64>>,
    pub outline: Option<u32>,
    pub top: Vec<(String, String)>,
    pub bottom: Vec<(String, String)>,
    pub foot: Vec<(String, String)>,
    pub end: Vec<(String, String)>,
}

fn header_text(units: &[u16]) -> Res<String> {
    let mut out = String::with_capacity(units.len());
    let mut it = char::decode_utf16(units.iter().copied()).peekable();
    while let Some(c) = it.next() {
        let c = match c {
            Ok(c) => c,
            Err(_) => return fail("머리 XML에 짝 없는 대리 문자"),
        };
        if xml_bad(c as u32) {
            return fail("머리 XML에 못 쓰는 글자");
        }
        if c == '\r' {
            if let Some(Ok('\n')) = it.peek() {
                it.next();
            }
            out.push('\n');
        } else {
            out.push(c);
        }
    }
    Ok(out)
}

fn roman(mut n: i64) -> String {
    let mut out = String::new();
    for (v, s) in [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"),
                   (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")] {
        while n >= v {
            out.push_str(s);
            n -= v;
        }
    }
    out
}

fn cycle(chars: &str, n: i64) -> String {
    if n < 1 {
        return n.to_string();
    }
    let v: Vec<char> = chars.chars().collect();
    v[((n - 1) as usize) % v.len()].to_string()
}

fn cycle_from(base: u32, len: i64, n: i64) -> String {
    if n < 1 {
        return n.to_string();
    }
    char::from_u32(base + ((n - 1) % len) as u32).unwrap().to_string()
}

pub(crate) fn number_text(format: u8, n: i64) -> String {
    match format {
        1 => match n {
            1..=20 => char::from_u32(0x2460 + (n - 1) as u32).unwrap().to_string(),
            21..=35 => char::from_u32(0x3251 + (n - 21) as u32).unwrap().to_string(),
            36..=50 => char::from_u32(0x32B1 + (n - 36) as u32).unwrap().to_string(),
            _ => n.to_string(),
        },
        2 => roman(n),
        3 => roman(n).to_lowercase(),
        4 => cycle_from('A' as u32, 26, n),
        5 => cycle_from('a' as u32, 26, n),
        6 => cycle_from(0x24B6, 26, n),
        7 => cycle_from(0x24D0, 26, n),
        8 => cycle("가나다라마바사아자차카타파하", n),
        9 => cycle_from(0x326E, 14, n),
        10 => cycle("ㄱㄴㄷㄹㅁㅂㅅㅇㅈㅊㅋㅌㅍㅎ", n),
        11 => cycle_from(0x3260, 14, n),
        12 => cycle("일이삼사오육칠팔구십", n),
        13 => cycle("一二三四五六七八九十", n),
        14 => cycle_from(0x3280, 10, n),
        _ => n.to_string(),
    }
}

pub(crate) fn bullet_char(s: &str) -> String {
    s.chars()
        .map(|x| {
            let o = x as u32;
            if (0xE000..=0xF8FF).contains(&o) {
                match o {
                    0xF06C => '\u{25CF}',
                    0xF06E => '\u{25A0}',
                    0xF075 => '\u{25C6}',
                    0xF0A7 => '\u{25AA}',
                    0xF0B7 => '\u{2022}',
                    0xF0D8 => '\u{27A2}',
                    0xF0FC => '\u{2713}',
                    _ => '\u{2022}',
                }
            } else {
                x
            }
        })
        .collect()
}

fn para_shape(d: &[u8]) -> Res<Option<Heading>> {
    if d.len() < 42 {
        return fail("문단 모양 레코드가 짧음");
    }
    let a1 = le32(d, 0);
    let id = le16(d, 30) as u32;
    let mut at = 42;
    if d.len() - at >= 4 {
        at += 4;
        if d.len() - at >= 4 {
            at += 4;
            if d.len() - at >= 4 {
                at += 4;
            }
        }
    }
    let mut pad = [0u8; 4];
    let rest = &d[at..];
    let n = rest.len().min(4);
    pad[..n].copy_from_slice(&rest[..n]);
    let stored = u32::from_le_bytes(pad);
    let level = if stored != 0 { stored as u64 } else { (a1 >> 25 & 7) as u64 };
    let kind = match a1 >> 23 & 3 {
        1 => HeadKind::Outline,
        2 => HeadKind::Number,
        3 => HeadKind::Bullet,
        _ => return Ok(None),
    };
    Ok(Some(Heading { kind, id, level }))
}

fn numbering(d: &[u8]) -> Res<Vec<Level>> {
    let mut r = Rd::new(d);
    let mut heads: Vec<(u32, Vec<u16>)> = Vec::with_capacity(10);
    for _ in 0..7 {
        let a = r.u32()?;
        r.take(8)?;
        heads.push((a, r.wstr()?));
    }
    r.take(2)?;
    let mut starts: Vec<i64> = vec![1; 10];
    if r.left() >= 28 {
        for s in starts.iter_mut().take(7) {
            *s = r.u32()? as i64;
        }
        let mut ext = 0;
        for _ in 0..3 {
            if r.left() < 14 {
                break;
            }
            let a = r.u32()?;
            r.take(8)?;
            heads.push((a, r.wstr()?));
            ext += 1;
        }
        if r.left() >= 12 && ext == 3 {
            for s in starts.iter_mut().skip(7) {
                *s = r.u32()? as i64;
            }
        }
    }
    let mut out = Vec::with_capacity(heads.len());
    for (i, (a, text)) in heads.iter().enumerate() {
        out.push(Level { start: starts[i], format: (a >> 5 & 0xFF) as u8, text: header_text(text)? });
    }
    Ok(out)
}

fn bullet(d: &[u8]) -> Res<String> {
    if d.len() < 22 {
        return fail("글머리표 레코드가 짧음");
    }
    let c = le16(d, 12);
    if c == 0 {
        return Ok(String::new());
    }
    let s = header_text(&[c])?;
    Ok(s.chars().map(|x| if matches!(x, '\t' | '\n' | '\r') { ' ' } else { x }).collect())
}

impl Heads {
    pub fn from_docinfo(recs: &[Rec<'_>]) -> Res<Heads> {
        let mut h = Heads {
            para: Vec::new(),
            numbering: Vec::new(),
            bullet: Vec::new(),
            count: HashMap::new(),
            outline: None,
            top: Vec::new(),
            bottom: Vec::new(),
            foot: Vec::new(),
            end: Vec::new(),
        };
        let mut props = false;
        let mut counts: Option<Vec<i32>> = None;
        let mut faces = 0i64;
        for r in recs {
            match r.tag {
                16 => {
                    if !props && r.data.len() < 26 {
                        return fail("문서 속성 레코드가 짧음");
                    }
                    props = true;
                }
                17 => {
                    if counts.is_none() {
                        counts = Some(r.data.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect());
                    }
                }
                19 => faces += 1,
                23 => h.numbering.push(numbering(r.data)?),
                24 => h.bullet.push(bullet(r.data)?),
                25 => h.para.push(para_shape(r.data)?),
                _ => {}
            }
        }
        let counts = match counts {
            Some(c) if props => c,
            _ => return fail("DocInfo에 문서 속성·아이디 표가 없음"),
        };
        if counts.len() < 8 {
            return fail("아이디 표가 짧음");
        }
        let want: i64 = counts[1..8].iter().map(|&n| n.max(0) as i64).sum();
        if faces < want {
            return fail("글꼴 레코드가 모자람");
        }
        Ok(h)
    }

    pub fn prefix(&mut self, shape: u16) -> String {
        let head = match self.para.get(shape as usize) {
            Some(Some(h)) => *h,
            _ => return String::new(),
        };
        let mut refid = head.id;
        if head.kind == HeadKind::Bullet {
            let ch = match (refid as usize).checked_sub(1).and_then(|i| self.bullet.get(i)) {
                Some(s) => bullet_char(s),
                None => String::new(),
            };
            return if ch.is_empty() { ch } else { ch + " " };
        }
        if head.kind == HeadKind::Outline {
            refid = match self.outline {
                Some(o) => o,
                None => return String::new(),
            };
        }
        let levels = match (refid as usize).checked_sub(1).and_then(|i| self.numbering.get(i)) {
            Some(l) => l,
            None => return String::new(),
        };
        let n = head.level + 1;
        if levels.is_empty() || n > levels.len() as u64 {
            return String::new();
        }
        let count = self.count.entry(refid).or_default();
        let v = match count.get(&n) {
            Some(x) => x + 1,
            None => levels[(n - 1) as usize].start,
        };
        count.insert(n, v);
        count.split_off(&(n + 1));
        let mut text = levels[(n - 1) as usize].text.clone();
        for k in (1..=levels.len() as u64).rev() {
            let pat = format!("^{k}");
            if text.contains(&pat) {
                let lv = &levels[(k - 1) as usize];
                let value = count.get(&k).copied().unwrap_or(lv.start);
                text = text.replace(&pat, &number_text(lv.format, value));
            }
        }
        if text.is_empty() {
            text
        } else {
            text + " "
        }
    }

    pub fn wrap(self, blocks: Vec<Block>) -> Vec<Item> {
        let mut out = Vec::with_capacity(blocks.len() + self.top.len() + self.bottom.len() + self.foot.len() + self.end.len());
        out.extend(self.top.into_iter().map(|(a, b)| Item::Header(a, b)));
        out.extend(blocks.into_iter().map(Item::Body));
        out.extend(self.bottom.into_iter().map(|(a, b)| Item::Footer(a, b)));
        out.extend(self.foot.into_iter().map(|(a, b)| Item::Note(a, b)));
        out.extend(self.end.into_iter().map(|(a, b)| Item::Note(a, b)));
        out
    }
}
