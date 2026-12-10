use crate::checks::xq::*;
use crate::model::Doc;
use serde_json::{json, Value};

#[derive(Default, Clone)]
pub struct Line {
    pub text: Vec<char>,
    pub x: f64,
    pub w: f64,
    pub top: f64,
    pub size: f64,
}

#[derive(Default, Clone)]
pub struct PageMap {
    pub lines: Vec<Line>,
    pub imgs: Vec<(f64, f64)>,
    pub rects: Vec<(f64, f64)>,
}

#[derive(Clone, Copy)]
struct Seg {
    textpos: usize,
    vertpos: f64,
    vertsize: f64,
    textheight: f64,
    baseline: f64,
    horzpos: f64,
    horzsize: f64,
}

fn segs(p: N) -> Vec<Seg> {
    let f = |s: &N, k: &str| ai(s, k, 0) as f64 / 100.0;
    kid(p, "linesegarray")
        .map(|ls| {
            kids(ls, "lineseg")
                .map(|s| Seg {
                    textpos: ai(&s, "textpos", 0).max(0) as usize,
                    vertpos: f(&s, "vertpos"),
                    vertsize: f(&s, "vertsize"),
                    textheight: f(&s, "textheight"),
                    baseline: f(&s, "baseline"),
                    horzpos: f(&s, "horzpos"),
                    horzsize: f(&s, "horzsize"),
                })
                .collect()
        })
        .unwrap_or_default()
}

fn units(p: N) -> Vec<char> {
    let mut s = Vec::new();
    for run in kids(p, "run") {
        for ch in run.children().filter(|c| c.is_element()) {
            if is(&ch, "t") {
                for t in ch.children() {
                    if t.is_text() {
                        s.extend(t.text().unwrap_or("").chars());
                    } else if t.is_element() {
                        match t.tag_name().name() {
                            "tab" if t.attribute("leader") == Some("3") => s.extend("···     ".chars()),
                            "tab" => s.extend(std::iter::repeat(' ').take(8)),
                            "lineBreak" => s.push(' '),
                            "nbSpace" | "fwSpace" => s.push(' '),
                            "hyphen" => s.push('-'),
                            _ => s.extend(std::iter::repeat(' ').take(8)),
                        }
                    }
                }
            } else if !is(&ch, "linesegarray") {
                s.extend(std::iter::repeat(' ').take(8));
            }
        }
    }
    s
}

fn ink_top(base: f64, size: f64) -> f64 {
    base - 0.8167 * size + 0.233
}

fn glyph(c: char) -> (f64, f64, f64) {
    match c {
        '■' => (0.761, 0.191, -0.048),
        '□' => (0.812, 0.161, -0.027),
        '※' => (1.0, -0.059, -0.059),
        _ => (1.0, 0.0, 0.0),
    }
}

fn wide(c: char) -> bool {
    let u = c as u32;
    (0x1100..=0x11FF).contains(&u) || (0x2E80..=0xD7FF).contains(&u) || (0xF900..=0xFAFF).contains(&u) || (0xFF00..=0xFF60).contains(&u) || (0x25A0..=0x25FF).contains(&u)
}

struct Geo {
    left: f64,
    text_w: f64,
    body_top: f64,
    body_h: f64,
}

struct Walk<'b, 'a> {
    notes: Vec<(usize, N<'b, 'a>)>,
    pages: Vec<PageMap>,
    page: usize,
    last: f64,
    started: bool,
    geo: Geo,
    xs: Vec<f64>,
    gap: f64,
    col: usize,
    top: f64,
    bot: f64,
}

fn col_xs(cp: N, text_w: f64) -> (Vec<f64>, f64) {
    let n = ai(&cp, "colCount", 1).max(1) as usize;
    let gap = ai(&cp, "sameGap", 0) as f64 / 100.0;
    let sizes: Vec<(f64, f64)> = kids(cp, "colSz").map(|c| (ai(&c, "width", 0) as f64 / 100.0, ai(&c, "gap", 0) as f64 / 100.0)).collect();
    if cp.attribute("sameSz") == Some("0") && sizes.len() == n {
        let mut x = 0.0;
        let xs = sizes.iter().map(|(w, g)| {
            let a = x;
            x += w + g;
            a
        });
        return (xs.collect(), sizes.iter().map(|s| s.1).fold(0.0, f64::max));
    }
    let cw = (text_w - gap * (n as f64 - 1.0)) / n as f64;
    ((0..n).map(|k| k as f64 * (cw + gap)).collect(), gap)
}

