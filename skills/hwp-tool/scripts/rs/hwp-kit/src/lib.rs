pub mod diff;
pub mod doc;
pub mod dom;
pub mod formmap;
pub mod plan;
pub mod py;
pub mod read;

use serde_json::Value;
pub use hwpa_out::Outcome;
use std::path::{Path, PathBuf};

const USAGE: &str = "쓰는 법: hwp-kit form-map <파일> | hwp-kit form-ops <파일> --data <JSON 파일 또는 JSON 글> | hwp-kit diff <앞 파일> <뒤 파일> [--json]";


fn spots_of(file: &Path) -> Result<formmap::Spots, String> {
    let (path, _tmp) = if doc::is_ole(file)? {
        let (p, t) = doc::hwp_to_hwpx(file)?;
        (p, Some(t))
    } else {
        (file.to_path_buf(), None)
    };
    let d = doc::Doc::open(&path, true).map_err(|e| format!("미지원: {e}"))?;
    formmap::scan(file, &d)
}

fn load_data(arg: &str) -> Result<serde_json::Map<String, Value>, String> {
    let raw = py::strip(arg);
    let text = if raw.starts_with('{') {
        raw.to_string()
    } else {
        let bytes = std::fs::read(arg).map_err(|e| format!("미지원: 값 파일 읽기({e})"))?;
        if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
            return Err("미지원: BOM이 붙은 값 파일".into());
        }
        String::from_utf8(bytes).map_err(|_| "미지원: UTF-8이 아닌 값 파일".to_string())?
    };
    match serde_json::from_str::<Value>(&text) {
        Ok(Value::Object(m)) => Ok(m),
        Ok(_) => Err("미지원: 값 JSON이 {묶음: …} 모양이 아님".into()),
        Err(_) => Err("미지원: 값 JSON 해석".into()),
    }
}

fn read_units(p: &Path) -> Result<Vec<read::Unit>, String> {
    let mut head = [0u8; 4];
    {
        use std::io::Read;
        let mut f = std::fs::File::open(p).map_err(|e| format!("미지원: 열기({e})"))?;
        let n = f.read(&mut head).map_err(|e| format!("미지원: 읽기({e})"))?;
        if n < 4 {
            return Err("미지원: 글자 파일 읽기".into());
        }
    }
    if head == [0xd0, 0xcf, 0x11, 0xe0] {
        return read::read_hwp5(p);
    }
    if head == *b"PK\x03\x04" {
        return read::read_hwpx(p).map_err(|e| if e.starts_with("미지원") { e } else { format!("미지원: hwpx 읽기({e})") });
    }
    Err("미지원: hwp·hwpx가 아닌 형식".into())
}

fn run(args: &[String], o: &mut Outcome) -> Result<i32, String> {
    let cmd = args.first().map(String::as_str).unwrap_or("");
    match cmd {
        "form-map" => {
            let [_, file] = args else { return Err(USAGE.into()) };
            let s = spots_of(&PathBuf::from(file))?;
            o.out.extend_from_slice((format!("{}\n", py::dumps(&formmap::to_json(&s)))).as_bytes());
            Ok(0)
        }
        "form-ops" => {
            let [_, file, flag, data] = args else { return Err(USAGE.into()) };
            if flag != "--data" {
                return Err(USAGE.into());
            }
            let data = load_data(data)?;
            let s = spots_of(&PathBuf::from(file))?;
            let p = plan::plan(&s, &data)?;
            for line in &p.report {
                o.say(line);
            }
            match p.ops {
                Some(ops) => {
                    o.out.extend_from_slice((format!("{}\n", py::dumps(&Value::Array(ops)))).as_bytes());
                    Ok(0)
                }
                None => {
                    for line in &p.problems {
                        o.say(&format!("문제: {line}"));
                    }
                    o.say("저장하지 않았습니다. 위 문제를 고치세요(form-map으로 자리 이름을 다시 보세요).");
                    Ok(1)
                }
            }
        }
        "diff" => {
            let (paths, json): (Vec<&String>, bool) = {
                let json = args[1..].iter().any(|a| a == "--json");
                (args[1..].iter().filter(|a| *a != "--json").collect(), json)
            };
            let [a, b] = paths.as_slice() else { return Err(USAGE.into()) };
            let ua = read_units(Path::new(a.as_str()))?;
            let ub = read_units(Path::new(b.as_str()))?;
            let res = diff::diff(&ua, &ub);
            if json {
                o.out.extend_from_slice((py::dumps(&res)).as_bytes());
            } else {
                o.out.extend_from_slice((format!("{}\n", diff::to_text(&res))).as_bytes());
            }
            Ok(0)
        }
        _ => Err(USAGE.into()),
    }
}

pub fn cli(argv: &[String]) -> Outcome {
    let mut o = Outcome::default();
    match run(argv, &mut o) {
        Ok(code) => {
            o.code = code;
            o
        }
        Err(e) => {
            let e = if e.starts_with("미지원") || e == USAGE { e } else { format!("미지원: {e}") };
            let mut f = Outcome::fail(2, e);
            f.err.insert_str(0, &o.err);
            f
        }
    }
}
