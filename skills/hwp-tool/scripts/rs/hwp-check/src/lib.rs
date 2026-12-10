pub mod checks;
pub mod model;
pub mod pagemap;

pub use hwpa_out::Outcome;

pub fn cli(args: &[String]) -> Outcome {
    let mut file = None;
    let mut opts = serde_json::Value::Object(Default::default());
    let mut only = Vec::new();
    let mut skip = Vec::new();
    let mut list = false;
    let mut strict = true;
    let mut cut_error = false;
    let mut layout = None;
    let mut relaid = None;
    let mut from_hwpx = false;
    let mut npages: Option<usize> = None;
    let mut compare = None;
    let mut i = 0;
    let split = |s: &str| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect::<Vec<_>>();
    while i < args.len() {
        match args[i].as_str() {
            "--options" => {
                i += 1;
                let p = args.get(i).cloned().unwrap_or_default();
                match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())) {
                    Ok(v) => opts = v,
                    Err(e) => return Outcome::fail(2, format!("검사 설정 파일을 읽지 못함({p}): {e}")),
                }
            }
            "--only" => {
                i += 1;
                only = split(args.get(i).map(|s| s.as_str()).unwrap_or(""));
            }
            "--skip" => {
                i += 1;
                skip = split(args.get(i).map(|s| s.as_str()).unwrap_or(""));
            }
            "--list" => list = true,
            "--lenient" => strict = false,
            "--cut-error" => cut_error = true,
            "--layout-from" => {
                i += 1;
                from_hwpx = args.get(i).map(|s| s == "hwpx").unwrap_or(false);
            }
            "--pages" => {
                i += 1;
                npages = args.get(i).and_then(|s| s.parse().ok());
            }
            "--compare" => {
                i += 1;
                compare = args.get(i).cloned();
            }
            "--relaid" => {
                i += 1;
                relaid = args.get(i).cloned();
            }
            "--layout" => {
                i += 1;
                let p = args.get(i).cloned().unwrap_or_default();
                match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).map_err(|e| e.to_string())) {
                    Ok(v) => layout = Some(v),
                    Err(e) => return Outcome::fail(2, format!("쪽 배치 파일을 읽지 못함({p}): {e}")),
                }
            }
            a => file = Some(a.to_string()),
        }
        i += 1;
    }
    if list {
        let v: Vec<_> = checks::registry()
            .iter()
            .map(|c| serde_json::json!({"이름": c.id, "종류": c.name, "수준": if c.level == checks::Level::Error {"오류"} else {"경고"}, "기본": c.on}))
            .collect();
        let mut o = Outcome::default();
        o.print(&serde_json::to_string_pretty(&v).unwrap());
        return o;
    }
    let Some(file) = file else {
        return Outcome::fail(2, "쓰는 법: hwp-check <file.hwpx> [--options opts.json] [--only 이름,이름] [--skip 이름,이름] [--layout 쪽.json] [--relaid 다시저장.hwpx] [--lenient] [--cut-error] [--list]");
    };
    let d = match model::Doc::open(&file) {
        Ok(d) => d,
        Err(e) => return Outcome::fail(1, e.to_string()),
    };
    if let Some(c) = compare {
        let v: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&c).unwrap_or_default()).unwrap_or_default();
        let pdf = v.get("layout").cloned().unwrap_or(v);
        let mut o = Outcome::default();
        o.print(&pagemap::compare(&d, &pdf).to_string());
        return o;
    }
    if from_hwpx && layout.is_none() {
        let src = relaid.clone().unwrap_or_else(|| file.clone());
        layout = model::Doc::open(&src).ok().and_then(|r| pagemap::layout(&r, npages));
        if let (Some(p), Some(l)) = (std::env::var_os("HWP_CHECK_MAP_OUT"), layout.as_ref()) {
            let _ = std::fs::write(p, l.to_string());
        }
    }
    let out = checks::run_all(&d, &checks::Opts { raw: opts, strict, layout, relaid, cut_error }, &only, &skip);
    let s = serde_json::to_string(&out).unwrap();
    let mut o = Outcome::default();
    o.print(&s);
    o
}
