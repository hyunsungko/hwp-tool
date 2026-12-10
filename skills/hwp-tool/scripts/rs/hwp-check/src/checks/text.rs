use super::{cap, found, prose, q, readable, Finding, Opts};
use crate::model::{Doc, Para};
use regex::Regex;
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

fn hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

struct Pat {
    name: &'static str,
    re: Regex,
    ascii_alone: bool,
}

static PH: LazyLock<Vec<Pat>> = LazyLock::new(|| {
    let p = |name, re: &str, ascii_alone| Pat { name, re: Regex::new(re).unwrap(), ascii_alone };
    vec![
        p("○○", r"[○◯]{2,}", false),
        p("OO", r"OO+", true),
        p("XXX", r"[Xx]{3,}", true),
        p("{{…}}", r"\{\{[^}]*\}\}", false),
        p("[내용]", r"[\[［](내용|제목|이름|성명|날짜|입력|작성|기관명|부서명|회사명)[\]］]", false),
        p("(작성)", r"^\s*\((작성|작성 중|작성 예정|내용|내용 입력)\)\s*$", false),
        p("TBD", r"TBD|TBA", true),
        p("입력 안내", r"입력하세요|입력해\s?주세요|(을|를) 넣으세요", false),
    ]
});

static EXAMPLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"예시|예\)|예:|〈예〉|<예>|\(예\)|가상|사례").unwrap());

fn ascii_alone(t: &str, s: usize, e: usize) -> bool {
    let before = t[..s].chars().last().map(|c| c.is_ascii_alphabetic()).unwrap_or(false);
    let after = t[e..].chars().next().map(|c| c.is_ascii_alphabetic()).unwrap_or(false);
    !before && !after
}

pub fn placeholder(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    for p in d.paras.iter().filter(|p| readable(p)) {
        let t = p.text.trim();
        if p.cell.is_some() && p.kind == crate::model::Kind::Cell && matches!(t, "?" | "??" | "???" | "？") {
            out.push(found("남은 자리표시", p, |w| format!("{w}: 셀에 「{t}」만 있음 — 값을 채우거나 비우세요")));
            continue;
        }
        let example = EXAMPLE.is_match(&p.text);
        for pat in PH.iter() {
            let mask = matches!(pat.name, "○○" | "OO" | "XXX");
            if mask && (example || p.text.chars().filter(|c| hangul(*c)).count() > 24) {
                continue;
            }
            if let Some(m) = pat.re.find_iter(&p.text).find(|m| !pat.ascii_alone || ascii_alone(&p.text, m.start(), m.end())) {
                let s = p.text[..m.start()].chars().rev().take(10).collect::<Vec<_>>().into_iter().rev().collect::<String>();
                let e: String = p.text[m.end()..].chars().take(10).collect();
                let ex = format!("{s}{}{e}", m.as_str());
                out.push(found("남은 자리표시", p, |w| format!("{w}: 채우지 않은 자리표시 {} {} — 실제 내용으로 바꾸세요", pat.name, q(&ex))));
                break;
            }
        }
    }
    cap(out, 15, "남은 자리표시")
}

pub fn sentences(t: &str) -> Vec<String> {
    let cs: Vec<char> = t.chars().collect();
    let mut out = Vec::new();
    let mut s = 0;
    for i in 0..cs.len() {
        if matches!(cs[i], '.' | '?' | '!') && i > 0 && (hangul(cs[i - 1]) || matches!(cs[i - 1], ')' | '」' | '"' | '”')) && (i + 1 == cs.len() || cs[i + 1].is_whitespace()) {
            let seg: String = cs[s..=i].iter().collect();
            if !seg.trim().is_empty() {
                out.push(seg.trim().to_string());
            }
            s = i + 1;
        }
    }
    let seg: String = cs[s..].iter().collect();
    if !seg.trim().is_empty() {
        out.push(seg.trim().to_string());
    }
    out
}

