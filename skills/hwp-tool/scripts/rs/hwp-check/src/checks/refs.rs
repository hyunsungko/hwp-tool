use super::{cap, found, prose, readable, Finding, Opts};
use crate::model::{Doc, Kind, Para};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

static DEF_BR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*[<〈\[［【]\s*(표|그림)\s*(\d+(?:-\d+)?)\s*[>〉\]］】]").unwrap());
static DEF_DOT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(표|그림)\s*(\d+(?:-\d+)?)\s*[.:]\s").unwrap());
static MENTION_BR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[<〈\[［]\s*(표|그림)\s*(\d+(?:-\d+)?)\s*[>〉\]］]").unwrap());
static MENTION_REF: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(표|그림)\s*(\d+(?:-\d+)?)\s*(?:을|를)?\s*(참조|참고)").unwrap());

pub fn captions(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut defs: BTreeMap<String, Vec<(String, &Para)>> = BTreeMap::new();
    let mut mentions: Vec<(String, String, &Para)> = Vec::new();
    for p in d.paras.iter().filter(|p| readable(p)) {
        let def = DEF_BR.captures(&p.text).or_else(|| DEF_DOT.captures(&p.text));
        let skip = def.as_ref().map(|m| m.get(0).unwrap().end()).unwrap_or(0);
        if let Some(m) = &def {
            defs.entry(m[1].to_string()).or_default().push((m[2].to_string(), p));
        }
        for re in [&*MENTION_BR, &*MENTION_REF] {
            for m in re.captures_iter(&p.text) {
                if m.get(0).unwrap().start() >= skip {
                    mentions.push((m[1].to_string(), m[2].to_string(), p));
                }
            }
        }
    }
    let mut out = Vec::new();
    for (k, v) in &defs {
        let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
        for (n, p) in v {
            *seen.entry(n.as_str()).or_default() += 1;
            if seen[n.as_str()] == 2 {
                out.push(found("표·그림 번호", p, |w| format!("{w}: 〈{k} {n}〉 번호가 두 번 쓰임 — 번호를 다시 매기세요")));
            }
        }
        if v.iter().all(|(n, _)| !n.contains('-')) {
            let nums: BTreeSet<u32> = v.iter().filter_map(|(n, _)| n.parse().ok()).collect();
            let max = *nums.iter().max().unwrap_or(&0);
            let missing: Vec<String> = (1..max).filter(|i| !nums.contains(i)).map(|i| i.to_string()).collect();
            if !missing.is_empty() {
                let p = v[0].1;
                out.push(found("표·그림 번호", p, |w| format!("〈{k}〉 번호가 건너뜀: {} 없음(첫 제목 {w}) — 번호를 차례로 매기세요", missing.join(", "))));
            }
        }
        let names: BTreeSet<&str> = v.iter().map(|(n, _)| n.as_str()).collect();
        let mut told = BTreeSet::new();
        for (mk, mn, p) in &mentions {
            if mk == k && !names.contains(mn.as_str()) && told.insert(mn.clone()) {
                out.push(found("표·그림 번호", p, |w| format!("{w}: 본문이 〈{k} {mn}〉을 가리키는데 그런 {k}가 없음 — 번호를 고치세요")));
            }
        }
    }
    out
}