impl<'b, 'a> Walk<'b, 'a> {
    fn at(&mut self, i: usize) -> &mut PageMap {
        while self.pages.len() <= i {
            self.pages.push(PageMap::default());
        }
        &mut self.pages[i]
    }

    fn new_page(&mut self) {
        self.page += 1;
        self.col = 0;
        self.top = 0.0;
        self.bot = 0.0;
    }

    fn lines_of(&mut self, p: N, page: usize, x0: f64, y0: f64) {
        let u = units(p);
        let ss = segs(p);
        for (i, s) in ss.iter().enumerate() {
            let end = ss.get(i + 1).map(|n| n.textpos).unwrap_or(u.len()).min(u.len());
            let text: Vec<char> = if s.textpos < end { u[s.textpos..end].to_vec() } else { vec![] };
            let size = s.textheight;
            let top = ink_top(y0 + s.vertpos + s.baseline, size);
            self.at(page).lines.push(Line { text, x: x0 + s.horzpos, w: s.horzsize, top, size });
        }
    }

    fn body_para(&mut self, p: N<'b, 'a>) {
        let ss = segs(p);
        let mut fresh = false;
        if let Some(cp) = kids(p, "run").flat_map(|r| kids(r, "ctrl")).find_map(|c| kid(c, "colPr")) {
            let (xs, gap) = col_xs(cp, self.geo.text_w);
            if self.started && p.attribute("pageBreak") != Some("1") {
                self.top += self.bot + gap.max(self.gap) / 2.0;
                self.bot = 0.0;
                fresh = true;
            }
            self.xs = xs;
            self.gap = gap;
            self.col = 0;
        }
        let mut at = Vec::new();
        let mut xo = Vec::new();
        let mut tops = Vec::new();
        for (i, s) in ss.iter().enumerate() {
            if self.started && i == 0 && p.attribute("pageBreak") == Some("1") {
                self.new_page();
            } else if self.started && !(fresh && i == 0) && (s.vertpos < self.last + 0.01 || (i == 0 && p.attribute("columnBreak") == Some("1"))) {
                if self.col + 1 < self.xs.len() {
                    self.col += 1;
                } else {
                    self.new_page();
                }
            }
            self.started = true;
            self.last = s.vertpos;
            self.bot = self.bot.max(s.vertpos + s.vertsize);
            at.push(self.page);
            tops.push(self.top);
            xo.push(self.xs[self.col]);
        }
        let first_page = at.first().copied().unwrap_or(self.page);
        let pg = self.page;
        let u = units(p);
        let bt = self.geo.body_top;
        let left0 = self.geo.left;
        for (i, s) in ss.iter().enumerate() {
            let pg = at[i];
            let left = left0 + xo[i];
            let end = ss.get(i + 1).map(|n| n.textpos).unwrap_or(u.len()).min(u.len());
            let text: Vec<char> = if s.textpos < end { u[s.textpos..end].to_vec() } else { vec![] };
            let size = s.textheight;
            let top = ink_top(bt + tops[i] + s.vertpos + s.baseline, size);
            self.at(pg).lines.push(Line { text, x: left + s.horzpos, w: s.horzsize, top, size });
        }
        for f in p.descendants().filter(|e| is(e, "footNote")) {
            if let Some(sub) = kid(f, "subList") {
                self.notes.push((at.last().copied().unwrap_or(first_page), sub));
            }
        }
        let Some(s0) = ss.first().copied() else { return };
        let left = left0 + xo[0];
        let rt = tops[0];
        for run in kids(p, "run") {
            for obj in run.children().filter(|c| c.is_element()) {
                let name = obj.tag_name().name();
                let pos = kid(obj, "pos");
                let tac = pos.map(|q| q.attribute("treatAsChar") == Some("1")).unwrap_or(true);
                let sz = kid(obj, "sz");
                let (ow, oh) = sz.map(|z| (ai(&z, "width", 0) as f64 / 100.0, ai(&z, "height", 0) as f64 / 100.0)).unwrap_or((0.0, 0.0));
                let om = kid(obj, "outMargin");
                let omt = om.map(|m| ai(&m, "top", 0) as f64 / 100.0).unwrap_or(0.0);
                let oml = om.map(|m| ai(&m, "left", 0) as f64 / 100.0).unwrap_or(0.0);
                let horz = pos.map(|q| ai(&q, "horzOffset", 0) as f64 / 100.0).unwrap_or(0.0);
                let vert = pos.map(|q| ai(&q, "vertOffset", 0) as f64 / 100.0).unwrap_or(0.0);
                let (y_rel, x) = if tac { (rt + s0.vertpos + omt, left + s0.horzpos + oml) } else { (rt + s0.vertpos + vert + omt, left + horz + oml) };
                match name {
                    "tbl" => {
                        let endpg = self.table(obj, first_page, x, y_rel);
                        if endpg.0 > pg {
                            self.new_page();
                            self.page = endpg.0;
                            self.last = endpg.1;
                            self.bot = endpg.1;
                        }
                    }
                    "pic" | "rect" | "ellipse" | "polygon" | "container" | "ole" | "equation" => {
                        let top = bt + y_rel;
                        self.at(first_page).imgs.push((top, top + oh));
                        let _ = ow;
                    }
                    _ => {}
                }
            }
        }
    }