pub fn long(d: &Doc, o: &Opts) -> Vec<Finding> {
    let max = o.raw.get("sentence_max").and_then(|v| v.as_u64()).unwrap_or(120) as usize;
    let mut out = Vec::new();
    for p in d.paras.iter().filter(|p| prose(p)) {
        for s in sentences(&p.text) {
            let n = s.chars().count();
            if n > max {
                out.push(found("긴 문장", p, |w| format!("{w}: 문장 하나가 {n}자 {} — {max}자 안으로 나누세요", q(&s))));
            }
        }
    }
    cap(out, 10, "긴 문장")
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
enum End {
    Da,
    Formal,
    Noun,
}

fn ending(s: &str) -> Option<End> {
    let t: String = s.trim_end_matches(|c: char| matches!(c, '.' | ' ' | ')' | '"' | '”' | '」')).to_string();
    let cs: Vec<char> = t.chars().collect();
    if cs.len() < 8 || !t.contains(' ') {
        return None;
    }
    let last = *cs.last()?;
    let prev = cs[cs.len() - 2];
    if last == '다' && prev == '니' {
        return Some(End::Formal);
    }
    if last == '다' {
        return Some(End::Da);
    }
    if "음함됨임짐씀냄둠줌봄옴움늚".contains(last) {
        return Some(End::Noun);
    }
    None
}

fn end_name(e: End) -> &'static str {
    match e {
        End::Da => "…다.",
        End::Formal => "…습니다.",
        End::Noun => "…음·함",
    }
}

pub fn endings(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut groups: BTreeMap<u32, BTreeMap<End, Vec<(&Para, String)>>> = BTreeMap::new();
    for p in d.paras.iter().filter(|p| prose(p)) {
        for s in sentences(&p.text) {
            if let Some(e) = ending(&s) {
                groups.entry(p.para_pr).or_default().entry(e).or_default().push((p, s));
            }
        }
    }
    let mut out = Vec::new();
    for (_, g) in groups {
        let big: Vec<_> = g.iter().filter(|(_, v)| v.len() >= 3).collect();
        if big.len() < 2 {
            continue;
        }
        let major = big.iter().max_by_key(|(_, v)| v.len()).unwrap();
        for (e, v) in &big {
            if *e == major.0 {
                continue;
            }
            let ex: Vec<String> = v.iter().take(3).map(|(_, s)| {
                let cs: Vec<char> = s.chars().collect();
                cs[cs.len().saturating_sub(8)..].iter().collect()
            }).collect();
            let (p0, _) = &v[0];
            out.push(found("문장 끝 섞임", p0, |w| format!(
                "같은 수준의 본문 문단에서 문장 끝이 섞임: {} {}문장, {} {}문장. 적은 쪽 첫 자리 {w}, 예: 「{}」 — 한 가지로 맞추세요",
                end_name(*major.0), major.1.len(), end_name(**e), v.len(), ex.join(" / ")
            )));
        }
    }
    out
}

const TERMS: [(&str, &str); 9] = [
    ("데이타", "데이터"),
    ("컨텐츠", "콘텐츠"),
    ("어플리케이션", "애플리케이션"),
    ("메세지", "메시지"),
    ("리더쉽", "리더십"),
    ("워크샵", "워크숍"),
    ("싸이트", "사이트"),
    ("화이팅", "파이팅"),
    ("스케쥴", "스케줄"),
];

const PARTICLES: [&str; 22] = [
    "에서는", "으로는", "에게서", "에서", "으로", "에게", "까지", "부터", "보다", "처럼", "과의", "와의", "은", "는", "이", "가", "을", "를", "의", "에", "로", "도",
];

fn stem(w: &str) -> String {
    for p in PARTICLES {
        if let Some(s) = w.strip_suffix(p) {
            if s.chars().count() >= 2 {
                return s.to_string();
            }
        }
    }
    w.to_string()
}

fn words(t: &str) -> Vec<String> {
    t.split(|c: char| c.is_whitespace())
        .map(|w| w.trim_matches(|c: char| !hangul(c)).to_string())
        .collect()
}

