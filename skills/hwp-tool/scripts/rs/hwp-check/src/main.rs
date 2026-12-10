mod checks;
mod model;

use std::io::Write;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut file = None;
    let mut opts = serde_json::Value::Object(Default::default());
    let mut only = Vec::new();
    let mut skip = Vec::new();
    let mut list = false;
    let mut strict = true;
    let mut cut_error = false;
    let mut layout = None;
    let mut relaid = None;
    let mut i = 0;
    let split = |s: &str| s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect::<Vec<_>>();
    while i < args.len() {
        match args[i].as_str() {
            "--options" => {
                i += 1;
                let p = args.get(i).cloned().unwrap_or_default();
                match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str(&s).map_err(|e| e.to_string())) {
                    Ok(v) => opts = v,
                    Err(e) => {
                        eprintln!("검사 설정 파일을 읽지 못함({p}): {e}");
                        std::process::exit(2);
                    }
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
            "--relaid" => {
                i += 1;
                relaid = args.get(i).cloned();
            }
            "--layout" => {
                i += 1;
                let p = args.get(i).cloned().unwrap_or_default();
                match std::fs::read_to_string(&p).map_err(|e| e.to_string()).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).map_err(|e| e.to_string())) {
                    Ok(v) => layout = Some(v),
                    Err(e) => {
                        eprintln!("쪽 배치 파일을 읽지 못함({p}): {e}");
                        std::process::exit(2);
                    }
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
        println!("{}", serde_json::to_string_pretty(&v).unwrap());
        return;
    }
    let Some(file) = file else {
        eprintln!("쓰는 법: hwp-check <file.hwpx> [--options opts.json] [--only 이름,이름] [--skip 이름,이름] [--layout 쪽.json] [--relaid 다시저장.hwpx] [--lenient] [--cut-error] [--list]");
        std::process::exit(2);
    };
    let d = match model::Doc::open(&file) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let out = checks::run_all(&d, &checks::Opts { raw: opts, strict, layout, relaid, cut_error }, &only, &skip);
    let s = serde_json::to_string(&out).unwrap();
    let mut so = std::io::stdout().lock();
    let _ = so.write_all(s.as_bytes());
    let _ = so.write_all(b"\n");
}
