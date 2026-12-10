use ab_glyph::{Font, FontVec, GlyphId, OutlineCurve};
use std::path::PathBuf;
use tiny_skia::{
    Color, FillRule, LineCap, LineJoin, Mask, Paint, PathBuilder, Pixmap, Rect, Stroke, StrokeDash, Transform,
};

const DPI: f64 = 200.0;
const BASE: &str = "#C00000";
const INK: &str = "#333333";
const FONT_FILES: [&str; 4] = ["malgun.ttf", "NanumGothic.ttf", "gulim.ttc", "batang.ttc"];

pub struct Chart {
    pub path: PathBuf,
    pub caption: String,
    pub width_mm: f64,
}

struct Spec {
    line: bool,
    title: String,
    x: Option<Vec<String>>,
    series: Vec<(String, Vec<f64>)>,
    xlabel: String,
    ylabel: String,
    lines: Vec<(String, String)>,
    width_mm: f64,
    height_mm: f64,
    labels: bool,
}

fn pt(v: f64) -> f64 {
    v * DPI / 72.0
}

fn tilde(s: &str) -> String {
    let parts: Vec<&str> = s.split('~').collect();
    let n = parts.len();
    parts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let p = if i > 0 { p.trim_start() } else { p };
            if i + 1 < n { p.trim_end() } else { p }
        })
        .collect::<Vec<_>>()
        .join("~")
}

fn number(t: &str) -> Result<f64, String> {
    t.replace(',', "").trim().parse::<f64>().map_err(|_| format!("차트 값을 숫자로 읽지 못했습니다: {t}"))
}

fn strip_remark(v: &str) -> &str {
    let t = v.trim_end();
    if t.ends_with(')') || t.ends_with('）') {
        if let Some(i) = t.rfind(['(', '（']) {
            return t[..i].trim_end();
        }
    }
    t
}

fn thousands(t: &str) -> bool {
    let t = t.strip_prefix(['-', '+']).unwrap_or(t);
    let int = t.split('.').next().unwrap_or("");
    let mut groups = int.split(',');
    let head = groups.next().unwrap_or("");
    (1..=3).contains(&head.len())
        && head.bytes().all(|b| b.is_ascii_digit())
        && groups.all(|g| g.len() == 3 && g.bytes().all(|b| b.is_ascii_digit()))
}

fn values(v: &str, n: Option<usize>) -> Result<Vec<f64>, String> {
    let v = strip_remark(v);
    let toks: Vec<&str> = if v.contains(';') {
        v.split(';').map(str::trim).filter(|t| !t.is_empty()).collect()
    } else {
        v.split(char::is_whitespace).map(|t| t.trim_end_matches(',')).filter(|t| !t.is_empty()).collect()
    };
    let split: Vec<&str> = toks.iter().flat_map(|t| t.split(',')).map(str::trim).filter(|t| !t.is_empty()).collect();
    let grouped = toks.iter().filter(|t| t.contains(',')).all(|t| thousands(t));
    let use_split = !grouped || n.map_or(false, |n| toks.len() != n && split.len() == n);
    (if use_split { split } else { toks }).into_iter().map(number).collect()
}

fn parse(spec: &str) -> Result<Spec, String> {
    let mut c = Spec {
        line: false,
        title: String::new(),
        x: None,
        series: vec![],
        xlabel: String::new(),
        ylabel: String::new(),
        lines: vec![],
        width_mm: 150.0,
        height_mm: 60.0,
        labels: true,
    };
    let mut raw_series = vec![];
    for raw in spec.lines() {
        let Some((k, v)) = raw.split_once(':') else { continue };
        let (k, v) = (k.trim().to_lowercase(), v.trim());
        match k.as_str() {
            "type" | "종류" => c.line = matches!(strip_remark(v), "꺾은선" | "line"),
            "title" | "제목" => c.title = v.to_string(),
            "x" | "가로" => c.x = Some(v.split(',').map(|t| tilde(t.trim())).collect()),
            "y" | "세로" | "값" => {
                let v = strip_remark(v);
                let (name, vals) = v.split_once('=').unwrap_or(("", v));
                raw_series.push((name.trim().to_string(), vals.trim().to_string()));
            }
            "xlabel" | "가로이름" => c.xlabel = v.to_string(),
            "ylabel" | "세로이름" => c.ylabel = v.to_string(),
            "line" | "기준선" => {
                let (at, label) = v.split_once('|').unwrap_or((v, ""));
                c.lines.push((tilde(at.trim()), label.trim().to_string()));
            }
            "width_mm" | "폭" => c.width_mm = number(v)?,
            "height_mm" | "높이" => c.height_mm = number(v)?,
            "labels" | "값표시" => c.labels = !["no", "false", "0", "아니오", "끔"].contains(&v.to_lowercase().as_str()),
            _ => {}
        }
    }
    if c.x.is_none() {
        if let Some(raw) = spec.lines().find(|r| !r.contains(':') && r.contains(',')) {
            c.x = Some(raw.split(',').map(|t| t.trim().to_string()).collect());
        }
    }
    let nx = c.x.as_ref().map(|x| x.len());
    for (name, vals) in raw_series {
        c.series.push((name, values(&vals, nx)?));
    }
    if c.series.is_empty() || c.x.as_ref().map_or(true, |x| x.is_empty()) {
        return Err("차트에는 x(가로 이름)와 y(값)가 있어야 합니다".into());
    }
    let n = c.x.as_ref().unwrap().len();
    if c.series.iter().any(|(_, ys)| ys.len() != n) {
        return Err(format!("차트 값의 개수가 가로 이름 개수({n})와 다릅니다"));
    }
    Ok(c)
}

