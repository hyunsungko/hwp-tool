use crate::hancom::{lines, req, Hancom};
use crate::qa;
use hwpa_out::Outcome;
use serde_json::{json, Value};
use std::path::Path;
use std::time::Instant;

pub struct Args {
    pub file: String,
    pub output: String,
    pub style: String,
    pub header: Option<String>,
    pub cli: md2ops::report::Cli,
    pub polish: bool,
    pub check: bool,
    pub check_dir: Option<String>,
    pub timing: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Step {
    Build,
    Apply,
    Layout,
    LonelyTitles,
    ShortTails,
    Contents,
    Checks,
}

struct Run<'a> {
    a: &'a Args,
    src: String,
    base: String,
    here: &'a Path,
    h: Hancom,
    o: Outcome,
    steps: Vec<(Step, f64)>,
    pages: usize,
}

type R<T> = Result<T, String>;

fn entries(src: &str, cli: &md2ops::report::Cli, base: &str) -> R<Vec<md2ops::report::Entry>> {
    use md2ops::md::Block;
    let (md, opts) = md2ops::report::settings(src, cli)?;
    let mut bs = md2ops::md::blocks(&md)?;
    if matches!(bs.first(), Some(Block::H1(_))) {
        bs.remove(0);
        if let Some(Block::P(s)) = bs.first() {
            if s.chars().count() < 80 {
                bs.remove(0);
            }
        }
    }
    md2ops::report::heads(&bs, opts.toc, base, md2ops::report::BODY_W)
}

