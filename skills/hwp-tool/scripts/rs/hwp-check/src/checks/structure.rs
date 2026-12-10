use super::{cap, found, q, Finding, Opts};
use crate::model::{cell_name, mm, Doc, Kind, Table, MM};

fn tf(kind: &str, t: &Table, r: Option<u32>, c: Option<u32>, text: String) -> Finding {
    Finding {
        kind: kind.into(),
        text,
        table: Some(t.no),
        row: r,
        cell: match (r, c) {
            (Some(r), Some(c)) => Some(cell_name(c, r)),
            _ => None,
        },
        ..Default::default()
    }
}

pub fn nested(d: &Doc, _: &Opts) -> Vec<Finding> {
    d.tables
        .iter()
        .filter_map(|t| {
            let o = t.outer?;
            Some(tf(
                "표 안의 표",
                t,
                Some(o.row),
                Some(o.col),
                format!(
                    "표 {} 셀 {} 안에 표 {}가 들어 있음 — 표 안의 표는 쪽 나눔과 변환에서 깨지기 쉬우니 셀을 합치거나 나누어 한 표로 만드세요",
                    o.table,
                    cell_name(o.col, o.row),
                    t.no
                ),
            ))
        })
        .collect()
}

pub fn narrow(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    for t in &d.tables {
        let bad: Vec<_> = t
            .cells
            .iter()
            .filter(|c| {
                let s = c.text.trim();
                s.chars().any(|ch| ch.is_alphanumeric()) && c.w > 0 && c.w < mm(6.0) && !(s.chars().count() == 1 && c.w >= mm(3.5))
            })
            .collect();
        if let Some(c) = bad.first() {
            out.push(tf(
                "좁은 셀",
                t,
                Some(c.r),
                Some(c.c),
                format!(
                    "표 {} 셀 {}: 폭 {:.1}mm에 글 {}이 들어 있음{} — 열을 6mm 넘게 넓히세요",
                    t.no,
                    cell_name(c.c, c.r),
                    c.w as f64 / MM,
                    q(&c.text),
                    if bad.len() > 1 { format!("(이 표에 이런 셀 {}개)", bad.len()) } else { String::new() }
                ),
            ));
        }
    }
    out
}

pub fn picture(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    for p in &d.pics {
        if let Some(s) = p.cell {
            let t = &d.tables[s.table - 1];
            if let Some(c) = t.cells.iter().find(|c| c.r == s.row && c.c == s.col) {
                let room = c.w - c.margin;
                if c.w > 0 && p.width > room + mm(1.0) {
                    out.push(tf(
                        "넘치는 그림",
                        t,
                        Some(s.row),
                        Some(s.col),
                        format!(
                            "표 {} 셀 {}: 그림 폭 {:.0}mm가 셀 안쪽 폭 {:.0}mm보다 넓음 — 그림을 줄이거나 셀을 넓히세요",
                            t.no,
                            cell_name(s.col, s.row),
                            p.width as f64 / MM,
                            room as f64 / MM
                        ),
                    ));
                }
            }
        } else if let Some(bw) = d.body_width {
            if p.inline && p.width > bw + mm(1.0) {
                out.push(Finding {
                    kind: "넘치는 그림".into(),
                    para: Some(p.top),
                    text: format!(
                        "본문 문단 {}: 그림 폭 {:.0}mm가 본문 폭 {:.0}mm보다 넓음 — 그림을 본문 폭 안으로 줄이세요",
                        p.top,
                        p.width as f64 / MM,
                        bw as f64 / MM
                    ),
                    ..Default::default()
                });
            }
        }
    }
    out
}