fn rgb(c: &str) -> [f64; 3] {
    [1, 3, 5].map(|i| i64::from_str_radix(&c[i..i + 2], 16).unwrap_or(0) as f64)
}

fn color(c: &str) -> Color {
    let [r, g, b] = rgb(c);
    Color::from_rgba8(r as u8, g as u8, b as u8, 255)
}

fn paint(c: &str) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(color(c));
    p.anti_alias = true;
    p
}

fn fmt_g(y: f64) -> String {
    if !y.is_finite() {
        return if y.is_nan() { "nan".into() } else if y > 0.0 { "inf".into() } else { "-inf".into() };
    }
    let e = format!("{:.5e}", y);
    let (mant, exp) = e.split_once('e').unwrap();
    let x: i32 = exp.parse().unwrap();
    let strip = |s: String| if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_string() } else { s };
    if (-4..6).contains(&x) {
        strip(format!("{:.*}", (5 - x) as usize, y))
    } else {
        format!("{}e{}{:02}", strip(mant.to_string()), if x < 0 { '-' } else { '+' }, x.abs())
    }
}

fn scale_range(vmin: f64, vmax: f64, n: f64) -> (f64, f64) {
    let dv = (vmax - vmin).abs();
    let meanv = (vmax + vmin) / 2.0;
    let offset = if meanv.abs() / dv < 100.0 { 0.0 } else { 10f64.powf(meanv.abs().log10().floor()).copysign(meanv) };
    (10f64.powf((dv / n).log10().floor()), offset)
}

fn raw_ticks(vmin: f64, vmax: f64, nbins: f64) -> Vec<f64> {
    let (scale, offset) = scale_range(vmin, vmax, nbins);
    let (lo, hi) = (vmin - offset, vmax - offset);
    let steps: Vec<f64> = [0.1, 0.2, 0.25, 0.5, 1.0, 2.0, 2.5, 5.0, 10.0, 20.0].iter().map(|s| s * scale).collect();
    let raw_step = (hi - lo) / nbins;
    let istep = steps.iter().position(|&s| s >= raw_step).unwrap_or(steps.len() - 1);
    let tol = |step: f64| {
        if offset > 0.0 {
            (10f64.powf((offset / step).log10() - 12.0)).max(1e-10).min(0.4999)
        } else {
            1e-10
        }
    };
    let mut ticks = vec![];
    for &step in steps[..=istep].iter().rev() {
        let best = (lo / step).floor() * step;
        let t = tol(step);
        let le = |x: f64| {
            let (d, m) = ((x / step).floor(), x.rem_euclid(step));
            if (m / step - 1.0).abs() < t { d + 1.0 } else { d }
        };
        let ge = |x: f64| {
            let (d, m) = ((x / step).floor(), x.rem_euclid(step));
            if (m / step).abs() < t { d } else { d + 1.0 }
        };
        let (l, h) = (le(lo - best), ge(hi - best));
        ticks = (l as i64..=h as i64).map(|i| i as f64 * step + best).collect();
        if ticks.iter().filter(|&&v| v <= hi && v >= lo).count() >= 2 {
            break;
        }
    }
    ticks.into_iter().map(|v| v + offset).collect()
}

fn np_round(x: f64, d: i32) -> f64 {
    let p = 10f64.powi(d);
    (x * p).round_ties_even() / p
}

fn format_ticks(locs: &[f64]) -> Vec<String> {
    let mut range = locs.iter().cloned().fold(f64::MIN, f64::max) - locs.iter().cloned().fold(f64::MAX, f64::min);
    if range == 0.0 {
        range = locs.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    }
    if range == 0.0 {
        range = 1.0;
    }
    let oom = range.log10().floor() as i32;
    let mut sig = (3 - oom).max(0);
    let thresh = 1e-3 * 10f64.powi(oom);
    while sig >= 0 {
        if locs.iter().map(|&v| (v - np_round(v, sig)).abs()).fold(0.0, f64::max) < thresh {
            sig -= 1;
        } else {
            break;
        }
    }
    let sig = (sig + 1) as usize;
    locs.iter().map(|v| format!("{:.*}", sig, v)).collect()
}

struct Face {
    font: FontVec,
    upem: f64,
    asc: f64,
    desc: f64,
}

fn be16(b: &[u8], o: usize) -> Option<i16> {
    Some(i16::from_be_bytes([*b.get(o)?, *b.get(o + 1)?]))
}

