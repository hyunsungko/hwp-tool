use fancy_regex::{Captures, Regex};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::sync::LazyLock;

macro_rules! re {
    ($name:ident, $pat:expr) => {
        pub static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).unwrap());
    };
}

re!(INLINE, r"\*\*(.+?)\*\*|__(.+?)__|`([^`]+)`|\[([^\]]+)\]\([^)]+\)|(?<![\w*])\*([^*\s][^*]*?)\*(?![\w*])");
re!(PLAIN1, r"\*\*(.+?)\*\*|__(.+?)__|`([^`]+)`");
re!(PLAIN2, r"(?<![\w*])\*([^*\s][^*]*?)\*(?![\w*])");
re!(HEAD, r"^(#{1,6})\s+(.*)$");
re!(IMG_LINE, r"^\s*!\[[^\]]*\]\([^)]+\)\s*$");
re!(IMG_CAP, r"^\s*!\[([^\]]*)\]\(([^)]+)\)");
re!(TROW, r"^\s*\|.*\|\s*$");
re!(SEP, r"^:?-{2,}:?$");
re!(BUL, r"^\s*[-*+]\s+");
re!(NUM, r"^\s*\d+[.)]\s+");
re!(PB, r"^\s*<!--\s*쪽\s*-->\s*$");
re!(HR, r"^\s*(-{3,}|\*{3,}|_{3,})\s*$");
re!(PARA_NOTE, r"^\s*(주\s*[:：)]|※|\*\s|자료\s*[:：]|출처\s*[:：])");
re!(NOTE, r"^\s*(주\s*[:：)]|\*\s|※|자료\s*[:：]|출처\s*[:：])");
re!(CAPTION, r"^\s*(\[[^\]]{1,60}\]|<표\s*\d+>.*|\[표\s*\d+\].*)\s*$");
re!(LABEL_RUN, r"^(\([^)]{1,16}\))\s*");
re!(NOTE_HEAD, r"^\s*주\s*[:：)]\s*");
re!(NOTE_STAR, r"^\s*\*\s+");
re!(FRONT, r"(?s)^---\n(.*?)\n---\n");

pub fn is(re: &Regex, s: &str) -> bool {
    re.is_match(s).unwrap_or(false)
}

pub fn caps<'t>(re: &Regex, s: &'t str) -> Option<Captures<'t>> {
    re.captures(s).ok().flatten()
}

pub fn sub(re: &Regex, s: &str, mut f: impl FnMut(&Captures) -> String) -> String {
    let mut out = String::new();
    let mut pos = 0;
    for c in re.captures_iter(s) {
        let c = c.unwrap();
        let m = c.get(0).unwrap();
        out.push_str(&s[pos..m.start()]);
        out.push_str(&f(&c));
        pos = m.end();
    }
    out.push_str(&s[pos..]);
    out
}

pub fn sub_first(re: &Regex, s: &str, to: &str) -> String {
    match caps(re, s) {
        Some(c) => {
            let m = c.get(0).unwrap();
            format!("{}{}{}", &s[..m.start()], to, &s[m.end()..])
        }
        None => s.to_string(),
    }
}

fn g<'a>(c: &Captures<'a>, i: usize) -> Option<&'a str> {
    c.get(i).map(|m| m.as_str()).filter(|s| !s.is_empty())
}

pub fn runs(text: &str) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut pos = 0;
    for c in INLINE.captures_iter(text) {
        let c = c.unwrap();
        let m = c.get(0).unwrap();
        if m.start() > pos {
            out.push(json!({"text": &text[pos..m.start()]}));
        }
        if let Some(t) = g(&c, 1).or(g(&c, 2)) {
            out.push(json!({"text": t, "bold": true}));
        } else if let Some(t) = g(&c, 5) {
            out.push(json!({"text": t, "italic": true}));
        } else {
            out.push(json!({"text": g(&c, 3).or(g(&c, 4)).unwrap_or("")}));
        }
        pos = m.end();
    }
    if pos < text.len() {
        out.push(json!({"text": &text[pos..]}));
    }
    out.retain(|r| r["text"].as_str().map_or(false, |s| !s.is_empty()));
    if out.is_empty() {
        out.push(json!({"text": ""}));
    }
    out
}

pub fn plain(s: &str) -> String {
    let s = sub(&PLAIN1, s, |c| g(c, 1).or(g(c, 2)).or(g(c, 3)).unwrap_or("").to_string());
    sub(&PLAIN2, &s, |c| c.get(1).map_or("", |m| m.as_str()).to_string())
}

pub fn pystrip(s: &str) -> &str {
    s.trim_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c))
}

pub fn clen(s: &str) -> usize {
    s.chars().count()
}

#[derive(Clone, Debug)]
pub enum Block {
    H1(String),
    H2(String),
    H3(String),
    P(String),
    Bullet(String),
    Number(String),
    Quote(String),
    PageBreak,
    Table(Vec<Vec<String>>),
    Image(String, String),
    Kpi(Vec<Vec<String>>),
    Chart(String),
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    H1,
    H2,
    H3,
    P,
    Bullet,
    Number,
    Quote,
    PageBreak,
    Table,
    Image,
    Kpi,
    Chart,
    None,
}

impl Block {
    pub fn kind(&self) -> Kind {
        match self {
            Block::H1(_) => Kind::H1,
            Block::H2(_) => Kind::H2,
            Block::H3(_) => Kind::H3,
            Block::P(_) => Kind::P,
            Block::Bullet(_) => Kind::Bullet,
            Block::Number(_) => Kind::Number,
            Block::Quote(_) => Kind::Quote,
            Block::PageBreak => Kind::PageBreak,
            Block::Table(_) => Kind::Table,
            Block::Image(..) => Kind::Image,
            Block::Kpi(_) => Kind::Kpi,
            Block::Chart(_) => Kind::Chart,
        }
    }

