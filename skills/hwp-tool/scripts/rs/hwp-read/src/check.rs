use crate::model::{fail, Rd, Res};
use crate::records::{
    is_object_ctrl, ListKind, ATNO, COLD, EN, FN, FOOT, HEAD, IDXM, NWNO, PGCT, PGHD, PGNP, S_ARC, S_CON, S_CUR, S_ELL,
    S_LIN, S_POL, S_REC, SECD, TCPS, TDUT,
};

#[derive(Clone, Copy)]
enum F {
    N(usize),
    W,
}
use F::{N, W};

fn need(r: &mut Rd, fields: &[F]) -> Res<()> {
    for f in fields {
        match f {
            N(n) => {
                r.take(*n)?;
            }
            W => {
                r.wstr()?;
            }
        }
    }
    Ok(())
}

fn optional(r: &mut Rd, groups: &[&[F]]) -> Res<()> {
    for g in groups {
        for f in g.iter() {
            match f {
                N(n) => {
                    if r.left() < *n {
                        return Ok(());
                    }
                    r.take(*n)?;
                }
                W => {
                    if r.left() < 2 {
                        return Ok(());
                    }
                    r.wstr()?;
                }
            }
        }
    }
    Ok(())
}

fn simple(d: &[u8], fields: &[F], groups: &[&[F]]) -> Res<()> {
    let mut r = Rd::new(d);
    need(&mut r, fields)?;
    optional(&mut r, groups)
}

fn count(r: &mut Rd, n: i64, size: usize) -> Res<()> {
    if n > 0 {
        let total = (n as u64).checked_mul(size as u64).filter(|&t| t <= r.left() as u64);
        match total {
            Some(t) => {
                r.take(t as usize)?;
            }
            None => return fail("레코드가 짧음"),
        }
    }
    Ok(())
}

fn utf16_raw(r: &mut Rd, n: u64) -> Res<()> {
    let want = n.saturating_mul(2);
    let got = want.min(r.left() as u64) as usize;
    r.take(got)?;
    if want > got as u64 {
        r.raw(usize::MAX);
        if got % 2 != 0 {
            return fail("글자열이 잘림");
        }
    }
    Ok(())
}

fn i32_at(r: &mut Rd) -> Res<i32> {
    Ok(r.u32()? as i32)
}

fn fill(r: &mut Rd) -> Res<()> {
    let t = r.u32()?;
    if t & 1 != 0 {
        r.take(12)?;
    }
    if t & 4 != 0 {
        r.take(17)?;
        let n = i32_at(r)? as i64;
        if n > 2 {
            count(r, n, 4)?;
        }
        count(r, n, 4)?;
    }
    if t & 2 != 0 {
        r.take(6)?;
    }
    let extra = r.u32()? as usize;
    r.raw(extra);
    Ok(())
}

const MAX_DEPTH: usize = 100;

fn pset(r: &mut Rd, depth: usize) -> Res<()> {
    if depth > MAX_DEPTH {
        return fail("속성 묶음이 너무 깊음");
    }
    r.take(2)?;
    let n = r.u16()? as i16;
    r.take(2)?;
    for _ in 0..n.max(0) {
        r.take(2)?;
        let t = r.u16()?;
        pval(r, t, depth + 1)?;
    }
    Ok(())
}

fn pval(r: &mut Rd, t: u16, depth: usize) -> Res<()> {
    if depth > MAX_DEPTH {
        return fail("속성 묶음이 너무 깊음");
    }
    match t {
        1 => {
            r.wstr()?;
        }
        0x8000 => pset(r, depth + 1)?,
        0x8001 => {
            let n = r.u16()? as i16;
            r.take(2)?;
            for _ in 0..n.max(0) {
                let et = r.u16()?;
                pval(r, et, depth + 1)?;
            }
        }
        0x8002 => {
            r.take(2)?;
        }
        _ => {
            r.take(4)?;
        }
    }
    Ok(())
}

fn num(d: &[u8]) -> Res<()> {
    let mut r = Rd::new(d);
    for _ in 0..7 {
        r.take(12)?;
        r.wstr()?;
    }
    r.take(2)?;
    if r.left() >= 28 {
        r.take(28)?;
        let mut ext = 0;
        for _ in 0..3 {
            if r.left() < 14 {
                break;
            }
            r.take(12)?;
            r.wstr()?;
            ext += 1;
        }
        if r.left() >= 12 && ext == 3 {
            r.take(12)?;
        }
    }
    Ok(())
}