fn be32(b: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*b.get(o)?, *b.get(o + 1)?, *b.get(o + 2)?, *b.get(o + 3)?]))
}

fn typo_metrics(b: &[u8]) -> Option<(f64, f64, f64)> {
    let base = if b.get(0..4)? == b"ttcf" { be32(b, 12)? as usize } else { 0 };
    let n = be16(b, base + 4)? as usize;
    let table = |tag: &[u8]| {
        (0..n).find_map(|i| {
            let r = base + 12 + i * 16;
            (b.get(r..r + 4)? == tag).then(|| be32(b, r + 8)).flatten().map(|o| o as usize)
        })
    };
    let upem = be16(b, table(b"head")? + 18)? as u16 as f64;
    if let Some(o) = table(b"OS/2") {
        return Some((upem, be16(b, o + 68)? as f64, -(be16(b, o + 70)? as f64)));
    }
    let h = table(b"hhea")?;
    Some((upem, be16(b, h + 4)? as f64, -(be16(b, h + 6)? as f64)))
}

fn load_face() -> Result<Face, String> {
    let dir = std::env::var("WINDIR").map(|w| PathBuf::from(w).join("Fonts")).unwrap_or_else(|_| PathBuf::from("C:/Windows/Fonts"));
    for f in FONT_FILES {
        let Ok(bytes) = std::fs::read(dir.join(f)) else { continue };
        let Some((upem, asc, desc)) = typo_metrics(&bytes) else { continue };
        if let Ok(font) = FontVec::try_from_vec_and_index(bytes, 0) {
            return Ok(Face { font, upem, asc, desc });
        }
    }
    Err(format!("차트에 쓸 한글 글꼴 파일을 찾지 못했습니다({} 폴더의 {})", dir.display(), FONT_FILES.join(", ")))
}

struct Run {
    glyphs: Vec<(GlyphId, f64)>,
    scale: f64,
    xmin: f64,
    w: f64,
    a: f64,
    d: f64,
}

fn points(c: &OutlineCurve) -> Vec<(f64, f64)> {
    let p = |q: &ab_glyph::Point| (q.x as f64, q.y as f64);
    match c {
        OutlineCurve::Line(a, b) => vec![p(a), p(b)],
        OutlineCurve::Quad(a, b, e) => vec![p(a), p(b), p(e)],
        OutlineCurve::Cubic(a, b, e, f) => vec![p(a), p(b), p(e), p(f)],
    }
}

impl Face {
    fn run(&self, s: &str, size: f64) -> Run {
        let scale = pt(size) / self.upem;
        let (mut pen, mut prev, mut glyphs) = (0.0, None, vec![]);
        let (mut x0, mut x1, mut y0, mut y1) = (f64::MAX, f64::MIN, f64::MAX, f64::MIN);
        for ch in s.chars() {
            let id = self.font.glyph_id(ch);
            if let Some(p) = prev {
                pen += (self.font.kern_unscaled(p, id) as f64 * scale).round();
            }
            if let Some(o) = self.font.outline(id) {
                for (x, y) in o.curves.iter().flat_map(points) {
                    x0 = x0.min(pen + x * scale);
                    x1 = x1.max(pen + x * scale);
                    y0 = y0.min(y * scale);
                    y1 = y1.max(y * scale);
                }
            }
            glyphs.push((id, pen));
            pen += (self.font.h_advance_unscaled(id) as f64 * scale).round();
            prev = Some(id);
        }
        let (h, d) = if x0 > x1 { (0.0, 0.0) } else { (y1.round() - y0.round(), -y0.round()) };
        let (xmin, w) = (0.0, pen);
        let em = pt(size) / self.upem;
        Run { glyphs, scale, xmin, w, a: (h - d).max(self.asc * em), d: d.max(self.desc * em) }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Ha {

    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq)]
enum Va {
    Top,
    Bottom,
    CenterBaseline,
}

#[derive(Clone, Copy)]
struct Bx {
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
}

impl Bx {
    fn union(self, o: Bx) -> Bx {
        Bx { x0: self.x0.min(o.x0), y0: self.y0.min(o.y0), x1: self.x1.max(o.x1), y1: self.y1.max(o.y1) }
    }
    fn grow(self, p: f64) -> Bx {
        Bx { x0: self.x0 - p, y0: self.y0 - p, x1: self.x1 + p, y1: self.y1 + p }
    }
    fn overlaps(&self, o: &Bx) -> bool {
        self.x0 < o.x1 && o.x0 < self.x1 && self.y0 < o.y1 && o.y0 < self.y1
    }
    fn contains(&self, x: f64, y: f64) -> bool {
        self.x0 < x && x < self.x1 && self.y0 < y && y < self.y1
    }
}

struct Label {
    run: Run,
    color: &'static str,
    bx: Bx,
    ox: f64,
    oy: f64,
    vertical: bool,
    backing: f64,
    in_axes: bool,
    rot: f64,
}

fn place_rot(run: Run, color: &'static str, x: f64, y: f64, deg: f64) -> Label {
    let (w, a, d) = (run.w, run.a, run.d);
    let r = deg.to_radians();
    let (c, s) = (r.cos(), r.sin());
    let pts = [(0.0, -d), (w, -d), (0.0, a), (w, a)].map(|(u, v)| (u * c - v * s, u * s + v * c));
    let (x0, x1) = pts.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.0), m.1.max(p.0)));
    let (y0, y1) = pts.iter().fold((f64::MAX, f64::MIN), |m, p| (m.0.min(p.1), m.1.max(p.1)));
    let (ox, oy) = (x - x1, y - y1);
    let bx = Bx { x0: ox + x0, y0: oy + y0, x1: x, y1: y };
    Label { ox, oy, run, color, bx, vertical: false, backing: 0.0, in_axes: false, rot: r }
}

