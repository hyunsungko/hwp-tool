use hwpa_out::Outcome;
use serde_json::Value;
use std::collections::HashMap;

const GROUPS: &[&[&str]] = &[
    &["넣기", "입력", "삽입", "넣", "추가"],
    &["지우기", "삭제", "지우", "없애기"],
    &["고치기", "수정", "편집", "바꾸기", "변경"],
    &["만들기", "생성", "작성"],
    &["보이기", "보기", "표시"],
    &["숨기기", "감추기"],
    &["합치기", "병합"],
    &["나누기", "분할"],
    &["붙이기", "붙여넣기"],
    &["복사", "복사하기"],
    &["글자", "문자"],
    &["그림", "이미지"],
    &["셀", "칸"],
    &["줄", "행"],
    &["열", "칸"],
    &["문단", "단락"],
    &["쪽", "페이지"],
    &["찾기", "검색"],
    &["저장", "저장하기"],
    &["인쇄", "프린트"],
    &["굵게", "진하게", "볼드"],
    &["기울임", "이탤릭"],
    &["취소선", "가운데줄"],
    &["되돌리기", "실행취소"],
    &["확대축소", "확대", "줌"],
];

fn synonyms() -> HashMap<&'static str, Vec<&'static str>> {
    let mut m: HashMap<&'static str, Vec<&'static str>> = HashMap::new();
    for g in GROUPS {
        for w in g.iter() {
            let mut list = m.get(w).cloned().unwrap_or_default();
            for x in g.iter() {
                if !list.contains(x) {
                    list.push(x);
                }
            }
            m.insert(w, list);
        }
    }
    m
}

fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn py_str(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::Null => "None".into(),
        other => other.to_string(),
    }
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) | Some(Value::Bool(false)) => false,
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Object(m)) => !m.is_empty(),
        Some(Value::Array(a)) => !a.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::Bool(true)) => true,
    }
}

pub fn run(data_path: &std::path::Path, query: Option<&str>, items: bool) -> Result<Outcome, String> {
    let raw = std::fs::read(data_path).map_err(|e| format!("actions.json: {e}"))?;
    let data: Value = serde_json::from_slice(&raw).map_err(|e| format!("actions.json: {e}"))?;
    let sets = data.get("sets").and_then(Value::as_object).ok_or("actions.json: sets")?;
    let actions = data.get("actions").and_then(Value::as_object).ok_or("actions.json: actions")?;
    let syn = synonyms();
    let qs: Vec<String> = query.unwrap_or("").to_lowercase().split_whitespace().map(String::from).collect();
    let empty = Value::Object(Default::default());
    let mut names: Vec<&String> = actions.keys().collect();
    names.sort();
    let mut o = Outcome::default();
    let mut hits = 0;
    for name in names {
        let v = &actions[name.as_str()];
        let set = text(v, "set");
        let st = sets.get(set).unwrap_or(&empty);
        let say = if !text(v, "desc").is_empty() { text(v, "desc") } else { text(v, "words") };
        let hay = [name.as_str(), set, text(v, "desc"), text(v, "words"), text(st, "desc")].join(" ").to_lowercase();
        let flat = hay.replace(' ', "");
        let ok = qs.iter().all(|q| {
            let alts: Vec<&str> = syn.get(q.as_str()).cloned().unwrap_or_else(|| vec![q.as_str()]);
            alts.iter().any(|x| hay.contains(x) || flat.contains(x))
        });
        if !ok {
            continue;
        }
        hits += 1;
        let mut line = name.clone();
        if !say.is_empty() {
            line += &format!(" — {say}");
        }
        if !set.is_empty() {
            line += &format!("  [셋 {set}");
            if !text(st, "desc").is_empty() {
                line += &format!(": {}", text(st, "desc"));
            }
            line += "]";
        }
        if items && truthy(st.get("items")) {
            if let Some(m) = st.get("items").and_then(Value::as_object) {
                for (k, x) in m {
                    line += &format!("\n    {k}:{}", py_str(x.get("type").unwrap_or(&Value::Null)));
                    if let Some(d) = x.get("default") {
                        line += &format!("={}", py_str(d));
                    }
                    if !text(x, "desc").is_empty() {
                        line += &format!("  {}", text(x, "desc"));
                    }
                }
            }
        }
        o.print(&line);
    }
    if hits == 0 {
        o.say("맞는 액션이 없습니다. 낱말을 줄이거나 영어 이름의 일부로 찾아보세요.");
    }
    Ok(o)
}
