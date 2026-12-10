use hwpa_hancom::{connect, connect_or_spawn, Error, Reply};
use serde_json::{json, Value};
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "hancom ping | layout SRC DST | page-images SRC DIR [DPI] | page-count SRC | pdf SRC DST | \
ops SRC|new DST OPS.json [--keep-going] | page-text SRC [N] | convert SRC DST [--single-file] [--plus] | shutdown";

fn show(r: &Reply) -> Value {
    for l in &r.lines {
        eprintln!("{l}");
    }
    r.raw.clone()
}

fn run(args: &[String]) -> Result<Value, Error> {
    let a = |i: usize| -> Result<&str, Error> {
        args.get(i).map(String::as_str).ok_or_else(|| Error::Protocol(format!("인자가 모자람\n{USAGE}")))
    };
    let flag = |f: &str| args.iter().any(|x| x == f);
    if a(0)? == "shutdown" {
        return match connect() {
            Ok(c) => c.shutdown().map(|_| json!({"ok": true})),
            Err(Error::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({"ok": true, "running": false})),
            Err(e) => Err(e),
        };
    }
    let mut c = connect_or_spawn()?;
    Ok(match a(0)? {
        "ping" | "version" => {
            let p = c.ping()?;
            json!({"version": p.version, "pid": p.pid, "hidden": p.hidden, "started": p.started, "hancom_pid": p.hancom_pid})
        }
        "layout" => show(&c.layout(Path::new(a(1)?), Path::new(a(2)?))?),
        "page-images" => {
            let dpi = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(80);
            show(&c.page_images(Path::new(a(1)?), Path::new(a(2)?), dpi, None)?.reply)
        }
        "page-count" => show(&c.page_count(Path::new(a(1)?))?.reply),
        "pdf" => show(&c.pdf(Path::new(a(1)?), Path::new(a(2)?))?.reply),
        "ops" => {
            let text = std::fs::read_to_string(a(3)?)?;
            let v: Value = serde_json::from_str(&text).map_err(|e| Error::Protocol(e.to_string()))?;
            let ops = if v.is_array() { v } else { v["ops"].clone() };
            let src = a(1)?;
            let src = if src == "new" { None } else { Some(Path::new(src)) };
            show(&c.ops(src, Path::new(a(2)?), &ops, flag("--keep-going"))?)
        }
        "page-text" => {
            let n = args.get(2).and_then(|s| s.parse().ok());
            show(&c.page_text(Path::new(a(1)?), n)?.reply)
        }
        "convert" => show(&c.convert(Path::new(a(1)?), Path::new(a(2)?), flag("--single-file"), flag("--plus"))?),
        other => return Err(Error::Protocol(format!("모르는 명령: {other}\n{USAGE}"))),
    })
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    }
    match run(&args) {
        Ok(v) => {
            println!("{v}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            if let Error::Server { lines, .. } = &e {
                for l in lines {
                    eprintln!("{l}");
                }
            }
            println!("{}", json!({"ok": false, "error": e.to_string()}));
            ExitCode::from(1)
        }
    }
}
