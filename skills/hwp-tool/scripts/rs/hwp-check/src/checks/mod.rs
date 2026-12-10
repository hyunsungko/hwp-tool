use crate::model::{cell_name, Doc, Kind, Para};
use serde_json::{json, Map, Value};

pub mod contrast;
pub mod form;
pub mod numbers;
pub mod pages;
pub mod print;
pub mod refs;
pub mod structure;
pub mod text;
pub mod totals;
pub mod xq;

#[derive(Default, Clone)]
pub struct Finding {
    pub kind: String,
    pub text: String,
    pub table: Option<usize>,
    pub row: Option<u32>,
    pub para: Option<usize>,
    pub cell: Option<String>,
    pub level: Option<Level>,
    pub page: Option<u32>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Level {
    Error,
    Warn,
}

pub struct Opts {
    pub raw: Value,
    pub strict: bool,
    pub layout: Option<Value>,
    pub relaid: Option<String>,
    pub cut_error: bool,
}

impl Opts {
    pub fn list(&self, k: &str) -> Vec<String> {
        self.raw.get(k).and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default()
    }
}

pub type CheckFn = fn(&Doc, &Opts) -> Vec<Finding>;

pub struct Check {
    pub id: &'static str,
    pub on_page: bool,
    pub name: &'static str,
    pub level: Level,
    pub on: bool,
    pub run: CheckFn,
}

pub fn registry() -> Vec<Check> {
    use Level::*;
    vec![
        Check { on_page: false, id: "nested", name: "표 안의 표", level: Warn, on: false, run: structure::nested },
        Check { on_page: false, id: "narrow", name: "좁은 셀", level: Warn, on: true, run: structure::narrow },
        Check { on_page: false, id: "picture", name: "넘치는 그림", level: Error, on: true, run: structure::picture },
        Check { on_page: false, id: "grid", name: "표 격자 어긋남", level: Error, on: true, run: structure::grid },
        Check { on_page: false, id: "lines", name: "어긋난 세로선", level: Warn, on: true, run: structure::lines },
        Check { on_page: false, id: "blank", name: "빈 문단·공백 맞춤", level: Warn, on: true, run: structure::blank },
        Check { on_page: false, id: "placeholder", name: "남은 자리표시", level: Error, on: true, run: text::placeholder },
        Check { on_page: false, id: "rate", name: "비율 계산", level: Warn, on: true, run: numbers::rate },
        Check { on_page: false, id: "pctsum", name: "비율 합계", level: Warn, on: true, run: numbers::pct_sum },
        Check { on_page: false, id: "mismatch", name: "글과 표 값 다름", level: Warn, on: true, run: numbers::mismatch },
        Check { on_page: false, id: "long", name: "긴 문장", level: Warn, on: true, run: text::long },
        Check { on_page: false, id: "endings", name: "문장 끝 섞임", level: Warn, on: true, run: text::endings },
        Check { on_page: false, id: "terms", name: "용어 섞임", level: Warn, on: true, run: text::terms },
        Check { on_page: false, id: "typo", name: "겹친 말·괄호", level: Warn, on: true, run: text::typo },
        Check { on_page: false, id: "notation", name: "표기 섞임", level: Warn, on: true, run: text::notation },
        Check { on_page: false, id: "captions", name: "표·그림 번호", level: Warn, on: true, run: refs::captions },
        Check { on_page: false, id: "citations", name: "각주·인용", level: Warn, on: true, run: refs::citations },
        Check { on_page: false, id: "fonts", name: "글꼴", level: Warn, on: true, run: print::fonts },
        Check { on_page: false, id: "gray", name: "흑백 인쇄 색", level: Warn, on: true, run: print::gray },
        Check { on_page: false, id: "fixed", name: "고정 문구", level: Error, on: true, run: print::fixed },
        Check { on_page: false, id: "leftover", name: "남은 기호", level: Error, on: true, run: form::leftover },
        Check { on_page: false, id: "default_font", name: "기본 바탕 글꼴", level: Error, on: false, run: form::default_font },
        Check { on_page: false, id: "wide", name: "넓은 표", level: Error, on: true, run: form::wide },
        Check { on_page: false, id: "unstyled", name: "서식 없는 표", level: Error, on: true, run: form::unstyled },
        Check { on_page: false, id: "totals", name: "표 합계", level: Error, on: true, run: totals::totals },
        Check { on_page: false, id: "contrast", name: "인쇄 대비·작은 글자", level: Error, on: true, run: contrast::contrast_checks },
        Check { on_page: true, id: "pages", name: "빈 쪽·쪽 끝 제목·여백 밖 글", level: Error, on: true, run: pages::pages },
        Check { on_page: true, id: "table_pages", name: "표 쪽 배치·쪽 아래 빈 곳", level: Warn, on: true, run: pages::table_pages },
        Check { on_page: true, id: "word_cut", name: "낱말 잘림", level: Warn, on: true, run: pages::word_cut },
    ]
}

pub fn run_all(d: &Doc, o: &Opts, only: &[String], skip: &[String]) -> Vec<Value> {
    let mut skip: Vec<String> = skip.to_vec();
    skip.extend(o.list("disable"));
    let enable = o.list("enable");
    let mut out = Vec::new();
    let rows = pages::rowpages(d, o);
    for c in registry() {
        let hit = |l: &[String]| l.iter().any(|x| x == c.id || x == c.name);
        let on = if !only.is_empty() { hit(only) } else { (c.on || hit(&enable)) && !hit(&skip) };
        if !on {
            continue;
        }
        for mut f in (c.run)(d, o) {
            if let (false, None, Some(t), Some(rp)) = (c.on_page, f.page, f.table, rows.as_ref()) {
                if let Some(Some(p)) = rp.get(&t).and_then(|v| v.get(f.row.unwrap_or(0) as usize)) {
                    f.page = Some(*p as u32);
                }
            }
            let mut m = Map::new();
            m.insert("수준".into(), json!(if f.level.unwrap_or(c.level) == Level::Error { "오류" } else { "경고" }));
            m.insert("종류".into(), json!(f.kind));
            m.insert("검사".into(), json!(c.id));
            m.insert("내용".into(), json!(f.text));
            if let Some(t) = f.table {
                m.insert("표".into(), json!(t));
            }
            if let Some(r) = f.row {
                m.insert("행".into(), json!(r));
            }
            if let Some(p) = f.page {
                m.insert("쪽".into(), json!(p));
            }
            if let Some(p) = f.para {
                m.insert("문단".into(), json!(p));
            }
            if let Some(s) = f.cell {
                m.insert("셀".into(), json!(s));
            }
            out.push(Value::Object(m));
        }
    }
    out
}

pub fn q(s: &str) -> String {
    let t: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let n = t.chars().count();
    if n <= 30 {
        format!("「{t}」")
    } else {
        format!("「{}…」", t.chars().take(29).collect::<String>())
    }
}

pub fn at(p: &Para, f: &mut Finding) -> String {
    match (p.kind, p.cell) {
        (Kind::Cell, Some(s)) => {
            let n = cell_name(s.col, s.row);
            f.table = Some(s.table);
            f.row = Some(s.row);
            f.cell = Some(n.clone());
            format!("표 {} 셀 {}", s.table, n)
        }
        (Kind::Caption, Some(s)) => {
            f.table = Some(s.table);
            format!("표 {} 제목", s.table)
        }
        (Kind::Note, _) => {
            f.para = Some(p.top);
            format!("본문 문단 {}의 각주", p.top)
        }
        (Kind::HeadFoot, _) => "머리말·꼬리말".into(),
        _ => {
            f.para = Some(p.top);
            format!("본문 문단 {}", p.top)
        }
    }
}

pub fn found(kind: &str, p: &Para, msg: impl FnOnce(&str) -> String) -> Finding {
    let mut f = Finding { kind: kind.into(), ..Default::default() };
    let w = at(p, &mut f);
    f.text = msg(&w);
    f
}

pub fn readable(p: &Para) -> bool {
    matches!(p.kind, Kind::Body | Kind::Cell | Kind::Caption | Kind::Other)
}

pub fn prose(p: &Para) -> bool {
    p.kind == Kind::Body
}

pub fn cap(mut v: Vec<Finding>, n: usize, kind: &str) -> Vec<Finding> {
    if v.len() > n {
        let more = v.len() - n;
        v.truncate(n);
        v.push(Finding { kind: kind.into(), text: format!("같은 문제가 {more}곳 더 있음"), ..Default::default() });
    }
    v
}