pub fn terms(d: &Doc, o: &Opts) -> Vec<Finding> {
    let mut pairs: Vec<(String, String)> = TERMS.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    if let Some(a) = o.raw.get("terms").and_then(|v| v.as_array()) {
        for x in a {
            if let Some(v) = x.as_array() {
                if v.len() == 2 {
                    pairs.push((v[0].as_str().unwrap_or("").into(), v[1].as_str().unwrap_or("").into()));
                }
            }
        }
    }
    let paras: Vec<&Para> = d.paras.iter().filter(|p| readable(p)).collect();
    let mut out = Vec::new();
    for (a, b) in pairs.iter().filter(|(a, b)| !a.is_empty() && !b.is_empty()) {
        let na: usize = paras.iter().map(|p| p.text.matches(a.as_str()).count()).sum();
        let nb: usize = paras.iter().map(|p| p.text.matches(b.as_str()).count()).sum();
        if na > 0 && nb > 0 {
            let (minor, mn) = if na <= nb { (a, na) } else { (b, nb) };
            let p = paras.iter().find(|p| p.text.contains(minor.as_str())).unwrap();
            out.push(found("용어 섞임", p, |w| format!("「{a}」 {na}번과 「{b}」 {nb}번이 섞여 씀(적은 쪽 「{minor}」 {mn}번, 첫 자리 {w}) — 하나로 맞추세요")));
        }
    }
    let mut joined: HashMap<String, (usize, &Para)> = HashMap::new();
    let mut spaced: HashMap<String, (usize, &Para)> = HashMap::new();
    for p in &paras {
        let ws = words(&p.text);
        for w in &ws {
            let s = stem(w);
            if s.chars().count() >= 4 && s.chars().all(hangul) {
                joined.entry(s).or_insert((0, p)).0 += 1;
            }
        }
        for w in ws.windows(2) {
            let (a, b) = (&w[0], stem(&w[1]));
            let (la, lb) = (a.chars().count(), b.chars().count());
            if (2..=5).contains(&la) && (2..=5).contains(&lb) && a.chars().all(hangul) && b.chars().all(hangul) && stem(a) == *a {
                spaced.entry(format!("{a}{b}")).or_insert((0, p)).0 += 1;
            }
        }
    }
    let mut sp = Vec::new();
    for (k, (ns, ps)) in &spaced {
        if let Some((nj, pj)) = joined.get(k) {
            if ns.max(nj) >= &4 && ns.min(nj) * 3 <= *ns.max(nj) {
                let (p, minor) = if ns <= nj { (ps, "띄어 쓴") } else { (pj, "붙여 쓴") };
                sp.push(found("용어 섞임", p, |w| format!("「{k}」을(를) 붙여 {nj}번, 띄어 {ns}번 씀 — 적은 쪽({minor} 것, 첫 자리 {w})을 맞추세요")));
            }
        }
    }
    sp.sort_by(|a, b| a.text.cmp(&b.text));
    out.extend(cap(sp, 8, "용어 섞임"));
    out
}

static DOUBLE_PARTICLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"을를|를을|은는|는은").unwrap());
static SPACE_PUNCT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[가-힣A-Za-z)] +[.,]").unwrap());
static DOUBLE_SPACE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\S( {2,4})\S").unwrap());

const PAIRS: [(char, char); 9] = [('(', ')'), ('[', ']'), ('{', '}'), ('「', '」'), ('『', '』'), ('“', '”'), ('〈', '〉'), ('《', '》'), ('【', '】')];

fn marker_close(cs: &[char], i: usize) -> bool {
    let prev = if i > 0 { cs[i - 1] } else { ' ' };
    if prev.is_ascii_digit() {
        return true;
    }
    let before = if i > 1 { cs[i - 2] } else { ' ' };
    let lone = !before.is_alphanumeric() && !hangul(before);
    lone && ("가나다라마바사아자차카타파하".contains(prev) || prev.is_ascii_alphabetic() || matches!(prev, '①'..='⑳' | 'ⅰ'..='ⅹ' | 'Ⅰ'..='Ⅹ'))
}

fn balance(t: &str, carry: &mut [i32; 9], bad: &mut [i32; 9]) {
    let cs: Vec<char> = t.chars().collect();
    for i in 0..cs.len() {
        for (k, (a, b)) in PAIRS.iter().enumerate() {
            if cs[i] == *a {
                carry[k] += 1;
            } else if cs[i] == *b {
                if carry[k] > 0 {
                    carry[k] -= 1;
                } else if !(k == 0 && marker_close(&cs, i)) && !(k == 1 && i > 0 && cs[i - 1].is_ascii_digit()) {
                    bad[k] -= 1;
                }
            }
        }
    }
}

