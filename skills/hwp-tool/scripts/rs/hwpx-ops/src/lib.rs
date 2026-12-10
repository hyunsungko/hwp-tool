pub mod dom;
pub mod doc;
pub mod ops;
pub mod pyre;
pub mod merge;
pub mod val;

pub use hwpa_out::Outcome;

fn default_blank() -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    Ok(exe.parent().and_then(|p| p.parent()).ok_or("exe 위치")?.join("data").join("blank.hwpx").to_string_lossy().into_owned())
}

pub fn apply(src: Option<&str>, out: &str, list: &[serde_json::Value], blank: Option<&str>) -> Result<Vec<String>, String> {
    if !out.to_lowercase().ends_with(".hwpx") {
        return Err("미지원: 출력이 .hwpx가 아님".into());
    }
    let parsed = ops::parse_all(list)?;
    let (path, new) = match src {
        None => (match blank {
            Some(b) => b.to_string(),
            None => default_blank()?,
        }, true),
        Some(src) => {
            let mut h = [0u8; 4];
            use std::io::Read;
            std::fs::File::open(src).and_then(|mut f| f.read_exact(&mut h)).map_err(|e| format!("원본: {e}"))?;
            if h == [0xd0, 0xcf, 0x11, 0xe0] {
                return Err("미지원: HWP 원본".into());
            }
            (src.to_string(), false)
        }
    };
    let mut d = doc::Doc::open(&path, new)?;
    let mut ed = ops::Editor::new();
    let mut lines = vec![];
    for (i, (name, o)) in parsed.iter().enumerate() {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| ed.apply(&mut d, o)));
        match r {
            Ok(Ok(s)) => lines.push(format!("[{}] {}: {}", i + 1, name, s)),
            Ok(Err(e)) => return Err(format!("[{}] {}: 실패 — {}", i + 1, name, e)),
            Err(_) => return Err(format!("[{}] {}: 내부 오류", i + 1, name)),
        }
    }
    d.save(out)?;
    Ok(lines)
}

fn run(src: &str, out: &str, ops_path: &str, blank: Option<&str>) -> Result<Vec<String>, String> {
    if !out.to_lowercase().ends_with(".hwpx") {
        return Err("미지원: 출력이 .hwpx가 아님".into());
    }
    let raw = std::fs::read(ops_path).map_err(|e| format!("ops 파일: {e}"))?;
    let json: serde_json::Value = serde_json::from_slice(&raw).map_err(|e| format!("ops JSON: {e}"))?;
    let list = json.as_array().ok_or("ops는 목록이어야 합니다")?;
    apply(if src == "new" { None } else { Some(src) }, out, list, blank)
}

pub fn cli(argv: &[String]) -> Outcome {
    let mut pos = vec![];
    let mut blank = None;
    let mut i = 0;
    while i < argv.len() {
        if argv[i] == "--blank" && i + 1 < argv.len() {
            blank = Some(argv[i + 1].clone());
            i += 2;
        } else {
            pos.push(argv[i].clone());
            i += 1;
        }
    }
    if pos.len() != 3 {
        return Outcome::fail(2, "쓰는 법: hwpx-ops <in.hwpx|new> <out.hwpx> <ops.json> [--blank path]");
    }
    match run(&pos[0], &pos[1], &pos[2], blank.as_deref()) {
        Ok(lines) => {
            let mut o = Outcome::default();
            for l in lines {
                o.print(&l);
            }
            o
        }
        Err(e) => Outcome::fail(3, e),
    }
}