pub fn grid(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    for t in &d.tables {
        let (nr, nc) = (t.rows as usize, t.cols as usize);
        if nr == 0 || nc == 0 {
            continue;
        }
        let mut occ = vec![0u8; nr * nc];
        let mut outside = None;
        for c in &t.cells {
            for r in c.r..c.r + c.rs {
                for k in c.c..c.c + c.cs {
                    if r as usize >= nr || k as usize >= nc {
                        outside.get_or_insert((c.r, c.c));
                    } else {
                        let v = &mut occ[r as usize * nc + k as usize];
                        *v = v.saturating_add(1);
                    }
                }
            }
        }
        let hole = occ.iter().position(|v| *v == 0);
        let over = occ.iter().position(|v| *v > 1);
        let mut say = |r: u32, c: u32, what: &str| {
            out.push(tf(
                "표 격자 어긋남",
                t,
                Some(r),
                Some(c),
                format!("표 {} 셀 {}: {what} — 한글에서 열리지 않거나 표가 깨질 수 있음. 셀 합치기·나누기를 다시 하세요", t.no, cell_name(c, r)),
            ))
        };
        if let Some((r, c)) = outside {
            say(r, c, &format!("셀이 표 크기({}줄 {}열) 밖으로 나감", nr, nc));
        } else if let Some(i) = over {
            say((i / nc) as u32, (i % nc) as u32, "두 셀이 같은 자리를 겹쳐 차지함");
        } else if let Some(i) = hole {
            say((i / nc) as u32, (i % nc) as u32, "이 자리를 덮는 셀이 없음(구멍)");
        }
    }
    out
}

fn xs(t: &Table) -> (Vec<Option<i64>>, Option<(u32, u32, i64)>) {
    let n = t.cols as usize;
    let mut x: Vec<Option<i64>> = vec![None; n + 1];
    if n == 0 {
        return (x, None);
    }
    x[0] = Some(0);
    let mut clash = None;
    for _ in 0..=n {
        let mut changed = false;
        for c in &t.cells {
            let (a, b) = (c.c as usize, (c.c + c.cs) as usize);
            if b > n || c.w <= 0 {
                continue;
            }
            match (x[a], x[b]) {
                (Some(xa), None) => {
                    x[b] = Some(xa + c.w);
                    changed = true;
                }
                (None, Some(xb)) => {
                    x[a] = Some(xb - c.w);
                    changed = true;
                }
                (Some(xa), Some(xb)) => {
                    let gap = (xa + c.w - xb).abs();
                    if gap >= mm(0.3) && gap <= mm(4.0) && clash.is_none() {
                        clash = Some((c.r, c.c, gap));
                    }
                }
                _ => {}
            }
        }
        if !changed {
            break;
        }
    }
    (x, clash)
}

fn fmt_mm(v: i64) -> String {
    format!("{:.1}mm", v as f64 / MM)
}