#[derive(Clone, Copy, PartialEq)]
enum XMode {
    Plain,
    Wrap,
    Rotate,
}

fn wrap2(face: &Face, s: &str) -> Option<(String, String)> {
    s.char_indices()
        .filter(|&(_, ch)| ch == ' ')
        .map(|(i, _)| (s[..i].trim_end().to_string(), s[i + 1..].trim_start().to_string()))
        .filter(|(a, b)| !a.is_empty() && !b.is_empty())
        .min_by(|p, q| {
            let m = |t: &(String, String)| face.run(&t.0, 9.0).w.max(face.run(&t.1, 9.0).w);
            m(p).partial_cmp(&m(q)).unwrap()
        })
}

fn place(run: Run, color: &'static str, x: f64, y: f64, ha: Ha, va: Va) -> Label {
    let (w, a, d) = (run.w, run.a, run.d);
    let left = x - match ha { Ha::Center => w / 2.0, Ha::Right => w };
    let bottom = match va { Va::Bottom => y, Va::Top => y - (a + d), Va::CenterBaseline => y - d - a / 2.0 };
    let bx = Bx { x0: left, y0: bottom, x1: left + w, y1: bottom + a + d };
    Label { ox: left - run.xmin, oy: bottom + d, run, color, bx, vertical: false, backing: 0.0, in_axes: false, rot: 0.0 }
}

fn place_vertical(run: Run, color: &'static str, x: f64, y: f64) -> Label {
    let (w, h) = (run.w, run.a + run.d);
    let bx = Bx { x0: x - h, y0: y - w / 2.0, x1: x, y1: y + w / 2.0 };
    Label { ox: x - run.d, oy: y - w / 2.0 - run.xmin, run, color, bx, vertical: true, backing: 0.0, in_axes: false, rot: 0.0 }
}

struct Plot {
    ax: Bx,
    xlim: (f64, f64),
    ylim: (f64, f64),
}

impl Plot {
    fn tx(&self, x: f64) -> f64 {
        self.ax.x0 + (x - self.xlim.0) / (self.xlim.1 - self.xlim.0) * (self.ax.x1 - self.ax.x0)
    }
    fn ty(&self, y: f64) -> f64 {
        self.ax.y0 + (y - self.ylim.0) / (self.ylim.1 - self.ylim.0) * (self.ax.y1 - self.ax.y0)
    }
}

struct Model {
    c: Spec,
    xcat: Vec<String>,
    palette: Vec<String>,
    xlim: (f64, f64),
    ylim: (f64, f64),
    off: f64,
    bars: Vec<(usize, f64, f64, f64)>,
}

impl Model {
    fn new(c: Spec, palette: &[String]) -> Result<Model, String> {
        let palette = if palette.is_empty() { vec!["#2F4C8F".to_string()] } else { palette.to_vec() };
        let xcat = c.x.clone().unwrap();
        let n = c.series.len() as f64;
        let mut top = c.series.iter().flat_map(|s| s.1.iter().cloned()).fold(f64::MIN, f64::max);
        if top == 0.0 {
            top = 1.0;
        }
        let mut bars = vec![];
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for (k, (_, ys)) in c.series.iter().enumerate() {
            for (i, &y) in ys.iter().enumerate() {
                if c.line {
                    lo = lo.min(i as f64);
                    hi = hi.max(i as f64);
                } else {
                    let w = 0.6 / n;
                    let x = i as f64 - 0.3 + w * (k as f64 + 0.5);
                    bars.push((k, x, w * 0.92, y));
                    lo = lo.min(x - w * 0.46);
                    hi = hi.max(x + w * 0.46);
                }
            }
        }
        for (at, _) in &c.lines {
            if let Some(i) = xcat.iter().position(|v| v == at) {
                lo = lo.min(i as f64 - 0.5);
                hi = hi.max(i as f64 - 0.5);
            } else {
                number(at)?;
            }
        }
        if hi - lo < 1e-12 {
            let e = if lo == 0.0 { 0.05 } else { 0.05 * lo.abs() };
            lo -= e;
            hi += e;
        }
        let m = (hi - lo) * 0.05;
        let low = c.series.iter().flat_map(|s| s.1.iter().cloned()).fold(f64::MAX, f64::min);
        let (ylim, off) = if low < 0.0 {
            let up = c.series.iter().flat_map(|s| s.1.iter().cloned()).fold(0.0f64, f64::max);
            let span = up - low;
            ((low - span * 0.15, up + span * 0.3), span * 0.015)
        } else {
            ((0.0, top * 1.3), top * 0.015)
        };
        Ok(Model { xlim: (lo - m, hi + m), ylim, off, bars, xcat, palette, c })
    }