fn quote_bad(t: &str) -> Option<String> {
    let cs: Vec<char> = t.chars().collect();
    let year = |i: usize| cs.get(i + 1).map(|c| c.is_ascii_digit()).unwrap_or(false) && cs.get(i + 2).map(|c| c.is_ascii_digit()).unwrap_or(false);
    let (mut l, mut r) = (0, 0);
    for i in 0..cs.len() {
        match cs[i] {
            '‘' if !year(i) => l += 1,
            '’' if !year(i) && !(i > 0 && cs[i - 1].is_ascii_alphabetic() && cs.get(i + 1).map(|c| c.is_ascii_alphabetic()).unwrap_or(false)) => r += 1,
            _ => {}
        }
    }
    let mut v = Vec::new();
    if l != r {
        v.push(format!("‘{l}개·’{r}개"));
    }
    if t.matches('"').count() % 2 == 1 {
        v.push("곧은 따옴표 \" 홀수".into());
    }
    if v.is_empty() {
        None
    } else {
        Some(v.join(", "))
    }
}

fn unit_of(p: &Para) -> (u8, usize, u32, u32) {
    match p.cell {
        Some(s) if p.kind == crate::model::Kind::Cell => (1, s.table, s.row, s.col),
        _ => (0, p.top, 0, 0),
    }
}

fn brackets(d: &Doc) -> Vec<Finding> {
    let ps: Vec<&Para> = d.paras.iter().filter(|p| readable(p)).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < ps.len() {
        let u = unit_of(ps[i]);
        let mut j = i;
        let (mut carry, mut bad) = ([0i32; 9], [0i32; 9]);
        let mut first_bad: Option<&Para> = None;
        let mut quotes: Option<(String, &Para)> = None;
        let mut text = String::new();
        let mut body_links = 0;
        while j < ps.len() && (j == i || unit_of(ps[j]) == u || (u.0 == 0 && unit_of(ps[j]).0 == 0 && carry.iter().any(|c| *c > 0) && body_links < 2)) {
            if u.0 == 0 && j > i {
                body_links += 1;
            }
            let before = bad;
            balance(&ps[j].text, &mut carry, &mut bad);
            if before != bad && first_bad.is_none() {
                first_bad = Some(ps[j]);
            }
            if quotes.is_none() {
                if let Some(q) = quote_bad(&ps[j].text) {
                    quotes = Some((q, ps[j]));
                }
            }
            text.push_str(&ps[j].text);
            text.push(' ');
            j += 1;
        }
        let mut msg = Vec::new();
        for (k, (a, b)) in PAIRS.iter().enumerate() {
            if bad[k] < 0 {
                msg.push(format!("짝 없는 {b} {}개", -bad[k]));
            }
            if carry[k] > 0 {
                msg.push(format!("닫히지 않은 {a} {}개", carry[k]));
                first_bad.get_or_insert(ps[i]);
            }
        }
        if !msg.is_empty() {
            let p = first_bad.unwrap_or(ps[i]);
            out.push(found("괄호 짝", p, |w| format!("{w}: 괄호 짝이 맞지 않음({}) {} — 빠진 짝을 넣으세요", msg.join(", "), q(&text))));
        } else if let Some((qm, p)) = quotes {
            out.push(found("괄호 짝", p, |w| format!("{w}: 따옴표 짝이 맞지 않음({qm}) {} — 빠진 짝을 넣으세요", q(&p.text))));
        }
        i = j;
    }
    out
}

fn snippet(t: &str, s: usize, e: usize) -> String {
    let a: String = t[..s].chars().rev().take(8).collect::<Vec<_>>().into_iter().rev().collect();
    let b: String = t[e..].chars().take(8).collect();
    format!("{a}{}{b}", &t[s..e])
}