pub fn lines(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut grids = Vec::new();
    for t in &d.tables {
        let (x, clash) = xs(t);
        if let Some((r, c, gap)) = clash {
            out.push(tf(
                "어긋난 세로선",
                t,
                Some(r),
                Some(c),
                format!("표 {} 셀 {}: 셀 폭이 같은 열의 다른 줄과 {} 어긋나 세로선이 엇갈림 — 열 너비를 같게 맞추세요", t.no, cell_name(c, r), fmt_mm(gap)),
            ));
        }
        for j in 0..t.cols as usize {
            if let (Some(a), Some(b)) = (x[j], x[j + 1]) {
                let w = b - a;
                let own = t.cells.iter().any(|c| c.c as usize == j && c.cs == 1);
                if w >= mm(0.3) && w <= mm(4.0) && !own && j > 0 && j + 1 < t.cols as usize {
                    out.push(tf(
                        "어긋난 세로선",
                        t,
                        None,
                        None,
                        format!("표 {}: 세로선 두 개가 {}·{}에 있어 {}만 떨어짐 — 하나로 맞추세요", t.no, fmt_mm(a), fmt_mm(b), fmt_mm(w)),
                    ));
                    break;
                }
            }
        }
        if t.in_body && t.outer.is_none() && x.iter().all(|v| v.is_some()) {
            grids.push((t, x.iter().map(|v| v.unwrap()).collect::<Vec<i64>>()));
        }
    }
    for w in grids.windows(2) {
        let ((a, xa), (b, xb)) = (&w[0], &w[1]);
        if b.top <= a.top || !between_empty(d, a.top, b.top) {
            continue;
        }
        if (xa.last().unwrap() - xb.last().unwrap()).abs() > mm(1.0) {
            continue;
        }
        if xa.len() != xb.len() {
            continue;
        }
        let ia = &xa[1..xa.len() - 1];
        let ib = &xb[1..xb.len() - 1];
        let mut near = Vec::new();
        for &p in ia {
            if let Some(&q) = ib.iter().min_by_key(|&&q| (q - p).abs()) {
                let g = (q - p).abs();
                if g >= mm(0.3) && g <= mm(4.0) {
                    near.push(format!("{}↔{}", fmt_mm(p), fmt_mm(q)));
                }
            }
        }
        if !near.is_empty() {
            out.push(Finding {
                kind: "어긋난 세로선".into(),
                table: Some(b.no),
                text: format!(
                    "표 {}와 바로 아래 표 {}의 세로선이 조금씩 어긋남(표 왼쪽에서 {}) — 같은 자리로 맞추거나 확실히 다르게 하세요",
                    a.no,
                    b.no,
                    near.join(", ")
                ),
                ..Default::default()
            });
        }
    }
    out
}

static SIGN: std::sync::LazyLock<regex::Regex> =
    std::sync::LazyLock::new(|| regex::Regex::new(r"년\s+월|월\s+일|\d+\s*년\s+\d+\s*월|\(인\)|\(서명|서명\)|직인|귀하|귀중|(작성자|신청인|제출인|대표자|위원)\s*[:：]?").unwrap());

fn between_empty(d: &Doc, a: usize, b: usize) -> bool {
    d.paras.iter().filter(|p| p.kind == Kind::Body && p.top > a && p.top < b).all(|p| p.text.trim().is_empty())
}

pub fn blank(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    let body: Vec<_> = d.paras.iter().filter(|p| p.kind == Kind::Body).collect();
    let mut i = body.iter().position(|p| !p.text.trim().is_empty() || p.has_obj).unwrap_or(body.len());
    while i < body.len() {
        let mut j = i;
        while j < body.len() && body[j].text.trim().is_empty() && !body[j].has_obj {
            j += 1;
        }
        if j - i >= 3 {
            out.push(Finding {
                kind: "빈 문단 더미".into(),
                para: Some(body[i].top),
                text: format!("본문 문단 {}부터 빈 문단 {}개가 이어짐 — 쪽 나누기나 문단 간격으로 바꾸세요", body[i].top, j - i),
                ..Default::default()
            });
        }
        i = j.max(i + 1);
    }
    let mut sp = Vec::new();
    for p in d.paras.iter().filter(|p| p.kind == Kind::Body && !SIGN.is_match(&p.text)) {
        let cs: Vec<char> = p.text.chars().collect();
        let mut k = 0;
        while k < cs.len() {
            if matches!(cs[k], ' ' | '\u{a0}' | '\u{3000}') {
                let s = k;
                while k < cs.len() && matches!(cs[k], ' ' | '\u{a0}' | '\u{3000}') {
                    k += 1;
                }
                if k - s >= 5 && s > 0 && k < cs.len() {
                    let around: String = cs[s.saturating_sub(8)..(k + 8).min(cs.len())].iter().collect();
                    sp.push(found("공백 맞춤", p, |w| format!("{w}: 공백 {}개를 이어 써서 글을 맞춤 {} — 탭이나 표로 맞추세요", k - s, q(&around))));
                    break;
                }
            } else {
                k += 1;
            }
        }
    }
    out.extend(cap(sp, 8, "공백 맞춤"));
    out
}