static REF_HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:[IVX0-9]+\.?\s*|[■□◆▣●○]\s*)?(참고\s?문헌|참고자료 목록|References?|Bibliography)\s*$").unwrap());
static ENTRY_NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\[(\d+)\]").unwrap());
static ENTRY_AUTH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*([가-힣]{2,4}|[A-Z][A-Za-z'\-]+)").unwrap());
static YEAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:19|20)\d{2}").unwrap());
static CITE_NUM: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d+(?:\s*[,\-–]\s*\d+)*)\]").unwrap());
static CITE_AY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\(([가-힣]{2,4}|[A-Z][A-Za-z'\-]+)(?:\s*외|\s+et al\.?|\s*등)?,\s*((?:19|20)\d{2})[a-z]?\)").unwrap()
});

pub fn citations(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    for (i, n) in d.notes.iter().enumerate() {
        if n.text.trim().is_empty() {
            let what = if n.endnote { "미주" } else { "각주" };
            out.push(Finding {
                kind: "각주·인용".into(),
                para: Some(n.top),
                text: format!("본문 문단 {}: {} {}번 표시는 있는데 내용이 비어 있음 — 내용을 쓰거나 표시를 지우세요", n.top, what, i + 1),
                ..Default::default()
            });
        }
    }
    let head_cell = |p: &Para| {
        p.kind == Kind::Cell
            && p.cell.map(|s| d.tables[s.table - 1].rows == 1 && d.tables[s.table - 1].outer.is_none()).unwrap_or(false)
            && REF_HEAD.is_match(&p.text)
    };
    let Some(h) = d.paras.iter().find(|p| (p.kind == Kind::Body && REF_HEAD.is_match(&p.text)) || head_cell(p)).map(|p| p.top) else { return out };
    let entries: Vec<&Para> = d.paras.iter().filter(|p| p.kind == Kind::Body && p.top > h && !p.text.trim().is_empty()).collect();
    let before: Vec<&Para> = d.paras.iter().filter(|p| (prose(p) || p.kind == Kind::Cell) && p.top < h).collect();
    let mut nums: BTreeMap<u32, &Para> = BTreeMap::new();
    let mut ays: Vec<(String, String, &Para)> = Vec::new();
    for e in &entries {
        if let Some(m) = ENTRY_NUM.captures(&e.text) {
            nums.insert(m[1].parse().unwrap_or(0), e);
        } else if let (Some(a), Some(y)) = (ENTRY_AUTH.captures(&e.text), YEAR.find(&e.text)) {
            ays.push((a[1].to_string(), y.as_str().to_string(), e));
        }
    }
    let mut cited_n: BTreeMap<u32, &Para> = BTreeMap::new();
    let mut cited_ay: Vec<(String, String, &Para)> = Vec::new();
    for p in &before {
        for m in CITE_NUM.captures_iter(&p.text) {
            for part in m[1].split(',') {
                let ab: Vec<u32> = part.split(|c| c == '-' || c == '–').filter_map(|x| x.trim().parse().ok()).collect();
                if ab.len() == 2 && ab[0] <= ab[1] && ab[1] - ab[0] < 50 {
                    for k in ab[0]..=ab[1] {
                        cited_n.entry(k).or_insert(p);
                    }
                } else if ab.len() == 1 {
                    cited_n.entry(ab[0]).or_insert(p);
                }
            }
        }
        for m in CITE_AY.captures_iter(&p.text) {
            cited_ay.push((m[1].to_string(), m[2].to_string(), p));
        }
    }
    let mut v = Vec::new();
    if !nums.is_empty() {
        for (k, p) in &cited_n {
            if !nums.contains_key(k) {
                v.push(found("각주·인용", p, |w| format!("{w}: 인용 [{k}]이 참고문헌 목록에 없음 — 목록에 넣거나 번호를 고치세요")));
            }
        }
        if !cited_n.is_empty() {
            for (k, p) in &nums {
                if !cited_n.contains_key(k) {
                    v.push(found("각주·인용", p, |w| format!("{w}: 참고문헌 [{k}]이 본문에서 한 번도 인용되지 않음 — 인용하거나 목록에서 빼세요")));
                }
            }
        }
    }
    if !ays.is_empty() {
        for (a, y, p) in &cited_ay {
            if !ays.iter().any(|(ea, ey, _)| ea == a && ey == y) {
                v.push(found("각주·인용", p, |w| format!("{w}: 인용 ({a}, {y})이 참고문헌 목록에 없음 — 목록에 넣거나 인용을 고치세요")));
            }
        }
        if !cited_ay.is_empty() {
            for (a, y, p) in &ays {
                if !cited_ay.iter().any(|(ca, cy, _)| ca == a && cy == y) {
                    v.push(found("각주·인용", p, |w| format!("{w}: 참고문헌 ({a}, {y})이 본문에서 인용되지 않음 — 인용하거나 목록에서 빼세요")));
                }
            }
        }
    }
    out.extend(cap(v, 12, "각주·인용"));
    out
}