    fn xmode(&self, face: &Face, p: &Plot) -> XMode {
        if self.xcat.len() < 2 {
            return XMode::Plain;
        }
        let slot = (p.tx(1.0) - p.tx(0.0)).abs() - pt(1.0);
        let wide: Vec<&String> = self.xcat.iter().filter(|s| face.run(s, 9.0).w > slot).collect();
        if wide.is_empty() {
            return XMode::Plain;
        }
        let fits = wide.iter().all(|s| match wrap2(face, s) {
            Some((a, b)) => face.run(&a, 9.0).w <= slot && face.run(&b, 9.0).w <= slot,
            None => false,
        });
        if fits { XMode::Wrap } else { XMode::Rotate }
    }

    fn yticks(&self, p: &Plot) -> (Vec<f64>, Vec<String>) {
        let (vmin, vmax) = if self.ylim.0 <= self.ylim.1 { self.ylim } else { (self.ylim.1, self.ylim.0) };
        let space = ((p.ax.y1 - p.ax.y0) / DPI * 72.0 / 18.0).floor();
        let locs = raw_ticks(vmin, vmax, space.clamp(1.0, 9.0));
        let labels = format_ticks(&locs);
        let eps = (vmax - vmin) * 1e-10;
        locs.into_iter().zip(labels).filter(|(v, _)| *v >= vmin - eps && *v <= vmax + eps).unzip()
    }

    fn labels(&self, face: &Face, p: &Plot, mode: XMode) -> Vec<Label> {
        let mut out = vec![];
        let (ticks, names) = self.yticks(p);
        for (v, s) in ticks.iter().zip(names) {
            out.push(place(face.run(&s, 9.0), INK, p.ax.x0 - pt(3.5), p.ty(*v), Ha::Right, Va::CenterBaseline));
        }
        let ytick_x0 = out.iter().fold(p.ax.x0, |a, l| a.min(l.bx.x0));
        let nyt = out.len();
        let slot = if self.xcat.len() > 1 { (p.tx(1.0) - p.tx(0.0)).abs() - pt(1.0) } else { f64::MAX };
        for (i, s) in self.xcat.iter().enumerate() {
            let (x, y) = (p.tx(i as f64), p.ax.y0 - pt(3.5));
            let split = if mode == XMode::Wrap && face.run(s, 9.0).w > slot { wrap2(face, s) } else { None };
            match (mode, split) {
                (XMode::Rotate, _) => out.push(place_rot(face.run(s, 9.0), INK, x, y, 30.0)),
                (_, Some((a, b))) => {
                    let first = place(face.run(&a, 9.0), INK, x, y, Ha::Center, Va::Top);
                    let y2 = first.bx.y0 - pt(1.0);
                    out.push(first);
                    out.push(place(face.run(&b, 9.0), INK, x, y2, Ha::Center, Va::Top));
                }
                _ => out.push(place(face.run(s, 9.0), INK, x, y, Ha::Center, Va::Top)),
            }
        }
        let xtick_y0 = out[nyt..].iter().fold(p.ax.y0, |a, l| a.min(l.bx.y0));
        if !self.c.xlabel.is_empty() {
            out.push(place(face.run(&self.c.xlabel, 9.0), INK, (p.ax.x0 + p.ax.x1) / 2.0, xtick_y0 - pt(4.0), Ha::Center, Va::Top));
        }
        if !self.c.ylabel.is_empty() {
            out.push(place_vertical(face.run(&self.c.ylabel, 9.0), INK, ytick_x0 - pt(4.0), (p.ax.y0 + p.ax.y1) / 2.0));
        }
        if self.c.labels {
            for (k, (_, ys)) in self.c.series.iter().enumerate() {
                for (i, &y) in ys.iter().enumerate() {
                    let x = if self.c.line { i as f64 } else { self.bars.iter().filter(|b| b.0 == k).nth(i).unwrap().1 };
                    let mut l = if !self.c.line && y < 0.0 {
                        place(face.run(&fmt_g(y), 8.0), INK, p.tx(x), p.ty(y - self.off), Ha::Center, Va::Top)
                    } else {
                        place(face.run(&fmt_g(y), 8.0), INK, p.tx(x), p.ty(y + self.off), Ha::Center, Va::Bottom)
                    };
                    l.in_axes = true;
                    out.push(l);
                }
            }
        }
        for (at, label) in &self.c.lines {
            if label.is_empty() {
                continue;
            }
            if let Some(i) = self.xcat.iter().position(|v| v == at) {
                let mut l = place(face.run(label, 8.5), BASE, p.tx(i as f64 - 0.5 - 0.08), p.ty(self.ylim.0 + (self.ylim.1 - self.ylim.0) * 0.98), Ha::Right, Va::Top);
                l.backing = pt(1.5);
                l.in_axes = true;
                out.push(l);
            } else if let Ok(y) = number(at) {
                let mut l = place(face.run(label, 8.5), BASE, p.tx(self.xcat.len() as f64 - 0.5), p.ty(y), Ha::Right, Va::Bottom);
                l.in_axes = true;
                out.push(l);
            }
        }
        out
    }