fn squash(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

pub fn toc_numbers(entries: &[md2ops::report::Entry], texts: &[Vec<String>]) -> Option<Vec<i64>> {
    let lines: Vec<(usize, String)> = texts.iter().enumerate().flat_map(|(pg, ts)| ts.iter().map(move |t| (pg, squash(t)))).collect();
    let mut pos = lines.iter().position(|(_, t)| t == "차례")?;
    let keys: Vec<(String, String)> = entries.iter().map(|(_, tag, text)| (squash(text).chars().take(10).collect(), squash(tag))).collect();
    let mut found = vec![];
    for (key, tag) in keys.iter().chain(keys.iter()) {
        let a = key.clone();
        let b = format!("{tag}{key}");
        let c = format!("{tag}.{key}");
        while pos < lines.len() && !(lines[pos].1.starts_with(&a) || lines[pos].1.starts_with(&b) || lines[pos].1.starts_with(&c)) {
            pos += 1;
        }
        if pos >= lines.len() {
            return None;
        }
        found.push(lines[pos].0 as i64);
        pos += 1;
    }
    let last = found[keys.len() - 1];
    Some(found[keys.len()..].iter().map(|p| p - last).collect())
}

fn toc_fill_ops(path: &str, entries: &[md2ops::report::Entry], nums: &[String]) -> R<Option<Vec<Value>>> {
    if entries.is_empty() {
        return Ok(None);
    }
    let mut d = hwpx_ops::doc::Doc::open(path, false)?;
    let body = d.body();
    let mut at = 0;
    let mut ks = vec![];
    for (_, _, text) in entries {
        let key: String = squash(text).chars().take(10).collect();
        loop {
            if at >= body.len() {
                return Ok(None);
            }
            let t: String = hwpx_ops::doc::para_text(&mut d.dom, body[at]).into_iter().collect();
            if t.contains('\t') && squash(t.split('\t').next().unwrap_or("")).contains(&key) {
                break;
            }
            at += 1;
        }
        ks.push(at);
        at += 1;
    }
    Ok(Some(
        ks.iter()
            .zip(nums)
            .map(|(k, n)| json!({"op": "replace", "find": "\\t[^\\t]*$", "regex": true, "to": format!("\t{n}"), "scope": {"para": k}}))
            .collect(),
    ))
}

pub fn break_before_titles(path: &str, out: &str, nums: &[i64]) -> R<usize> {
    let mut d = hwpx_ops::doc::Doc::open(path, false)?;
    let tables = d.tables();
    let mut done = 0;
    for &k in nums {
        if k < 1 || k as usize > tables.len() {
            continue;
        }
        let tbl = tables[k as usize - 1];
        let Some(pos) = d.dom.find(tbl, "hp:pos") else { continue };
        if d.dom.get(pos, "treatAsChar") == Some("1") {
            continue;
        }
        for (a, v) in [("treatAsChar", "1"), ("vertRelTo", "PARA"), ("horzRelTo", "COLUMN"), ("vertOffset", "0"), ("horzOffset", "0"), ("horzAlign", "LEFT")] {
            d.dom.set(pos, a, v);
        }
        if let Some(p) = d.owner_para(tbl) {
            let mut up = d.dom.parent(p);
            let mut in_cell = false;
            while let Some(x) = up {
                in_cell |= d.dom.tag(x) == "hp:tc";
                up = d.dom.parent(x);
            }
            if d.dom.parent(p).is_some() && !in_cell {
                d.dom.set(p, "pageBreak", "0");
                d.touch(Some(p));
            }
        }
        done += 1;
    }
    if done > 0 {
        d.save(out)?;
    }
    Ok(done)
}

fn laid_lines(path: &str, n: usize) -> Option<Vec<Vec<String>>> {
    if qa::multicol(path) {
        return None;
    }
    let d = hwp_check::model::Doc::open(path).ok()?;
    let lay = hwp_check::pagemap::layout(&d, Some(n))?;
    let mut texts = vec![];
    for pg in lay["pages"].as_array()? {
        let mut rows: std::collections::BTreeMap<i64, Vec<(String, f64)>> = Default::default();
        for c in pg["chars"].as_array()? {
            let top = c[3].as_f64()?;
            rows.entry((top / 3.0).round_ties_even() as i64).or_default().push((c[0].as_str()?.to_string(), c[1].as_f64()?));
        }
        texts.push(
            rows.into_values()
                .map(|mut v| {
                    v.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
                    v.into_iter().map(|x| x.0).collect::<String>()
                })
                .collect(),
        );
    }
    Some(texts)
}

fn pages_of(lines: &[String]) -> Option<usize> {
    let l = lines.iter().rev().find(|l| l.starts_with("다듬기:"))?;
    let s = l.trim_end().strip_suffix("쪽")?;
    s.rsplit(' ').next()?.parse().ok()
}

fn remove(p: &str) {
    let _ = std::fs::remove_file(p);
}

impl Run<'_> {
    fn step<T>(&mut self, s: Step, f: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        let t = Instant::now();
        let r = f(self);
        self.steps.push((s, t.elapsed().as_secs_f64()));
        r
    }

    fn numbers(&self, toc_numbers: bool) -> R<Option<Vec<String>>> {
        if !toc_numbers {
            return Ok(None);
        }
        Ok(Some(vec!["0".to_string(); entries(&self.src, &self.a.cli, &self.base)?.len()]))
    }

    fn build(&mut self, tight: bool, toc_numbers: bool) -> R<Vec<Value>> {
        let nums = self.numbers(toc_numbers)?;
        self.step(Step::Build, |r| {
            if r.a.style == "report" {
                md2ops::report::to_ops(&r.src, r.a.header.as_deref(), &r.base, &r.a.cli, nums.as_deref(), tight)
            } else {
                md2ops::paper::to_paper_ops(&r.src, r.a.header.as_deref(), &r.base)
            }
        })
    }

    fn apply(&mut self, src: Option<&str>, target: &str, ops: &[Value], report: bool) -> R<()> {
        let blank = self.here.join("data").join("blank.hwpx").to_string_lossy().into_owned();
        let got = self.step(Step::Apply, |_| hwpx_ops::apply(src, target, ops, Some(&blank)))?;
        if report {
            for l in got.iter().filter(|l| l.contains("실패")) {
                self.o.say(l);
            }
        }
        Ok(())
    }

    fn layout(&mut self, src: &str, dst: &str) -> R<usize> {
        let v = self.step(Step::Layout, |r| r.h.call(req("layout", src, Some(dst))))?;
        let ls = lines(&v);
        for l in &ls {
            self.o.say(l);
        }
        pages_of(&ls).ok_or_else(|| "줄 배치 쪽수를 읽지 못함".into())
    }

    fn relayout(&mut self, src: &str, dst: &str) -> R<usize> {
        let v = self.step(Step::Layout, |r| r.h.call(req("relayout", src, Some(dst))))?;
        for l in lines(&v) {
            self.o.say(&l);
        }
        v["pages"].as_u64().map(|n| n as usize).ok_or_else(|| "다시 배치 쪽수가 없음".into())
    }

    fn quick_rep(&mut self, path: &str, pages: usize) -> R<qa::Rep> {
        qa::inspect(&mut self.h, path, Some(pages), None, true, false)
    }

    fn lonely_titles(&mut self, path: &str, mut pages: usize) -> R<usize> {
        for _ in 0..2 {
            let rep = self.step(Step::LonelyTitles, |r| r.quick_rep(path, pages))?;
            let mut nums: Vec<i64> = rep.problems.iter().filter(|p| p["종류"] == "쪽 끝 표 제목").filter_map(|p| p["표"].as_i64()).filter(|n| *n != 0).collect();
            nums.sort();
            nums.dedup();
            if nums.is_empty() {
                return Ok(pages);
            }
            let tmp = format!("{path}.fix.hwpx");
            if self.step(Step::LonelyTitles, |_| break_before_titles(path, &tmp, &nums))? == 0 {
                return Ok(pages);
            }
            pages = self.layout(&tmp, path)?;
            remove(&tmp);
            self.o.say(&format!("쪽 끝 표 제목 {}곳: 그 표를 통째로 옮기는 표로 바꾸고 다시 배치함", nums.len()));
        }
        Ok(pages)
    }

    fn short_tails(&mut self, path: &str, pages: usize, skip: i64) -> R<usize> {
        let rep = self.step(Step::ShortTails, |r| r.quick_rep(path, pages))?;
        Ok(rep
            .problems
            .iter()
            .filter(|p| p["종류"] == "쪽 아래 빈 곳" && p["쪽"].as_i64().unwrap_or(0) > skip)
            .filter(|p| {
                let s = p["내용"].as_str().unwrap_or("");
                s.find("쪽 아래 ").and_then(|i| {
                    let rest = &s[i + "쪽 아래 ".len()..];
                    let d: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
                    (!d.is_empty() && rest[d.len()..].starts_with("%가 빔")).then(|| d.parse::<i64>().unwrap_or(0))
                }) >= Some(80)
            })
            .count())
    }

    fn pull_back_tail(&mut self, toc_numbers: bool) -> R<()> {
        let (_, opts) = md2ops::report::settings(&self.src, &self.a.cli)?;
        let skip = opts.cover as i64 + (opts.toc > 0) as i64;
        let out = self.a.output.clone();
        let before = self.short_tails(&out, self.pages, skip)?;
        if before == 0 {
            return Ok(());
        }
        let ops = self.build(true, toc_numbers)?;
        let tmp = format!("{out}.tight.tmp.hwpx");
        self.apply(None, &tmp, &ops, false)?;
        let alt = format!("{out}.tight.hwpx");
        let n = self.layout(&tmp, &alt)?;
        remove(&tmp);
        let n = self.lonely_titles(&alt, n)?;
        let after = self.short_tails(&alt, n, skip)?;
        if after < before {
            std::fs::rename(&alt, &out).map_err(|e| e.to_string())?;
            self.pages = n;
            self.o.say(&format!("몇 줄만 넘어간 쪽 {}곳: 줄 간격을 조금 줄여 앞 쪽에 넣음", before - after));
        } else {
            remove(&alt);
        }
        Ok(())
    }

    fn contents(&mut self) -> R<()> {
        let out = self.a.output.clone();
        let es = entries(&self.src, &self.a.cli, &self.base)?;
        let pages = self.pages;
        let texts = match laid_lines(&out, pages) {
            Some(t) => Some(t),
            None => {
                let v = self.step(Step::Contents, |r| r.h.call(req("page_text", &out, None)))?;
                v["text"].as_array().map(|a| a.iter().map(|p| p.as_str().unwrap_or("").split('\n').map(String::from).collect()).collect())
            }
        };
        let nums = texts.as_ref().and_then(|t| toc_numbers(&es, t)).map(|v| v.iter().map(|n| n.to_string()).collect::<Vec<_>>());
        let mut ops = match &nums {
            Some(n) => toc_fill_ops(&out, &es, n)?,
            None => None,
        };
        let mut nums = nums;
        if ops.is_none() {
            self.o.say("차례: 제목이 놓인 쪽을 찾지 못해 쪽 번호를 비워 둠");
            let blank = vec![String::new(); es.len()];
            ops = Some(toc_fill_ops(&out, &es, &blank)?.unwrap_or_default());
            nums = Some(blank);
        }
        let (tmp, laid) = (format!("{out}.toc.hwpx"), format!("{out}.toc_laid.hwpx"));
        let ops = ops.unwrap_or_default();
        self.apply(Some(&out), &tmp, &ops, false)?;
        self.pages = self.relayout(&tmp, &laid)?;
        remove(&tmp);
        std::fs::rename(&laid, &out).map_err(|e| e.to_string())?;
        if nums.as_ref().and_then(|n| n.first()).map_or(false, |s| !s.is_empty()) {
            self.o.say(&format!("차례: 항목 {}개에 쪽 번호를 넣음(본문 첫 쪽 = 1)", es.len()));
        }
        Ok(())
    }

    fn checks(&mut self, to_hwp: bool) -> R<()> {
        let folder = self.a.check_dir.as_ref().map(|c| qa::join(c, "검수"));
        let out = self.a.output.clone();
        let pages = (self.h.on() && !to_hwp).then_some(self.pages);
        let rep = self.step(Step::Checks, |r| qa::inspect(&mut r.h, &out, pages, folder.as_deref(), true, true))?;
        for l in qa::summary(&rep) {
            self.o.say(&l);
        }
        if qa::has_error(&rep) {
            self.o.say(&format!(
                "검수에 걸렸습니다 — 위 오류를 고치고 쪽 그림을 확인한 뒤 넘기세요(파일은 저장됨: {}). 검수를 건너뛰려면 --no-check",
                self.a.output
            ));
            self.o.code = 3;
        }
        Ok(())
    }
}

