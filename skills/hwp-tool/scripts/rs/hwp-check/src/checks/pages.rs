use super::form::fnd;
use super::xq::*;
use super::{Finding, Level, Opts};
use crate::model::Doc;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};

pub struct Ch {
    t: String,
    x0: f64,
    x1: f64,
    top: f64,
    bottom: f64,
    size: f64,
}

pub struct Page {
    w: f64,
    h: f64,
    chars: Vec<Ch>,
    imgs: Vec<Vec<f64>>,
    rects: Vec<Vec<f64>>,
}

fn nums(v: &serde_json::Value) -> Vec<Vec<f64>> {
    v.as_array().map(|a| a.iter().filter_map(|r| r.as_array().map(|r| r.iter().filter_map(|x| x.as_f64()).collect())).collect()).unwrap_or_default()
}

pub fn parse_layout(v: &serde_json::Value) -> Vec<Page> {
    let f = |x: &serde_json::Value, k: &str| x.get(k).and_then(|v| v.as_f64()).unwrap_or(0.0);
    let none = serde_json::Value::Null;
    v.get("pages")
        .and_then(|p| p.as_array())
        .map(|ps| {
            ps.iter()
                .map(|p| Page {
                    w: f(p, "w"),
                    h: f(p, "h"),
                    imgs: nums(p.get("imgs").unwrap_or(&none)),
                    rects: nums(p.get("rects").unwrap_or(&none)),
                    chars: p
                        .get("chars")
                        .and_then(|c| c.as_array())
                        .map(|cs| {
                            cs.iter()
                                .filter_map(|c| {
                                    let a = c.as_array()?;
                                    Some(Ch {
                                        t: a.first()?.as_str()?.to_string(),
                                        x0: a.get(1)?.as_f64()?,
                                        x1: a.get(2)?.as_f64()?,
                                        top: a.get(3)?.as_f64()?,
                                        bottom: a.get(4)?.as_f64()?,
                                        size: a.get(5)?.as_f64()?,
                                    })
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default()
}

pub struct Laid {
    pub texts: Vec<Vec<String>>,
    pub heads: Vec<Vec<bool>>,
    pub over: Vec<(usize, String)>,
    pub ink: Vec<f64>,
    pub geo: (f64, f64),
    pub rowpages: HashMap<usize, Vec<Option<usize>>>,
}

pub fn laid(x: &Hx, pages: &[Page]) -> Laid {
    let (left, right) = (x.margin("left"), x.margin("right"));
    let mut sizes: Vec<(i64, usize)> = Vec::new();
    let mut texts = Vec::new();
    let mut maxs = Vec::new();
    let mut over = Vec::new();
    let mut inks = Vec::new();
    let mut geos = Vec::new();
    for pg in pages {
        let top = x.margin("top") + x.margin("header") - 4.0;
        let bot = pg.h - x.margin("bottom") - x.margin("footer") + 4.0;
        geos.push((top, bot));
        let chars: Vec<&Ch> = pg.chars.iter().filter(|c| !strip(&c.t).is_empty() && top <= c.top && c.top <= bot).collect();
        let mut ink = chars.iter().map(|c| c.bottom).fold(f64::NEG_INFINITY, f64::max);
        if chars.is_empty() {
            ink = top;
        }
        for im in &pg.imgs {
            if im.len() >= 2 && im[0] >= top - 2.0 && im[1] <= bot + 6.0 {
                ink = ink.max(im[1]);
            }
        }
        for ob in &pg.rects {
            if ob.len() >= 3 && ob[0] >= top - 2.0 && ob[1] <= bot + 6.0 && ob[2] < 0.9 * (bot - top) {
                ink = ink.max(ob[1]);
            }
        }
        inks.push(ink);
        let mut lines: BTreeMap<i64, Vec<&Ch>> = BTreeMap::new();
        for ch in chars.iter().copied() {
            lines.entry(round_half_even(ch.top / 3.0)).or_default().push(ch);
            let s = round_half_even(ch.size);
            match sizes.iter_mut().find(|(k, _)| *k == s) {
                Some(e) => e.1 += 1,
                None => sizes.push((s, 1)),
            }
        }
        let ov: Vec<&&Ch> = chars.iter().filter(|c| c.x1 > pg.w - right + 6.0 || c.x0 < left - 6.0).collect();
        over.push((ov.len(), ov.iter().take(20).map(|c| c.t.as_str()).collect::<String>()));
        let mut t = Vec::new();
        let mut m = Vec::new();
        for ln in lines.values() {
            let mut s: Vec<&&Ch> = ln.iter().collect();
            s.sort_by(|a, b| a.x0.partial_cmp(&b.x0).unwrap_or(std::cmp::Ordering::Equal));
            t.push(s.iter().map(|c| c.t.as_str()).collect::<String>());
            m.push(ln.iter().map(|c| c.size).fold(f64::NEG_INFINITY, f64::max));
        }
        texts.push(t);
        maxs.push(m);
    }
    let mut body = 10;
    let mut best = 0;
    for (k, n) in &sizes {
        if *n > best {
            best = *n;
            body = *k;
        }
    }
    let heading = ((body + 1).max(12)) as f64;
    let heads = maxs.iter().map(|m| m.iter().map(|s| *s >= heading - 0.2).collect()).collect();
    let rowpages = locate_rows(x, &texts);
    Laid {
        texts,
        heads,
        over,
        ink: inks,
        geo: geos.first().copied().unwrap_or((0.0, 1.0)),
        rowpages,
    }
}

fn locate_rows(x: &Hx, texts: &[Vec<String>]) -> HashMap<usize, Vec<Option<usize>>> {
    let streams: Vec<String> = texts.iter().map(|pg| pg.iter().map(|t| norm(t)).collect()).collect();
    let mut out = HashMap::new();
    let (mut pg, mut off) = (0usize, 0usize);
    for (ki, tbl) in x.tables().into_iter().enumerate() {
        if is_nested(tbl) {
            continue;
        }
        let mut rows: Vec<Option<usize>> = Vec::new();
        for (ri, tr) in kids(tbl, "tr").enumerate() {
            let mut key_ = String::new();
            for tc in kids(tr, "tc").take(3) {
                let t = norm(&cell_text(tc));
                if !t.is_empty() {
                    key_ = take(&t, 3);
                    break;
                }
            }
            let mut found = None;
            if clen(&key_) >= 2 {
                let span = if ri == 0 { 4 } else { 2 };
                for q in pg..streams.len().min(pg + span) {
                    let from = if q == pg { off } else { 0 };
                    if from <= streams[q].len() {
                        if let Some(i) = streams[q][from..].find(&key_) {
                            found = Some((q, from + i + key_.len()));
                            break;
                        }
                    }
                }
            }
            match found {
                Some((q, o)) => {
                    pg = q;
                    off = o;
                    rows.push(Some(pg + 1));
                }
                None => rows.push(None),
            }
        }
        if let Some(mut cur) = rows.iter().flatten().next().copied() {
            for r in rows.iter_mut() {
                match r {
                    Some(p) => cur = *p,
                    None => *r = Some(cur),
                }
            }
        }
        out.insert(ki + 1, rows);
    }
    out
}

fn layout_of<'a>(d: &'a Doc, o: &Opts) -> Option<(Hx<'a>, Vec<Page>)> {
    let v = o.layout.as_ref()?;
    Some((Hx::new(d)?, parse_layout(v)))
}

fn page_list(l: &Laid) -> (Vec<Finding>, HashSet<usize>) {
    let mut out = Vec::new();
    let mut flagged = HashSet::new();
    let n = l.texts.len();
    for i in 0..n {
        let (texts, heads) = (&l.texts[i], &l.heads[i]);
        let pno = i + 1;
        let f = |kind: &str, text: String| {
            let mut x = fnd(kind, Level::Error, text);
            x.page = Some(pno as u32);
            x
        };
        if texts.is_empty() {
            out.push(f("빈 쪽", "본문에 글이 없는 쪽".into()));
        } else if heads.iter().all(|h| *h) {
            out.push(f("제목만 있는 쪽", take(&texts.join(" / "), 60)));
        } else if pno < n && *heads.last().unwrap() {
            flagged.insert(pno);
            out.push(f("쪽 끝 제목", format!("'{}'가 쪽 끝에 홀로 남고 내용은 다음 쪽", take(texts.last().unwrap(), 40))));
        }
        if l.over[i].0 > 0 {
            out.push(f("여백 밖 글", format!("본문 여백 밖으로 나간 글 {}자: {}", l.over[i].0, l.over[i].1)));
        }
    }
    (out, flagged)
}

pub fn pages(d: &Doc, o: &Opts) -> Vec<Finding> {
    let Some((x, pg)) = layout_of(d, o) else { return vec![] };
    page_list(&laid(&x, &pg)).0
}

fn para_info(n: N) -> (String, bool) {
    let mut t = strip(&para_text(n).replace(OBJ, "")).to_string();
    let mut one = false;
    if let Some(tb) = path(n, &["run", "tbl"]) {
        one = kids(tb, "tr").count() == 1;
        if t.is_empty() {
            t = strip(&tb.descendants().filter(|c| is(c, "tc")).map(cell_text).collect::<String>()).to_string();
        }
    }
    (t, one)
}

fn sib_texts<'b, 'a>(p: N<'b, 'a>, limit: usize, back: bool) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut n = if back { p.prev_sibling_element() } else { p.next_sibling_element() };
    while let Some(m) = n {
        if out.len() >= limit {
            break;
        }
        if is(&m, "p") {
            let (t, one) = para_info(m);
            if !t.is_empty() {
                out.push((t, one));
            }
        }
        n = if back { m.prev_sibling_element() } else { m.next_sibling_element() };
    }
    out
}

fn owner_top<'b, 'a>(el: N<'b, 'a>) -> Option<N<'b, 'a>> {
    let p = el.ancestors().skip(1).find(|a| is(a, "p"))?;
    if p.ancestors().skip(1).any(|a| is(&a, "tc")) {
        return None;
    }
    Some(p)
}

fn heading_like(t: &str, one: bool) -> bool {
    let s = strip(t);
    if clen(s) > 60 {
        return false;
    }
    let head = Regex::new(r"^([■□◆◇▣▶●○▪]|\[.{1,40}\]$|\d{1,2}[.)]\s|[가-하][.)]\s)").unwrap();
    if one || head.is_match(s) {
        return true;
    }
    clen(s) <= 30 && !Regex::new(r"(다|요|음|함)[.)]?$").unwrap().is_match(s)
}

pub fn table_pages(d: &Doc, o: &Opts) -> Vec<Finding> {
    let Some((x, pg)) = layout_of(d, o) else { return vec![] };
    let l = laid(&x, &pg);
    let (_, mut flagged) = page_list(&l);
    let note = Regex::new(r"^(주\s*[:：]|\*|＊|※|자료\s*[:：]|출처\s*[:：]|비고\s*[:：]|\[주\]|주\d?\))").unwrap();
    let fig = Regex::new(r"^\s*[<〈\[]?\s*그림").unwrap();
    let texts = &l.texts;
    let npg = texts.len();
    let (top, bot) = l.geo;
    let toc: HashSet<usize> = (0..npg)
        .filter(|i| {
            let titled = texts[*i].iter().find(|t| !t.trim().is_empty()).map(|t| t.split_whitespace().collect::<String>() == "차례").unwrap_or(false);
            let led = texts[*i].iter().filter(|t| t.contains("···") || t.contains(".....") || t.contains("-----")).count() >= 3;
            titled || led
        })
        .collect();
    let last_lines: Vec<String> = (0..npg)
        .map(|i| if toc.contains(&i) { String::new() } else { norm(&texts[i][texts[i].len().saturating_sub(5)..].concat()) })
        .collect();
    let first_line: Vec<String> = (0..npg).map(|i| texts[i].first().cloned().unwrap_or_default()).collect();
    let mut out = Vec::new();
    for (ki, tbl) in x.tables().into_iter().enumerate() {
        let k = ki + 1;
        if is_nested(tbl) {
            continue;
        }
        let nrows = kids(tbl, "tr").count();
        let Some(rp) = l.rowpages.get(&k) else { continue };
        if nrows < 2 || rp.is_empty() || rp.len() != nrows {
            continue;
        }
        let cells = cells_of(tbl);
        let title = title_of(&cells);
        let mut byrow: HashMap<i64, Vec<bool>> = HashMap::new();
        for c in &cells {
            byrow.entry(c.r).or_default().push(c.header);
        }
        let hdr: HashSet<i64> = byrow.iter().filter(|(_, v)| v.iter().all(|h| *h)).map(|(r, _)| *r).collect();
        let body: Vec<usize> = (0..nrows).filter(|i| !hdr.contains(&(*i as i64))).collect();
        let pages: Vec<usize> = body.iter().filter_map(|i| rp[*i]).collect();
        if pages.is_empty() {
            continue;
        }
        let (p1, p2) = (*pages.iter().min().unwrap(), *pages.iter().max().unwrap());
        let para = owner_top(tbl);
        if p2 > p1 {
            let a = body.iter().filter(|i| rp[**i] == Some(p1)).count();
            let b = body.iter().filter(|i| rp[**i] == Some(p2)).count();
            if a.min(b) <= 2 {
                let mut f = fnd(
                    "표 쪽 걸침",
                    Level::Warn,
                    format!("표 {k}({title}): {p1}쪽에 {a}줄, {p2}쪽에 {b}줄만 걸쳐 표가 쪼개짐 — 표 앞에 쪽 나누기를 넣거나 앞 문단을 줄여 한 쪽에 모으세요"),
                );
                f.page = Some(p1 as u32);
                f.table = Some(k);
                f.row = Some(body[0] as u32);
                out.push(f);
            }
        }
        let first_pg = rp[body[0]].unwrap_or(p1);
        if let Some(para) = para {
            if first_pg > 1 {
                for (t, one) in sib_texts(para, 2, true) {
                    if fig.is_match(&t) {
                        break;
                    }
                    if !heading_like(&t, one) {
                        continue;
                    }
                    let key_ = take(&norm(&t), 8);
                    if clen(&key_) >= 3 && last_lines[first_pg - 2].contains(&key_) && !flagged.contains(&(first_pg - 1)) {
                        let mut f = fnd(
                            "쪽 끝 표 제목",
                            Level::Error,
                            format!(
                                "표 {k}({title})의 제목 「{}」이 {}쪽 끝에 홀로 남고 표는 {first_pg}쪽에서 시작 — 제목과 표를 같은 쪽에 두세요(쪽 나누기를 제목 앞으로)",
                                take(&t, 30),
                                first_pg - 1
                            ),
                        );
                        f.page = Some((first_pg - 1) as u32);
                        f.table = Some(k);
                        f.row = Some(body[0] as u32);
                        out.push(f);
                        flagged.insert(first_pg - 1);
                    }
                    break;
                }
            }
        }
        let last_pg = body.iter().filter_map(|i| rp[*i]).max().unwrap_or(p2);
        if let Some(para) = para {
            if last_pg < npg {
                let nx = sib_texts(para, 2, false);
                let fl = strip(&first_line[last_pg]).to_string();
                if let Some((n0, _)) = nx.first() {
                    if note.is_match(n0) && note.is_match(&fl) && take(&norm(&fl), 10) == take(&norm(n0), 10) {
                        let mut f = fnd(
                            "표 주석 분리",
                            Level::Warn,
                            format!(
                                "{}쪽 맨 위: 표 {k}({title})의 주석 「{}…」이 표가 있는 {last_pg}쪽에서 떨어져 나옴 — 표 마지막 줄과 주석을 같은 쪽에 두세요",
                                last_pg + 1,
                                take(n0, 24)
                            ),
                        );
                        f.page = Some((last_pg + 1) as u32);
                        f.table = Some(k);
                        f.row = Some((nrows - 1) as u32);
                        out.push(f);
                    }
                }
            }
        }
    }
    let h = bot - top;
    for i in 0..npg.saturating_sub(1) {
        if h <= 0.0 || texts[i].is_empty() || toc.contains(&i) {
            continue;
        }
        let empty = 1.0 - (l.ink[i] - top) / h;
        if empty >= 1.0 / 3.0 {
            let nxt = take(strip(&first_line[i + 1]), 20);
            let mut f = fnd(
                "쪽 아래 빈 곳",
                Level::Warn,
                format!("쪽 아래 {:.0}%가 빔 — 다음 쪽 첫 줄 「{nxt}」(표·그림·쪽 나누기가 통째로 넘어갔는지 확인)", empty * 100.0),
            );
            f.page = Some((i + 1) as u32);
            out.push(f);
        }
    }
    out
}

struct Seg {
    textpos: i64,
}

fn word_breaks(text: &[char], starts: &[i64]) -> Vec<(bool, usize, usize, usize, usize)> {
    let ws = |c: char| c.is_whitespace();
    let s: String = text.iter().collect();
    let mut blanks = Vec::new();
    for m in Regex::new(r"\(\s*\)").unwrap().find_iter(&s) {
        blanks.push((s[..m.start()].chars().count(), s[..m.end()].chars().count()));
    }
    let n = text.len();
    let mut out: Vec<(bool, usize, usize, usize, usize)> = Vec::new();
    for i in 1..starts.len() {
        let pos = starts[i];
        if !(0 < pos && (pos as usize) < n) {
            continue;
        }
        let pos = pos as usize;
        if let Some(&(b0, b1)) = blanks.iter().find(|(b0, b1)| *b0 < pos && pos < *b1) {
            let (mut a, mut b) = (b0, b1);
            while (a as i64) > starts[i - 1] && !ws(text[a - 1]) {
                a -= 1;
            }
            while b < n && !ws(text[b]) {
                b += 1;
            }
            out.push((true, i, pos, a, b));
            continue;
        }
        if !ws(text[pos - 1]) && !ws(text[pos]) {
            let (mut a, mut b) = (pos, pos);
            while (a as i64) > starts[i - 1] && !ws(text[a - 1]) {
                a -= 1;
            }
            while b < n && !ws(text[b]) {
                b += 1;
            }
            for &(b0, b1) in &blanks {
                if b0 < a && a <= b1 {
                    a = b0;
                    while (a as i64) > starts[i - 1] && !ws(text[a - 1]) {
                        a -= 1;
                    }
                }
                if b0 <= b && b < b1 {
                    b = b1;
                }
            }
            out.push((true, i, pos, a, b));
        }
    }
    if starts.len() >= 2 && 0 < *starts.last().unwrap() && (*starts.last().unwrap() as usize) < n {
        let st = *starts.last().unwrap() as usize;
        let last: String = text[st..].iter().collect();
        let ll = clen(strip(&last));
        if 0 < ll && ll <= 2 && !out.iter().any(|x| x.1 == starts.len() - 1) {
            out.push((false, starts.len() - 1, st, st, n));
        }
    }
    out
}

pub fn word_cut(d: &Doc, o: &Opts) -> Vec<Finding> {
    let Some((x, pg)) = layout_of(d, o) else { return vec![] };
    let warn = |t: &str| vec![fnd("검수 못 함", Level::Warn, t.into())];
    let d2 = match o.relaid.as_deref().and_then(|p| Doc::open(p).ok()) {
        Some(d2) => d2,
        None => return warn("한컴이 줄 나눔 정보를 저장하지 못해 낱말 잘림 검사를 건너뜀"),
    };
    let Some(x2) = Hx::new(&d2) else { return warn("한컴이 줄 나눔 정보를 저장하지 못해 낱말 잘림 검사를 건너뜀") };
    if x2.tables().len() != x.tables().len() {
        return warn("한컴이 다시 저장한 문서의 표 수가 달라 낱말 잘림 검사를 건너뜀");
    }
    let l = laid(&x, &pg);
    let level = if o.cut_error { Level::Error } else { Level::Warn };
    let tindex = x2.tindex();
    let wrapped = |p: N| -> bool {
        x2.para_pr(p.attribute("paraPrIDRef"))
            .and_then(|pr| kid(pr, "breakSetting"))
            .map(|bs| bs.attribute("breakNonLatinWord") == Some("BREAK_WORD"))
            .unwrap_or(false)
    };
    struct G<'b, 'a> {
        k: Option<usize>,
        c: i64,
        w: String,
        rows: Vec<i64>,
        tbl: Option<N<'b, 'a>>,
        p: String,
    }
    let mut groups: Vec<G> = Vec::new();
    for p in x2.all_paras() {
        let Some(t) = plain_text(p) else { continue };
        if t.is_empty() {
            continue;
        }
        let mut segs: Vec<Seg> = kid(p, "linesegarray").map(|ls| kids(ls, "lineseg").map(|s| Seg { textpos: ai(&s, "textpos", 0) }).collect()).unwrap_or_default();
        if segs.len() < 2 {
            continue;
        }
        segs.sort_by_key(|s| s.textpos);
        let starts: Vec<i64> = segs.iter().map(|s| s.textpos).collect();
        let tc: Vec<char> = t.chars().collect();
        let ww = wrapped(p);
        let iss: Vec<_> = word_breaks(&tc, &starts)
            .into_iter()
            .filter(|x| x.0)
            .filter(|x| !matches!(tc[x.2 - 1], ',' | 'ㆍ' | '·'))
            .collect();
        if iss.is_empty() {
            continue;
        }
        let word = |x: &(bool, usize, usize, usize, usize)| -> String {
            let a: String = tc[x.3..x.2].iter().collect();
            let b: String = tc[x.2..x.4].iter().collect();
            format!("{a}/{b}")
        };
        match tc_of(p) {
            None => {
                if ww {
                    for it in &iss {
                        let w = word(it);
                        if !groups.iter().any(|g| g.k.is_none() && g.c == 0 && g.w == w) {
                            groups.push(G { k: None, c: 0, w, rows: vec![], tbl: None, p: take(&t, 12) });
                        }
                    }
                }
            }
            Some(cell) => {
                let tbl = tbl_of_tc(cell);
                let (r, c) = addr(cell);
                let k = tbl.and_then(|t| tindex.get(&key(&t)).copied());
                for it in &iss {
                    let w = word(it);
                    let i = match groups.iter().position(|g| g.k == k && g.c == c && g.w == w) {
                        Some(i) => i,
                        None => {
                            groups.push(G { k, c, w, rows: vec![], tbl, p: String::new() });
                            groups.len() - 1
                        }
                    };
                    if !groups[i].rows.contains(&r) {
                        groups[i].rows.push(r);
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    let mut titles: HashMap<usize, String> = HashMap::new();
    for g in groups.iter().take(100) {
        let Some(k) = g.k else {
            out.push(fnd("낱말 잘림", Level::Warn, format!("본문 「{}…」: 낱말이 줄 끝에서 잘림 「{}」", g.p, g.w)));
            continue;
        };
        let title = titles.entry(k).or_insert_with(|| g.tbl.map(|t| title_of(&cells_of(t))).unwrap_or_default()).clone();
        let mut rows = g.rows.clone();
        rows.sort();
        let empty = vec![];
        let rp = l.rowpages.get(&k).unwrap_or(&empty);
        let page = rows.first().and_then(|r| rp.get(*r as usize).copied().flatten());
        let mut rtxt = rows.iter().take(6).map(|r| (r + 1).to_string()).collect::<Vec<_>>().join("·");
        if rows.len() > 6 {
            rtxt += &format!(" 외 {}줄", rows.len() - 6);
        }
        let mut f = fnd(
            "낱말 잘림",
            level,
            format!("표 {k}({title}) 줄 {rtxt} 열 {}: 낱말이 줄 끝에서 잘림 「{}」 — 열 너비를 넓히거나 글자 수를 줄이세요", g.c + 1, g.w),
        );
        f.table = Some(k);
        f.row = rows.first().map(|r| *r as u32);
        f.page = page.map(|p| p as u32);
        out.push(f);
    }
    if groups.len() > 100 {
        out.push(fnd("낱말 잘림", Level::Warn, format!("잘린 낱말이 {}곳 더 있음", groups.len() - 100)));
    }
    out
}

pub fn rowpages(d: &Doc, o: &Opts) -> Option<HashMap<usize, Vec<Option<usize>>>> {
    let (x, pg) = layout_of(d, o)?;
    Some(laid(&x, &pg).rowpages)
}
