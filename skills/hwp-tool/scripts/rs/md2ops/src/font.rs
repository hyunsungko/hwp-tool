use std::collections::HashMap;
use std::sync::OnceLock;

pub struct Face {
    cmap: HashMap<u32, u16>,
    adv: Vec<u16>,
    kern: HashMap<(u16, u16), i16>,
    scale: i64,
}

fn u16_at(b: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(o)?, *b.get(o + 1)?]))
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]))
}

fn tables(b: &[u8]) -> Option<HashMap<[u8; 4], usize>> {
    let n = u16_at(b, 4)? as usize;
    let mut out = HashMap::new();
    for i in 0..n {
        let r = 12 + i * 16;
        let tag = [*b.get(r)?, b[r + 1], b[r + 2], b[r + 3]];
        out.insert(tag, u32_at(b, r + 8)? as usize);
    }
    Some(out)
}

fn cmap4(b: &[u8], s: usize, out: &mut HashMap<u32, u16>) -> Option<()> {
    let seg = u16_at(b, s + 6)? as usize / 2;
    let ends = s + 14;
    let starts = ends + seg * 2 + 2;
    let deltas = starts + seg * 2;
    let ranges = deltas + seg * 2;
    for i in 0..seg {
        let end = u16_at(b, ends + i * 2)? as u32;
        let start = u16_at(b, starts + i * 2)? as u32;
        let delta = u16_at(b, deltas + i * 2)?;
        let ro = u16_at(b, ranges + i * 2)? as usize;
        for c in start..=end {
            if c == 0xFFFF {
                continue;
            }
            let g = if ro == 0 {
                (c as u16).wrapping_add(delta)
            } else {
                let at = ranges + i * 2 + ro + (c - start) as usize * 2;
                let g = u16_at(b, at)?;
                if g == 0 { 0 } else { g.wrapping_add(delta) }
            };
            out.insert(c, g);
        }
    }
    Some(())
}

fn cmap12(b: &[u8], s: usize, out: &mut HashMap<u32, u16>) -> Option<()> {
    let n = u32_at(b, s + 12)? as usize;
    for i in 0..n {
        let r = s + 16 + i * 12;
        let (a, z, g) = (u32_at(b, r)?, u32_at(b, r + 4)?, u32_at(b, r + 8)?);
        for c in a..=z {
            out.insert(c, (g + (c - a)) as u16);
        }
    }
    Some(())
}

impl Face {
    fn parse(b: &[u8], px: i64) -> Option<Face> {
        let t = tables(b)?;
        let upem = u16_at(b, *t.get(b"head")? + 18)? as i64;
        let nhm = u16_at(b, *t.get(b"hhea")? + 34)? as usize;
        let ng = u16_at(b, *t.get(b"maxp")? + 4)? as usize;
        let hm = *t.get(b"hmtx")?;
        let mut adv = Vec::with_capacity(ng);
        for g in 0..ng {
            adv.push(u16_at(b, hm + g.min(nhm - 1) * 4)?);
        }
        let cm = *t.get(b"cmap")?;
        let mut subs = Vec::new();
        for i in 0..u16_at(b, cm + 2)? as usize {
            let r = cm + 4 + i * 8;
            subs.push((u16_at(b, r)?, u16_at(b, r + 2)?, cm + u32_at(b, r + 4)? as usize));
        }
        let mut cmap = HashMap::new();
        let pick12 = subs.iter().find(|s| ((s.0 == 3 && s.1 == 10) || (s.0 == 0 && (s.1 == 4 || s.1 == 6))) && u16_at(b, s.2) == Some(12));
        let pick4 = subs.iter().find(|s| ((s.0 == 3 && s.1 == 1) || s.0 == 0) && u16_at(b, s.2) == Some(4));
        if let Some(s) = pick12 {
            cmap12(b, s.2, &mut cmap)?;
        } else if let Some(s) = pick4 {
            cmap4(b, s.2, &mut cmap)?;
        } else {
            return None;
        }
        let mut kern = HashMap::new();
        if let Some(&k) = t.get(b"kern") {
            let n = u16_at(b, k + 2)? as usize;
            let mut at = k + 4;
            for _ in 0..n {
                let len = u16_at(b, at + 2)? as usize;
                let cov = u16_at(b, at + 4)?;
                if cov >> 8 == 0 && cov & 1 == 1 {
                    let np = u16_at(b, at + 6)? as usize;
                    for i in 0..np {
                        let r = at + 14 + i * 6;
                        kern.insert((u16_at(b, r)?, u16_at(b, r + 2)?), u16_at(b, r + 4)? as i16);
                    }
                    break;
                }
                at += len;
            }
        }
        let scale = ((px * 64) << 16) / upem;
        Some(Face { cmap, adv, kern, scale })
    }

    fn glyph(&self, c: char) -> u16 {
        self.cmap.get(&(c as u32)).copied().unwrap_or(0)
    }

    pub fn length(&self, text: &str) -> f64 {
        let mut total: i64 = 0;
        let mut last: u16 = 0;
        for ch in text.chars() {
            let g = self.glyph(ch);
            if last != 0 && g != 0 {
                if let Some(&k) = self.kern.get(&(last, g)) {
                    total += pix_round(mul_fix(k as i64, self.scale)) / 64;
                }
            }
            let a = self.adv.get(g as usize).copied().unwrap_or(0) as i64;
            total += pix_round(mul_fix(a, self.scale));
            last = g;
        }
        total as f64 / 64.0
    }
}

fn mul_fix(a: i64, b: i64) -> i64 {
    let ab = a * b;
    (ab + 0x8000 + (ab >> 63)) >> 16
}

fn pix_round(x: i64) -> i64 {
    (x + 32) & !63
}

fn load(bold: bool) -> Option<Face> {
    let win = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());
    let path = std::path::Path::new(&win).join("Fonts").join(if bold { "malgunbd.ttf" } else { "malgun.ttf" });
    let b = std::fs::read(path).ok()?;
    Face::parse(&b, 1000)
}

static REG: OnceLock<Option<Face>> = OnceLock::new();
static BOLD: OnceLock<Option<Face>> = OnceLock::new();

pub fn face(bold: bool) -> &'static Option<Face> {
    if bold { BOLD.get_or_init(|| load(true)) } else { REG.get_or_init(|| load(false)) }
}

fn char_em(ch: char) -> f64 {
    if ch as u32 >= 0x2E80 {
        return 0.95;
    }
    if ch.is_numeric() && ch.to_digit(10).is_some() {
        return 0.56;
    }
    if "%@&WM".contains(ch) {
        return 0.86;
    }
    if ch.is_uppercase() {
        return 0.64;
    }
    if ch.is_alphabetic() {
        return 0.52;
    }
    if ch == ' ' {
        return 0.28;
    }
    if "().,:;'`|!-~·ㆍ[]/".contains(ch) {
        return 0.36;
    }
    0.6
}

pub fn text_mm(text: &str, size_pt: f64, ratio: f64, bold: bool) -> f64 {
    let em = match face(bold) {
        Some(f) => f.length(text) / 1000.0,
        None => {
            let ems: Vec<f64> = text.chars().map(char_em).collect();
            crate::num::pysum(&ems) * if bold { 1.06 } else { 1.0 }
        }
    };
    em * size_pt * 0.3528 * ratio / 100.0 * 0.97
}