pub fn run(a: &Args, here: &Path) -> R<Outcome> {
    let t = Instant::now();
    let raw = std::fs::read(&a.file).map_err(|e| e.to_string())?;
    let src = String::from_utf8(raw).map_err(|e| e.to_string())?;
    if src.starts_with('\u{feff}') {
        return Err("BOM".into());
    }
    let src = src.replace("\r\n", "\n").replace('\r', "\n");
    let base = std::path::absolute(&a.file).map_err(|e| e.to_string())?.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
    let report = a.style == "report";
    let toc = report && md2ops::report::settings(&src, &a.cli)?.1.toc > 0;
    let to_hwp = a.output.to_lowercase().ends_with(".hwp");
    let h = if a.polish { Hancom::start() } else { Hancom::off() };
    let polish = h.on();
    let mut r = Run { a, src, base, here, h, o: Outcome::default(), steps: vec![], pages: 0 };
    let toc_numbers = toc && polish && !to_hwp;
    let ops = r.build(false, toc_numbers)?;
    let target = if to_hwp || polish { format!("{}.tmp.hwpx", a.output) } else { a.output.clone() };
    r.apply(None, &target, &ops, true)?;
    if polish {
        r.pages = r.layout(&target, &a.output)?;
        remove(&target);
        if report && a.check && !to_hwp {
            r.pages = r.lonely_titles(&a.output, r.pages)?;
            r.pull_back_tail(toc_numbers)?;
        }
        if toc_numbers {
            r.contents()?;
        }
    } else if to_hwp {
        let warns = hwpx2hwp::convert(&target, &a.output);
        remove(&target);
        for w in warns? {
            r.o.say(&format!("변환 경고: {w}"));
        }
    }
    if toc && !toc_numbers {
        r.o.say("차례: 한컴 줄 배치가 없어(또는 .hwp로 저장해) 쪽 번호 없이 항목만 넣음");
    }
    r.o.say(&format!(
        "Markdown → {}({}{}) · {:.1}초 · 저장: {}",
        if to_hwp { "HWP" } else { "HWPX" },
        a.style,
        if polish { ", 한컴 줄 배치" } else { "" },
        t.elapsed().as_secs_f64(),
        a.output
    ));
    if a.check {
        r.checks(to_hwp)?;
    }
    if a.timing {
        let mut total = std::collections::BTreeMap::<String, (f64, usize)>::new();
        for (s, sec) in &r.steps {
            let e = total.entry(format!("{s:?}")).or_default();
            e.0 += sec;
            e.1 += 1;
        }
        let mut order: Vec<String> = vec![];
        for (s, _) in &r.steps {
            let k = format!("{s:?}");
            if !order.contains(&k) {
                order.push(k);
            }
        }
        for k in order {
            let (sec, n) = total[&k];
            r.o.say(&format!("단계 {k}: {sec:.2}초 ({n}번)"));
        }
        r.o.say(&format!("한컴 다리: {}", if r.h.on() { "씀" } else { r.h.failed.as_deref().unwrap_or("안 씀") }));
    }
    Ok(r.o)
}