    fn table(&mut self, tbl: N, page: usize, x: f64, y_rel: f64) -> (usize, f64) {
        let rows: Vec<N> = kids(tbl, "tr").collect();
        let nr = rows.len();
        let cells: Vec<Cell> = rows.iter().flat_map(|tr| kids(*tr, "tc")).map(cell).collect();
        let ncol = cells.iter().map(|c| c.col + c.cspan).max().unwrap_or(0);
        let mut xs: Vec<Option<f64>> = vec![None; ncol + 1];
        xs[0] = Some(0.0);
        for _ in 0..=ncol {
            for c in &cells {
                if let (Some(a), None) = (xs[c.col], xs[c.col + c.cspan]) {
                    xs[c.col + c.cspan] = Some(a + c.w);
                }
            }
        }
        let mut heights = vec![0.0f64; nr];
        for c in cells.iter().filter(|c| c.rspan == 1 && c.row < nr) {
            heights[c.row] = heights[c.row].max(c.min_h).max(c.need);
        }
        for c in cells.iter().filter(|c| c.rspan > 1 && c.row < nr) {
            let end = (c.row + c.rspan).min(nr);
            let have: f64 = heights[c.row..end].iter().sum();
            let want = c.need.max(c.min_h);
            if want > have + 0.01 {
                heights[end - 1] += want - have;
            }
        }
        let split = tbl.attribute("pageBreak") != Some("NONE") && kid(tbl, "pos").map(|q| q.attribute("treatAsChar") != Some("1")).unwrap_or(true);
        let repeat = tbl.attribute("repeatHeader") == Some("1");
        let hdr_rows: Vec<usize> = rows
            .iter()
            .enumerate()
            .take_while(|(_, tr)| kids(**tr, "tc").all(|tc| tc.attribute("header") == Some("1")))
            .map(|(i, _)| i)
            .collect();
        let bt = self.geo.body_top;
        let limit = self.geo.body_h;
        let mut pg = page;
        let mut y = y_rel;
        for ri in 0..nr {
            if split && y + heights[ri] > limit + 0.5 && y > 0.5 {
                pg += 1;
                y = 0.0;
                if repeat && !hdr_rows.contains(&ri) {
                    for hi in &hdr_rows {
                        self.row(&cells, *hi, &heights, &xs, pg, x, bt + y);
                        y += heights[*hi];
                    }
                }
            }
            self.row(&cells, ri, &heights, &xs, pg, x, bt + y);
            y += heights[ri];
        }
        (pg, y)
    }

    fn row(&mut self, cells: &[Cell], ri: usize, heights: &[f64], xs: &[Option<f64>], page: usize, x: f64, top: f64) {
        self.at(page).rects.push((top, top + heights[ri]));
        for c in cells.iter().filter(|c| c.row == ri) {
            let ch: f64 = heights[ri..(ri + c.rspan).min(heights.len())].iter().sum();
            let room = ch - c.mt - c.mb - c.content;
            let off = match c.valign {
                1 => (room / 2.0).max(0.0),
                2 => room.max(0.0),
                _ => 0.0,
            };
            let cx = x + xs.get(c.col).copied().flatten().unwrap_or(0.0);
            for p in c.paras.clone() {
                self.lines_of(p, page, cx + c.ml, top + c.mt + off);
            }
        }
    }
}

struct Cell<'b, 'a> {
    row: usize,
    col: usize,
    rspan: usize,
    cspan: usize,
    w: f64,
    min_h: f64,
    need: f64,
    content: f64,
    ml: f64,
    mt: f64,
    mb: f64,
    valign: u8,
    paras: Vec<N<'b, 'a>>,
}

