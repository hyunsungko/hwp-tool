pub mod body;
pub mod check;
pub mod container;
pub mod extra;
pub mod fields;
pub mod heads;
pub mod hwpx;
pub mod model;
pub mod outline;
pub mod records;
pub mod render;

pub use hwpa_out::Outcome;

use model::{Block, Fail, Info, Item, Res};
use std::time::Instant;

pub struct Args {
    pub file: String,
    pub format: String,
    pub output: Option<String>,
}

pub fn parse_args(argv: &[String]) -> Result<Args, String> {
    let mut file = None;
    let mut format = "md".to_string();
    let mut output = None;
    let mut it = argv.iter().cloned();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--format" => format = it.next().ok_or("--format 값이 없음")?,
            "-o" | "--output" => output = Some(it.next().ok_or("-o 값이 없음")?),
            _ if file.is_none() => file = Some(a),
            _ => return Err(format!("모르는 인자: {a}")),
        }
    }
    if !matches!(format.as_str(), "md" | "text" | "json") {
        return Err(format!("모르는 형식: {format}"));
    }
    Ok(Args { file: file.ok_or("파일 이름이 없음")?, format, output })
}

pub fn text_mode(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() + s.len() / 16);
    for &b in s.as_bytes() {
        if b == b'\n' {
            out.push(b'\r');
        }
        out.push(b);
    }
    out
}

fn is_zip(file: &str) -> bool {
    use std::io::Read;
    let mut h = [0u8; 4];
    std::fs::File::open(file).and_then(|mut f| f.read_exact(&mut h)).is_ok() && &h == b"PK"
}

fn hwp5(file: &str) -> Res<(Vec<Item>, Info)> {
    let doc = container::open(file)?;
    let di = records::Tree::build(records::read_records(&doc.docinfo)?);
    di.validate()?;
    check::docinfo(&di.recs)?;
    let mut heads = heads::Heads::from_docinfo(&di.recs)?;
    let mut blocks: Vec<Block> = Vec::new();
    for raw in &doc.sections {
        let tree = records::Tree::build(records::read_records(raw)?);
        blocks.extend(body::Builder::section(&tree, &mut heads)?);
    }
    let info = Info::Hwp5 { version: doc.version, compressed: doc.compressed, sections: doc.sections.len() };
    Ok((heads.wrap(blocks), info))
}

pub struct Reading {
    pub text: String,
    pub summary: String,
}

pub fn items(file: &str) -> Res<(Vec<Item>, Info)> {
    if is_zip(file) {
        let (items, sections) = hwpx::read(file)?;
        Ok((items, Info::Hwpx { sections }))
    } else {
        hwp5(file)
    }
}

pub fn read(file: &str, format: &str) -> Res<Reading> {
    let t0 = Instant::now();
    let (items, info) = items(file)?;
    let text = match format {
        "json" => render::to_json(&items, &info),
        "text" => render::to_text(&items),
        _ => render::to_markdown(&items),
    };
    let paras = items.iter().filter(|i| matches!(i, Item::Body(Block::P(_)))).count();
    let tables = items.iter().filter(|i| matches!(i, Item::Body(Block::Table(_)))).count();
    let summary = format!("{} · 문단 {} · 표 {} · {:.2}초", info.format(), paras, tables, t0.elapsed().as_secs_f64());
    Ok(Reading { text, summary })
}

fn run(a: &Args) -> Res<Outcome> {
    let r = read(&a.file, &a.format)?;
    let bytes = text_mode(&r.text);
    let mut o = Outcome::default();
    match &a.output {
        Some(path) => {
            if let Some(dir) = std::path::Path::new(path).parent() {
                if !dir.as_os_str().is_empty() {
                    std::fs::create_dir_all(dir).map_err(|e| Fail(format!("폴더 만들기 실패: {e}")))?;
                }
            }
            std::fs::write(path, &bytes).map_err(|e| Fail(format!("쓰기 실패: {e}")))?;
            o.say(&format!("저장: {path}"));
        }
        None => o.out = bytes,
    }
    o.say(&r.summary);
    Ok(o)
}

pub fn cli(argv: &[String]) -> Outcome {
    if let Some(o) = extra::dispatch(argv) {
        return o;
    }
    let args = match parse_args(argv) {
        Ok(a) => a,
        Err(e) => return Outcome::fail(64, format!("쓰는 법: hwp-read 파일.hwp [--format md|text|json] [-o 결과] ({e})")),
    };
    match run(&args) {
        Ok(o) => o,
        Err(Fail(msg)) => Outcome::fail(2, format!("읽기 실패: {msg}")),
    }
}
