mod body;
mod check;
mod container;
mod heads;
mod model;
mod records;
mod render;

use model::{Block, Fail, Info, Item, Res};
use std::io::Write;
use std::time::Instant;

struct Args {
    file: String,
    format: String,
    output: Option<String>,
}

fn parse_args() -> Result<Args, String> {
    let mut file = None;
    let mut format = "md".to_string();
    let mut output = None;
    let mut it = std::env::args().skip(1);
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

fn text_mode(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() + s.len() / 16);
    for &b in s.as_bytes() {
        if b == b'\n' {
            out.push(b'\r');
        }
        out.push(b);
    }
    out
}

fn run(a: &Args) -> Res<()> {
    let t0 = Instant::now();
    let doc = container::open(&a.file)?;
    let di = records::Tree::build(records::read_records(&doc.docinfo)?);
    di.validate()?;
    check::docinfo(&di.recs)?;
    let mut heads = heads::Heads::from_docinfo(&di.recs)?;
    let mut blocks: Vec<Block> = Vec::new();
    for raw in &doc.sections {
        let tree = records::Tree::build(records::read_records(raw)?);
        blocks.extend(body::Builder::section(&tree, &mut heads)?);
    }
    let info = Info { version: doc.version, compressed: doc.compressed, sections: doc.sections.len() };
    let items: Vec<Item> = heads.wrap(blocks);
    let text = match a.format.as_str() {
        "json" => render::to_json(&items, &info),
        "text" => render::to_text(&items),
        _ => render::to_markdown(&items),
    };
    let bytes = text_mode(&text);
    match &a.output {
        Some(path) => {
            if let Some(dir) = std::path::Path::new(path).parent() {
                if !dir.as_os_str().is_empty() {
                    std::fs::create_dir_all(dir).map_err(|e| Fail(format!("폴더 만들기 실패: {e}")))?;
                }
            }
            std::fs::write(path, &bytes).map_err(|e| Fail(format!("쓰기 실패: {e}")))?;
            eprintln!("저장: {path}");
        }
        None => {
            let mut so = std::io::stdout().lock();
            so.write_all(&bytes).map_err(|e| Fail(format!("쓰기 실패: {e}")))?;
            so.flush().map_err(|e| Fail(format!("쓰기 실패: {e}")))?;
        }
    }
    let paras = items.iter().filter(|i| matches!(i, Item::Body(Block::P(_)))).count();
    let tables = items.iter().filter(|i| matches!(i, Item::Body(Block::Table(_)))).count();
    eprintln!("{} · 문단 {} · 표 {} · {:.2}초", info.format(), paras, tables, t0.elapsed().as_secs_f64());
    Ok(())
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("쓰는 법: hwp-read 파일.hwp [--format md|text|json] [-o 결과] ({e})");
            std::process::exit(64);
        }
    };
    if let Err(Fail(msg)) = run(&args) {
        eprintln!("읽기 실패: {msg}");
        std::process::exit(2);
    }
}