fn cell<'b, 'a>(tc: N<'b, 'a>) -> Cell<'b, 'a> {
    let g = |n: &str, k: &str, d: i64| kid(tc, if n == "a" { "cellAddr" } else if n == "s" { "cellSpan" } else if n == "z" { "cellSz" } else { "cellMargin" }).map(|e| ai(&e, k, d)).unwrap_or(d);
    let sub = kid(tc, "subList");
    let paras: Vec<N> = sub.map(|s| kids(s, "p").collect()).unwrap_or_default();
    let content = paras.iter().flat_map(|p| segs(*p)).map(|s| s.vertpos + s.vertsize).fold(0.0, f64::max);
    let (mt, mb) = (g("m", "top", 0) as f64 / 100.0, g("m", "bottom", 0) as f64 / 100.0);
    Cell {
        row: g("a", "rowAddr", 0).max(0) as usize,
        col: g("a", "colAddr", 0).max(0) as usize,
        rspan: g("s", "rowSpan", 1).max(1) as usize,
        cspan: g("s", "colSpan", 1).max(1) as usize,
        w: g("z", "width", 0) as f64 / 100.0,
        min_h: g("z", "height", 0) as f64 / 100.0,
        need: content + mt + mb,
        content,
        ml: g("m", "left", 0) as f64 / 100.0,
        mt,
        mb,
        valign: match sub.and_then(|s| s.attribute("vertAlign")) {
            Some("CENTER") => 1,
            Some("BOTTOM") => 2,
            _ => 0,
        },
        paras,
    }
}

pub fn build(d: &Doc) -> Option<Vec<PageMap>> {
    let x = Hx::new(d)?;
    let pp = x.page_pr()?;
    let m = kid(pp, "margin")?;
    let (mut w, mut h) = (ai(&pp, "width", 0) as f64 / 100.0, ai(&pp, "height", 0) as f64 / 100.0);
    if pp.attribute("landscape") == Some("NARROWLY") {
        std::mem::swap(&mut w, &mut h);
    }
    let g = |k: &str| ai(&m, k, 0) as f64 / 100.0;
    let geo = Geo { left: g("left") + g("gutter"), text_w: w - g("left") - g("right") - g("gutter"), body_top: g("top") + g("header"), body_h: h - g("top") - g("header") - g("bottom") - g("footer") };
    let between = pp.parent().and_then(|sp| kid(sp, "footNotePr")).and_then(|f| kid(f, "noteSpacing")).map(|n| ai(&n, "betweenNotes", 0) as f64 / 100.0).unwrap_or(0.0);
    let bottom = geo.body_top + geo.body_h;
    let mut wk = Walk { notes: vec![], pages: vec![], page: 0, last: 0.0, started: false, geo, xs: vec![0.0], gap: 0.0, col: 0, top: 0.0, bot: 0.0 };
    for p in x.body() {
        wk.body_para(p);
    }
    let notes = std::mem::take(&mut wk.notes);
    let mut pages: Vec<usize> = notes.iter().map(|n| n.0).collect();
    pages.dedup();
    for pg in pages {
        let here: Vec<(Vec<N>, f64)> = notes
            .iter()
            .filter(|n| n.0 == pg)
            .map(|n| {
                let ps: Vec<N> = kids(n.1, "p").collect();
                let h = ps.iter().flat_map(|p| segs(*p)).map(|s| s.vertpos + s.vertsize).fold(0.0, f64::max);
                (ps, h)
            })
            .collect();
        let total: f64 = here.iter().map(|n| n.1).sum::<f64>() + between * here.len().saturating_sub(1) as f64;
        let mut y = bottom - total;
        let left = wk.geo.left;
        for (ps, h) in here {
            for p in ps {
                wk.lines_of(p, pg, left, y);
            }
            y += h + between;
        }
    }
    Some(wk.pages)
}