    fn plot(&self, ax: Bx) -> Plot {
        Plot { ax, xlim: self.xlim, ylim: self.ylim }
    }
}

struct Canvas {
    pm: Pixmap,
    h: f64,
}

impl Canvas {
    fn path(&mut self, build: impl FnOnce(&mut PathBuilder), p: &Paint, stroke: Option<&Stroke>, clip: Option<&Mask>) {
        let mut pb = PathBuilder::new();
        build(&mut pb);
        let Some(path) = pb.finish() else { return };
        match stroke {
            Some(s) => self.pm.stroke_path(&path, p, s, Transform::identity(), clip),
            None => self.pm.fill_path(&path, p, FillRule::Winding, Transform::identity(), clip),
        }
    }

    fn rect(&mut self, x0: f64, r0: f64, x1: f64, r1: f64, c: &str, clip: Option<&Mask>) {
        if let Some(r) = Rect::from_ltrb(x0.min(x1) as f32, r0.min(r1) as f32, x0.max(x1) as f32, r0.max(r1) as f32) {
            self.pm.fill_rect(r, &paint(c), Transform::identity(), clip);
        }
    }

    fn line(&mut self, pts: &[(f64, f64)], c: &str, width: f64, dash: Option<(f64, f64)>, cap: LineCap, clip: Option<&Mask>) {
        let mut s = Stroke { width: width as f32, line_cap: cap, line_join: LineJoin::Round, ..Stroke::default() };
        if let Some((on, off)) = dash {
            s.dash = StrokeDash::new(vec![on as f32, off as f32], 0.0);
        }
        self.path(
            |pb| {
                pb.move_to(pts[0].0 as f32, pts[0].1 as f32);
                for q in &pts[1..] {
                    pb.line_to(q.0 as f32, q.1 as f32);
                }
            },
            &paint(c),
            Some(&s),
            clip,
        );
    }

    fn text(&mut self, face: &Face, l: &Label) {
        if l.backing > 0.0 {
            let b = l.bx.grow(l.backing);
            self.rect(b.x0, self.h - b.y1, b.x1, self.h - b.y0, "#FFFFFF", None);
        }
        let (ox, oy) = (l.ox.round(), l.oy.round());
        let (h, s, vertical) = (self.h, l.run.scale, l.vertical);
        let (rc, rs) = (l.rot.cos(), l.rot.sin());
        let at = move |pen: f64, x: f64, y: f64| -> (f32, f32) {
            let (gx, gy) = (pen + x * s, y * s);
            if vertical {
                ((ox - gy) as f32, (h - (oy + gx)) as f32)
            } else {
                let (rx, ry) = (gx * rc - gy * rs, gx * rs + gy * rc);
                ((ox + rx) as f32, (h - (oy + ry)) as f32)
            }
        };
        let glyphs: Vec<_> = l.run.glyphs.iter().filter_map(|&(id, pen)| face.font.outline(id).map(|o| (o, pen))).collect();
        self.path(
            |pb| {
                for (o, pen) in &glyphs {
                    let mut last: Option<(f64, f64)> = None;
                    for c in &o.curves {
                        let q = points(c);
                        if last != Some(q[0]) {
                            if last.is_some() {
                                pb.close();
                            }
                            let (x, y) = at(*pen, q[0].0, q[0].1);
                            pb.move_to(x, y);
                        }
                        let m: Vec<(f32, f32)> = q[1..].iter().map(|p| at(*pen, p.0, p.1)).collect();
                        match m.len() {
                            1 => pb.line_to(m[0].0, m[0].1),
                            2 => pb.quad_to(m[0].0, m[0].1, m[1].0, m[1].1),
                            _ => pb.cubic_to(m[0].0, m[0].1, m[1].0, m[1].1, m[2].0, m[2].1),
                        }
                        last = q.last().copied();
                    }
                    if last.is_some() {
                        pb.close();
                    }
                }
            },
            &paint(l.color),
            None,
            None,
        );
    }
}

fn snap(v: f64, width: f64) -> f64 {
    (v + 0.5).floor() + if (width.round() as i64) % 2 == 1 { 0.5 } else { 0.0 }
}

struct Entry {
    name: String,
    color: String,
}

fn legend_box(face: &Face, entries: &[Entry]) -> (f64, f64, Vec<Run>) {
    let fs = pt(8.5);
    let runs: Vec<Run> = entries.iter().map(|e| face.run(&e.name, 8.5)).collect();
    let rows: Vec<(f64, f64)> = runs.iter().map(|r| (r.a.max(0.7 * fs), r.d)).collect();
    let w = runs.iter().fold(0.0f64, |a, r| a.max(r.w)) + 2.0 * fs + 0.8 * fs + 0.8 * fs;
    let h = rows.iter().map(|(a, d)| a + d).sum::<f64>() + 0.5 * fs * (rows.len() as f64 - 1.0) + 0.8 * fs;
    (w, h, runs)
}