pub fn typo(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut out = Vec::new();
    for p in d.paras.iter().filter(|p| readable(p)) {
        let t = &p.text;
        if let Some(m) = DOUBLE_PARTICLE.find(t) {
            out.push(found("겹친 말", p, |w| format!("{w}: 조사가 겹침 {} — 하나를 지우세요", q(&snippet(t, m.start(), m.end())))));
        }
        let ws: Vec<&str> = t.split(' ').collect();
        let same = |a: &str, b: &str| {
            a == b || b.strip_prefix(a).map(|r| ["은", "는", "이", "가", "을", "를", "에", "도", "만", "과", "와", "로"].contains(&r)).unwrap_or(false)
        };
        if let Some(i) = (0..ws.len().saturating_sub(1)).find(|&i| !ws[i].is_empty() && same(ws[i], ws[i + 1]) && ws[i].chars().all(hangul) && ws[i].chars().count() <= 6) {
            out.push(found("겹친 말", p, |w| format!("{w}: 같은 낱말이 두 번 이어짐 「{} {}」 — 하나를 지우세요", ws[i], ws[i + 1])));
        }
        if p.kind == crate::model::Kind::Body && t.trim().chars().count() > 10 {
            if let Some(m) = DOUBLE_SPACE.captures_iter(t).find(|m| {
                let g = m.get(1).unwrap();
                let a = t[..g.start()].chars().last().map(hangul).unwrap_or(false);
                let b = t[g.end()..].chars().next().map(hangul).unwrap_or(false);
                t[..g.start()].chars().count() >= 12 && a && b
            }) {
                let g = m.get(1).unwrap();
                out.push(found("겹친 공백", p, |w| format!("{w}: 공백이 {}개 겹침 {} — 하나로 줄이세요", g.as_str().len(), q(&snippet(t, g.start(), g.end())))));
            }
        }
        if let Some(m) = SPACE_PUNCT.find_iter(t).find(|m| {
            let nx = t[m.end()..].chars().next();
            !matches!(nx, Some(c) if c.is_ascii_digit() || c == '.')
        }) {
            out.push(found("문장부호 앞 공백", p, |w| format!("{w}: 마침표·쉼표 앞에 공백 {} — 공백을 지우세요", q(&snippet(t, m.start(), m.end())))));
        }
    }
    out.extend(brackets(d));
    cap(out, 15, "겹친 말·괄호")
}

struct Form {
    group: &'static str,
    name: &'static str,
    re: Regex,
    tail_not_hangul: bool,
}

static FORMS: LazyLock<Vec<Form>> = LazyLock::new(|| {
    let f = |group, name, re: &str, tail_not_hangul| Form { group, name, re: Regex::new(re).unwrap(), tail_not_hangul };
    vec![
        f("날짜", "2026.12.10", r"(?:19|20)\d{2}\.(?:0?[1-9]|1[0-2])\.(?:0?[1-9]|[12]\d|3[01])", false),
        f("날짜", "2026. 12. 10.", r"(?:19|20)\d{2}\. (?:0?[1-9]|1[0-2])\. (?:0?[1-9]|[12]\d|3[01])\.", false),
        f("날짜", "2026-12-10", r"(?:19|20)\d{2}-(?:0?[1-9]|1[0-2])-(?:0?[1-9]|[12]\d|3[01])", false),
        f("날짜", "2026/12/10", r"(?:19|20)\d{2}/(?:0?[1-9]|1[0-2])/(?:0?[1-9]|[12]\d|3[01])", false),
        f("퍼센트", "18%", r"\d%", false),
        f("퍼센트", "18 %", r"\d %", false),
        f("단위", "10명", r"\d(명|건|개|곳)", false),
        f("단위", "10 명", r"\d (명|건|개|곳)", true),
    ]
});

pub fn notation(d: &Doc, _: &Opts) -> Vec<Finding> {
    let mut count: BTreeMap<&str, BTreeMap<&str, (usize, Option<(&Para, String)>)>> = BTreeMap::new();
    for p in d.paras.iter().filter(|p| readable(p)) {
        for f in FORMS.iter() {
            for m in f.re.find_iter(&p.text) {
                if f.tail_not_hangul && p.text[m.end()..].chars().next().map(hangul).unwrap_or(false) {
                    continue;
                }
                let e = count.entry(f.group).or_default().entry(f.name).or_insert((0, None));
                e.0 += 1;
                if e.1.is_none() {
                    e.1 = Some((p, m.as_str().to_string()));
                }
            }
        }
    }
    let mut out = Vec::new();
    for (g, forms) in count {
        if forms.len() < 2 {
            continue;
        }
        let (mname, mv) = forms.iter().max_by_key(|(_, v)| v.0).unwrap();
        if mv.0 < 2 {
            continue;
        }
        for (name, v) in &forms {
            if name == mname || v.0 >= mv.0 {
                continue;
            }
            let (p, ex) = v.1.as_ref().unwrap();
            out.push(found("표기 섞임", p, |w| format!(
                "{g} 표기가 섞임: 「{mname}」꼴 {}번, 「{name}」꼴 {}번. 적은 쪽 첫 자리 {w} {} — 「{mname}」꼴로 맞추세요",
                mv.0, v.0, q(ex)
            )));
        }
    }
    out
}