pub fn layout(d: &Doc, n: Option<usize>) -> Option<Value> {
    let x = Hx::new(d)?;
    let pp = x.page_pr()?;
    let (mut w, mut h) = (ai(&pp, "width", 0) as f64 / 100.0, ai(&pp, "height", 0) as f64 / 100.0);
    if pp.attribute("landscape") == Some("NARROWLY") {
        std::mem::swap(&mut w, &mut h);
    }
    let mut pages = build(d)?;
    if let Some(n) = n {
        while pages.len() < n {
            pages.push(PageMap::default());
        }
    }
    let out: Vec<Value> = pages
        .iter()
        .map(|pg| {
            let mut chars = Vec::new();
            for ln in &pg.lines {
                let est: f64 = ln.text.iter().map(|c| if wide(*c) { 1.0 } else { 0.5 }).sum::<f64>() * ln.size;
                let k = if est > ln.w && ln.w > 0.0 { ln.w / est } else { 1.0 };
                let mut cx = ln.x;
                for c in &ln.text {
                    let cw = if wide(*c) { 1.0 } else { 0.5 } * ln.size * k;
                    if !c.is_whitespace() && *c != OBJ {
                        let (k, dt, db) = glyph(*c);
                        chars.push(json!([c.to_string(), cx, cx + cw, ln.top + dt * ln.size, ln.top + ln.size * (1.0 + db), ln.size * k]));
                    }
                    cx += cw;
                }
            }
            json!({
                "w": w, "h": h,
                "chars": chars,
                "imgs": pg.imgs.iter().map(|(a, b)| json!([a, b])).collect::<Vec<_>>(),
                "rects": pg.rects.iter().map(|(a, b)| json!([a, b, b - a])).collect::<Vec<_>>(),
            })
        })
        .collect();
    Some(json!({"단위": "pt", "pages": out}))
}

pub fn compare(d: &Doc, pdf: &Value) -> Value {
    use crate::checks::pages::{laid, parse_layout};
    let Some(x) = Hx::new(d) else { return json!({"오류": "문서를 읽지 못함"}) };
    let n = pdf.get("pages").and_then(|p| p.as_array()).map(|a| a.len());
    let Some(mine) = layout(d, n) else { return json!({"오류": "쪽 지도를 만들지 못함"}) };
    let (a, b) = (laid(&x, &parse_layout(pdf)), laid(&x, &parse_layout(&mine)));
    let heads = |l: &crate::checks::pages::Laid| -> Vec<(usize, String)> {
        let mut v = Vec::new();
        for (i, (t, h)) in l.texts.iter().zip(&l.heads).enumerate() {
            for (s, hh) in t.iter().zip(h) {
                if *hh {
                    v.push((i + 1, norm(s)));
                }
            }
        }
        v
    };
    let (ha, hb) = (heads(&a), heads(&b));
    let head_bad: Vec<_> = ha.iter().filter(|h| !hb.contains(h)).chain(hb.iter().filter(|h| !ha.contains(h))).map(|(p, t)| format!("{p}:{}", take(t, 20))).collect();
    let mut rows = 0;
    let mut row_bad = Vec::new();
    for (k, ra) in &a.rowpages {
        let rb = b.rowpages.get(k).cloned().unwrap_or_default();
        for (i, p) in ra.iter().enumerate() {
            rows += 1;
            if rb.get(i).copied().flatten() != *p {
                row_bad.push(format!("표{k} 행{i}: pdf {:?} hwpx {:?}", p, rb.get(i).copied().flatten()));
            }
        }
    }
    let np = a.texts.len().max(b.texts.len());
    let mut last_bad = Vec::new();
    let mut ink = 0.0f64;
    for i in 0..np {
        let la = a.texts.get(i).and_then(|t| t.last()).map(|s| norm(s)).unwrap_or_default();
        let lb = b.texts.get(i).and_then(|t| t.last()).map(|s| norm(s)).unwrap_or_default();
        if la != lb {
            last_bad.push(format!("{}쪽 pdf「{}」 hwpx「{}」", i + 1, take(&la, 24), take(&lb, 24)));
        }
        if let (Some(ia), Some(ib)) = (a.ink.get(i), b.ink.get(i)) {
            ink = ink.max((ia - ib).abs() * 25.4 / 72.0);
        }
    }
    let lines_bad: Vec<String> = (0..np)
        .filter(|i| a.texts.get(*i).map(|t| t.len()) != b.texts.get(*i).map(|t| t.len()))
        .map(|i| format!("{}쪽 줄 수 pdf {} hwpx {}", i + 1, a.texts.get(i).map(|t| t.len()).unwrap_or(0), b.texts.get(i).map(|t| t.len()).unwrap_or(0)))
        .collect();
    json!({
        "쪽": [a.texts.len(), b.texts.len()],
        "제목": ha.len(), "제목 다름": head_bad,
        "행": rows, "행 다름": row_bad,
        "끝 줄 다름": last_bad,
        "줄 수 다름": lines_bad,
        "잉크 차 mm": (ink * 10.0).round() / 10.0,
        "잉크": a.ink.iter().zip(&b.ink).map(|(p, q)| format!("{:.1}/{:.1}", p, q)).collect::<Vec<_>>(),
    })
}