fn render(c: Spec, palette: &[String]) -> Result<Pixmap, String> {
    let face = load_face()?;
    let (fw, fh) = (c.width_mm / 25.4 * DPI, c.height_mm / 25.4 * DPI);
    let (wi, hi) = (fw as u32, fh as u32);
    let mut pm = Pixmap::new(wi.max(1), hi.max(1)).ok_or("차트 크기가 잘못되었습니다")?;
    pm.fill(Color::WHITE);
    let model = Model::new(c, palette)?;
    let first = model.plot(Bx { x0: 0.125 * fw, y0: 0.11 * fh, x1: 0.9 * fw, y1: 0.88 * fh });
    let fit = |mode: XMode| {
        let tight = model.labels(&face, &first, mode).iter().fold(first.ax, |b, l| if l.bx.x1 > l.bx.x0 && l.bx.y1 > l.bx.y0 { b.union(l.bx) } else { b });
        let pad = pt(1.08 * 9.0);
        Bx {
            x0: first.ax.x0 - tight.x0 + pad,
            y0: first.ax.y0 - tight.y0 + pad,
            x1: fw - (tight.x1 - first.ax.x1 + pad),
            y1: fh - (tight.y1 - first.ax.y1 + pad),
        }
    };
    let mut ax = fit(XMode::Plain);
    let mode = model.xmode(&face, &model.plot(ax));
    if mode != XMode::Plain {
        ax = fit(mode);
    }
    let p = model.plot(ax);
    let labels = model.labels(&face, &p, mode);
    let h = hi as f64;
    let mut cv = Canvas { pm, h };
    let (cx0, cx1, cr0, cr1) = (ax.x0.round(), ax.x1.round(), (h - ax.y1).round(), (h - ax.y0).round());
    let mut clip = Mask::new(wi, hi).ok_or("차트 크기가 잘못되었습니다")?;
    let mut cb = PathBuilder::new();
    if let Some(r) = Rect::from_ltrb(cx0 as f32, cr0 as f32, cx1 as f32, cr1 as f32) {
        cb.push_rect(r);
    }
    if let Some(path) = cb.finish() {
        clip.fill_path(&path, FillRule::Winding, false, Transform::identity());
    }
    let clip = Some(&clip);

    let gw = pt(0.6);
    for v in model.yticks(&p).0 {
        let r = snap(h - p.ty(v), gw);
        cv.line(&[(snap(ax.x0, gw), r), (snap(ax.x1, gw), r)], "#E5E5E5", gw, None, LineCap::Square, clip);
    }
    let mut bar_boxes = vec![];
    for &(k, x, w, y) in &model.bars {
        let (l, r) = (p.tx(x - w / 2.0), p.tx(x + w / 2.0));
        let (b, t) = (p.ty(0.0), p.ty(y));
        bar_boxes.push(Bx { x0: l.min(r), y0: b.min(t), x1: l.max(r), y1: b.max(t) });
        cv.rect(snap(l, 0.0), snap(h - t, 0.0), snap(r, 0.0), snap(h - b, 0.0), &model.palette[k % model.palette.len()], clip);
    }
    let mut paths: Vec<Vec<(f64, f64)>> = vec![];
    if model.c.line {
        for (k, (_, ys)) in model.c.series.iter().enumerate() {
            let col = &model.palette[k % model.palette.len()];
            let pts: Vec<(f64, f64)> = ys.iter().enumerate().map(|(i, &y)| (p.tx(i as f64), p.ty(y))).collect();
            let px: Vec<(f64, f64)> = pts.iter().map(|&(x, y)| (x, h - y)).collect();
            if px.len() > 1 {
                cv.line(&px, col, pt(1.8), None, LineCap::Square, clip);
            }
            for &(x, r) in &px {
                let rad = pt(3.5);
                cv.path(|pb| pb.push_circle(x as f32, r as f32, rad as f32), &paint(col), None, clip);
            }
            paths.push(pts);
        }
    }
    let dw = pt(1.2);
    for (at, _) in &model.c.lines {
        let seg = if let Some(i) = model.xcat.iter().position(|v| v == at) {
            let x = p.tx(i as f64 - 0.5);
            vec![(x, ax.y0), (x, ax.y1)]
        } else {
            let y = p.ty(number(at)?);
            vec![(ax.x0, y), (ax.x1, y)]
        };
        let px: Vec<(f64, f64)> = seg.iter().map(|&(x, y)| (snap(x, dw), snap(h - y, dw))).collect();
        cv.line(&px, BASE, dw, Some((3.7 * dw, 1.6 * dw)), LineCap::Butt, clip);
        paths.push(seg);
    }
    let sw = pt(0.8);
    if model.ylim.0 < 0.0 {
        let z = snap(h - p.ty(0.0), sw);
        cv.line(&[(snap(ax.x0, sw), z), (snap(ax.x1, sw), z)], "#999999", sw, None, LineCap::Butt, None);
    }
    cv.line(&[(snap(ax.x0, sw), snap(h - ax.y0, sw)), (snap(ax.x0, sw), snap(h - ax.y1, sw))], "#999999", sw, None, LineCap::Square, None);
    cv.line(&[(snap(ax.x0, sw), snap(h - ax.y0, sw)), (snap(ax.x1, sw), snap(h - ax.y0, sw))], "#999999", sw, None, LineCap::Square, None);
    for l in &labels {
        cv.text(&face, l);
    }

    let n = model.c.series.len();
    if n > 1 || model.c.series.iter().any(|s| !s.0.is_empty()) {
        let entries: Vec<Entry> = model
            .c
            .series
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.0.is_empty())
            .map(|(k, s)| Entry { name: s.0.clone(), color: model.palette[k % model.palette.len()].clone() })
            .collect();
        if !entries.is_empty() {
            let (lw, lh, runs) = legend_box(&face, &entries);
            let gap = pt(0.5 * 8.5);
            let (l0, l1, b0, b1) = (ax.x0 + gap, ax.x1 - gap - lw, ax.y0 + gap, ax.y1 - gap - lh);
            let (lc, bc) = ((l0 + l1) / 2.0, (b0 + b1) / 2.0);
            let spots = [(l1, b1), (l0, b1), (l0, b0), (l1, b0), (l1, bc), (l0, bc), (l1, bc), (lc, b0), (lc, b1), (lc, bc)];
            let boxes: Vec<Bx> = bar_boxes.iter().cloned().chain(labels.iter().filter(|l| l.in_axes).map(|l| l.bx)).collect();
            let cross = |b: &Bx, s: &[(f64, f64)]| {
                s.windows(2).any(|w| {
                    let (a, c) = (w[0], w[1]);
                    (0..=64).any(|t| {
                        let t = t as f64 / 64.0;
                        let (x, y) = (a.0 + (c.0 - a.0) * t, a.1 + (c.1 - a.1) * t);
                        x >= b.x0 && x <= b.x1 && y >= b.y0 && y <= b.y1
                    })
                })
            };
            let mut best = (usize::MAX, spots[0]);
            for &(l, b) in &spots {
                let bx = Bx { x0: l, y0: b, x1: l + lw, y1: b + lh };
                let bad = paths.iter().map(|s| s.iter().filter(|q| bx.contains(q.0, q.1)).count()).sum::<usize>()
                    + boxes.iter().filter(|o| bx.overlaps(o)).count()
                    + paths.iter().filter(|s| cross(&bx, s)).count();
                if bad < best.0 {
                    best = (bad, (l, b));
                }
                if bad == 0 {
                    break;
                }
            }
            let fs = pt(8.5);
            let (lx, ly) = best.1;
            let mut top = ly + lh - 0.4 * fs;
            for (e, r) in entries.iter().zip(runs) {
                let a = r.a.max(0.7 * fs);
                let base = top - a;
                let hx = lx + 0.4 * fs;
                if model.c.line {
                    let cy = h - (base + 0.35 * fs);
                    cv.line(&[(hx, cy), (hx + 2.0 * fs, cy)], &e.color, pt(1.8), None, LineCap::Square, None);
                    let mx = hx + fs;
                    cv.path(|pb| pb.push_circle(mx as f32, cy as f32, (pt(3.0) + pt(0.5)) as f32), &paint(&e.color), None, None);
                } else {
                    cv.rect(hx, h - (base + 0.7 * fs), hx + 2.0 * fs, h - base, &e.color, None);
                }
                let d = r.d;
                let tx = hx + 2.0 * fs + 0.8 * fs;
                let lab = Label { ox: tx - r.xmin, oy: base, bx: Bx { x0: tx, y0: base - d, x1: tx + r.w, y1: base + a }, run: r, color: "#000000", vertical: false, backing: 0.0, in_axes: false, rot: 0.0 };
                cv.text(&face, &lab);
                top = base - d - 0.5 * fs;
            }
        }
    }
    Ok(cv.pm)
}

fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3))
}

pub fn render_block(spec: &str, palette: &[String]) -> Result<Chart, String> {
    let c = parse(spec)?;
    let (caption, width_mm) = (c.title.clone(), c.width_mm);
    let dir = std::env::temp_dir().join("hwpchart");
    std::fs::create_dir_all(&dir).map_err(|e| format!("차트 폴더를 만들지 못했습니다: {e}"))?;
    let path = dir.join(format!("chart_{:016x}.png", fnv(&format!("{spec}\u{0}{}", palette.join(",")))));
    let png = render(c, palette)?.encode_png().map_err(|e| format!("차트 그림을 저장하지 못했습니다: {e}"))?;
    std::fs::write(&path, png).map_err(|e| format!("차트 그림을 저장하지 못했습니다: {e}"))?;
    Ok(Chart { path, caption, width_mm })
}