fn ctrl(d: &[u8]) -> Res<()> {
    let mut r = Rd::new(d);
    let c = r.u32()?;
    if is_object_ctrl(c) {
        need(&mut r, &[N(40)])?;
        return optional(&mut r, &[&[W]]);
    }
    if c >> 24 == b'%' as u32 {
        need(&mut r, &[N(5), W, N(4)])?;
        return optional(&mut r, &[&[N(4)]]);
    }
    match c {
        COLD => {
            let attr = r.u16()?;
            r.take(2)?;
            let n = ((attr >> 2) & 0xFF) as i64;
            if attr >> 12 & 1 == 0 && n > 0 {
                count(&mut r, n, 2)?;
            }
            r.take(8)?;
        }
        TCPS => {
            r.wstr()?;
            r.take(3)?;
            let n = r.u8()? as i64;
            count(&mut r, n, 4)?;
        }
        SECD => {
            need(&mut r, &[N(24)])?;
            optional(&mut r, &[&[N(2)]])?;
        }
        HEAD | FOOT | PGHD | PGCT => need(&mut r, &[N(4)])?,
        FN | EN => {
            need(&mut r, &[N(8)])?;
            optional(&mut r, &[&[N(4), N(4)]])?;
        }
        ATNO | PGNP => need(&mut r, &[N(12)])?,
        NWNO => need(&mut r, &[N(6)])?,
        IDXM => need(&mut r, &[W, W, N(2)])?,
        TDUT => need(&mut r, &[W, W, N(20)])?,
        _ => {}
    }
    Ok(())
}

fn list(d: &[u8], kind: ListKind) -> Res<()> {
    let mut r = Rd::new(d);
    r.take(8)?;
    let mut tail = false;
    match kind {
        ListKind::Cell => {
            r.take(26)?;
            if r.left() >= 4 {
                r.take(4)?;
                tail = true;
            }
        }
        ListKind::Caption => {
            r.take(14)?;
        }
        ListKind::Textbox => {
            r.take(12)?;
            if r.left() >= 13 {
                r.take(12)?;
                tail = true;
            }
        }
        ListKind::Header => {
            r.take(10)?;
        }
        ListKind::Plain => {}
    }
    if tail && r.left() >= 1 {
        let flag = r.peek();
        if flag == 0 || flag == 0xFF {
            r.take(1)?;
            if flag == 0xFF {
                pset(&mut r, 0)?;
            }
        }
    }
    Ok(())
}

fn shape(d: &[u8], top: bool) -> Res<()> {
    let mut r = Rd::new(d);
    let k = r.u32()?;
    if top {
        r.take(4)?;
    }
    r.take(42)?;
    let n = r.u16()? as i64;
    r.take(48)?;
    count(&mut r, n, 96)?;
    match k {
        S_LIN | S_REC | S_ELL | S_ARC | S_POL | S_CUR => {
            r.take(13)?;
            fill(&mut r)?;
        }
        S_CON => {
            let n = r.u16()? as i64;
            count(&mut r, n, 4)?;
        }
        _ => {}
    }
    Ok(())
}

pub fn record(tag: u16, d: &[u8], kind: ListKind, top: bool) -> Res<()> {
    match tag {
        16 => simple(d, &[N(26)], &[]),
        18 => {
            let mut r = Rd::new(d);
            let attr = r.u16()?;
            if attr & 0xF == 0 {
                r.wstr()?;
                r.wstr()?;
            } else {
                r.take(2)?;
                if attr & 0xF == 1 || r.left() >= 2 {
                    r.wstr()?;
                }
            }
            Ok(())
        }
        19 => {
            let mut r = Rd::new(d);
            let attr = r.u8()?;
            r.wstr()?;
            if attr & 0x80 != 0 {
                r.take(1)?;
                r.wstr()?;
            }
            if attr & 0x40 != 0 {
                r.take(10)?;
            }
            if attr & 0x20 != 0 {
                r.wstr()?;
            }
            Ok(())
        }
        20 => {
            let mut r = Rd::new(d);
            r.take(2 + 24 + 6)?;
            fill(&mut r)
        }
        21 => simple(d, &[N(68)], &[&[N(2)], &[N(4)]]),
        22 => {
            let mut r = Rd::new(d);
            r.take(4)?;
            let n = i32_at(&mut r)? as i64;
            count(&mut r, n, 8)
        }
        23 => num(d),
        24 => simple(d, &[N(22)], &[&[N(2)]]),
        25 => simple(d, &[N(42)], &[&[N(4)], &[N(4), N(4)]]),
        26 => simple(d, &[W, W, N(8)], &[]),
        27 | 87 => {
            let mut r = Rd::new(d);
            if r.left() >= 6 {
                pset(&mut r, 0)?;
            }
            Ok(())
        }
        30 | 93 => simple(d, &[N(4)], &[]),
        31 => simple(d, &[N(20)], &[]),
        66 => simple(d, &[N(22)], &[&[N(2)]]),
        71 => ctrl(d),
        72 => list(d, kind),
        73 => simple(d, &[N(40)], &[]),
        74 => simple(d, &[N(28)], &[]),
        75 => simple(d, &[N(14)], &[]),
        76 => shape(d, top),
        77 => {
            let mut r = Rd::new(d);
            r.take(4)?;
            let rows = r.u16()? as i64;
            r.take(12)?;
            count(&mut r, rows, 2)?;
            r.take(2)?;
            if r.left() >= 2 {
                let n = r.u16()? as i64;
                count(&mut r, n, 10)?;
            }
            Ok(())
        }
        78 => simple(d, &[N(16)], &[&[N(4)]]),
        79 => simple(d, &[N(33)], &[]),
        80 => simple(d, &[N(60)], &[]),
        81 => simple(d, &[N(25)], &[]),
        82 | 83 => {
            let mut r = Rd::new(d);
            let n = i32_at(&mut r)? as i64;
            count(&mut r, n, 8)
        }
        84 => simple(d, &[N(26)], &[]),
        85 => simple(d, &[N(82)], &[]),
        88 => simple(d, &[N(4), W, N(10)], &[&[N(2)], &[W], &[W]]),
        91 => simple(d, &[N(12), W], &[]),
        92 => simple(d, &[N(22)], &[]),
        94 => {
            let mut r = Rd::new(d);
            r.take(8)?;
            let n1 = r.u32()? as u64;
            let n2 = r.u32()? as u64;
            utf16_raw(&mut r, n1)?;
            utf16_raw(&mut r, n2)
        }
        96 => simple(d, &[N(16)], &[]),
        97 => {
            let mut r = Rd::new(d);
            let n = r.u32()? as u64;
            utf16_raw(&mut r, n)
        }
        _ => Ok(()),
    }
}