    pub fn text(&self) -> &str {
        match self {
            Block::H1(s) | Block::H2(s) | Block::H3(s) | Block::P(s) | Block::Bullet(s) | Block::Number(s)
            | Block::Quote(s) | Block::Chart(s) => s,
            _ => "",
        }
    }
}

pub fn blocks(md: &str) -> Result<Vec<Block>, String> {
    let md = md.replace("\r\n", "\n");
    let lines: Vec<&str> = md.split('\n').collect();
    let mut out = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let flush = |para: &mut Vec<String>, out: &mut Vec<Block>| {
        if !para.is_empty() {
            let j: Vec<&str> = para.iter().map(|s| pystrip(s)).collect();
            out.push(Block::P(j.join(" ")));
            para.clear();
        }
    };
    let mut i = 0;
    while i < lines.len() {
        let s = lines[i].trim_end_matches(|c: char| c.is_whitespace() || ('\x1c'..='\x1f').contains(&c));
        let st = pystrip(s);
        if st.starts_with("```chart") {
            flush(&mut para, &mut out);
            let mut spec = Vec::new();
            i += 1;
            while i < lines.len() && !pystrip(lines[i]).starts_with("```") {
                spec.push(lines[i]);
                i += 1;
            }
            out.push(Block::Chart(spec.join("\n")));
        } else if st.starts_with("```kpi") {
            flush(&mut para, &mut out);
            let mut rows = Vec::new();
            i += 1;
            while i < lines.len() && !pystrip(lines[i]).starts_with("```") {
                if !pystrip(lines[i]).is_empty() {
                    rows.push(lines[i].split('|').map(|c| pystrip(c).to_string()).collect());
                }
                i += 1;
            }
            out.push(Block::Kpi(rows));
        } else if let Some(m) = caps(&HEAD, s) {
            flush(&mut para, &mut out);
            let lv = m.get(1).unwrap().as_str().len();
            let t = pystrip(pystrip(m.get(2).unwrap().as_str()).trim_matches('#')).to_string();
            out.push(match lv { 1 => Block::H1(t), 2 => Block::H2(t), _ => Block::H3(t) });
        } else if is(&IMG_LINE, s) {
            flush(&mut para, &mut out);
            let mm = caps(&IMG_CAP, s).unwrap();
            out.push(Block::Image(mm.get(1).unwrap().as_str().to_string(), mm.get(2).unwrap().as_str().to_string()));
        } else if is(&TROW, s) {
            flush(&mut para, &mut out);
            let mut rows: Vec<Vec<String>> = Vec::new();
            while i < lines.len() && is(&TROW, lines[i]) {
                let inner = pystrip(lines[i]).trim_matches('|');
                let cells: Vec<String> = inner.split('|').map(|c| pystrip(c).to_string()).collect();
                if !cells.iter().filter(|c| !c.is_empty()).all(|c| is(&SEP, c)) {
                    rows.push(cells);
                }
                i += 1;
            }
            let n = rows.iter().map(|r| r.len()).max().ok_or("미지원: 구분 줄만 있는 표")?;
            out.push(Block::Table(rows.into_iter().map(|mut r| { r.resize(n, String::new()); r }).collect()));
            continue;
        } else if is(&BUL, s) {
            flush(&mut para, &mut out);
            out.push(Block::Bullet(sub_first(&BUL, s, "")));
        } else if is(&NUM, s) {
            flush(&mut para, &mut out);
            out.push(Block::Number(st.to_string()));
        } else if s.starts_with('>') {
            flush(&mut para, &mut out);
            out.push(Block::Quote(pystrip(s.trim_start_matches(|c| c == '>' || c == ' ')).to_string()));
        } else if is(&PB, s) {
            flush(&mut para, &mut out);
            out.push(Block::PageBreak);
        } else if is(&HR, s) || st.is_empty() {
            flush(&mut para, &mut out);
        } else {
            if !para.is_empty() && is(&PARA_NOTE, s) {
                flush(&mut para, &mut out);
            }
            para.push(s.to_string());
        }
        i += 1;
    }
    flush(&mut para, &mut out);
    Ok(out)
}

pub fn front_matter(md: &str) -> (BTreeMap<String, String>, String) {
    let md = md.replace("\r\n", "\n");
    let mut meta = BTreeMap::new();
    let Some(m) = caps(&FRONT, &md) else { return (meta, md) };
    for line in m.get(1).unwrap().as_str().split('\n') {
        if let Some((k, v)) = line.split_once(':') {
            meta.insert(pystrip(k).to_string(), pystrip(v).to_string());
        }
    }
    let end = m.get(0).unwrap().end();
    (meta, md[end..].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_marks() {
        let r = runs("가 **굵게** 와 *기울임* 과 `코드` [링크](http://x) a*b*c");
        let t: Vec<&str> = r.iter().map(|x| x["text"].as_str().unwrap()).collect();
        assert_eq!(t, ["가 ", "굵게", " 와 ", "기울임", " 과 ", "코드", " ", "링크", " a*b*c"]);
        assert_eq!(plain("**a** *b* x*y*"), "a b x*y*");
    }

    #[test]
    fn table_rows_pad_and_drop_rule() {
        let b = blocks("| a | b | c |\n|---|:--:|\n| 1 | 2 |\n").unwrap();
        match &b[0] {
            Block::Table(r) => assert_eq!(r, &vec![vec!["a", "b", "c"], vec!["1", "2", ""]]),
            _ => panic!(),
        }
    }
}