fn xml_ok(units: &[u16]) -> bool {
    let mut i = 0;
    while i < units.len() {
        let u = units[i] as u32;
        if (0xD800..0xDC00).contains(&u) {
            if i + 1 < units.len() && (0xDC00..0xE000).contains(&(units[i + 1] as u32)) {
                i += 2;
                continue;
            }
            return false;
        }
        if (0xDC00..0xE000).contains(&u) || crate::model::xml_bad(u) {
            return false;
        }
        i += 1;
    }
    true
}

fn text(r: &mut Rd) -> Res<()> {
    if !xml_ok(&r.wstr()?) {
        return fail("머리 XML에 쓸 수 없는 글자");
    }
    Ok(())
}

fn valid_time(t: &[u16]) -> bool {
    let (y, mo, d, h, mi) = (t[0] as u32, t[1] as u32, t[2] as u32, t[3] as u32, t[4] as u32);
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let days = match mo {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if leap { 29 } else { 28 },
        _ => return false,
    };
    (1971..=2999).contains(&y) && (1..=days).contains(&d) && h < 24 && mi < 60
}

pub fn docinfo(recs: &[crate::records::Rec<'_>]) -> Res<()> {
    let of = |t: u16| recs.iter().filter(move |r| r.tag == t);
    if of(16).next().is_none() {
        return fail("문서 속성 레코드가 없음");
    }
    let ids = match of(17).next() {
        Some(r) => r.data,
        None => return fail("아이디 표 레코드가 없음"),
    };
    let counts: Vec<i32> = ids.chunks_exact(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
    if counts.len() < 8 {
        return fail("아이디 표가 짧음");
    }
    let total: i64 = counts[1..8].iter().map(|&n| n.max(0) as i64).sum();
    let faces: Vec<&[u8]> = of(19).map(|r| r.data).collect();
    if total > faces.len() as i64 {
        return fail("글꼴 레코드가 모자람");
    }
    for d in &faces[..total as usize] {
        let mut r = Rd::new(d);
        let attr = r.u8()?;
        text(&mut r)?;
        if attr & 0x80 != 0 {
            r.take(1)?;
            text(&mut r)?;
        }
    }
    for x in of(23) {
        let mut r = Rd::new(x.data);
        for _ in 0..7 {
            r.take(12)?;
            text(&mut r)?;
        }
        r.take(2)?;
        if r.left() >= 28 {
            r.take(28)?;
            for _ in 0..3 {
                if r.left() < 14 {
                    break;
                }
                r.take(12)?;
                text(&mut r)?;
            }
        }
    }
    for x in of(24) {
        let mut r = Rd::new(x.data);
        r.take(12)?;
        let c = r.u16()?;
        if c != 0 && !xml_ok(&[c]) {
            return fail("머리 XML에 쓸 수 없는 글머리표");
        }
    }
    for x in of(26) {
        let mut r = Rd::new(x.data);
        text(&mut r)?;
        text(&mut r)?;
    }
    if of(96).next().is_some() || of(97).next().is_some() {
        for x in of(96) {
            let mut r = Rd::new(x.data);
            r.take(4)?;
            let t: Vec<u16> = (0..6).map(|_| r.u16()).collect::<Res<_>>()?;
            if !valid_time(&t) {
                return fail("변경 추적 시각이 이상함");
            }
        }
        for x in of(97) {
            let mut r = Rd::new(x.data);
            let n = r.u32()? as usize;
            let raw = r.raw(n.saturating_mul(2));
            let units: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
            if !xml_ok(&units) {
                return fail("머리 XML에 쓸 수 없는 글자");
            }
        }
    }
    if let Some(x) = of(32).next() {
        if x.data.len() < 4 {
            return fail("변경 추적 설정이 짧음");
        }
    }
    Ok(())
}
